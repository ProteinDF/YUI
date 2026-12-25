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

/// `oneshot` のプラグインを動かすコマンド。`{input}` と `{output}` は、呼ぶたびに置き換える。
pub fn oneshot_command_for(python: &str, folder: &Path, name: &str, version: &str) -> Vec<String> {
    let mut argv = command_for(python, folder, name, version);
    argv.extend([
        "--oneshot".to_string(),
        super::oneshot::INPUT_PLACEHOLDER.to_string(),
        super::oneshot::OUTPUT_PLACEHOLDER.to_string(),
    ]);
    argv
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
    use crate::plugin_process::convert;
    use crate::plugin_process::protocol::{
        ApiInfo, ApiVersion, AppInfo, InitializeParams, PluginInfo,
    };
    use rmpv::Value as Mp;
    use serde_json::{Value, json};
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::Arc;
    use std::thread;
    use std::time::{Duration, Instant};

    const WAIT: Duration = Duration::from_secs(10);

    /// `msgpack` のパッケージが入っているか
    fn has_msgpack_package(python: &str) -> bool {
        Command::new(python)
            .args(["-c", "import msgpack"])
            .output()
            .is_ok_and(|out| out.status.success())
    }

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
            let _ = fs::remove_dir_all(&self.0);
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

    /// 自前の実装と、`msgpack` のパッケージ（あれば）の両方で確かめる（`oneshot` の入出力に使う）
    fn for_each_msgpack(test: impl Fn(&str, bool)) {
        let Some(python) = find_python() else {
            eprintln!("runner: skipped (no Python found)");
            return;
        };
        test(&python, true);
        if has_msgpack_package(&python) {
            test(&python, false);
        } else {
            eprintln!(
                "runner: the msgpack package is not installed; only the built-in one was tested"
            );
        }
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

    /// ランナーを `--oneshot` で動かす呼び出し方（`builtin` なら自前の msgpack を使わせる）
    fn oneshot_plugin(
        python: &str,
        scratch: &Scratch,
        source: &str,
        builtin: bool,
    ) -> crate::plugin_process::oneshot::OneshotPlugin {
        let folder = scratch.plugin(source);
        let mut argv = oneshot_command_for(python, &folder, "sample", "0.1.0");
        if builtin {
            argv.push("--builtin-msgpack".into());
        }
        crate::plugin_process::oneshot::OneshotPlugin::new("sample", &folder, argv, &scratch.log())
    }

    #[test]
    fn the_oneshot_command_has_the_input_and_output_marks_at_the_end() {
        let argv = oneshot_command_for("python3", Path::new("/p/sample"), "sample", "0.1.0");
        assert_eq!(
            &argv[argv.len() - 3..],
            ["--oneshot", "{input}", "{output}"]
        );
        assert!(crate::plugin_process::oneshot::has_placeholders(&argv));
    }

    #[test]
    fn a_oneshot_call_runs_one_command_and_returns_its_value() {
        for_each_msgpack(|python, builtin| {
            let scratch = Scratch::new("once");
            let plugin = oneshot_plugin(python, &scratch, PLUGIN, builtin);
            let value = Mp::Map(vec![
                (Mp::from("n"), Mp::from(-70_000)),
                (Mp::from("text"), Mp::from("日本語")),
                (Mp::from("list"), Mp::Array(vec![Mp::Nil, Mp::F64(2.5)])),
            ]);
            let rx = plugin.call("plugin.sample.echo", Mp::Nil, value.clone());
            assert_eq!(
                rx.recv_timeout(WAIT).expect("an answer"),
                Ok(Some(convert::to_json(&value).unwrap())),
                "builtin={builtin}"
            );
        });
    }

    #[test]
    fn a_oneshot_call_gets_the_target_and_print_goes_to_the_log() {
        for_each_msgpack(|python, builtin| {
            let scratch = Scratch::new("once-target");
            let plugin = oneshot_plugin(python, &scratch, PLUGIN, builtin);
            let target = Mp::Map(vec![
                (Mp::from("kind"), Mp::from("atom")),
                (Mp::from("atom_id"), Mp::from(12)),
            ]);
            let rx = plugin.call("plugin.sample.target", target, Mp::Nil);
            assert_eq!(rx.recv_timeout(WAIT).expect("an answer"), Ok(None));
            let log = scratch.log_text();
            assert!(
                log.contains("sample: target={'kind': 'atom', 'atom_id': 12}"),
                "{log}"
            );
            assert!(log.contains("sample: printed to stdout"), "{log}");
        });
    }

    #[test]
    fn a_oneshot_failure_has_its_reason() {
        for_each_msgpack(|python, builtin| {
            let scratch = Scratch::new("once-fail");
            let plugin = oneshot_plugin(python, &scratch, PLUGIN, builtin);
            let rx = plugin.call("plugin.sample.boom", Mp::Nil, Mp::Nil);
            assert_eq!(rx.recv_timeout(WAIT).unwrap(), rejected("ValueError: boom"));
            let rx = plugin.call("plugin.sample.nope", Mp::Nil, Mp::Nil);
            let reason = rx
                .recv_timeout(WAIT)
                .unwrap()
                .unwrap_err()
                .reason()
                .to_string();
            assert!(reason.contains("unknown command"), "{reason}");
            // 送れない値を返したときも、失敗の結果になる
            let rx = plugin.call("plugin.sample.unsendable", Mp::Nil, Mp::Nil);
            let reason = rx
                .recv_timeout(WAIT)
                .unwrap()
                .unwrap_err()
                .reason()
                .to_string();
            assert!(reason.contains("cannot be sent"), "{reason}");
        });
    }

    #[test]
    fn a_oneshot_plugin_that_fails_to_register_reports_the_last_stderr_line() {
        for_each_msgpack(|python, builtin| {
            let scratch = Scratch::new("once-register");
            let plugin = oneshot_plugin(
                python,
                &scratch,
                "def register(app):\n    raise RuntimeError('cannot register')\n",
                builtin,
            );
            let rx = plugin.call("plugin.sample.echo", Mp::Nil, Mp::Nil);
            let reason = rx
                .recv_timeout(WAIT)
                .unwrap()
                .unwrap_err()
                .reason()
                .to_string();
            assert!(
                reason.contains("register failed: RuntimeError: cannot register"),
                "{reason}"
            );
        });
    }

    #[test]
    fn closing_the_standard_input_ends_the_runner() {
        for_each_msgpack(|python, builtin| {
            let scratch = Scratch::new("stop");
            let _ = builtin;
            let plugin = start_initialized(python, &scratch, PLUGIN);
            let started = Instant::now();
            plugin.shutdown(WAIT);
            assert!(started.elapsed() < Duration::from_secs(5));
        });
    }
}
