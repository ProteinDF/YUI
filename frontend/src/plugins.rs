//! プラグインの読み込みと実行（段階 6k、architecture.md §6.4 と §8.6）。
//!
//! `<config>/yui/plugins/<name>/` の `plugin.yaml` を検査し、`settings.yaml` の `plugins: enabled:` に
//! 書かれたものだけを、子プロセスとして起動する（`plugin_process`）。`command` のないプラグインは、
//! Python のパッケージとして、同梱のランナーで動かす。失敗は、そのプラグインだけを外して警告にする
//! （アプリは止まらない）。読み込みと失敗は `plugin.log` に書く（Log Viewer で開ける）。

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[cfg(test)]
use crate::plugin_process::child::CommandError;
use crate::plugin_process::child::{ChildPlugin, CommandOutcome, InitializeError};
use crate::plugin_process::oneshot::{self, OneshotPlugin};
use crate::plugin_process::protocol::{
    self, ApiInfo, ApiVersion, InitializeParams, InitializeResult, PluginInfo,
};
use crate::plugin_process::{convert, python};

/// このアプリが答えるプラグイン API の版（`major.minor`）。プラグインが必要とする最低の版
/// （`plugin.yaml` の `api_version`、`initialize` の `apiVersion`）が、これで満たされなければならない。
pub const API_VERSION: ApiVersion = ApiVersion::new(1, 0);
/// プラグインのログ（読み込みの結果、`app.log`、標準エラー、失敗）
pub const LOG_FILE: &str = "plugin.log";
/// 起動から `initialize` の答えが届くまでに待つ時間。過ぎたら、そのプラグインを失敗にする。
const LOAD_WAIT: Duration = Duration::from_secs(5);
/// プラグインを止めるとき、標準入力を閉じてから、終わるのを待つ時間
const STOP_GRACE: Duration = Duration::from_millis(500);

/// 動いているプラグインの子プロセス（名前 → 子プロセス）
static RUNNING: Mutex<BTreeMap<String, Arc<ChildPlugin>>> = Mutex::new(BTreeMap::new());
/// 呼ぶたびにプロセスを起動するプラグイン（名前 → 呼び出し方）
static ONESHOT: Mutex<BTreeMap<String, Arc<OneshotPlugin>>> = Mutex::new(BTreeMap::new());

/// プラグインの動かし方（architecture.md §6.4）。`plugin.yaml` の `mode`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PluginMode {
    /// 長く動く 1 つのプロセス。`initialize` の答えでコマンドとメニュー項目を宣言する
    #[default]
    Resident,
    /// コマンドを呼ぶたびに、入出力のファイルを渡してプロセスを起動する
    Oneshot,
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
    /// `oneshot` のプラグインのメニュー項目（`register` がないので、`plugin.yaml` に書く）
    pub menu_items: Vec<DeclaredItem>,
    /// `oneshot` のプラグインの、メニューに出さないコマンドの識別子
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
        Some(serde_yaml::Value::String(s)) if s == "oneshot" => PluginMode::Oneshot,
        Some(_) => return Err("plugin.yaml 'mode' must be 'resident' or 'oneshot'".into()),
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
            "plugin.yaml 'menu_items' and 'commands' are only for mode: oneshot (a resident plugin declares them in its answer to initialize)"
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
    if manifest.mode == PluginMode::Oneshot {
        return load_oneshot(&folder, &manifest, python, log);
    }

    // `command` があればそのまま実行する。なければ Python のパッケージとして、ランナーで動かす。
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
    let api = Arc::new(crate::plugin_api::PluginApi::new(&manifest.name));
    let plugin = ChildPlugin::spawn(&manifest.name, &argv, &folder, log, api).map_err(|e| {
        if uses_runner {
            format!("{e}; set 'plugins.python' in settings.yaml to the Python to use")
        } else {
            e
        }
    })?;
    // 初期化に失敗したら、`plugin` はここで捨てられ、プロセスは止まる
    let contribution = initialize_plugin(&plugin, &manifest)?;
    if let Ok(mut running) = RUNNING.lock() {
        running.insert(manifest.name.clone(), Arc::new(plugin));
    }
    Ok((manifest.version, contribution))
}

/// `oneshot` のプラグインを読む。プロセスは起動しない（呼ぶたびに起動する）。メニュー項目は `plugin.yaml` から。
fn load_oneshot(
    folder: &Path,
    manifest: &Manifest,
    python: Option<&str>,
    log: &Path,
) -> Result<(String, crate::plugin_menu::Contribution), String> {
    let template = if manifest.command.is_empty() {
        if !folder.join("__init__.py").is_file() {
            return Err("the plugin has no 'command' and no __init__.py".into());
        }
        let python = python.unwrap_or(python::default_python());
        python::oneshot_command_for(python, folder, &manifest.name, &manifest.version)
    } else if oneshot::has_placeholders(&manifest.command) {
        manifest.command.clone()
    } else {
        return Err(format!(
            "a oneshot 'command' must contain {} and {}",
            oneshot::INPUT_PLACEHOLDER,
            oneshot::OUTPUT_PLACEHOLDER
        ));
    };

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
        return Err("a oneshot plugin declares no command (use menu_items or commands)".into());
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
    let contribution =
        crate::plugin_menu::contribution_from_register(&manifest.name, commands, items)?;
    if let Ok(mut oneshots) = ONESHOT.lock() {
        oneshots.insert(
            manifest.name.clone(),
            Arc::new(OneshotPlugin::new(&manifest.name, folder, template, log)),
        );
    }
    Ok((manifest.version.clone(), contribution))
}

/// 起動のときに読んだ、`oneshot` のプラグインか（失敗しても外さない。呼び出しごとの失敗として扱う）
pub fn is_oneshot(name: &str) -> bool {
    ONESHOT
        .lock()
        .is_ok_and(|oneshots| oneshots.contains_key(name))
}

/// `initialize` を送って答えを検査し、通知 `initialized` を送る。プロセスが先に終わったときは、
/// 標準エラーの最後の行を理由にする。
fn initialize_plugin(
    plugin: &ChildPlugin,
    manifest: &Manifest,
) -> Result<crate::plugin_menu::Contribution, String> {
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
        plugin: PluginInfo {
            name: manifest.name.clone(),
        },
    };
    let result = plugin.initialize(&params, LOAD_WAIT).map_err(|e| match e {
        InitializeError::Timeout => format!(
            "did not answer initialize within {} seconds",
            LOAD_WAIT.as_secs()
        ),
        InitializeError::Exited => exit_reason(plugin),
        InitializeError::Failed(reason) => reason,
    })?;
    let contribution = check_initialize_result(manifest, result)?;
    plugin
        .notify("initialized", serde_json::json!({}))
        .map_err(|e| format!("cannot send initialized ({e})"))?;
    Ok(contribution)
}

/// `initialize` の答え（名前、必要な API の版、能力）を検査する
fn check_initialize_result(
    manifest: &Manifest,
    result: InitializeResult,
) -> Result<crate::plugin_menu::Contribution, String> {
    if result.name != manifest.name {
        return Err(format!(
            "the plugin says its name is '{}', not '{}'",
            result.name, manifest.name
        ));
    }
    if !result.api_version.is_met_by(API_VERSION) {
        return Err(format!(
            "the plugin needs API {}, but this app has {API_VERSION}",
            result.api_version
        ));
    }
    crate::plugin_menu::contribution_from_register(
        &manifest.name,
        result.capabilities.commands,
        result.capabilities.menu_items,
    )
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

/// プラグインのコマンドを、その子プロセスに頼む。返るのは結果の受け口（待つのは呼び出し側）。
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
    let oneshot = ONESHOT
        .lock()
        .map_err(|_| "the plugin list is unusable".to_string())?
        .get(plugin)
        .cloned();
    match oneshot {
        Some(plugin) => Ok(plugin.call(id, convert::from_json(target), convert::from_json(args))),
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

/// アプリを終えるとき、すべてのプラグインを止める（終わるのを待つ）。
pub fn stop_all() {
    let plugins: Vec<Arc<ChildPlugin>> = RUNNING
        .lock()
        .map(|mut running| std::mem::take(&mut *running).into_values().collect())
        .unwrap_or_default();
    let handles: Vec<_> = plugins
        .into_iter()
        .map(|plugin| std::thread::spawn(move || plugin.shutdown(STOP_GRACE)))
        .collect();
    for handle in handles {
        let _ = handle.join();
    }
    oneshot::kill_all();
}

/// ログに 1 行足す。書けなくても、読み込みは続ける。
pub(crate) fn append_log(log: &Path, line: &str) {
    if let Some(parent) = log.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(log) {
        let _ = writeln!(file, "{line}");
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
        let text = format!("{GOOD}mode: oneshot\ncommand: [python3, run.py, \"{{input}}\"]\n");
        let m = parse_manifest(&text, "sample").expect("valid");
        assert_eq!(m.mode, PluginMode::Oneshot);
        assert_eq!(m.command, ["python3", "run.py", "{input}"]);

        let resident = format!("{GOOD}mode: resident\n");
        assert_eq!(
            parse_manifest(&resident, "sample").unwrap().mode,
            PluginMode::Resident
        );
    }

    #[test]
    fn rejects_a_wrong_mode_or_command() {
        let bad_mode = parse_manifest(&format!("{GOOD}mode: daemon\n"), "sample").unwrap_err();
        assert!(bad_mode.contains("'mode'"), "{bad_mode}");

        for bad in [
            "command: python3\n",
            "command: []\n",
            "command: [python3, 1]\n",
        ] {
            let error = parse_manifest(&format!("{GOOD}{bad}"), "sample").unwrap_err();
            assert!(error.contains("'command'"), "{bad}: {error}");
        }
    }

    #[test]
    fn parses_the_menu_items_and_commands_of_a_oneshot_plugin() {
        let text = format!(
            "{GOOD}mode: oneshot\ncommand: [run, \"{{input}}\", \"{{output}}\"]\ncommands: [plugin.sample.extra]\nmenu_items:\n  - {{location: menu/view, order: 500, label: Say, command: plugin.sample.say, args: {{greeting: hi}}}}\n  - {{location: context/viewport, order: 1, label: Show, command: plugin.sample.show}}\n"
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
        let oneshot = format!("{GOOD}mode: oneshot\n");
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
            let error = parse_manifest(&format!("{oneshot}{bad}"), "sample").unwrap_err();
            assert!(error.contains(needs), "{bad}: {error}");
        }
        // 常駐のプラグインは `register` で宣言するので、書けない
        let resident = parse_manifest(
            &format!(
                "{GOOD}menu_items:\n  - {{location: menu/view, order: 1, label: L, command: c}}\n"
            ),
            "sample",
        )
        .unwrap_err();
        assert!(resident.contains("only for mode: oneshot"), "{resident}");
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
        let _ = fs::remove_dir_all(&dir);
    }

    use crate::plugin_process::child::test_plugin_path;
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
        let _ = fs::remove_dir_all(&dir);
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
        let _ = fs::remove_dir_all(&dir);
    }

    /// 同梱のサンプル（`examples/plugins/` の 3 つ）が、そのまま読めて、コマンドも動く。
    #[test]
    fn the_example_plugins_load_and_their_commands_run() {
        let Some(python) = python_or_skip() else {
            return;
        };
        let dir = scratch("example");
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/plugins");
        for name in ["hello-yui", "atom-info", "hello-oneshot"] {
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
            "hello-oneshot".to_string(),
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
        // `oneshot` のサンプルは、呼ぶたびに新しいプロセスが動く（プロセスの番号が違う）
        for _ in 0..2 {
            let once = invoke(
                "hello-oneshot",
                "plugin.hello-oneshot.say",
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
            .filter_map(|l| l.strip_prefix("hello-oneshot: hi from the View menu (process "))
            .collect();
        assert_eq!(pids.len(), 2, "two calls, two processes: {text}");
        stop_plugin("hello-yui");
        stop_plugin("atom-info");
        let _ = fs::remove_dir_all(&dir);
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
        let _ = fs::remove_dir_all(&dir);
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
        let _ = fs::remove_dir_all(&dir);
    }

    /// `command` のあるプラグインは、そのまま実行する（Python でなくてよい）。
    #[test]
    fn a_plugin_with_its_own_command_runs_as_it_is() {
        let dir = scratch("own-command");
        let program = test_plugin_path();
        make_plugin(
            &dir,
            "test-plugin",
            &format!("command: [\"{program}\"]\n"),
            None,
        );
        let warnings = load_all(&dir, &["test-plugin".to_string()], None);
        assert!(warnings.is_empty(), "{warnings:?}");

        let echoed = invoke(
            "test-plugin",
            "plugin.test-plugin.echo",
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
        stop_plugin("test-plugin");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_plugin_that_does_not_fit_the_rules_is_refused_with_a_reason() {
        let dir = scratch("refused");
        let program = test_plugin_path();

        // 名前が、プラグインの自己申告と違う
        make_plugin(&dir, "other", &format!("command: [\"{program}\"]\n"), None);
        // `oneshot` の `command` に、入力と出力の印がない
        make_plugin(
            &dir,
            "later",
            "mode: oneshot\ncommand: [\"x\"]\nmenu_items:\n  - {location: menu/view, order: 1, label: L, command: plugin.later.x}\n",
            None,
        );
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
            has("a oneshot 'command' must contain {input} and {output}"),
            "{warnings:?}"
        );
        assert!(has("no 'command' and no __init__.py"), "{warnings:?}");
        assert!(
            has("cannot start 'yui-no-such-program-xyz'"),
            "{warnings:?}"
        );
        let _ = fs::remove_dir_all(&dir);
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
            let _ = fs::remove_dir_all(&dir);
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
        let _ = fs::remove_dir_all(&dir);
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
        let _ = fs::remove_dir_all(&dir);
    }

    /// `oneshot` のプラグイン: メニュー項目は `plugin.yaml` から。プロセスは呼ぶたびに起動する。
    #[test]
    fn a_oneshot_plugin_declares_its_items_in_plugin_yaml_and_runs_once_per_call() {
        let dir = scratch("oneshot");
        let program = test_plugin_path();
        make_plugin(
            &dir,
            "oneshot-one",
            &format!(
                "mode: oneshot\ncommand: [\"{program}\", oneshot, \"{{input}}\", \"{{output}}\"]\nmenu_items:\n  - {{location: menu/view, order: 500, label: Echo, command: plugin.oneshot-one.echo}}\ncommands: [plugin.oneshot-one.fail]\n"
            ),
            None,
        );
        let warnings = load_all(&dir, &["oneshot-one".to_string()], None);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(is_oneshot("oneshot-one"));
        assert!(!is_oneshot("never-heard-of"));
        assert!(
            log_text(&dir).contains("oneshot-one 0.1.0: loaded"),
            "{}",
            log_text(&dir)
        );

        let wait = |reply: Receiver<CommandOutcome>| {
            reply
                .recv_timeout(Duration::from_secs(10))
                .expect("replies")
        };
        let echoed = invoke(
            "oneshot-one",
            "plugin.oneshot-one.echo",
            &serde_json::json!({"target": null, "args": {"n": 3}}),
        )
        .expect("a oneshot plugin");
        assert_eq!(wait(echoed), Ok(Some(serde_json::json!({"n": 3}))));
        // `commands` だけに書いたコマンドも呼べる。失敗は、その呼び出しの失敗
        let failed = invoke(
            "oneshot-one",
            "plugin.oneshot-one.fail",
            &serde_json::json!({}),
        )
        .expect("a oneshot plugin");
        assert_eq!(
            wait(failed),
            Err(CommandError::Rejected("boom".to_string()))
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// Python のパッケージを `oneshot` で動かす: ランナーが `register(app)` でコマンドを探し、
    /// 呼ぶたびに 1 回だけ実行する。`add_menu_item` は無視される（項目は `plugin.yaml` から）。
    #[test]
    fn a_python_oneshot_plugin_runs_register_and_the_command_for_each_call() {
        let Some(python) = python_or_skip() else {
            return;
        };
        let dir = scratch("py-oneshot");
        make_plugin(
            &dir,
            "py-once",
            "mode: oneshot\nmenu_items:\n  - {location: menu/view, order: 500, label: Say, command: plugin.py-once.say}\n",
            Some(concat!(
                "def register(app):\n",
                "    def say(ctx, args):\n",
                "        app.log('said ' + args['word'] + ' at ' + str(ctx.target['atom_id']))\n",
                "        return {'echo': args['word']}\n",
                "    def boom(ctx, args):\n",
                "        raise ValueError('bad')\n",
                "    app.add_command('plugin.py-once.say', say)\n",
                "    app.add_command('plugin.py-once.boom', boom)\n",
                "    app.add_menu_item('menu/help', 1, 'Ignored', 'plugin.py-once.say')\n",
            )),
        );
        let warnings = load_all(&dir, &["py-once".to_string()], Some(&python));
        assert!(warnings.is_empty(), "{warnings:?}");

        let wait = |reply: Receiver<CommandOutcome>| {
            reply
                .recv_timeout(Duration::from_secs(20))
                .expect("replies")
        };
        let said = invoke(
            "py-once",
            "plugin.py-once.say",
            &serde_json::json!({"target": {"kind": "atom", "atom_id": 7}, "args": {"word": "hi"}}),
        )
        .expect("a oneshot plugin");
        assert_eq!(wait(said), Ok(Some(serde_json::json!({"echo": "hi"}))));
        assert!(
            log_text(&dir).contains("py-once: said hi at 7"),
            "{}",
            log_text(&dir)
        );

        // 宣言していないコマンド（`boom` は `plugin.yaml` にない）も、渡せば実行される。例外は理由つきの失敗
        let boom = invoke("py-once", "plugin.py-once.boom", &serde_json::json!({}))
            .expect("a oneshot plugin");
        assert_eq!(
            wait(boom),
            Err(CommandError::Rejected("ValueError: bad".to_string()))
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_oneshot_plugin_that_does_not_fit_the_rules_is_refused_with_a_reason() {
        let dir = scratch("oneshot-refused");
        let item =
            "menu_items:\n  - {location: menu/view, order: 1, label: L, command: plugin.NAME.x}\n";
        let with_item = |name: &str| item.replace("NAME", name);
        // `command` も `__init__.py` もない
        make_plugin(
            &dir,
            "no-code",
            &format!("mode: oneshot\n{}", with_item("no-code")),
            None,
        );
        // コマンドを 1 つも宣言していない
        make_plugin(
            &dir,
            "no-decl",
            "mode: oneshot\ncommand: [x, \"{input}\", \"{output}\"]\n",
            None,
        );
        // 場所を知らない
        make_plugin(
            &dir,
            "bad-place",
            "mode: oneshot\ncommand: [x, \"{input}\", \"{output}\"]\nmenu_items:\n  - {location: menu/edit, order: 1, label: L, command: plugin.bad-place.x}\n",
            None,
        );
        // 識別子が名前空間の外
        make_plugin(
            &dir,
            "bad-id",
            "mode: oneshot\ncommand: [x, \"{input}\", \"{output}\"]\nmenu_items:\n  - {location: menu/view, order: 1, label: L, command: file.new}\n",
            None,
        );
        let enabled: Vec<String> = ["no-code", "no-decl", "bad-place", "bad-id"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let warnings = load_all(&dir, &enabled, None);
        assert_eq!(warnings.len(), 4, "{warnings:?}");
        let has = |needle: &str| warnings.iter().any(|w| w.contains(needle));
        assert!(has("no 'command' and no __init__.py"), "{warnings:?}");
        assert!(has("declares no command"), "{warnings:?}");
        assert!(has("unknown menu location 'menu/edit'"), "{warnings:?}");
        assert!(has("must start with 'plugin.bad-id.'"), "{warnings:?}");
        assert!(!is_oneshot("no-code") && !is_oneshot("bad-id"));
        let _ = fs::remove_dir_all(&dir);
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
