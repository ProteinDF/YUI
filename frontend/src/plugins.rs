//! プラグインの読み込みと実行（段階 6k、architecture.md §6.4 と §8.6）。
//!
//! `<config>/yui/plugins/<name>/` の `plugin.yaml` を検査し、`settings.yaml` の `plugins: enabled:` に
//! 書かれたものだけを、子プロセスとして動かす（`plugin_process`）。`resident` は起動時に、`on_demand` は
//! コマンドを呼ぶたびに起動する。`command` のないプラグインは、Python のパッケージとして、同梱のランナーで動かす。
//! 読み込みの失敗は、そのプラグインだけを外して警告にする（アプリは止まらない）。読み込みと失敗は `plugin.log` に書く（Log Viewer で開ける）。

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(test)]
use crate::plugin_process::child::CommandError;
use crate::plugin_process::child::{ChildPlugin, CommandOutcome, InitializeError};
use crate::plugin_process::on_demand::{self, OnDemandPlugin};
use crate::plugin_process::protocol::{
    self, ApiInfo, ApiVersion, InitializeParams, InitializeResult, PluginInfo,
};
use crate::plugin_process::python;

/// このアプリが答えるプラグイン API の版（`major.minor`）。プラグインが必要とする最低の版
/// （`plugin.yaml` の `api_version`、`initialize` の `apiVersion`）が、これで満たされなければならない。
pub const API_VERSION: ApiVersion = ApiVersion::new(1, 0);
/// プラグインのログ（読み込みの結果、`app.log`、標準エラー、失敗）
pub const LOG_FILE: &str = "plugin.log";
/// 起動から `initialize` の答えが届くまでに待つ時間。過ぎたら、そのプラグインを失敗にする。
const LOAD_WAIT: Duration = Duration::from_secs(5);
/// プラグインを止めるとき、標準入力を閉じてから、終わるのを待つ時間
pub(crate) const STOP_GRACE: Duration = Duration::from_millis(500);
/// すべてのプラグインが終わるのを、アプリを終えるときに待つ時間の上限（全部で）
const QUIT_LIMIT: Duration = Duration::from_secs(2);
/// 廃止したファイル渡し（`oneshot`）で、`command` に書いた印
const REMOVED_PLACEHOLDERS: [&str; 2] = ["{input}", "{output}"];

/// 動いているプラグインの子プロセス（名前 → 子プロセス）
static RUNNING: Mutex<BTreeMap<String, Arc<ChildPlugin>>> = Mutex::new(BTreeMap::new());
/// 呼び出しごとにプロセスを起動するプラグイン（名前 → 呼び出し方）
static ON_DEMAND: Mutex<BTreeMap<String, Arc<OnDemandPlugin>>> = Mutex::new(BTreeMap::new());

/// プラグインの動かし方（architecture.md §6.4）。`plugin.yaml` の `mode`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PluginMode {
    /// 長く動く 1 つのプロセス。`initialize` の答えでコマンドとメニュー項目を宣言する
    #[default]
    Resident,
    /// コマンドを呼ぶたびに、新しいプロセスを起動する。コマンドとメニュー項目は `plugin.yaml` に書く
    OnDemand,
}

/// `plugin.yaml` の内容
#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    /// プラグインが必要とする、API の最低の版
    pub api_version: ApiVersion,
    // 表示は段階 6k-iv（プラグインの一覧）で使う
    pub description: String,
    pub author: String,
    /// 動かし方（省くと `resident`）
    pub mode: PluginMode,
    /// 起動するコマンド（プログラムと引数。シェルは通さない）。省くと空（Python のパッケージとして、ランナーで動かす）
    pub command: Vec<String>,
    /// `on_demand` のプラグインのメニュー項目（起動時にプロセスがないので、`plugin.yaml` に書く）
    pub menu_items: Vec<DeclaredItem>,
    /// `on_demand` のプラグインの、メニューに出さないコマンドの識別子
    pub commands: Vec<String>,
}

/// `plugin.yaml` の `menu_items` の 1 項目（`register` の `add_menu_item` と同じ項目）
#[derive(Debug, Clone, PartialEq)]
pub struct DeclaredItem {
    pub location: String,
    pub order: i64,
    pub label: String,
    pub command: String,
    pub args: serde_json::Value,
}

/// プラグインを置くフォルダー（`<config>/yui/plugins`）
pub fn plugins_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("yui").join("plugins"))
}

/// 名前は、フォルダーの名前であり、Python のモジュール名（`-` は `_` に置き換える）にもなる。
/// 英字で始まり、英数字・`_`・`-` だけ。64 字まで。
pub fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic())
        && name.len() <= 64
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// `plugin.yaml` を検査する。`name` はフォルダーの名前と同じでなければならず、
/// `api_version`（必要とする API の最低の版）はこのアプリの API の版で満たされなければならない。
pub fn parse_manifest(text: &str, folder: &str) -> Result<Manifest, String> {
    let value: serde_yaml::Value =
        serde_yaml::from_str(text).map_err(|e| format!("invalid plugin.yaml ({e})"))?;
    let map = value
        .as_mapping()
        .ok_or_else(|| "plugin.yaml must be a mapping".to_string())?;
    let string = |key: &str| match map.get(key) {
        Some(serde_yaml::Value::String(s)) => Some(s.clone()),
        _ => None,
    };

    let name = string("name").ok_or_else(|| "plugin.yaml needs a 'name'".to_string())?;
    if name != folder {
        return Err(format!(
            "plugin.yaml name '{name}' does not match its folder '{folder}'"
        ));
    }
    let version = string("version").ok_or_else(|| "plugin.yaml needs a 'version'".to_string())?;
    let api_version = parse_api_version(map.get("api_version"))?;
    if !api_version.is_met_by(API_VERSION) {
        return Err(format!(
            "api_version {api_version} is not supported (this app supports {API_VERSION})"
        ));
    }
    let mode = match map.get("mode") {
        None => PluginMode::Resident,
        Some(serde_yaml::Value::String(s)) if s == "resident" => PluginMode::Resident,
        Some(serde_yaml::Value::String(s)) if s == "on_demand" => PluginMode::OnDemand,
        Some(serde_yaml::Value::String(s)) if s == "oneshot" => {
            return Err(
                "plugin.yaml 'mode: oneshot' was removed; use 'mode: on_demand' (a new process for each call, with the same protocol as resident)"
                    .into(),
            );
        }
        Some(_) => return Err("plugin.yaml 'mode' must be 'resident' or 'on_demand'".into()),
    };
    let command_error = || "plugin.yaml 'command' must be a non-empty list of strings".to_string();
    let command = match map.get("command") {
        None => Vec::new(),
        Some(serde_yaml::Value::Sequence(items)) => {
            let list: Option<Vec<String>> = items
                .iter()
                .map(|item| item.as_str().map(str::to_string))
                .collect();
            match list {
                Some(list) if !list.is_empty() => list,
                _ => return Err(command_error()),
            }
        }
        Some(_) => return Err(command_error()),
    };
    if let Some(mark) = REMOVED_PLACEHOLDERS
        .iter()
        .find(|mark| command.iter().any(|arg| arg.contains(**mark)))
    {
        return Err(format!(
            "plugin.yaml 'command' contains {mark}, but passing files was removed; use 'mode: on_demand' and speak the plugin protocol over the standard input and output"
        ));
    }
    let commands = match map.get("commands") {
        None => Vec::new(),
        Some(serde_yaml::Value::Sequence(items)) => items
            .iter()
            .map(|item| item.as_str().map(str::to_string))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| "plugin.yaml 'commands' must be a list of command ids".to_string())?,
        Some(_) => return Err("plugin.yaml 'commands' must be a list of command ids".into()),
    };
    let menu_items = match map.get("menu_items") {
        None => Vec::new(),
        Some(serde_yaml::Value::Sequence(items)) => items
            .iter()
            .enumerate()
            .map(|(i, item)| declared_item(i, item))
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => return Err("plugin.yaml 'menu_items' must be a list".into()),
    };
    if mode == PluginMode::Resident && (!commands.is_empty() || !menu_items.is_empty()) {
        return Err(
            "plugin.yaml 'menu_items' and 'commands' are only for mode: on_demand (a resident plugin declares them in its answer to initialize)"
                .into(),
        );
    }
    Ok(Manifest {
        name,
        version,
        api_version,
        description: string("description").unwrap_or_default(),
        author: string("author").unwrap_or_default(),
        mode,
        command,
        menu_items,
        commands,
    })
}

/// `api_version` を読む。`1`（`1.0` の意味）か、引用符つきの `"1.2"`。引用符のない `1.10` は、YAML では数の `1.1` に
/// なって版が変わるので、小数は受けない。
fn parse_api_version(value: Option<&serde_yaml::Value>) -> Result<ApiVersion, String> {
    let needs =
        || "plugin.yaml needs an 'api_version' (major.minor, for example 1 or \"1.2\")".to_string();
    match value.ok_or_else(needs)? {
        serde_yaml::Value::Number(n) => {
            if n.is_f64() {
                return Err(
                    "plugin.yaml 'api_version' must be in quotes when it has a minor number (for example \"1.10\"), because YAML reads 1.10 as the number 1.1"
                        .into(),
                );
            }
            ApiVersion::parse(&n.to_string())
        }
        serde_yaml::Value::String(text) => ApiVersion::parse(text),
        _ => Err(needs()),
    }
    .map_err(|reason| format!("plugin.yaml 'api_version' is wrong: {reason}"))
}

/// `menu_items` の 1 項目を読む（`location`、`order`、`label`、`command` が要り、`args` は省ける）
fn declared_item(index: usize, item: &serde_yaml::Value) -> Result<DeclaredItem, String> {
    let at = |what: &str| format!("plugin.yaml menu_items[{index}] needs {what}");
    let map = item
        .as_mapping()
        .ok_or_else(|| format!("plugin.yaml menu_items[{index}] must be a mapping"))?;
    let string = |key: &str| map.get(key).and_then(|v| v.as_str()).map(str::to_string);
    let args = match map.get("args") {
        None | Some(serde_yaml::Value::Null) => serde_json::json!({}),
        Some(value) => serde_json::to_value(value)
            .map_err(|e| format!("plugin.yaml menu_items[{index}] 'args' cannot be used ({e})"))?,
    };
    Ok(DeclaredItem {
        location: string("location").ok_or_else(|| at("a 'location'"))?,
        order: map
            .get("order")
            .and_then(|v| v.as_i64())
            .ok_or_else(|| at("an integer 'order'"))?,
        label: string("label").ok_or_else(|| at("a 'label'"))?,
        command: string("command").ok_or_else(|| at("a 'command'"))?,
        args,
    })
}

/// 設定に書かれている、有効にしたプラグインの名前（一覧の表示と切り替えに使う）
static CONFIGURED: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// 起動のときの読み込みの結果（名前 → 成功なら `Ok`、失敗なら理由）
static STARTUP: Mutex<BTreeMap<String, Result<(), String>>> = Mutex::new(BTreeMap::new());

/// 設定に書かれている、有効にしたプラグインの名前
pub fn configured() -> Vec<String> {
    CONFIGURED.lock().map(|c| c.clone()).unwrap_or_default()
}

/// 設定を書き換えたあとの、有効にしたプラグインの名前
pub fn set_configured(names: &[String]) {
    if let Ok(mut configured) = CONFIGURED.lock() {
        *configured = names.to_vec();
    }
}

/// 起動のときの読み込みの結果。読み込みを試していなければ `None`。
pub fn startup_result(name: &str) -> Option<Result<(), String>> {
    STARTUP.lock().ok()?.get(name).cloned()
}

fn record_startup(name: &str, result: Result<(), String>) {
    if let Ok(mut startup) = STARTUP.lock() {
        startup.insert(name.to_string(), result);
    }
}

/// 起動時に呼ぶ。読み込めなかったものの理由（警告）を返す。`python` は、設定の `plugins.python`。
pub fn start(enabled: &[String], python: Option<&str>) -> Vec<String> {
    set_configured(enabled);
    if enabled.is_empty() {
        return Vec::new();
    }
    match plugins_dir() {
        Some(dir) => load_all(&dir, enabled, python),
        None => vec!["plugins: no configuration folder; no plugin is loaded".into()],
    }
}

/// `enabled` に並んだプラグインを、`dir` から読む。結果は `plugin.log` にも書く。
pub fn load_all(dir: &Path, enabled: &[String], python: Option<&str>) -> Vec<String> {
    let log = dir.join(LOG_FILE);
    let _ = fs::create_dir_all(dir);
    let mut warnings = Vec::new();
    let mut seen = HashSet::new();
    for name in enabled {
        if !seen.insert(name.as_str()) {
            continue;
        }
        match load_one(dir, name, python, &log) {
            Ok((version, contribution)) => {
                append_log(&log, &format!("{name} {version}: loaded"));
                crate::plugin_menu::record_loaded(contribution);
                record_startup(name, Ok(()));
            }
            Err(reason) => {
                append_log(&log, &format!("{name}: failed: {reason}"));
                warnings.push(format!("plugin {name}: {reason}"));
                record_startup(name, Err(reason));
            }
        }
    }
    warnings
}

fn load_one(
    dir: &Path,
    name: &str,
    python: Option<&str>,
    log: &Path,
) -> Result<(String, crate::plugin_menu::Contribution), String> {
    if !valid_name(name) {
        return Err("invalid plugin name".into());
    }
    let folder = dir.join(name);
    let text = fs::read_to_string(folder.join("plugin.yaml"))
        .map_err(|e| format!("cannot read plugin.yaml ({e})"))?;
    let manifest = parse_manifest(&text, name)?;
    let on_demand = manifest.mode == PluginMode::OnDemand;
    let version = manifest.version.clone();
    let launch = Launch::new(folder, manifest, python, log)?;
    let contribution = if on_demand {
        load_on_demand(launch)?
    } else {
        load_resident(&launch)?
    };
    Ok((version, contribution))
}

/// プラグインのプロセスの起動のしかた（どちらの寿命でも同じ）
pub(crate) struct Launch {
    pub(crate) manifest: Manifest,
    pub(crate) log: PathBuf,
    folder: PathBuf,
    argv: Vec<String>,
    /// 同梱のランナーで動かす（`command` のない Python のパッケージ）
    uses_runner: bool,
}

impl Launch {
    /// `command` があればそのまま実行する。なければ Python のパッケージとして、ランナーで動かす。
    pub(crate) fn new(
        folder: PathBuf,
        manifest: Manifest,
        python: Option<&str>,
        log: &Path,
    ) -> Result<Self, String> {
        let uses_runner = manifest.command.is_empty();
        let argv = if uses_runner {
            if !folder.join("__init__.py").is_file() {
                return Err("the plugin has no 'command' and no __init__.py".into());
            }
            let python = python.unwrap_or(python::default_python());
            python::command_for(python, &folder, &manifest.name, &manifest.version)
        } else {
            manifest.command.clone()
        };
        Ok(Self {
            manifest,
            log: log.to_path_buf(),
            folder,
            argv,
            uses_runner,
        })
    }

    /// 新しいプロセスを起動する
    pub(crate) fn spawn(&self) -> Result<ChildPlugin, String> {
        let name = &self.manifest.name;
        let api = Arc::new(crate::plugin_api::PluginApi::new(name));
        ChildPlugin::spawn(name, &self.argv, &self.folder, &self.log, api).map_err(|e| {
            if self.uses_runner {
                format!("{e}; set 'plugins.python' in settings.yaml to the Python to use")
            } else {
                e
            }
        })
    }

    /// `initialize` を送り、答えの名前と、必要な API の版を検査する。プロセスが先に終わったときは、
    /// 標準エラーの最後の行を理由にする。
    pub(crate) fn initialize(&self, plugin: &ChildPlugin) -> Result<InitializeResult, String> {
        let name = &self.manifest.name;
        let params = InitializeParams {
            protocol_version: protocol::PROTOCOL_VERSION,
            app: protocol::AppInfo {
                name: "YUI".into(),
                version: env!("CARGO_PKG_VERSION").into(),
            },
            api: ApiInfo {
                version: API_VERSION,
                methods: crate::plugin_api::method_names(),
            },
            plugin: PluginInfo { name: name.clone() },
        };
        let result = plugin.initialize(&params, LOAD_WAIT).map_err(|e| match e {
            InitializeError::Timeout => format!(
                "did not answer initialize within {} seconds",
                LOAD_WAIT.as_secs()
            ),
            InitializeError::Exited => exit_reason(plugin),
            InitializeError::Failed(reason) => reason,
        })?;
        if result.name != *name {
            return Err(format!(
                "the plugin says its name is '{}', not '{name}'",
                result.name
            ));
        }
        if !result.api_version.is_met_by(API_VERSION) {
            return Err(format!(
                "the plugin needs API {}, but this app has {API_VERSION}",
                result.api_version
            ));
        }
        Ok(result)
    }

    /// 通知 `initialized` を送る（答えの検査のあと）
    pub(crate) fn confirm(&self, plugin: &ChildPlugin) -> Result<(), String> {
        plugin
            .notify("initialized", serde_json::json!({}))
            .map_err(|e| format!("cannot send initialized ({e})"))
    }
}

/// `resident` のプラグインを起動する。初期化に失敗したら、`plugin` は捨てられ、プロセスは止まる。
fn load_resident(launch: &Launch) -> Result<crate::plugin_menu::Contribution, String> {
    let plugin = launch.spawn()?;
    let capabilities = launch.initialize(&plugin)?.capabilities;
    let contribution = crate::plugin_menu::contribution_from_register(
        &launch.manifest.name,
        capabilities.commands,
        capabilities.menu_items,
    )?;
    launch.confirm(&plugin)?;
    if let Ok(mut running) = RUNNING.lock() {
        running.insert(launch.manifest.name.clone(), Arc::new(plugin));
    }
    Ok(contribution)
}

/// `on_demand` のプラグインを読む。プロセスは起動しない（呼び出しごとに起動する）。コマンドとメニュー項目は
/// `plugin.yaml` から取り、`resident` と同じ検査を通す。
fn load_on_demand(launch: Launch) -> Result<crate::plugin_menu::Contribution, String> {
    let manifest = &launch.manifest;
    // コマンドは、メニュー項目のコマンドと `commands` を合わせたもの（重ねない）
    let mut commands: Vec<String> = Vec::new();
    for id in manifest
        .menu_items
        .iter()
        .map(|item| &item.command)
        .chain(&manifest.commands)
    {
        if !commands.contains(id) {
            commands.push(id.clone());
        }
    }
    if commands.is_empty() {
        return Err(
            "an on_demand plugin declares no command (use 'menu_items' or 'commands' in plugin.yaml)"
                .into(),
        );
    }
    let items = manifest
        .menu_items
        .iter()
        .map(|item| protocol::MenuItem {
            location: item.location.clone(),
            order: item.order,
            label: item.label.clone(),
            command: item.command.clone(),
            args: item.args.clone(),
        })
        .collect();
    let name = manifest.name.clone();
    let contribution = crate::plugin_menu::contribution_from_register(&name, commands, items)?;
    if let Ok(mut plugins) = ON_DEMAND.lock() {
        let plugin = OnDemandPlugin::new(launch, on_demand::calls());
        plugins.insert(name, Arc::new(plugin));
    }
    Ok(contribution)
}

/// 起動のときに読んだ、`on_demand` のプラグインか（失敗しても外さない。呼び出しごとの失敗として扱う）
pub fn is_on_demand(name: &str) -> bool {
    ON_DEMAND
        .lock()
        .is_ok_and(|plugins| plugins.contains_key(name))
}

/// `initialize` の答えの前にプロセスが終わったときの理由。ランナーは、失敗を `register failed: ...` の行で知らせる。
fn exit_reason(plugin: &ChildPlugin) -> String {
    let tail = plugin.stderr_tail(Duration::from_millis(500));
    match tail.last() {
        Some(line) => match line.strip_prefix("register failed: ") {
            Some(reason) => reason.to_string(),
            None => format!("the plugin process ended before it initialized ({line})"),
        },
        None => "the plugin process ended before it initialized".into(),
    }
}

/// プラグインのコマンドを、その子プロセスに頼む（`on_demand` なら、新しいプロセスを起動する）。
/// 返るのは結果の受け口（待つのは呼び出し側）。
/// `payload` は `{"target": ..., "args": ...}`。
pub fn invoke(
    plugin: &str,
    id: &str,
    payload: &serde_json::Value,
) -> Result<Receiver<CommandOutcome>, String> {
    let null = serde_json::Value::Null;
    let target = payload.get("target").unwrap_or(&null);
    let args = payload.get("args").unwrap_or(&null);
    let running = RUNNING
        .lock()
        .map_err(|_| "the plugin list is unusable".to_string())?
        .get(plugin)
        .cloned();
    if let Some(child) = running {
        return Ok(child.invoke(id, target.clone(), args.clone()));
    }
    let on_demand = ON_DEMAND
        .lock()
        .map_err(|_| "the plugin list is unusable".to_string())?
        .get(plugin)
        .cloned();
    match on_demand {
        Some(plugin) => Ok(plugin.call(id, target.clone(), args.clone())),
        None => Err(format!("plugin {plugin} is not running")),
    }
}

/// 動いているプラグインを止める（失敗して外すとき）。止まるのを待たない。
pub fn stop_plugin(name: &str) {
    let plugin = RUNNING
        .lock()
        .ok()
        .and_then(|mut running| running.remove(name));
    if let Some(plugin) = plugin {
        std::thread::spawn(move || plugin.shutdown(STOP_GRACE));
    }
}

/// アプリを終えるとき、すべてのプラグインを止める。プロセスが終わり、一時フォルダーが消えるまで、
/// 全部で最大 `QUIT_LIMIT` 待つ。
pub fn stop_all() {
    let residents = RUNNING
        .lock()
        .map(|mut running| std::mem::take(&mut *running).into_values().collect())
        .unwrap_or_default();
    stop_processes(residents, &on_demand::calls(), QUIT_LIMIT);
}

/// `residents` と、`calls` の動いている呼び出しを同時に止めて、終わるのを全部で最大 `limit` 待つ。
/// すべて終われば真。
pub(crate) fn stop_processes(
    residents: Vec<Arc<ChildPlugin>>,
    calls: &on_demand::Calls,
    limit: Duration,
) -> bool {
    let deadline = Instant::now() + limit;
    let (done, waiting) = mpsc::channel::<()>();
    for plugin in residents {
        let done = done.clone();
        std::thread::spawn(move || {
            plugin.shutdown(STOP_GRACE);
            drop(done);
        });
    }
    drop(done);
    let calls_ended = calls.stop(limit);
    // すべてのスレッドが `done` を捨てると、切断のエラーで戻る
    let left = deadline.saturating_duration_since(Instant::now());
    calls_ended && waiting.recv_timeout(left) == Err(mpsc::RecvTimeoutError::Disconnected)
}

/// ログに 1 行足す。同時に書かれても行が混ざりにくいように、改行まで 1 回で書く。書けなくても続ける。フォルダーは作らない（読み込みのときに `load_all` が作る）。
pub(crate) fn append_log(log: &Path, line: &str) {
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(log) {
        let _ = file.write_all(format!("{line}\n").as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str =
        "name: sample\nversion: 0.1.0\napi_version: 1\ndescription: a test\nauthor: someone\n";

    #[test]
    fn accepts_names_that_are_identifiers_once_dashes_become_underscores() {
        assert!(valid_name("sample"));
        assert!(valid_name("my-plugin_2"));
        assert!(!valid_name("2fast"));
        assert!(!valid_name("../escape"));
        assert!(!valid_name(""));
        assert!(!valid_name(&"a".repeat(65)));
    }

    #[test]
    fn parses_a_good_manifest() {
        let m = parse_manifest(GOOD, "sample").expect("valid");
        assert_eq!(m.name, "sample");
        assert_eq!(m.version, "0.1.0");
        assert_eq!(m.api_version, ApiVersion::new(1, 0));
        assert_eq!(m.author, "someone");
    }

    #[test]
    fn rejects_a_manifest_that_does_not_fit() {
        let other_name = parse_manifest(GOOD, "other").unwrap_err();
        assert!(other_name.contains("does not match"), "{other_name}");

        let newer_api = parse_manifest(&GOOD.replace("api_version: 1", "api_version: 2"), "sample")
            .unwrap_err();
        assert!(
            newer_api.contains("api_version 2.0 is not supported"),
            "{newer_api}"
        );

        let no_version = parse_manifest("name: sample\napi_version: 1\n", "sample").unwrap_err();
        assert!(no_version.contains("'version'"), "{no_version}");

        let not_a_mapping = parse_manifest("- a\n- b\n", "sample").unwrap_err();
        assert!(not_a_mapping.contains("mapping"), "{not_a_mapping}");
    }

    #[test]
    fn api_version_is_major_minor_and_must_be_met_by_the_app() {
        let with = |value: &str| {
            parse_manifest(
                &GOOD.replace("api_version: 1", &format!("api_version: {value}")),
                "sample",
            )
        };
        for ok in ["1", "\"1\"", "\"1.0\""] {
            assert_eq!(with(ok).unwrap().api_version, ApiVersion::new(1, 0), "{ok}");
        }
        // 版の minor が、このアプリの API より新しい
        let newer_minor = with("\"1.1\"").unwrap_err();
        assert!(
            newer_minor.contains("api_version 1.1 is not supported"),
            "{newer_minor}"
        );
        assert!(
            newer_minor.contains(&API_VERSION.to_string()),
            "{newer_minor}"
        );
        for bad in ["\"one\"", "\"1.\"", "\"1.2.3\"", "true", "[1]", "-1"] {
            let error = with(bad).unwrap_err();
            assert!(error.contains("api_version"), "{bad}: {error}");
        }
        // 引用符のない小数は、`1.10` が `1.1` になるので受けず、書き方を案内する
        for unquoted in ["1.0", "1.1", "1.10"] {
            let error = with(unquoted).unwrap_err();
            assert!(error.contains("must be in quotes"), "{unquoted}: {error}");
        }
        let missing = parse_manifest("name: sample\nversion: \"1\"\n", "sample").unwrap_err();
        assert!(missing.contains("'api_version'"), "{missing}");
    }

    #[test]
    fn mode_defaults_to_resident_and_command_to_empty() {
        let m = parse_manifest(GOOD, "sample").expect("valid");
        assert_eq!(m.mode, PluginMode::Resident);
        assert!(m.command.is_empty());
    }

    #[test]
    fn parses_the_mode_and_the_command() {
        let text = format!("{GOOD}mode: on_demand\ncommand: [python3, run.py, --fast]\n");
        let m = parse_manifest(&text, "sample").expect("valid");
        assert_eq!(m.mode, PluginMode::OnDemand);
        assert_eq!(m.command, ["python3", "run.py", "--fast"]);

        let resident = format!("{GOOD}mode: resident\n");
        assert_eq!(
            parse_manifest(&resident, "sample").unwrap().mode,
            PluginMode::Resident
        );
    }

    #[test]
    fn rejects_a_wrong_mode_or_command() {
        let bad_mode = parse_manifest(&format!("{GOOD}mode: daemon\n"), "sample").unwrap_err();
        assert!(
            bad_mode.contains("must be 'resident' or 'on_demand'"),
            "{bad_mode}"
        );

        for bad in [
            "command: python3\n",
            "command: []\n",
            "command: [python3, 1]\n",
        ] {
            let error = parse_manifest(&format!("{GOOD}{bad}"), "sample").unwrap_err();
            assert!(error.contains("'command'"), "{bad}: {error}");
        }
    }

    /// 廃止した `oneshot` と、ファイル渡しの印は、`on_demand` を案内する誤りになる
    #[test]
    fn the_removed_oneshot_mode_and_its_marks_point_at_on_demand() {
        let files = "command: [run, \"{input}\", \"{output}\"]\n";
        let oneshot = format!("{GOOD}mode: oneshot\n{files}");
        let error = parse_manifest(&oneshot, "sample").unwrap_err();
        assert!(
            error.contains("'mode: oneshot' was removed; use 'mode: on_demand'"),
            "{error}"
        );
        for (mode, command, mark) in [
            ("on_demand", files, "{input}"),
            (
                "on_demand",
                "command: [run, \"--out={output}\"]\n",
                "{output}",
            ),
            ("resident", files, "{input}"),
        ] {
            let text = format!("{GOOD}mode: {mode}\n{command}");
            let error = parse_manifest(&text, "sample").unwrap_err();
            assert!(
                error.contains(&format!("contains {mark}")) && error.contains("mode: on_demand"),
                "{error}"
            );
        }
    }

    #[test]
    fn parses_the_menu_items_and_commands_of_an_on_demand_plugin() {
        let text = format!(
            "{GOOD}mode: on_demand\ncommand: [run]\ncommands: [plugin.sample.extra]\nmenu_items:\n  - {{location: menu/view, order: 500, label: Say, command: plugin.sample.say, args: {{greeting: hi}}}}\n  - {{location: context/viewport, order: 1, label: Show, command: plugin.sample.show}}\n"
        );
        let m = parse_manifest(&text, "sample").expect("valid");
        assert_eq!(m.commands, ["plugin.sample.extra"]);
        assert_eq!(m.menu_items.len(), 2);
        assert_eq!(m.menu_items[0].location, "menu/view");
        assert_eq!(m.menu_items[0].order, 500);
        assert_eq!(m.menu_items[0].args["greeting"], "hi");
        // `args` を省くと空の連想配列
        assert_eq!(m.menu_items[1].args, serde_json::json!({}));
    }

    #[test]
    fn rejects_menu_items_that_do_not_fit() {
        let on_demand = format!("{GOOD}mode: on_demand\n");
        for (bad, needs) in [
            ("menu_items: x\n", "must be a list"),
            ("menu_items:\n  - nope\n", "must be a mapping"),
            (
                "menu_items:\n  - {order: 1, label: L, command: c}\n",
                "'location'",
            ),
            (
                "menu_items:\n  - {location: menu/view, label: L, command: c}\n",
                "'order'",
            ),
            (
                "menu_items:\n  - {location: menu/view, order: 1, command: c}\n",
                "'label'",
            ),
            (
                "menu_items:\n  - {location: menu/view, order: 1, label: L}\n",
                "'command'",
            ),
            ("commands: [1]\n", "'commands'"),
            ("commands: x\n", "'commands'"),
        ] {
            let error = parse_manifest(&format!("{on_demand}{bad}"), "sample").unwrap_err();
            assert!(error.contains(needs), "{bad}: {error}");
        }
        // 常駐のプラグインは `initialize` の答えで宣言するので、書けない
        let resident = parse_manifest(
            &format!(
                "{GOOD}menu_items:\n  - {{location: menu/view, order: 1, label: L, command: c}}\n"
            ),
            "sample",
        )
        .unwrap_err();
        assert!(resident.contains("only for mode: on_demand"), "{resident}");
    }

    /// テスト用の一時フォルダー（テストごとに別の名前）
    fn scratch(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("yui-plugins-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).expect("create the test folder");
        dir
    }

    #[test]
    fn reports_missing_and_broken_plugins_and_keeps_going() {
        let dir = scratch("failures");
        let bad = dir.join("bad");
        fs::create_dir_all(&bad).unwrap();
        fs::write(
            bad.join("plugin.yaml"),
            GOOD.replace("sample", "bad")
                .replace("api_version: 1", "api_version: 9"),
        )
        .unwrap();

        let enabled = vec![
            "absent".to_string(),
            "bad".to_string(),
            "absent".to_string(),
        ];
        let warnings = load_all(&dir, &enabled, None);

        assert_eq!(
            warnings.len(),
            2,
            "one warning per plugin, duplicates skipped: {warnings:?}"
        );
        assert!(
            warnings[0].starts_with("plugin absent: cannot read plugin.yaml"),
            "{warnings:?}"
        );
        assert!(
            warnings[1].contains("api_version 9.0 is not supported"),
            "{warnings:?}"
        );

        let log = fs::read_to_string(dir.join(LOG_FILE)).expect("log written");
        assert!(log.contains("absent: failed"), "{log}");
        assert!(log.contains("bad: failed"), "{log}");
        remove_scratch(&dir);
    }

    use crate::plugin_process::child::{remove_scratch, test_plugin_path};
    use crate::plugin_process::python::find_python;

    /// 動く Python。ない環境では `None` で、その Python を使うテストは読み飛ばす
    fn python_or_skip() -> Option<String> {
        let python = find_python();
        if python.is_none() {
            eprintln!("plugins: skipped (no Python found)");
        }
        python
    }

    /// `dir/<name>/` に、`plugin.yaml`（`GOOD` の名前を替えたもの。`extra` を足す）と `__init__.py` を作る
    fn make_plugin(dir: &Path, name: &str, extra: &str, init: Option<&str>) -> PathBuf {
        let folder = dir.join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("plugin.yaml"),
            format!("{}{extra}", GOOD.replace("sample", name)),
        )
        .unwrap();
        if let Some(init) = init {
            fs::write(folder.join("__init__.py"), init).unwrap();
        }
        folder
    }

    fn log_text(dir: &Path) -> String {
        fs::read_to_string(dir.join(LOG_FILE)).unwrap_or_default()
    }

    /// Python のプラグインが、`app.log` を使い、同じパッケージの別のモジュールを相対 import し、
    /// 失敗した別のプラグインは警告になる。
    #[test]
    fn a_plugin_registers_logs_and_fails_alone() {
        let Some(python) = python_or_skip() else {
            return;
        };
        let dir = scratch("python");
        let good = make_plugin(
            &dir,
            "good-one",
            "",
            Some("from . import helper\n\ndef register(app):\n    app.log(helper.VALUE)\n"),
        );
        fs::write(good.join("helper.py"), "VALUE = 'from helper'\n").unwrap();
        make_plugin(
            &dir,
            "broken",
            "",
            Some("def register(app):\n    raise RuntimeError('boom')\n"),
        );

        let enabled = vec!["good-one".to_string(), "broken".to_string()];
        let warnings = load_all(&dir, &enabled, Some(&python));
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].starts_with("plugin broken: RuntimeError: boom"),
            "{warnings:?}"
        );

        let log = log_text(&dir);
        assert!(log.contains("good-one 0.1.0: loaded"), "{log}");
        assert!(log.contains("good-one: from helper"), "{log}");
        assert!(log.contains("broken: failed: RuntimeError: boom"), "{log}");
        stop_plugin("good-one");
        remove_scratch(&dir);
    }

    /// 登録したコマンドを、プラグインのプロセスで実行する。例外は失敗として返る。
    #[test]
    fn a_menu_command_runs_in_the_plugin_process_and_a_failing_one_reports_it() {
        let Some(python) = python_or_skip() else {
            return;
        };
        let dir = scratch("command");
        make_plugin(
            &dir,
            "cmd",
            "",
            Some(concat!(
                "def register(app):\n",
                "    def say(ctx, args):\n",
                "        app.log('said ' + str(args['n']) + ' at ' + str(ctx.target['atom_id']))\n",
                "    def fail(ctx, args):\n",
                "        raise ValueError('bad')\n",
                "    app.add_command('plugin.cmd.say', say)\n",
                "    app.add_command('plugin.cmd.fail', fail)\n",
                "    app.add_menu_item('menu/view', 500, 'Say', 'plugin.cmd.say', {'n': 7})\n",
            )),
        );
        let warnings = load_all(&dir, &["cmd".to_string()], Some(&python));
        assert!(warnings.is_empty(), "{warnings:?}");

        let said = invoke(
            "cmd",
            "plugin.cmd.say",
            &serde_json::json!({"target": {"kind": "atom", "atom_id": 42}, "args": {"n": 7}}),
        )
        .expect("the plugin is running");
        let outcome = crate::plugin_menu::command_outcome(
            said.recv_timeout(Duration::from_secs(10)).expect("replies"),
        );
        assert_eq!(outcome, Ok(()));
        assert!(
            log_text(&dir).contains("cmd: said 7 at 42"),
            "{}",
            log_text(&dir)
        );

        let failed = invoke("cmd", "plugin.cmd.fail", &serde_json::json!({}))
            .expect("the plugin is running");
        let outcome = crate::plugin_menu::command_outcome(
            failed
                .recv_timeout(Duration::from_secs(10))
                .expect("replies"),
        );
        assert_eq!(
            outcome,
            Err(CommandError::Rejected("ValueError: bad".to_string()))
        );
        stop_plugin("cmd");
        remove_scratch(&dir);
    }

    /// 同梱のサンプルが、そのまま読めて、コマンドも動く。
    #[test]
    fn the_example_plugins_load_and_their_commands_run() {
        let Some(python) = python_or_skip() else {
            return;
        };
        let dir = scratch("example");
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/plugins");
        for name in [
            "hello-yui",
            "atom-info",
            "hello-on-demand",
            "selection-info",
        ] {
            let target = dir.join(name);
            fs::create_dir_all(&target).unwrap();
            for file in ["plugin.yaml", "__init__.py"] {
                fs::copy(examples.join(name).join(file), target.join(file))
                    .expect("the example is in the repository");
            }
        }

        let enabled = vec![
            "hello-yui".to_string(),
            "atom-info".to_string(),
            "hello-on-demand".to_string(),
            "selection-info".to_string(),
        ];
        let warnings = load_all(&dir, &enabled, Some(&python));
        assert!(warnings.is_empty(), "{warnings:?}");

        let wait = |reply: Receiver<CommandOutcome>| {
            crate::plugin_menu::command_outcome(
                reply
                    .recv_timeout(Duration::from_secs(10))
                    .expect("replies"),
            )
        };
        let hello = invoke(
            "hello-yui",
            "plugin.hello-yui.say",
            &serde_json::json!({"target": null, "args": {"greeting": "hi"}}),
        )
        .expect("running");
        assert_eq!(wait(hello), Ok(()));
        let atom = invoke(
            "atom-info",
            "plugin.atom-info.show",
            &serde_json::json!({"target": {"kind": "atom", "atom_id": 42}, "args": {}}),
        )
        .expect("running");
        assert_eq!(wait(atom), Ok(()));
        // `on_demand` のサンプルは、呼ぶたびに新しいプロセスが動く（プロセスの番号が違う）
        for _ in 0..2 {
            let once = invoke(
                "hello-on-demand",
                "plugin.hello-on-demand.say",
                &serde_json::json!({"target": null, "args": {"greeting": "hi"}}),
            )
            .expect("running");
            assert_eq!(wait(once), Ok(()));
        }

        let text = log_text(&dir);
        assert!(text.contains("hello-yui: hi from the View menu"), "{text}");
        assert!(text.contains("atom-info: atom 42"), "{text}");
        let pids: std::collections::BTreeSet<&str> = text
            .lines()
            .filter_map(|l| l.strip_prefix("hello-on-demand: hi from the View menu (process "))
            .collect();
        assert_eq!(pids.len(), 2, "two calls, two processes: {text}");
        stop_plugin("hello-yui");
        stop_plugin("atom-info");
        stop_plugin("selection-info");
        remove_scratch(&dir);
    }

    /// 手引きの例（`examples/protocol/raw-python`）は、プロトコルを直接話す。`msgpack` のパッケージがあれば動かす。
    #[test]
    fn the_raw_protocol_example_loads_and_answers() {
        let Some(python) = python_or_skip() else {
            return;
        };
        let dir = scratch("raw");
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/protocol/raw-python");
        let target = dir.join("raw-python");
        fs::create_dir_all(&target).unwrap();
        for file in ["plugin.yaml", "plugin.py"] {
            fs::copy(source.join(file), target.join(file))
                .expect("the example is in the repository");
        }
        // 例は `python3` と書いてある。ここでは、見つかった Python に替える
        let manifest = fs::read_to_string(target.join("plugin.yaml")).unwrap();
        fs::write(
            target.join("plugin.yaml"),
            manifest.replace("[python3,", &format!("[\"{python}\",")),
        )
        .unwrap();

        let warnings = load_all(&dir, &["raw-python".to_string()], None);
        assert!(warnings.is_empty(), "{warnings:?}");
        let reply = invoke(
            "raw-python",
            "plugin.raw-python.echo",
            &serde_json::json!({"target": {"kind": "atom", "atom_id": 5}, "args": {"greeting": "hi"}}),
        )
        .expect("running");
        let outcome = reply
            .recv_timeout(Duration::from_secs(10))
            .expect("replies");
        assert_eq!(outcome, Ok(Some(serde_json::json!({"greeting": "hi"}))));
        let log = log_text(&dir);
        assert!(
            log.contains("raw-python: echo {'greeting': 'hi'} for {'atom_id': 5, 'kind': 'atom'}"),
            "{log}"
        );
        assert!(
            log.contains("raw-python: YUI offers API 1.0 with 3 methods"),
            "{log}"
        );
        stop_plugin("raw-python");
        remove_scratch(&dir);
    }

    /// `initialize` が、文書にあるメソッドの一覧と API の版を渡し、プラグインは `rpc.discover` で文書を読める
    #[test]
    fn initialize_carries_the_api_and_the_plugin_can_discover_it() {
        let dir = scratch("discover");
        let program = test_plugin_path();
        make_plugin(
            &dir,
            "test-plugin",
            &format!("command: [\"{program}\", \"stderr\"]\n"),
            None,
        );
        let warnings = load_all(&dir, &["test-plugin".to_string()], None);
        assert!(warnings.is_empty(), "{warnings:?}");
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        // どちらの行も標準エラーから書かれる。`got initialized` が後なので、それを待つ。
        while !log_text(&dir).contains("got initialized") && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let log = log_text(&dir);
        assert!(
            log.contains(
                "test-plugin: initialize: protocolVersion=1 app=YUI api=1.0 methods=rpc.discover,structure/get,selection/get plugin=test-plugin"
            ),
            "{log}"
        );
        assert!(log.contains("test-plugin: got initialized"), "{log}");

        let reply = invoke(
            "test-plugin",
            "plugin.test-plugin.ask",
            &serde_json::json!({"args": {"method": "rpc.discover", "params": null}}),
        )
        .expect("running");
        let outcome = reply
            .recv_timeout(Duration::from_secs(10))
            .expect("replies");
        assert_eq!(
            outcome,
            Ok(Some(
                serde_json::json!({"result": crate::plugin_api::document()})
            ))
        );
        // 知らないメソッドは、JSON-RPC のエラー
        let reply = invoke(
            "test-plugin",
            "plugin.test-plugin.ask",
            &serde_json::json!({"args": {"method": "structure/put", "params": null}}),
        )
        .expect("running");
        let outcome = reply
            .recv_timeout(Duration::from_secs(10))
            .expect("replies")
            .expect("an answer");
        assert_eq!(outcome.unwrap()["error"]["code"], -32601);
        stop_plugin("test-plugin");
        remove_scratch(&dir);
    }

    /// `command` のあるプラグインは、そのまま実行する（Python でなくてよい）。
    #[test]
    fn a_plugin_with_its_own_command_runs_as_it_is() {
        let dir = scratch("own-command");
        let program = test_plugin_path();
        make_plugin(
            &dir,
            "own-command",
            &format!("command: [\"{program}\", \"\", own-command]\n"),
            None,
        );
        let warnings = load_all(&dir, &["own-command".to_string()], None);
        assert!(warnings.is_empty(), "{warnings:?}");

        let echoed = invoke(
            "own-command",
            "plugin.own-command.echo",
            &serde_json::json!({"target": null, "args": {"n": 3}}),
        )
        .expect("running");
        assert_eq!(
            crate::plugin_menu::command_outcome(
                echoed
                    .recv_timeout(Duration::from_secs(10))
                    .expect("replies")
            ),
            Ok(())
        );
        stop_plugin("own-command");
        remove_scratch(&dir);
    }

    #[test]
    fn a_plugin_that_does_not_fit_the_rules_is_refused_with_a_reason() {
        let dir = scratch("refused");
        let program = test_plugin_path();

        // 名前が、プラグインの自己申告と違う
        make_plugin(&dir, "other", &format!("command: [\"{program}\"]\n"), None);
        // 廃止した方式
        make_plugin(&dir, "later", "mode: oneshot\n", None);
        // `command` も `__init__.py` もない
        make_plugin(&dir, "empty", "", None);
        // 起動できない `command`
        make_plugin(
            &dir,
            "nobin",
            "command: [\"yui-no-such-program-xyz\"]\n",
            None,
        );

        let enabled: Vec<String> = ["other", "later", "empty", "nobin"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let warnings = load_all(&dir, &enabled, None);
        assert_eq!(warnings.len(), 4, "{warnings:?}");
        let has = |needle: &str| warnings.iter().any(|w| w.contains(needle));
        assert!(
            has("says its name is 'test-plugin', not 'other'"),
            "{warnings:?}"
        );
        assert!(
            has("plugin later: plugin.yaml 'mode: oneshot' was removed; use 'mode: on_demand'"),
            "{warnings:?}"
        );
        assert!(has("no 'command' and no __init__.py"), "{warnings:?}");
        assert!(
            has("cannot start 'yui-no-such-program-xyz'"),
            "{warnings:?}"
        );
        remove_scratch(&dir);
    }

    /// 新しい API が要る、名前が違う、`initialize` にエラーで答えるプラグインは、理由をつけて断る
    #[test]
    fn a_plugin_that_needs_a_newer_api_or_has_another_name_is_refused() {
        let program = test_plugin_path();
        // 版・名前・エラーの答えは、フォルダー（= `plugin.yaml` の名前）が `test-plugin` のときだけ区別できる
        let load = |mode: &str, name: &str| {
            let dir = scratch(mode);
            make_plugin(
                &dir,
                name,
                &format!("command: [\"{program}\", \"{mode}\"]\n"),
                None,
            );
            let warnings = load_all(&dir, &[name.to_string()], None);
            remove_scratch(&dir);
            warnings
        };
        let newer = load("newapi", "test-plugin");
        assert!(
            newer.len() == 1 && newer[0].contains("needs API 1.9, but this app has"),
            "{newer:?}"
        );
        let other = load("wrongname", "other");
        assert!(
            other.len() == 1 && other[0].contains("says its name is 'someone-else', not 'other'"),
            "{other:?}"
        );
        let refuses = load("badinit", "test-plugin");
        assert!(
            refuses.len() == 1 && refuses[0].contains("unsupported protocol"),
            "{refuses:?}"
        );
    }

    /// `initialize` に時間内に答えないプラグイン（`silent`）は、失敗になる
    #[test]
    fn a_plugin_that_never_registers_fails_after_the_wait() {
        let dir = scratch("quiet");
        let program = test_plugin_path();
        make_plugin(
            &dir,
            "test-plugin",
            &format!("command: [\"{program}\", \"silent\"]\n"),
            None,
        );
        let warnings = load_all(&dir, &["test-plugin".to_string()], None);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].contains("did not answer initialize within 5 seconds"),
            "{warnings:?}"
        );
        remove_scratch(&dir);
    }

    #[test]
    fn a_missing_python_points_at_the_setting() {
        let dir = scratch("no-python");
        make_plugin(&dir, "pyless", "", Some("def register(app):\n    pass\n"));
        let warnings = load_all(
            &dir,
            &["pyless".to_string()],
            Some("/no/such/python-for-yui"),
        );
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("cannot start"), "{warnings:?}");
        assert!(warnings[0].contains("plugins.python"), "{warnings:?}");
        remove_scratch(&dir);
    }

    fn wait_for(reply: Receiver<CommandOutcome>) -> CommandOutcome {
        reply
            .recv_timeout(Duration::from_secs(30))
            .expect("replies")
    }

    /// `on_demand` のプラグイン: メニュー項目は `plugin.yaml` から。プロセスは呼ぶたびに起動する。
    #[test]
    fn an_on_demand_plugin_declares_its_items_in_plugin_yaml_and_runs_once_per_call() {
        let dir = scratch("on-demand");
        let program = test_plugin_path();
        make_plugin(
            &dir,
            "od-one",
            &format!(
                "mode: on_demand\ncommand: [\"{program}\", stderr, od-one]\nmenu_items:\n  - {{location: menu/view, order: 500, label: Echo, command: plugin.od-one.echo, args: {{n: 1}}}}\ncommands: [plugin.od-one.fail]\n"
            ),
            None,
        );
        let log = dir.join(LOG_FILE);
        let (_, contribution) = load_one(&dir, "od-one", None, &log).expect("loads");
        assert_eq!(
            contribution.commands,
            ["plugin.od-one.echo", "plugin.od-one.fail"]
        );
        assert_eq!(contribution.items.len(), 1);
        assert_eq!(contribution.items[0].label, "Echo");
        assert_eq!(contribution.items[0].args, serde_json::json!({"n": 1}));
        assert!(is_on_demand("od-one"));
        assert!(!is_on_demand("never-heard-of"));

        let echoed = invoke(
            "od-one",
            "plugin.od-one.echo",
            &serde_json::json!({"target": null, "args": {"n": 3}}),
        );
        assert_eq!(
            wait_for(echoed.expect("an on_demand plugin")),
            Ok(Some(serde_json::json!({"n": 3})))
        );
        // `commands` だけに書いたコマンドも呼べる。失敗は、その呼び出しの失敗
        let failed = invoke("od-one", "plugin.od-one.fail", &serde_json::json!({}));
        assert_eq!(
            wait_for(failed.expect("an on_demand plugin")),
            Err(CommandError::Rejected("boom".to_string()))
        );
        remove_scratch(&dir);
    }

    /// 起動時にプロセスを起動しないので、起動できないプログラムでも読み込みは成功し、失敗は呼んだときに分かる。
    /// 何度失敗しても、プラグインは外れない。
    #[test]
    fn an_on_demand_plugin_is_not_started_at_load_and_a_failed_call_does_not_disable_it() {
        let dir = scratch("on-demand-fails");
        make_plugin(
            &dir,
            "od-missing",
            "mode: on_demand\ncommand: [yui-no-such-program-xyz]\ncommands: [plugin.od-missing.x]\n",
            None,
        );
        let warnings = load_all(&dir, &["od-missing".to_string()], None);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(log_text(&dir).contains("od-missing 0.1.0: loaded"));

        let mut app = crate::app::Yui::default();
        for _ in 0..2 {
            let reply = invoke("od-missing", "plugin.od-missing.x", &serde_json::json!({}));
            let error = wait_for(reply.expect("still there")).unwrap_err();
            assert!(error.reason().contains("cannot start"), "{error:?}");
            let _ = app.update(crate::app::Message::PluginCommandDone {
                plugin: "od-missing".into(),
                result: Err(error),
            });
            assert!(!crate::plugin_menu::is_failed("od-missing"));
        }
        assert!(
            log_text(&dir).contains("od-missing: plugin.od-missing.x failed: cannot start"),
            "{}",
            log_text(&dir)
        );
        remove_scratch(&dir);
    }

    /// 同じ Python のパッケージが、`plugin.yaml` の `mode` だけを変えて、どちらの寿命でも動く。
    /// `on_demand` では、モジュールの状態は残らない。
    #[test]
    fn a_python_package_runs_unchanged_in_both_lifetimes() {
        let Some(python) = python_or_skip() else {
            return;
        };
        let dir = scratch("lifetimes");
        for (name, extra) in [
            ("py-stays", "mode: resident\n"),
            (
                "py-fresh",
                "mode: on_demand\nmenu_items:\n  - {location: menu/view, order: 500, label: Say, command: plugin.py-fresh.say}\ncommands: [plugin.py-fresh.boom]\n",
            ),
        ] {
            let source = concat!(
                "import itertools\n",
                "numbers = itertools.count(1)\n",
                "def register(app):\n",
                "    def say(ctx, args):\n",
                "        app.log('said ' + args['word'] + ' at ' + str(ctx.target['atom_id']))\n",
                "        print('printed')\n",
                "        return {'echo': args['word'], 'call': next(numbers)}\n",
                "    def boom(ctx, args):\n",
                "        raise ValueError('bad')\n",
                "    app.add_command('plugin.NAME.say', say)\n",
                "    app.add_command('plugin.NAME.boom', boom)\n",
                "    app.add_menu_item('menu/view', 1, 'Say', 'plugin.NAME.say')\n",
            );
            make_plugin(&dir, name, extra, Some(&source.replace("NAME", name)));
        }
        let enabled = ["py-stays".to_string(), "py-fresh".to_string()];
        let warnings = load_all(&dir, &enabled, Some(&python));
        assert!(warnings.is_empty(), "{warnings:?}");

        for (name, second) in [("py-stays", 2), ("py-fresh", 1)] {
            for call in [1, second] {
                let said = invoke(
                    name,
                    &format!("plugin.{name}.say"),
                    &serde_json::json!({"target": {"kind": "atom", "atom_id": 7}, "args": {"word": "hi"}}),
                );
                assert_eq!(
                    wait_for(said.expect("usable")),
                    Ok(Some(serde_json::json!({"echo": "hi", "call": call}))),
                    "{name}: {}",
                    log_text(&dir)
                );
            }
            let boom = invoke(name, &format!("plugin.{name}.boom"), &serde_json::json!({}));
            assert_eq!(
                wait_for(boom.expect("usable")),
                Err(CommandError::Rejected("ValueError: bad".to_string()))
            );
            let log = log_text(&dir);
            assert!(log.contains(&format!("{name}: said hi at 7")), "{log}");
        }
        stop_plugin("py-stays");
        remove_scratch(&dir);
    }

    #[test]
    fn an_on_demand_plugin_that_does_not_fit_the_rules_is_refused_with_a_reason() {
        let dir = scratch("on-demand-refused");
        let item = |location: &str, command: &str| {
            format!(
                "menu_items:\n  - {{location: {location}, order: 1, label: L, command: {command}}}\n"
            )
        };
        let own = "mode: on_demand\ncommand: [x]\n";
        // `command` も `__init__.py` もない
        let no_code = format!("mode: on_demand\n{}", item("menu/view", "plugin.no-code.x"));
        make_plugin(&dir, "no-code", &no_code, None);
        // コマンドを 1 つも宣言していない
        make_plugin(&dir, "no-decl", own, None);
        // 場所を知らない
        let bad_place = format!("{own}{}", item("menu/edit", "plugin.bad-place.x"));
        make_plugin(&dir, "bad-place", &bad_place, None);
        // 識別子が名前空間の外
        let bad_id = format!("{own}{}", item("menu/view", "file.new"));
        make_plugin(&dir, "bad-id", &bad_id, None);

        let enabled = ["no-code", "no-decl", "bad-place", "bad-id"].map(str::to_string);
        let warnings = load_all(&dir, &enabled, None);
        assert_eq!(warnings.len(), 4, "{warnings:?}");
        let has = |needle: &str| warnings.iter().any(|w| w.contains(needle));
        assert!(has("no 'command' and no __init__.py"), "{warnings:?}");
        assert!(has("declares no command"), "{warnings:?}");
        assert!(has("unknown menu location 'menu/edit'"), "{warnings:?}");
        assert!(has("must start with 'plugin.bad-id.'"), "{warnings:?}");
        assert!(!is_on_demand("no-code") && !is_on_demand("bad-id"));
        remove_scratch(&dir);
    }

    #[test]
    fn a_command_for_a_plugin_that_is_not_running_fails_at_once() {
        let err = invoke(
            "never-started",
            "plugin.never-started.x",
            &serde_json::json!({}),
        )
        .unwrap_err();
        assert!(err.contains("not running"), "{err}");
    }
}
