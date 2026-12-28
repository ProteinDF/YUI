//! プラグイン API（architecture.md §6.4）: プラグインが YUI に送る要求に答える。
//!
//! メソッドは `docs/plugins/openrpc.json`（OpenRPC の文書）に書き、アプリに組み込んで `rpc.discover` で返す。
//! `initialize` のメソッド一覧も、同じ文書から取る。`structure/get` と `selection/get` は、アプリの状態を読むので、
//! アプリの更新ループ（`Message::PluginApi`）で答える。そうすると、答えは利用者が見ているものと一致する。
//! 要求に答えるスレッド（プラグインごとに 1 本）は、更新ループの答えを待つだけである。

use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use iced::futures::StreamExt;
use rmpv::Value as Mp;
use serde_json::{Value, json};
use yui_core::atom_group::{ModelAtomRange, iter_flat_atoms};
use yui_core::state::AppState;

use crate::app::Message;
use crate::plugin_process::child::ApiHandler;
use crate::plugin_process::private_files::{create_private_dir, random_dir, write_private_file};
use crate::plugin_process::protocol::RpcError;

/// 組み込んだ OpenRPC の文書
const OPENRPC: &str = include_str!("../../docs/plugins/openrpc.json");

/// アプリの更新ループの答えを待つ時間。過ぎたら、プラグインにエラーを返す。
const APP_ANSWER_WAIT: Duration = Duration::from_secs(10);

/// 構造のファイルの形式（`format`）と版（`format_version`）
pub const STRUCTURE_FORMAT: &str = "yui.structure";
pub const STRUCTURE_FORMAT_VERSION: u64 = 1;

/// この YUI が答える API の OpenRPC 文書（`rpc.discover` の答え）
pub fn document() -> &'static Value {
    static DOCUMENT: OnceLock<Value> = OnceLock::new();
    DOCUMENT.get_or_init(|| serde_json::from_str(OPENRPC).expect("openrpc.json is valid JSON"))
}

/// 文書に書かれたメソッドの名前（`initialize` の `api.methods`）
pub fn method_names() -> Vec<String> {
    document()["methods"]
        .as_array()
        .map(|methods| {
            methods
                .iter()
                .filter_map(|m| m["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// アプリの更新ループが答えるメソッド
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMethod {
    StructureGet,
    SelectionGet,
}

impl AppMethod {
    /// 答えるメソッドの全部。ここにないものは `from_name` で見つからず、答えない。
    const ALL: [AppMethod; 2] = [AppMethod::StructureGet, AppMethod::SelectionGet];

    fn name(self) -> &'static str {
        match self {
            AppMethod::StructureGet => "structure/get",
            AppMethod::SelectionGet => "selection/get",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|method| method.name() == name)
    }
}

/// 更新ループを通さずに答えるメソッド
const DISCOVER: &str = "rpc.discover";

type Answer = Result<Value, RpcError>;

/// プラグインからの要求 1 つ。アプリの更新ループが `answer` で答える（1 回だけ）。
#[derive(Debug, Clone)]
pub struct ApiCall {
    pub plugin: String,
    pub method: AppMethod,
    files: Arc<PluginFiles>,
    /// 答えの送り先。答えたあとと、待つのをやめたあとは `None`。
    reply: Arc<Mutex<Option<mpsc::Sender<Answer>>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

type CallSender = iced::futures::channel::mpsc::UnboundedSender<ApiCall>;
type CallReceiver = iced::futures::channel::mpsc::UnboundedReceiver<ApiCall>;

/// 要求のスレッドからアプリへの、要求の通り道（受け口は、購読が 1 度だけ取り出す）
fn calls() -> &'static (CallSender, Mutex<Option<CallReceiver>>) {
    static CALLS: OnceLock<(CallSender, Mutex<Option<CallReceiver>>)> = OnceLock::new();
    CALLS.get_or_init(|| {
        let (tx, rx) = iced::futures::channel::mpsc::unbounded();
        (tx, Mutex::new(Some(rx)))
    })
}

/// アプリが要求を受け取る購読（`Yui::subscription` に常に入れる）
pub fn subscription() -> iced::Subscription<Message> {
    iced::Subscription::run_with((), connect_calls)
}

#[allow(clippy::ptr_arg, clippy::trivially_copy_pass_by_ref)]
fn connect_calls(_: &()) -> iced::futures::stream::BoxStream<'static, Message> {
    iced::stream::channel(
        16,
        |mut output: iced::futures::channel::mpsc::Sender<Message>| async move {
            use iced::futures::SinkExt;
            let Some(mut receiver) = lock(&calls().1).take() else {
                return;
            };
            while let Some(call) = receiver.next().await {
                if output.send(Message::PluginApi(call)).await.is_err() {
                    break;
                }
            }
        },
    )
    .boxed()
}

/// プラグイン API。プラグインのプロセスごとに 1 つ作る。
pub struct PluginApi {
    files: Arc<PluginFiles>,
}

impl PluginApi {
    pub fn new(plugin: &str) -> Self {
        Self {
            files: Arc::new(PluginFiles::new(plugin)),
        }
    }
}

impl ApiHandler for PluginApi {
    fn handle(&self, plugin: &str, method: &str, params: Value) -> Result<Value, RpcError> {
        match method {
            DISCOVER => {
                no_params(&params)?;
                Ok(document().clone())
            }
            other => match AppMethod::from_name(other) {
                Some(app_method) => {
                    no_params(&params)?;
                    ask_app(plugin, app_method, &self.files, APP_ANSWER_WAIT)
                }
                None => Err(RpcError::method_not_found(other)),
            },
        }
    }

    fn command_started(&self) {
        self.files.command_started();
    }

    fn command_finished(&self) {
        self.files.command_finished();
    }

    fn stopped(&self) {
        self.files.stop();
    }
}

/// `params` がない（省く、`null`、空の連想配列か配列）ことを確かめる
fn no_params(params: &Value) -> Result<(), RpcError> {
    let empty = match params {
        Value::Null => true,
        Value::Object(map) => map.is_empty(),
        Value::Array(list) => list.is_empty(),
        _ => false,
    };
    if empty {
        Ok(())
    } else {
        Err(RpcError::invalid_params("this method takes no params"))
    }
}

/// アプリの更新ループに頼んで、答えを最大 `wait` 待つ
fn ask_app(plugin: &str, method: AppMethod, files: &Arc<PluginFiles>, wait: Duration) -> Answer {
    let (tx, rx) = mpsc::channel();
    let reply = Arc::new(Mutex::new(Some(tx)));
    let call = ApiCall {
        plugin: plugin.to_string(),
        method,
        files: files.clone(),
        reply: reply.clone(),
    };
    calls()
        .0
        .unbounded_send(call)
        .map_err(|_| RpcError::internal("the app is not running"))?;
    match rx.recv_timeout(wait) {
        Ok(answer) => answer,
        Err(RecvTimeoutError::Timeout) => {
            // 送り先を外して、後から処理されないようにする。答えを作っている最中なら、`lock` はそれが終わるのを
            // 待つので、その答えを使う。
            lock(&reply).take();
            rx.try_recv()
                .unwrap_or_else(|_| Err(RpcError::internal("the app did not answer in time")))
        }
        Err(RecvTimeoutError::Disconnected) => {
            Err(RpcError::internal("the app dropped the request"))
        }
    }
}

// ---------------------------------------------------------------------------
// アプリの更新ループの側
// ---------------------------------------------------------------------------

/// 答えるのに使う、アプリの状態の参照
pub struct ApiContext<'a> {
    pub state: &'a AppState,
    pub model_atom_ranges: &'a [ModelAtomRange],
    pub selection: &'a BTreeSet<u32>,
}

impl ApiContext<'_> {
    /// 今表示しているモデルの原子の id の範囲。モデルが決まっていなければ全部（`None`）。
    /// 表示モデルの名前が構造にないときは、空の範囲（`Some(1..=0)`）。
    fn active_range(&self) -> Option<(u32, u32)> {
        let model = self.state.active_model.as_deref()?;
        Some(
            self.model_atom_ranges
                .iter()
                .find(|r| r.model_key == model)
                .map_or((1, 0), |r| (r.start_id, r.end_id)),
        )
    }
}

/// 要求に答える（更新ループから呼ぶ）。止まったプラグインの要求と、待つのをやめた要求は、処理しない
/// （誰も消さないファイルを作らないため）。
pub fn answer(call: &ApiCall, context: &ApiContext<'_>) {
    // 答えを送るまで持ち続ける。途中で待つのをやめられて、ファイルだけが残ることはない。
    let mut reply = lock(&call.reply);
    let Some(tx) = reply.take() else { return };
    if call.files.is_stopped() {
        return;
    }
    let answer = match call.method {
        AppMethod::StructureGet => structure_get(&call.files, context),
        AppMethod::SelectionGet => Ok(selection_get(context)),
    };
    let _ = tx.send(answer);
}

/// `selection/get`: 選択している原子の id（昇順。表示しているモデルの原子だけ）
fn selection_get(context: &ApiContext<'_>) -> Value {
    let range = context.active_range();
    let atoms: Vec<u32> = context
        .selection
        .iter()
        .copied()
        .filter(|id| range.is_none_or(|(start, end)| (start..=end).contains(id)))
        .collect();
    json!({ "atoms": atoms })
}

/// `structure/get`: 構造をファイルに書いて、その場所と数を返す
fn structure_get(files: &PluginFiles, context: &ApiContext<'_>) -> Answer {
    let Some((value, atom_count, bond_count)) = structure_value(context) else {
        return Ok(Value::Null);
    };
    let mut bytes = Vec::new();
    rmpv::encode::write_value(&mut bytes, &value)
        .map_err(|e| RpcError::internal(format!("cannot encode the structure ({e})")))?;
    let path = files
        .write("structure", "msgpack", &bytes)
        .map_err(|e| RpcError::internal(format!("cannot write the structure file ({e})")))?;
    Ok(json!({
        "path": path.to_string_lossy(),
        "atomCount": atom_count,
        "bondCount": bond_count,
    }))
}

/// 構造のファイルの内容（`yui.structure`）と、原子と結合の数。構造がなければ `None`。
///
/// 原子の座標は、今のフレームのもの（軌跡のフレームは `molecule` の座標に反映されている）。
/// 原子の id は、選択と同じ（`iter_flat_atoms` の連番）。
pub fn structure_value(context: &ApiContext<'_>) -> Option<(Mp, usize, usize)> {
    let state = context.state;
    let atom_group = state.atom_group.as_ref()?;
    let all = &state.molecule.atoms;
    if all.is_empty() {
        return None;
    }
    // 原子の名前は、木から取る（`molecule` は名前を持たない）。数が合わなければ空にする。
    let names: Vec<&str> = iter_flat_atoms(atom_group)
        .map(|flat| flat.atom.name.as_str())
        .collect();
    let has_names = names.len() == all.len();

    let range = context.active_range();
    let in_range = |id: u32| range.is_none_or(|(start, end)| (start..=end).contains(&id));
    let atoms: Vec<(usize, &yui_core::state::Atom)> = all
        .iter()
        .enumerate()
        .filter(|(_, atom)| in_range(atom.id))
        .collect();

    let column = |f: &dyn Fn(usize, &yui_core::state::Atom) -> Mp| -> Mp {
        Mp::Array(atoms.iter().map(|&(i, atom)| f(i, atom)).collect())
    };
    let atom_columns = Mp::Map(vec![
        (Mp::from("id"), column(&|_, a| Mp::from(a.id))),
        (
            Mp::from("name"),
            column(&|i, _| Mp::from(if has_names { names[i] } else { "" })),
        ),
        (
            Mp::from("element"),
            column(&|_, a| Mp::from(a.element.as_str())),
        ),
        (Mp::from("x"), column(&|_, a| Mp::F32(a.position[0]))),
        (Mp::from("y"), column(&|_, a| Mp::F32(a.position[1]))),
        (Mp::from("z"), column(&|_, a| Mp::F32(a.position[2]))),
        (
            Mp::from("residue_name"),
            column(&|_, a| Mp::from(a.residue_name.as_str())),
        ),
        (
            Mp::from("residue_index"),
            column(&|_, a| Mp::from(a.residue_index)),
        ),
        (
            Mp::from("chain"),
            column(&|_, a| Mp::from(a.chain_id.as_str())),
        ),
    ]);

    let bonds: Vec<_> = state
        .molecule
        .bonds
        .iter()
        .filter(|b| in_range(b.atom_a) && in_range(b.atom_b))
        .collect();
    let bond_columns = Mp::Map(vec![
        (
            Mp::from("a"),
            Mp::Array(bonds.iter().map(|b| Mp::from(b.atom_a)).collect()),
        ),
        (
            Mp::from("b"),
            Mp::Array(bonds.iter().map(|b| Mp::from(b.atom_b)).collect()),
        ),
        (
            Mp::from("order"),
            Mp::Array(bonds.iter().map(|b| Mp::F32(b.order)).collect()),
        ),
    ]);

    let model = match state.active_model.as_deref() {
        Some(name) => Mp::from(name),
        None => Mp::Nil,
    };
    let document = Mp::Map(vec![
        (Mp::from("format"), Mp::from(STRUCTURE_FORMAT)),
        (
            Mp::from("format_version"),
            Mp::from(STRUCTURE_FORMAT_VERSION),
        ),
        (Mp::from("model"), model),
        (Mp::from("atoms"), atom_columns),
        (Mp::from("bonds"), bond_columns),
    ]);
    Some((document, atoms.len(), bonds.len()))
}

// ---------------------------------------------------------------------------
// プラグインごとの一時ファイル
// ---------------------------------------------------------------------------

/// コマンドの外で頼まれたファイルを、いくつ残すか。超えたら、古いものから消す。
const KEPT_FILES: usize = 8;

#[derive(Default)]
struct FilesState {
    /// 一時フォルダー（最初のファイルを書くときに作る）
    dir: Option<PathBuf>,
    /// 実行中のコマンドの数
    running_commands: usize,
    /// コマンドの実行中に作ったファイル（実行中のコマンドがなくなったら消す）
    scoped: Vec<PathBuf>,
    /// コマンドの外で作ったファイル（古い順。`KEPT_FILES` まで）
    kept: VecDeque<PathBuf>,
    /// 次のファイルの番号
    counter: u64,
    /// プロセスが止まった。これ以上ファイルを作らない。
    stopped: bool,
}

/// 1 つのプラグインのプロセスのために書くファイル
#[derive(Debug)]
struct PluginFiles {
    plugin: String,
    state: Mutex<FilesState>,
}

impl std::fmt::Debug for FilesState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FilesState({:?})", self.dir)
    }
}

impl PluginFiles {
    fn new(plugin: &str) -> Self {
        Self {
            plugin: plugin.to_string(),
            state: Mutex::default(),
        }
    }

    fn is_stopped(&self) -> bool {
        lock(&self.state).stopped
    }

    /// 新しいファイルに書いて、そのパスを返す（フォルダーはなければ作る）。
    /// コマンドの実行中なら、実行中のコマンドがなくなったときに消す。そうでなければ、新しいファイルに押し出された
    /// ときか、プロセスが止まったときに消す。
    fn write(&self, stem: &str, extension: &str, bytes: &[u8]) -> io::Result<PathBuf> {
        // 書き終えるまで持ち続ける。`stop` は、書いている途中には割り込まない。
        let mut state = lock(&self.state);
        if state.stopped {
            return Err(io::Error::other("the plugin was stopped"));
        }
        let dir = match &state.dir {
            Some(dir) => dir.clone(),
            None => {
                let dir = random_dir(&self.plugin)?;
                create_private_dir(&dir)?;
                state.dir = Some(dir.clone());
                dir
            }
        };
        state.counter += 1;
        let path = dir.join(format!("{stem}-{}.{extension}", state.counter));
        write_private_file(&path, bytes)?;
        if state.running_commands > 0 {
            state.scoped.push(path.clone());
        } else {
            state.kept.push_back(path.clone());
            if state.kept.len() > KEPT_FILES
                && let Some(oldest) = state.kept.pop_front()
            {
                let _ = fs::remove_file(oldest);
            }
        }
        Ok(path)
    }

    fn command_started(&self) {
        lock(&self.state).running_commands += 1;
    }

    fn command_finished(&self) {
        let mut state = lock(&self.state);
        state.running_commands = state.running_commands.saturating_sub(1);
        if state.running_commands == 0 {
            for path in state.scoped.drain(..) {
                let _ = fs::remove_file(path);
            }
        }
    }

    /// プロセスが止まったとき。フォルダーを、中のファイルごと消す。この後は、何も作らない。
    fn stop(&self) {
        // 消し終えるまで持ち続ける。別のスレッドが消している途中なら、済むまで待つ（戻ったら、フォルダーはない）。
        let mut state = lock(&self.state);
        state.stopped = true;
        if let Some(dir) = state.dir.take() {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Yui;
    use yui_core::atom_group::AtomGroupExt;

    /// 2 つのモデルを持つ構造（ペプチドを 2 回）を、状態に入れる
    fn state_with_two_models() -> (AppState, Vec<ModelAtomRange>) {
        let (peptide, _) = yui_core::atom_group::AtomGroup::create_test_peptide();
        let mut root = proteindf_bridge::AtomGroup::with_name("two");
        if let Some((key, model)) = peptide.groups().next() {
            root.set_group(key, model.clone());
            let mut second = model.clone();
            second.name = "model_2".to_string();
            root.set_group("model_2", second);
        }
        let atom_group: yui_core::atom_group::AtomGroup = root.into();
        let mut state = AppState {
            atom_group: Some(atom_group),
            ..AppState::default()
        };
        state.sync_molecule_from_atom_group();
        let ranges = yui_core::calculate_model_atom_ranges(state.atom_group.as_ref().unwrap());
        (state, ranges)
    }

    fn call(method: AppMethod, files: &Arc<PluginFiles>) -> (ApiCall, mpsc::Receiver<Answer>) {
        let (tx, rx) = mpsc::channel();
        let call = ApiCall {
            plugin: "p".into(),
            method,
            files: files.clone(),
            reply: Arc::new(Mutex::new(Some(tx))),
        };
        (call, rx)
    }

    #[test]
    fn the_document_lists_the_methods_that_the_app_answers() {
        let names = method_names();
        assert_eq!(names, ["rpc.discover", "structure/get", "selection/get"]);
        assert_eq!(
            document()["info"]["version"].as_str(),
            Some(crate::plugins::API_VERSION.to_string().as_str())
        );
    }

    #[test]
    fn the_document_and_the_app_have_the_same_methods() {
        // 両方向: 文書にあって答えないものも、答えるのに文書にないものも、ここで見つかる
        let documented: BTreeSet<String> = method_names().into_iter().collect();
        let mut answered: BTreeSet<String> = AppMethod::ALL
            .iter()
            .map(|method| method.name().to_string())
            .collect();
        answered.insert(DISCOVER.to_string());
        assert_eq!(documented, answered);

        let api = PluginApi::new("p");
        assert_eq!(api.handle("p", DISCOVER, Value::Null).unwrap(), *document());
        let error = api.handle("p", "no/such", Value::Null).unwrap_err();
        assert_eq!(error.code, -32601);
    }

    #[test]
    fn methods_that_take_no_params_refuse_params() {
        let api = PluginApi::new("p");
        for method in document()["methods"].as_array().unwrap() {
            let name = method["name"].as_str().unwrap();
            let error = api.handle("p", name, json!({"a": 1})).unwrap_err();
            assert_eq!(error.code, -32602, "{name}");
            // 返すエラーは、文書にも書いてある
            let errors = method["errors"].as_array().expect("errors");
            assert!(errors.iter().any(|e| e["code"] == -32602), "{name}");
        }
        assert!(api.handle("p", "rpc.discover", json!({})).is_ok());
        assert!(api.handle("p", "rpc.discover", json!([])).is_ok());
    }

    #[test]
    fn the_structure_has_columns_ids_and_names_like_the_selection() {
        let (state, ranges) = state_with_two_models();
        let selection: BTreeSet<u32> = [3, 1].into_iter().collect();
        let context = ApiContext {
            state: &state,
            model_atom_ranges: &ranges,
            selection: &selection,
        };
        let (doc, atoms, bonds) = structure_value(&context).expect("a structure");
        assert_eq!(atoms, state.molecule.atoms.len());
        assert_eq!(bonds, state.molecule.bonds.len());
        let map = doc.as_map().unwrap();
        let get = |m: &Vec<(Mp, Mp)>, key: &str| {
            m.iter()
                .find(|(k, _)| k.as_str() == Some(key))
                .map(|(_, v)| v.clone())
                .unwrap_or_else(|| panic!("no key {key}"))
        };
        assert_eq!(get(map, "format").as_str(), Some("yui.structure"));
        assert_eq!(get(map, "format_version").as_u64(), Some(1));
        let atom_map = get(map, "atoms");
        let atom_map = atom_map.as_map().unwrap();
        let ids = get(atom_map, "id");
        assert_eq!(ids.as_array().unwrap().len(), atoms);
        assert_eq!(ids.as_array().unwrap()[0].as_u64(), Some(1));
        let names = get(atom_map, "name");
        assert_eq!(names.as_array().unwrap()[0].as_str(), Some("N"));
        assert_eq!(names.as_array().unwrap()[1].as_str(), Some("CA"));
        for key in [
            "element",
            "x",
            "y",
            "z",
            "residue_name",
            "residue_index",
            "chain",
        ] {
            assert_eq!(get(atom_map, key).as_array().unwrap().len(), atoms, "{key}");
        }
        let bond_map = get(map, "bonds");
        let bond_map = bond_map.as_map().unwrap();
        for key in ["a", "b", "order"] {
            assert_eq!(get(bond_map, key).as_array().unwrap().len(), bonds, "{key}");
        }
    }

    #[test]
    fn the_active_model_limits_the_atoms_the_bonds_and_the_selection() {
        let (mut state, ranges) = state_with_two_models();
        assert_eq!(ranges.len(), 2);
        let total = state.molecule.atoms.len();
        let second = ranges[1].clone();
        state.active_model = Some(second.model_key.clone());
        let selection: BTreeSet<u32> = [1, second.start_id, second.end_id].into_iter().collect();
        let context = ApiContext {
            state: &state,
            model_atom_ranges: &ranges,
            selection: &selection,
        };
        let (doc, atoms, bonds) = structure_value(&context).expect("a structure");
        assert_eq!(atoms as u32, second.end_id - second.start_id + 1);
        assert!(atoms < total);
        assert!(bonds <= state.molecule.bonds.len());
        let map = doc.as_map().unwrap();
        let model = map
            .iter()
            .find(|(k, _)| k.as_str() == Some("model"))
            .unwrap();
        assert_eq!(model.1.as_str(), Some(second.model_key.as_str()));
        // 選択は、表示しているモデルの原子だけ。昇順。
        assert_eq!(
            selection_get(&context),
            json!({"atoms": [second.start_id, second.end_id]})
        );
        // 表示するモデルの名前が構造にないときは、何も返さない
        state.active_model = Some("no such model".into());
        let context = ApiContext {
            state: &state,
            model_atom_ranges: &ranges,
            selection: &selection,
        };
        assert_eq!(structure_value(&context).map(|v| v.1), Some(0));
        assert_eq!(selection_get(&context), json!({"atoms": []}));
    }

    #[test]
    fn no_structure_is_null_and_an_empty_selection_is_an_empty_list() {
        let state = AppState::default();
        let selection = BTreeSet::new();
        let context = ApiContext {
            state: &state,
            model_atom_ranges: &[],
            selection: &selection,
        };
        assert!(structure_value(&context).is_none());
        assert_eq!(
            structure_get(&PluginFiles::new("nobody"), &context).unwrap(),
            Value::Null
        );
        assert_eq!(selection_get(&context), json!({"atoms": []}));
    }

    #[test]
    fn the_structure_file_is_written_and_read_back_as_the_same_document() {
        let (state, ranges) = state_with_two_models();
        let selection = BTreeSet::new();
        let context = ApiContext {
            state: &state,
            model_atom_ranges: &ranges,
            selection: &selection,
        };
        let files = PluginFiles::new("file");
        let info = structure_get(&files, &context).unwrap();
        assert_eq!(info["atomCount"], state.molecule.atoms.len());
        let path = PathBuf::from(info["path"].as_str().unwrap());
        let bytes = fs::read(&path).unwrap();
        let read = rmpv::decode::read_value(&mut bytes.as_slice()).unwrap();
        assert_eq!(read, structure_value(&context).unwrap().0);
        files.stop();
        assert!(!path.parent().unwrap().exists());
    }

    #[test]
    fn a_file_made_during_a_command_goes_when_the_command_ends_and_one_made_outside_stays() {
        let files = PluginFiles::new("scope");
        let outside = files.write("structure", "msgpack", b"outside").unwrap();
        files.command_started();
        files.command_started();
        let inside = files.write("structure", "msgpack", b"inside").unwrap();
        assert_ne!(inside, outside);
        files.command_finished();
        // もう 1 つのコマンドが動いている間は、残す
        assert!(inside.exists());
        files.command_finished();
        assert!(!inside.exists());
        assert_eq!(fs::read(&outside).unwrap(), b"outside");
        files.stop();
        assert!(!outside.exists());
    }

    #[test]
    fn only_the_newest_files_made_outside_a_command_are_kept() {
        let files = PluginFiles::new("kept");
        let paths: Vec<PathBuf> = (0..KEPT_FILES + 3)
            .map(|_| files.write("structure", "msgpack", b"x").unwrap())
            .collect();
        let (old, new) = paths.split_at(3);
        assert!(old.iter().all(|path| !path.exists()));
        assert!(new.iter().all(|path| path.exists()));
        files.stop();
    }

    #[test]
    fn nothing_is_written_after_the_plugin_stopped() {
        let files = Arc::new(PluginFiles::new("stopped"));
        let (state, ranges) = state_with_two_models();
        let selection = BTreeSet::new();
        let context = ApiContext {
            state: &state,
            model_atom_ranges: &ranges,
            selection: &selection,
        };
        // 更新ループの順番を待っている間に、プラグインが止まる
        let (waiting, rx) = call(AppMethod::StructureGet, &files);
        files.stop();
        answer(&waiting, &context);
        assert!(rx.try_recv().is_err());
        assert!(files.write("structure", "msgpack", b"x").is_err());
        assert!(lock(&files.state).dir.is_none());
    }

    #[test]
    fn a_link_put_at_the_next_file_name_is_not_followed() {
        #[cfg(unix)]
        {
            use crate::plugin_process::private_files::PrivateDir;
            let scratch = PrivateDir::create("test").unwrap();
            let victim = scratch.path().join("victim");
            fs::write(&victim, b"mine").unwrap();
            let files = PluginFiles::new("link");
            let first = files.write("structure", "msgpack", b"x").unwrap();
            let next = first.with_file_name("structure-2.msgpack");
            std::os::unix::fs::symlink(&victim, &next).unwrap();
            assert!(files.write("structure", "msgpack", b"other").is_err());
            assert_eq!(fs::read(&victim).unwrap(), b"mine");
            files.stop();
            assert!(victim.exists());
        }
    }

    #[test]
    fn the_folder_and_the_file_are_private_and_the_name_is_random() {
        let files = PluginFiles::new("mode");
        let other = PluginFiles::new("mode");
        let path = files.write("structure", "msgpack", b"x").unwrap();
        let other_path = other.write("structure", "msgpack", b"x").unwrap();
        assert_ne!(path.parent(), other_path.parent());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            use std::path::Path;
            let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(path.parent().unwrap()), 0o700);
            assert_eq!(mode(&path), 0o600);
        }
        files.stop();
        other.stop();
    }

    /// 要求が、購読（`connect_calls`）とアプリの `update` を通って答えになる。購読の受け口は 1 つなので、
    /// 受け口を使うテストはこれだけにする。
    #[test]
    fn a_request_goes_through_the_subscription_and_the_update_loop() {
        let files = Arc::new(PluginFiles::new("loop"));
        // 誰も受け取らないうちに、待つのをやめた要求（後で届いても、処理されない）
        let late = ask_app("loop", AppMethod::StructureGet, &files, Duration::ZERO);
        assert_eq!(late.unwrap_err().code, -32603);

        let asking = files.clone();
        let plugin = std::thread::spawn(move || {
            let ask = |method| ask_app("loop", method, &asking, APP_ANSWER_WAIT).unwrap();
            (ask(AppMethod::SelectionGet), ask(AppMethod::StructureGet))
        });
        let mut app = Yui::default();
        let (state, ranges) = state_with_two_models();
        app.set_structure_for_test(state, ranges, [2, 5].into_iter().collect());
        let mut messages = connect_calls(&());
        for _ in 0..3 {
            let message = iced::futures::executor::block_on(messages.next()).expect("a request");
            assert!(matches!(message, Message::PluginApi(_)));
            let _ = app.update(message);
        }
        let (selected, structure) = plugin.join().unwrap();
        assert_eq!(selected, json!({"atoms": [2, 5]}));
        assert!(structure["atomCount"].as_u64().unwrap() > 0);
        let path = PathBuf::from(structure["path"].as_str().unwrap());
        assert!(path.is_file());
        // やめた要求のファイルはない
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        files.stop();

        on_demand_calls_can_ask_for_data_and_leave_nothing(&mut app, &mut messages);
    }

    /// `on_demand` のプロセスからの要求も、同じ経路で答える。終わったあとと、途中で止めたあとに、
    /// プロセスと一時フォルダーが残らない。
    fn on_demand_calls_can_ask_for_data_and_leave_nothing(
        app: &mut Yui,
        messages: &mut iced::futures::stream::BoxStream<'static, Message>,
    ) {
        use crate::plugin_process::child::test_plugin_path;
        use crate::plugin_process::on_demand::{
            Calls, assert_process_is_gone, test_launch, test_plugin,
        };
        use crate::plugin_process::private_files::PrivateDir;
        use iced::futures::FutureExt;

        const WAIT: Duration = Duration::from_secs(30);
        // `done` が値を返すまで、アプリの更新ループを回す
        let mut run_app = |done: &mut dyn FnMut() -> Option<Value>| -> Value {
            let deadline = std::time::Instant::now() + WAIT;
            loop {
                while let Some(Some(message)) = messages.next().now_or_never() {
                    let _ = app.update(message);
                }
                if let Some(value) = done() {
                    return value;
                }
                assert!(std::time::Instant::now() < deadline, "no answer");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let scratch = PrivateDir::create("on-demand-api").unwrap();
        let calls = Arc::new(Calls::default());
        if let Some(python) = crate::plugin_process::python::find_python() {
            use crate::plugin_process::on_demand::OnDemandPlugin;
            use crate::plugin_process::python::command_for;

            let folder = scratch.path().join("python-api");
            fs::create_dir(&folder).unwrap();
            fs::write(
                folder.join("__init__.py"),
                r#"
def register(app):
    def look(ctx, args):
        structure = app.structure()
        return [structure.model, structure.atoms, structure.bonds, app.selection()]
    app.add_command("plugin.python-api.look", look)
"#,
            )
            .unwrap();
            let mut command = command_for(&python, &folder, "python-api", "0.1.0");
            command.insert(1, "-S".into());
            let launch = test_launch(scratch.path(), "python-api", &command);
            let resident = launch.spawn().unwrap();
            launch.initialize(&resident).unwrap();
            launch.confirm(&resident).unwrap();
            let on_demand = OnDemandPlugin::new(launch, calls.clone());
            for rx in [
                resident.invoke("plugin.python-api.look", Value::Null, Value::Null),
                on_demand.call("plugin.python-api.look", Value::Null, Value::Null),
            ] {
                let result = run_app(&mut || rx.try_recv().ok().map(|o| o.unwrap().unwrap()));
                assert!(result[1]["id"].as_array().unwrap().len() > 5);
                assert_eq!(result[1]["name"][0], "N");
                assert_eq!(result[1]["element"][0], "N");
                assert!(result[2]["a"].is_array());
                assert_eq!(result[3], json!([2, 5]));
            }
            resident.shutdown(Duration::from_secs(2));
            assert!(calls.wait_until_idle(WAIT));

            let example = scratch.path().join("selection-info");
            fs::create_dir(&example).unwrap();
            fs::write(
                example.join("__init__.py"),
                include_str!("../../examples/plugins/selection-info/__init__.py"),
            )
            .unwrap();
            let command = command_for(&python, &example, "selection-info", "0.1.0");
            let launch = test_launch(scratch.path(), "selection-info", &command);
            let plugin = launch.spawn().unwrap();
            launch.initialize(&plugin).unwrap();
            launch.confirm(&plugin).unwrap();
            let rx = plugin.invoke("plugin.selection-info.show", Value::Null, Value::Null);
            run_app(&mut || {
                rx.try_recv().ok().map(|o| {
                    o.unwrap();
                    Value::Null
                })
            });
            run_app(&mut || {
                let log = fs::read_to_string(scratch.path().join("plugin.log")).unwrap_or_default();
                log.contains("selection-info: Atoms: 18; selected: 2; C: 2")
                    .then_some(Value::Null)
            });
            plugin.shutdown(Duration::from_secs(2));
        }
        let plugin = test_plugin(scratch.path(), "od-api", "", &calls);

        let rx = plugin.call("plugin.od-api.look", Value::Null, Value::Null);
        let seen = run_app(&mut || rx.try_recv().ok().map(|o| o.unwrap().unwrap()));
        assert_eq!(seen["selection"], json!({"result": {"atoms": [2, 5]}}));
        let structure = &seen["structure"]["result"];
        assert!(structure["atomCount"].as_u64().unwrap() > 0, "{seen}");
        // プラグインは、答える前にファイルを読めた
        assert!(seen["bytes"].as_u64().unwrap() > 0, "{seen}");
        assert!(calls.wait_until_idle(WAIT));
        let folder = |path: &str| PathBuf::from(path).parent().unwrap().to_path_buf();
        assert!(!folder(structure["path"].as_str().unwrap()).exists());
        assert_process_is_gone(seen["pid"].as_u64().unwrap());

        // 構造のファイルを受け取ったまま止まらない、`on_demand` の呼び出しと `resident` のプロセスを、
        // アプリを終えるときと同じ処理で止める
        let command = [test_plugin_path(), String::new(), "od-resident".into()];
        let launch = test_launch(scratch.path(), "od-resident", &command);
        let resident = Arc::new(launch.spawn().unwrap());
        launch.initialize(&resident).unwrap();
        launch.confirm(&resident).unwrap();
        let waiting = [
            plugin.call("plugin.od-api.hold", Value::Null, Value::Null),
            resident.invoke("plugin.od-resident.hold", Value::Null, Value::Null),
        ];
        let held = run_app(&mut || {
            let log = fs::read_to_string(scratch.path().join("plugin.log")).unwrap_or_default();
            let found: Vec<Value> = log
                .split("holding ")
                .skip(1)
                .filter_map(|rest| {
                    let (path, pid) = rest.split_once(".\n")?.0.split_once(" in ")?;
                    Some(json!({"path": path, "pid": pid.parse::<u64>().ok()?}))
                })
                .collect();
            (found.len() == 2).then(|| json!(found))
        });
        let held = held.as_array().unwrap();
        for one in held {
            assert!(PathBuf::from(one["path"].as_str().unwrap()).is_file());
        }
        // 上限は、混んだ計算機でも足りる長さ（アプリでは 2 秒）。止まらないプロセスを待ち続けないことを見る。
        let limit = Duration::from_secs(10);
        let started = std::time::Instant::now();
        assert!(crate::plugins::stop_processes(
            vec![resident.clone()],
            &calls,
            limit
        ));
        assert!(started.elapsed() < limit);
        for one in held {
            assert!(!folder(one["path"].as_str().unwrap()).exists());
            assert_process_is_gone(one["pid"].as_u64().unwrap());
        }
        // `resident` の失敗は、`stop_processes` が戻った少しあとに届くことがある（読み取りのスレッドが渡す）
        for rx in waiting {
            assert!(rx.recv_timeout(WAIT).expect("an answer").is_err());
        }
    }
}
