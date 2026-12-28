//! Python で書いたプラグインを動かす（architecture.md §6.4）。
//!
//! `plugin.yaml` に `command` がなく、`__init__.py` があるプラグインは、YUI が同梱するランナー
//! （`runner.py`）を、決めた Python で起動して動かす。ランナーが `register(app)` を呼び、結果を
//! `protocol` のメッセージで YUI に送る。

use std::path::Path;
#[cfg(test)]
use std::process::Command;

/// ランナーの Python のコード（`python -c` に渡す）
pub const RUNNER: &str = include_str!("runner.py");

/// 設定がないときに使う Python（`PATH` から探す）。Windows には `python3` の名前がないことが多い。
pub fn default_python() -> &'static str {
    if cfg!(windows) { "python" } else { "python3" }
}

/// ランナーを起動するコマンド（プログラムと引数。シェルは通さない）。
/// `-X utf8` は、OS の文字コードに左右されず、UTF-8 で読み書きするため。
pub fn command_for(python: &str, folder: &Path, name: &str, version: &str) -> Vec<String> {
    vec![
        python.to_string(),
        "-X".into(),
        "utf8".into(),
        "-c".into(),
        RUNNER.to_string(),
        folder.to_string_lossy().into_owned(),
        name.to_string(),
        version.to_string(),
    ]
}

#[cfg(test)]
/// 動く Python。見つからない環境（Python が入っていない）では `None`で、テストは読み飛ばす。
pub(crate) fn find_python() -> Option<String> {
    [default_python(), "python3", "python"]
        .into_iter()
        .find(|candidate| {
            Command::new(candidate)
                .arg("--version")
                .output()
                .is_ok_and(|out| out.status.success())
        })
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin_process::child::{
        ChildPlugin, CommandError, CommandOutcome, InitializeError,
    };
    use crate::plugin_process::on_demand::{Calls, OnDemandPlugin, test_launch};
    use crate::plugin_process::protocol::{
        ApiInfo, ApiVersion, AppInfo, InitializeParams, PluginInfo,
    };
    use serde_json::{Value, json};
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::Arc;
    use std::thread;
    use std::time::{Duration, Instant};

    const WAIT: Duration = Duration::from_secs(10);

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let dir = std::env::temp_dir()
                .join(format!("yui-runner-{tag}-{}-{nanos}", std::process::id()));
            fs::create_dir_all(&dir).expect("scratch folder");
            Scratch(dir)
        }

        fn log(&self) -> PathBuf {
            self.0.join("plugin.log")
        }

        fn log_text(&self) -> String {
            fs::read_to_string(self.log()).unwrap_or_default()
        }

        /// プラグインのフォルダー（`<scratch>/sample/__init__.py`）を作る
        fn plugin(&self, source: &str) -> PathBuf {
            let folder = self.0.join("sample");
            fs::create_dir_all(&folder).expect("plugin folder");
            fs::write(folder.join("__init__.py"), source).expect("write __init__.py");
            folder
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            crate::plugin_process::child::remove_scratch(&self.0);
        }
    }

    fn wait_until(mut condition: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + WAIT;
        while Instant::now() < deadline {
            if condition() {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        condition()
    }

    const PLUGIN: &str = r#"
def register(app):
    def echo(ctx, args):
        return args

    def target(ctx, args):
        app.log("target=%r" % (ctx.target,))
        print("printed to stdout")

    def boom(ctx, args):
        raise ValueError("boom")

    def unsendable(ctx, args):
        return {1, 2, 3}

    app.add_command("plugin.sample.echo", echo)
    app.add_command("plugin.sample.target", target)
    app.add_command("plugin.sample.boom", boom)
    app.add_command("plugin.sample.unsendable", unsendable)
    app.add_menu_item("menu/view", 500, "Echo", "plugin.sample.echo", {"greeting": "hi"})
    app.add_menu_item("context/viewport", 100, "Target", "plugin.sample.target")
"#;

    /// ランナーでプラグインを起動する（`initialize` はまだ送らない）
    fn start(python: &str, scratch: &Scratch, source: &str) -> ChildPlugin {
        let folder = scratch.plugin(source);
        let argv = command_for(python, &folder, "sample", "0.1.0");
        spawn(scratch, &folder, &argv)
    }

    fn spawn(scratch: &Scratch, folder: &Path, argv: &[String]) -> ChildPlugin {
        ChildPlugin::spawn(
            "sample",
            argv,
            folder,
            &scratch.log(),
            Arc::new(crate::plugin_api::PluginApi::new("sample")),
        )
        .expect("the runner starts")
    }

    fn initialize_params() -> InitializeParams {
        InitializeParams {
            protocol_version: 1,
            app: AppInfo {
                name: "YUI".into(),
                version: "0".into(),
            },
            api: ApiInfo {
                version: ApiVersion::new(1, 0),
                methods: vec!["rpc.discover".into()],
            },
            plugin: PluginInfo {
                name: "sample".into(),
            },
        }
    }

    /// 起動して、`initialize` を済ませる
    fn start_initialized(python: &str, scratch: &Scratch, source: &str) -> ChildPlugin {
        let plugin = start(python, scratch, source);
        let result = plugin.initialize(&initialize_params(), WAIT);
        assert!(result.is_ok(), "{result:?} ({})", scratch.log_text());
        plugin
            .notify("initialized", json!({}))
            .expect("initialized");
        plugin
    }

    /// Python が見つかったときだけ試す
    fn with_python(test: impl Fn(&str)) {
        match find_python() {
            Some(python) => test(&python),
            None => eprintln!("runner: skipped (no Python found)"),
        }
    }

    fn rejected(reason: &str) -> CommandOutcome {
        Err(CommandError::Rejected(reason.to_string()))
    }

    #[test]
    fn the_command_runs_the_runner_with_the_plugin_folder_name_and_version() {
        let argv = command_for("python3", Path::new("/p/sample"), "sample", "0.1.0");
        assert_eq!(&argv[..4], ["python3", "-X", "utf8", "-c"]);
        assert_eq!(argv[4], RUNNER);
        assert_eq!(&argv[5..], ["/p/sample", "sample", "0.1.0"]);
    }

    #[test]
    fn a_python_plugin_answers_initialize_with_its_commands_and_items() {
        with_python(|python| {
            let scratch = Scratch::new("register");
            let plugin = start(python, &scratch, PLUGIN);
            let result = plugin
                .initialize(&initialize_params(), WAIT)
                .unwrap_or_else(|e| panic!("{e:?} ({})", scratch.log_text()));
            assert_eq!(
                (result.name.as_str(), result.version.as_str()),
                ("sample", "0.1.0")
            );
            assert_eq!(result.api_version, ApiVersion::new(1, 0));
            let capabilities = result.capabilities;
            assert_eq!(
                capabilities.commands,
                [
                    "plugin.sample.echo",
                    "plugin.sample.target",
                    "plugin.sample.boom",
                    "plugin.sample.unsendable"
                ]
            );
            let items = capabilities.menu_items;
            assert_eq!(items.len(), 2);
            assert_eq!(items[0].location, "menu/view");
            assert_eq!(items[0].order, 500);
            assert_eq!(items[0].label, "Echo");
            assert_eq!(items[0].args, json!({"greeting": "hi"}));
            // `args` を省いたときは、空の連想配列（今までと同じ）
            assert_eq!(items[1].location, "context/viewport");
            assert_eq!(items[1].args, json!({}));
        });
    }

    #[test]
    fn a_protocol_version_the_runner_does_not_speak_is_refused_with_an_error() {
        with_python(|python| {
            let scratch = Scratch::new("version");
            let plugin = start(python, &scratch, PLUGIN);
            let mut params = initialize_params();
            params.protocol_version = 2;
            match plugin.initialize(&params, WAIT) {
                Err(InitializeError::Failed(reason)) => {
                    assert!(reason.contains("protocolVersion"), "{reason}")
                }
                other => panic!("expected a refusal, got {other:?}"),
            }
            assert!(wait_until(|| !plugin.is_alive()), "{}", scratch.log_text());
        });
    }

    #[test]
    fn values_survive_the_trip_to_python_and_back() {
        with_python(|python| {
            let scratch = Scratch::new("values");
            let plugin = start_initialized(python, &scratch, PLUGIN);
            let value = json!({
                "int": 1,
                "negative": -5,
                "u32": 3_000_000_000u64,
                "big": 1_099_511_627_776i64,
                "i64": -4_000_000_000i64,
                "float": 2.5,
                "true": true,
                "false": false,
                "nil": null,
                "text": "日本語 and ascii",
                "quote": "a \"quoted\" \\ back\nnew line\ttab",
                "long_text": "x".repeat(300),
                "huge_text": "y".repeat(70_000),
                "list": (0..20).collect::<Vec<_>>(),
                "nested": [1, null, {"k": []}],
            });
            let rx = plugin.invoke("plugin.sample.echo", Value::Null, value.clone());
            let outcome = rx.recv_timeout(WAIT).expect("an answer");
            assert_eq!(outcome, Ok(Some(value)));
        });
    }

    #[test]
    fn the_target_reaches_the_command_and_print_goes_to_the_log_not_the_protocol() {
        with_python(|python| {
            let scratch = Scratch::new("target");
            let plugin = start_initialized(python, &scratch, PLUGIN);
            let target = json!({"kind": "atom", "atom_id": 12});
            let rx = plugin.invoke("plugin.sample.target", target, Value::Null);
            // `print()` が通信を壊していれば、ここで結果が届かない
            assert_eq!(rx.recv_timeout(WAIT).expect("an answer"), Ok(None));
            assert!(
                scratch
                    .log_text()
                    .contains("sample: target={'atom_id': 12, 'kind': 'atom'}"),
                "{}",
                scratch.log_text()
            );
            assert!(
                wait_until(|| scratch.log_text().contains("sample: printed to stdout")),
                "{}",
                scratch.log_text()
            );
        });
    }

    #[test]
    fn an_exception_is_an_error_answer_with_its_reason_and_the_plugin_goes_on() {
        with_python(|python| {
            let scratch = Scratch::new("boom");
            let plugin = start_initialized(python, &scratch, PLUGIN);
            let rx = plugin.invoke("plugin.sample.boom", Value::Null, Value::Null);
            assert_eq!(
                rx.recv_timeout(WAIT).expect("an answer"),
                rejected("ValueError: boom")
            );
            // 失敗のあとも動く（失敗の扱いは YUI の側が決める）
            let rx = plugin.invoke("plugin.sample.echo", Value::Null, json!(7));
            assert_eq!(rx.recv_timeout(WAIT).unwrap(), Ok(Some(json!(7))));
            // 知らないコマンド
            let rx = plugin.invoke("plugin.sample.nope", Value::Null, Value::Null);
            let error = rx.recv_timeout(WAIT).unwrap().unwrap_err();
            assert!(error.reason().contains("unknown command"), "{error:?}");
            // 送れない値を返したときは、失敗の結果になる（通信は壊れない）
            let rx = plugin.invoke("plugin.sample.unsendable", Value::Null, Value::Null);
            let error = rx.recv_timeout(WAIT).unwrap().unwrap_err();
            assert!(error.reason().contains("cannot be sent"), "{error:?}");
            let rx = plugin.invoke("plugin.sample.echo", Value::Null, json!(8));
            assert_eq!(rx.recv_timeout(WAIT).unwrap(), Ok(Some(json!(8))));
        });
    }

    /// JSON にはなるが YUI が読めない値を、ランナーが送らない（送ると、通信が切れてプラグインが無効になる）
    #[test]
    fn text_and_values_that_yui_cannot_read_do_not_break_the_connection() {
        const SOURCE: &str = r#"
def register(app):
    def log(ctx, args):
        app.log("name \udce9 end")
        app.log("z" * (17 * 1024 * 1024))

    def deep(ctx, args):
        value = []
        for _ in range(int(args)):
            value = [value]
        return value

    def raise_text(ctx, args):
        raise ValueError(args * 1024 * 1024 * 17 if args == "e" else "bad \udce9 name")

    app.add_command("plugin.sample.log", log)
    app.add_command("plugin.sample.surrogate", lambda ctx, args: {"k\udce9": ["\ud83d\ude00", "\udce9"]})
    app.add_command("plugin.sample.large", lambda ctx, args: "x" * (16 * 1024 * 1024))
    app.add_command("plugin.sample.deep", deep)
    app.add_command("plugin.sample.number", lambda ctx, args: 10 ** 400)
    app.add_command("plugin.sample.raise", raise_text)
"#;
        with_python(|python| {
            let scratch = Scratch::new("unreadable");
            let plugin = start_initialized(python, &scratch, SOURCE);
            let run = |command: &str, args: Value| {
                plugin
                    .invoke(&format!("plugin.sample.{command}"), Value::Null, args)
                    .recv_timeout(WAIT)
                    .expect("an answer")
            };
            let refused = |outcome: CommandOutcome, text: &str| {
                assert!(
                    matches!(&outcome, Err(CommandError::Rejected(reason)) if reason.contains(text)),
                    "{text}: {:.300}",
                    format!("{outcome:?}")
                );
            };
            assert_eq!(run("log", Value::Null), Ok(None));
            assert!(scratch.log_text().contains("sample: name \u{fffd} end"));
            assert_eq!(
                run("surrogate", Value::Null),
                Ok(Some(json!({"k\u{fffd}": ["\u{1f600}", "\u{fffd}"]})))
            );
            refused(run("large", Value::Null), "larger than");
            assert!(run("deep", json!(50)).is_ok());
            refused(run("deep", json!(5000)), "too deeply");
            refused(run("number", Value::Null), "too large");
            refused(run("raise", Value::Null), "bad \u{fffd} name");
            refused(run("raise", json!("e")), "(cut)");
            // 送れる最大の近くまで試した後も、同じプロセスが答える
            assert!(plugin.is_alive());
        });
    }

    #[test]
    fn a_method_the_runner_does_not_know_is_answered_with_method_not_found() {
        with_python(|python| {
            let scratch = Scratch::new("method");
            let plugin = start_initialized(python, &scratch, PLUGIN);
            // `command/execute` の名前を間違えた要求は、プラグイン側からは出せないので、
            // `initialize` をもう一度送って確かめる
            let again = plugin.initialize(&initialize_params(), WAIT);
            match again {
                Err(InitializeError::Failed(reason)) => {
                    assert!(reason.contains("method not found"), "{reason}")
                }
                other => panic!("expected method not found, got {other:?}"),
            }
            // 動き続ける
            let rx = plugin.invoke("plugin.sample.echo", Value::Null, json!(1));
            assert_eq!(rx.recv_timeout(WAIT).unwrap(), Ok(Some(json!(1))));
        });
    }

    #[test]
    fn a_failure_in_register_is_an_error_answer_and_ends_the_process() {
        with_python(|python| {
            let scratch = Scratch::new("bad-register");
            let plugin = start(
                python,
                &scratch,
                "def register(app):\n    raise RuntimeError('cannot register')\n",
            );
            assert_eq!(
                plugin.initialize(&initialize_params(), WAIT),
                Err(InitializeError::Failed(
                    "RuntimeError: cannot register".into()
                ))
            );
            assert!(wait_until(|| !plugin.is_alive()), "{}", scratch.log_text());
            assert!(
                wait_until(|| scratch
                    .log_text()
                    .contains("sample: register failed: RuntimeError: cannot register")),
                "{}",
                scratch.log_text()
            );
        });
    }

    #[test]
    fn a_plugin_that_does_not_import_ends_the_process_too() {
        with_python(|python| {
            let scratch = Scratch::new("syntax");
            let plugin = start(python, &scratch, "def register(app:\n");
            assert!(matches!(
                plugin.initialize(&initialize_params(), WAIT),
                Err(InitializeError::Failed(reason)) if reason.contains("SyntaxError")
            ));
            assert!(wait_until(|| !plugin.is_alive()), "{}", scratch.log_text());
            assert!(
                wait_until(|| scratch.log_text().contains("register failed: SyntaxError")),
                "{}",
                scratch.log_text()
            );
        });
    }

    #[test]
    fn the_runner_needs_no_installed_package() {
        with_python(|python| {
            let scratch = Scratch::new("no-package");
            let folder = scratch.plugin(PLUGIN);
            // `-S` は site-packages を読まない。何か入れてあっても、import に失敗する。
            let mut argv = command_for(python, &folder, "sample", "0.1.0");
            argv.insert(1, "-S".into());
            let plugin = spawn(&scratch, &folder, &argv);
            assert!(
                plugin.initialize(&initialize_params(), WAIT).is_ok(),
                "{}",
                scratch.log_text()
            );
            let value = json!({"n": -70_000});
            let rx = plugin.invoke("plugin.sample.echo", Value::Null, value.clone());
            assert_eq!(rx.recv_timeout(WAIT).expect("an answer"), Ok(Some(value)));
        });
    }

    /// 構造のファイルを読むための、ランナーの自前の msgpack の読み取り（Python の API（フェーズ 6k-x）で使う）
    #[test]
    fn the_built_in_msgpack_reader_reads_what_yui_writes() {
        with_python(|python| {
            let scratch = Scratch::new("msgpack");
            let value = json!({
                "format": "yui.structure",
                "model": null,
                "id": (0..70_000).step_by(700).collect::<Vec<u32>>(),
                "x": [1.5, -2.25],
                "numbers": [-1, -100, -40_000, 3_000_000_000u64, 1_099_511_627_776i64],
                "name": ["CA", "日本語", "x".repeat(300)],
                "flags": [true, false],
            });
            let mut bytes = Vec::new();
            let packed = rmpv::ext::to_value(&value).expect("msgpack");
            rmpv::encode::write_value(&mut bytes, &packed).expect("encode");
            let (data, runner) = (scratch.0.join("data"), scratch.0.join("runner.py"));
            fs::write(&data, bytes).unwrap();
            fs::write(&runner, RUNNER).unwrap();
            let script = "import json, runpy, sys\n\
                          runner = runpy.run_path(sys.argv[1], run_name='runner')\n\
                          data = open(sys.argv[2], 'rb').read()\n\
                          print(json.dumps(runner['_builtin_unpackb'](data)))\n";
            let out = Command::new(python)
                .args(["-c", script])
                .args([&runner, &data])
                .output()
                .unwrap();
            let errors = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{errors}");
            let read: Value = serde_json::from_slice(&out.stdout).expect("JSON");
            assert_eq!(read, value);
        });
    }

    /// コマンドが `stdin` を指定せずに起動した子プロセスは、空の入力を読む（YUI の連絡を受け取らない）
    #[test]
    fn a_child_process_of_a_command_does_not_read_the_messages_of_yui() {
        const SOURCE: &str = r#"
import subprocess
import sys

def register(app):
    def read(ctx, args):
        code = "import sys; sys.stdout.write(sys.stdin.read())"
        child = subprocess.Popen([sys.executable, "-c", code], stdout=subprocess.PIPE)
        with open(args, "w") as marker:
            marker.write("started")
        try:
            # 入力が終わらなければ、ここで時間切れになる
            return child.communicate(timeout=5)[0].decode("utf-8")
        finally:
            child.kill()
            child.wait()

    app.add_command("plugin.sample.read", read)
    app.add_command("plugin.sample.echo", lambda ctx, args: args)
"#;
        with_python(|python| {
            let scratch = Scratch::new("child-stdin");
            let marker = scratch.0.join("started");
            let plugin = start_initialized(python, &scratch, SOURCE);
            let first = plugin.invoke("plugin.sample.read", Value::Null, json!(marker));
            assert!(wait_until(|| marker.exists()), "{}", scratch.log_text());
            // 子が動いている間に送った要求も、ランナーに届く
            let next = plugin.invoke("plugin.sample.echo", Value::Null, json!(7));
            assert_eq!(first.recv_timeout(WAIT).unwrap(), Ok(Some(json!(""))));
            assert_eq!(next.recv_timeout(WAIT).unwrap(), Ok(Some(json!(7))));
            plugin.shutdown(WAIT);

            // `on_demand` は、答えが届くまで標準入力を閉じない
            let folder = scratch.plugin(SOURCE);
            let command = command_for(python, &folder, "sample", "0.1.0");
            let launch = test_launch(&scratch.0, "sample", &command);
            let calls = Arc::new(Calls::default());
            let on_demand = OnDemandPlugin::new(launch, calls.clone());
            let rx = on_demand.call("plugin.sample.read", Value::Null, json!(marker));
            assert_eq!(rx.recv_timeout(WAIT).unwrap(), Ok(Some(json!(""))));
            assert!(calls.wait_until_idle(WAIT));
        });
    }

    #[test]
    fn closing_the_standard_input_ends_the_runner() {
        with_python(|python| {
            let scratch = Scratch::new("stop");
            let plugin = start_initialized(python, &scratch, PLUGIN);
            let started = Instant::now();
            plugin.shutdown(WAIT);
            assert!(started.elapsed() < Duration::from_secs(5));
        });
    }
}
