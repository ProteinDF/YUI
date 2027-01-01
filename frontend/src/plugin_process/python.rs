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

    #[cfg(unix)]
    struct RawRunner {
        child: std::process::Child,
        input: Option<std::process::ChildStdin>,
        output: Option<std::io::BufReader<std::process::ChildStdout>>,
    }

    #[cfg(unix)]
    impl RawRunner {
        fn start(python: &str, folder: &Path) -> Self {
            use std::process::Stdio;

            let argv = command_for(python, folder, "sample", "0.1.0");
            let mut child = Command::new(&argv[0])
                .args(&argv[1..])
                .current_dir(folder)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let input = child.stdin.take();
            let output = child.stdout.take().map(std::io::BufReader::new);
            let mut runner = Self {
                child,
                input,
                output,
            };
            runner.send(json!({"jsonrpc":"2.0", "id":1, "method":"initialize",
                "params":{"protocolVersion":1, "app":{"name":"YUI","version":"0"},
                    "api":{"version":"1.0","methods":["selection/get"]}}}));
            assert_eq!(runner.read()["id"], 1);
            runner
        }

        fn send(&mut self, value: Value) {
            use std::io::Write;

            let input = self.input.as_mut().unwrap();
            writeln!(input, "{value}").unwrap();
            input.flush().unwrap();
        }

        fn execute(&mut self, args: Value) {
            self.send(json!({"jsonrpc":"2.0", "id":2, "method":"command/execute",
                "params":{"command":"plugin.sample.run","args":args}}));
        }

        fn read(&mut self) -> Value {
            use std::io::BufRead;
            use std::sync::mpsc;

            let mut output = self.output.take().unwrap();
            let (tx, rx) = mpsc::channel();
            thread::spawn(move || {
                let mut line = String::new();
                let result = output.read_line(&mut line);
                let _ = tx.send((result, line, output));
            });
            let (result, line, output) = rx.recv_timeout(WAIT).expect("runner output timeout");
            self.output = Some(output);
            assert!(result.unwrap() > 0, "runner output closed");
            serde_json::from_str(&line).expect("JSON message")
        }

        fn wait(&mut self) -> std::process::ExitStatus {
            assert!(
                wait_until(|| self.child.try_wait().unwrap().is_some()),
                "runner did not exit"
            );
            self.child.wait().unwrap()
        }

        fn assert_no_output(&mut self) {
            use std::io::Read;
            use std::sync::mpsc;

            let mut output = self.output.take().unwrap();
            let (tx, rx) = mpsc::channel();
            thread::spawn(move || {
                let mut remaining = String::new();
                let result = output.read_to_string(&mut remaining);
                let _ = tx.send((result, remaining));
            });
            let (result, remaining) = rx.recv_timeout(WAIT).expect("runner output did not close");
            result.unwrap();
            assert_eq!(remaining, "");
        }

        fn stderr(&mut self) -> String {
            use std::io::Read;
            use std::sync::mpsc;

            let mut stderr = self.child.stderr.take().unwrap();
            let (tx, rx) = mpsc::channel();
            thread::spawn(move || {
                let mut text = String::new();
                let result = stderr.read_to_string(&mut text);
                let _ = tx.send((result, text));
            });
            let (result, text) = rx.recv_timeout(WAIT).expect("stderr did not close");
            result.unwrap();
            text
        }
    }

    #[cfg(unix)]
    impl Drop for RawRunner {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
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
        Err(CommandError::Rejected(
            crate::i18n::error::PluginReason::External(reason.to_string()),
        ))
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

    #[test]
    fn plugin_modules_named_copy_and_threading_do_not_break_the_runner() {
        with_python(|python| {
            let scratch = Scratch::new("shadowed-modules");
            let folder = scratch.plugin(
                r#"
def register(app):
    assert app.api_info()["app"]["name"] == "YUI"
    app.add_command("plugin.sample.info", lambda ctx, args: app.api_info())
"#,
            );
            // 先に読まれても失敗しないが、deepcopy の import は失敗する。
            fs::write(folder.join("copy.py"), "X = 1\n").unwrap();
            fs::write(
                folder.join("threading.py"),
                "raise RuntimeError('shadowed module')\n",
            )
            .unwrap();
            let argv = command_for(python, &folder, "sample", "0.1.0");
            let plugin = spawn(&scratch, &folder, &argv);
            assert!(
                plugin.initialize(&initialize_params(), WAIT).is_ok(),
                "{}",
                scratch.log_text()
            );
            let result = plugin
                .invoke("plugin.sample.info", Value::Null, Value::Null)
                .recv_timeout(WAIT)
                .unwrap()
                .unwrap()
                .unwrap();
            assert_eq!(result["app"]["name"], "YUI");
        });
    }

    #[cfg(unix)]
    #[test]
    fn cleanup_log_does_not_interrupt_finally_after_eof() {
        const SOURCE: &str = r#"
def register(app):
    def run(ctx, args):
        try:
            app.selection()
        finally:
            app.log("cleanup")
            with open(args, "w") as marker:
                marker.write("done")
    app.add_command("plugin.sample.run", run)
"#;
        with_python(|python| {
            for close_stderr in [false, true] {
                let scratch = Scratch::new("cleanup");
                let folder = scratch.plugin(SOURCE);
                let marker = scratch.0.join("done");
                let mut runner = RawRunner::start(python, &folder);
                runner.execute(json!(marker));
                assert_eq!(runner.read()["method"], "selection/get");
                if close_stderr {
                    drop(runner.child.stderr.take());
                }
                drop(runner.input.take());
                let status = runner.wait();
                if !close_stderr {
                    assert!(status.success());
                }
                runner.assert_no_output();
                assert_eq!(fs::read_to_string(marker).unwrap(), "done");
                if !close_stderr {
                    assert!(runner.stderr().contains("cleanup"));
                }
            }
        });
    }

    #[cfg(unix)]
    #[test]
    fn print_and_traceback_reach_stderr_before_the_command_finishes() {
        const SOURCE: &str = r#"
import traceback

def register(app):
    def run(ctx, args):
        print("print marker")
        try:
            raise ValueError("traceback marker")
        except ValueError:
            traceback.print_exc()
        app.selection()
    app.add_command("plugin.sample.run", run)
"#;
        with_python(|python| {
            use std::io::{BufRead, BufReader};
            use std::sync::mpsc;

            let scratch = Scratch::new("line-buffering");
            let folder = scratch.plugin(SOURCE);
            let mut runner = RawRunner::start(python, &folder);
            let stderr = runner.child.stderr.take().unwrap();
            let (tx, rx) = mpsc::channel();
            thread::spawn(move || {
                let mut seen_print = false;
                let mut seen_traceback = false;
                for line in BufReader::new(stderr).lines() {
                    let Ok(line) = line else { break };
                    seen_print |= line.contains("print marker");
                    seen_traceback |= line.contains("ValueError: traceback marker");
                    if seen_print && seen_traceback {
                        let _ = tx.send(());
                        break;
                    }
                }
            });
            runner.execute(Value::Null);
            assert_eq!(runner.read()["method"], "selection/get");
            rx.recv_timeout(WAIT).expect("stderr was not flushed");
            drop(runner.input.take());
            assert!(runner.wait().success());
            runner.assert_no_output();
        });
    }

    #[cfg(unix)]
    #[test]
    fn a_broken_stdout_stops_without_an_exception_the_command_can_catch() {
        const SOURCE: &str = r#"
import time

def register(app):
    def run(ctx, args):
        try:
            # 並列起動時に読み口が一時的に残っても、閉じるまで再試行する。
            for _ in range(500):
                app.log("test")
                time.sleep(0.01)
        except Exception:
            with open(args, "w") as marker:
                marker.write("caught")
    app.add_command("plugin.sample.run", run)
"#;
        with_python(|python| {
            let scratch = Scratch::new("broken-stdout");
            let folder = scratch.plugin(SOURCE);
            let marker = scratch.0.join("caught");
            let mut runner = RawRunner::start(python, &folder);
            drop(runner.output.take());
            runner.execute(json!(marker));
            assert_eq!(runner.wait().code(), Some(1));
            assert!(!marker.exists());
            assert!(runner.stderr().contains("cannot write to YUI"));
        });
    }

    #[cfg(unix)]
    #[test]
    fn swallowed_stop_on_eof_is_forcibly_terminated() {
        const SOURCE: &str = r#"
def register(app):
    def run(ctx, args):
        while True:
            try:
                app.selection()
            except BaseException:
                pass
    app.add_command("plugin.sample.run", run)
"#;
        with_python(|python| {
            let scratch = Scratch::new("swallowed-eof");
            let folder = scratch.plugin(SOURCE);
            let mut runner = RawRunner::start(python, &folder);
            runner.execute(Value::Null);
            assert_eq!(runner.read()["method"], "selection/get");
            let started = Instant::now();
            drop(runner.input.take());
            assert!(runner.wait().success());
            assert!(started.elapsed() >= Duration::from_secs(1));
            runner.assert_no_output();
        });
    }

    #[cfg(unix)]
    #[test]
    fn swallowed_stop_with_closed_output_and_error_is_forcibly_terminated() {
        const SOURCE: &str = r#"
def register(app):
    def run(ctx, args):
        with open(args, "w") as marker:
            marker.write("started")
        while True:
            try:
                app.log("test")
            except:
                pass
    app.add_command("plugin.sample.run", run)
"#;
        with_python(|python| {
            let scratch = Scratch::new("swallowed-write");
            let folder = scratch.plugin(SOURCE);
            let marker = scratch.0.join("started");
            let mut runner = RawRunner::start(python, &folder);
            drop(runner.output.take());
            drop(runner.child.stderr.take());
            let started = Instant::now();
            runner.execute(json!(marker));
            assert_eq!(runner.wait().code(), Some(1));
            assert!(started.elapsed() >= Duration::from_secs(1));
            assert_eq!(fs::read_to_string(marker).unwrap(), "started");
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

    #[test]
    fn runner_fits_the_windows_command_line() {
        assert!(RUNNER.len() < 24_000);
        assert!(RUNNER.encode_utf16().count() < 24_000);
    }

    #[test]
    fn reading_api_handles_responses_and_defers_commands() {
        use std::io::{BufRead, BufReader, Write};
        use std::process::{Child, ChildStdin, Stdio};
        use std::sync::mpsc::{self, Receiver};

        struct Runner {
            child: Child,
            input: Option<ChildStdin>,
            messages: Receiver<Value>,
        }
        impl Runner {
            fn send(&mut self, value: Value) {
                let input = self.input.as_mut().unwrap();
                writeln!(input, "{value}").unwrap();
                input.flush().unwrap();
            }
            fn send_raw(&mut self, line: &str) {
                let input = self.input.as_mut().unwrap();
                writeln!(input, "{line}").unwrap();
                input.flush().unwrap();
            }
            fn read(&self) -> Value {
                self.messages.recv_timeout(WAIT).expect("runner message")
            }
        }
        impl Drop for Runner {
            fn drop(&mut self) {
                let _ = self.child.kill();
                let _ = self.child.wait();
            }
        }
        const SOURCE: &str = r#"
import threading

def register(app):
    info = app.api_info()
    info["api"]["methods"].clear()
    assert app.has("structure/get") and not app.has("missing")
    assert app.api_info()["app"]["name"] == "YUI"
    try:
        app.selection()
        raise AssertionError("register accepted a request")
    except RuntimeError:
        pass

    saved = []
    def run(ctx, args):
        if args == "outside":
            saved.append(lambda: app.selection())
            result = []
            def other_thread():
                try:
                    app.structure()
                except RuntimeError:
                    result.append("thread refused")
            t = threading.Thread(target=other_thread)
            t.start()
            t.join(5)
            assert not t.is_alive()
            return result
        if args == "later":
            try:
                # A callback running on another thread after its command returned.
                result = []
                def call():
                    try:
                        saved[0]()
                    except RuntimeError:
                        result.append("refused")
                t = threading.Thread(target=call)
                t.start()
                t.join(5)
                assert not t.is_alive()
                return result
            finally:
                saved.clear()
        if args == "selection":
            return app.selection()
        if args == "structure":
            value = app.structure()
            return None if value is None else [value.model, value.atoms, value.bonds]
        if args == "error":
            try:
                app.selection()
            except app.YuiError as e:
                return [e.code, e.message, str(e)]
        if args == "bad-structure":
            try:
                app.structure()
            except app.YuiError as e:
                return [e.code, e.message]
        if args == "eof":
            try:
                app.selection()
            except Exception:
                return "caught"
        if args == "eof-retry":
            try:
                app.selection()
            except BaseException:
                try:
                    app.selection()
                except BaseException:
                    return "swallowed"
    app.add_command("plugin.sample.run", run)
"#;
        with_python(|python| {
            let scratch = Scratch::new("api");
            let folder = scratch.plugin(SOURCE);
            let argv = command_for(python, &folder, "sample", "0.1.0");
            let start_runner = || {
                let mut child = Command::new(&argv[0])
                    .args(&argv[1..])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap();
                let input = child.stdin.take();
                let stdout = child.stdout.take().unwrap();
                let (tx, messages) = mpsc::channel();
                thread::spawn(move || {
                    for line in BufReader::new(stdout).lines() {
                        let Ok(line) = line else { break };
                        let Ok(value) = serde_json::from_str(&line) else {
                            break;
                        };
                        if tx.send(value).is_err() {
                            break;
                        }
                    }
                });
                let mut runner = Runner {
                    child,
                    input,
                    messages,
                };
                runner.send(json!({"jsonrpc":"2.0", "id":1, "method":"initialize",
                    "params":{"protocolVersion":1, "app":{"name":"YUI","version":"0"},
                        "api":{"version":"1.0","methods":["structure/get","selection/get"]}}}));
                assert_eq!(runner.read()["id"], 1);
                runner
            };
            let mut runner = start_runner();
            let execute = |id, args| {
                json!({"jsonrpc":"2.0","id":id,
                    "method":"command/execute","params":{"command":"plugin.sample.run","args":args}})
            };
            runner.send(execute(2, "outside"));
            assert_eq!(runner.read()["result"], json!(["thread refused"]));
            runner.send(execute(3, "later"));
            assert_eq!(runner.read()["result"], json!(["refused"]));

            for atoms in [json!([2, 5]), json!([])] {
                runner.send(execute(4, "selection"));
                let request = runner.read();
                assert_eq!(request["method"], "selection/get");
                runner.send(json!({"jsonrpc":"2.0","id":request["id"],"result":{"atoms":atoms}}));
                assert_eq!(runner.read()["result"], atoms);
            }
            for result in [json!(null), json!([]), json!({}), json!({"atoms":"bad"})] {
                runner.send(execute(4, "error"));
                let request = runner.read();
                runner.send(json!({"jsonrpc":"2.0","id":request["id"],"result":result}));
                let answer = runner.read();
                assert_eq!(answer["result"][0], -32603);
                assert!(answer["result"][1].as_str().unwrap().contains("selection"));
            }
            let atoms = json!({"id":[1,2],"name":["N","CA"],"element":["N","C"],
                "x":[1.0,2.0],"y":[0.0,0.0],"z":[0.0,0.0],
                "residue_name":["ALA","ALA"],"residue_index":[1,1],"chain":["A","A"],
                "future_column":["first","second"]});
            let bonds = json!({"a":[1],"b":[2],"order":[1.0],"future_column":[true]});
            let structure = json!({"format":"yui.structure","format_version":1,
                "model":"model_1","atoms":atoms,"bonds":bonds,"future":true});
            let path = scratch.0.join("structure.msgpack");
            let mut bytes = Vec::new();
            rmpv::encode::write_value(&mut bytes, &rmpv::ext::to_value(&structure).unwrap())
                .unwrap();
            fs::write(&path, bytes).unwrap();
            runner.send(execute(5, "structure"));
            let request = runner.read();
            assert_eq!(request["method"], "structure/get");
            runner.send(json!({"jsonrpc":"2.0","id":request["id"],"result":{"path":path}}));
            assert_eq!(runner.read()["result"], json!(["model_1", atoms, bonds]));
            runner.send(execute(6, "structure"));
            let request = runner.read();
            runner.send(json!({"jsonrpc":"2.0","id":request["id"],"result":null}));
            assert!(runner.read()["result"].is_null());
            for (file, bytes) in [
                ("missing", None),
                ("corrupt", Some(vec![0xc1])),
                (
                    "format",
                    Some({
                        let mut data = structure.clone();
                        data["format"] = json!("other");
                        let mut bytes = Vec::new();
                        rmpv::encode::write_value(&mut bytes, &rmpv::ext::to_value(data).unwrap())
                            .unwrap();
                        bytes
                    }),
                ),
                (
                    "version",
                    Some({
                        let mut data = structure.clone();
                        data["format_version"] = json!(2);
                        let mut bytes = Vec::new();
                        rmpv::encode::write_value(&mut bytes, &rmpv::ext::to_value(data).unwrap())
                            .unwrap();
                        bytes
                    }),
                ),
            ] {
                let path = scratch.0.join(file);
                if let Some(bytes) = bytes {
                    fs::write(&path, bytes).unwrap();
                }
                runner.send(execute(60, "bad-structure"));
                let request = runner.read();
                runner.send(json!({"jsonrpc":"2.0","id":request["id"],"result":{"path":path}}));
                let answer = runner.read();
                assert_eq!(answer["result"][0], -32603);
                assert!(answer["result"][1].as_str().unwrap().contains("structure"));
            }
            runner.send(execute(7, "error"));
            let request = runner.read();
            runner.send(json!({"jsonrpc":"2.0","id":99999,"result":{}}));
            runner.send(json!({"jsonrpc":"2.0","id":request["id"],"error":{"code":-32601,"message":"missing"}}));
            assert_eq!(
                runner.read()["result"],
                json!([-32601, "missing", "-32601: missing"])
            );
            runner.send(execute(8, "error"));
            runner.read();
            runner.send(
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"bad line"}}),
            );
            assert_eq!(
                runner.read()["result"],
                json!([-32700, "bad line", "-32700: bad line"])
            );

            runner.send(execute(9, "selection"));
            let request = runner.read();
            runner.send(execute(10, "selection"));
            runner.send(execute(11, "selection"));
            runner.send(json!({"jsonrpc":"2.0","id":request["id"],"result":{"atoms":[1]}}));
            assert_eq!(runner.read()["id"], 9);
            for id in [10, 11] {
                let request = runner.read();
                assert_eq!(request["method"], "selection/get");
                runner.send(json!({"jsonrpc":"2.0","id":request["id"],"result":{"atoms":[id]}}));
                assert_eq!(runner.read()["id"], id);
            }
            runner.send(execute(12, "eof"));
            assert_eq!(runner.read()["method"], "selection/get");
            drop(runner.input.take());
            assert_eq!(
                runner.messages.recv_timeout(WAIT),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
            );
            assert!(wait_until(|| runner.child.try_wait().unwrap().is_some()));
            assert!(runner.child.wait().unwrap().success());

            let mut runner = start_runner();
            runner.send(execute(13, "eof-retry"));
            assert_eq!(runner.read()["method"], "selection/get");
            drop(runner.input.take());
            assert_eq!(
                runner.messages.recv_timeout(WAIT),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
            );
            assert!(wait_until(|| runner.child.try_wait().unwrap().is_some()));
            assert!(runner.child.wait().unwrap().success());

            let mut runner = start_runner();
            runner.send(execute(13, "eof"));
            assert_eq!(runner.read()["method"], "selection/get");
            runner.send_raw("not JSON");
            assert!(wait_until(|| runner.child.try_wait().unwrap().is_some()));
            assert_eq!(runner.child.wait().unwrap().code(), Some(1));
        });
    }

    #[test]
    fn a_request_after_the_command_returns_is_refused_on_the_same_thread() {
        with_python(|python| {
            let scratch = Scratch::new("after-command");
            let runner = scratch.0.join("runner.py");
            fs::write(&runner, RUNNER).unwrap();
            let script = r#"
import io, runpy, sys
r = runpy.run_path(sys.argv[1], run_name="runner")
channel = r["_Channel"](io.StringIO(), io.StringIO())
app = r["_App"](channel)
app.add_command("test", lambda ctx, args: None)
r["_execute"](app, channel, {"id": 1, "params": {"command": "test"}})
before = channel._out.getvalue()
try:
    app.selection()
except RuntimeError:
    assert channel._out.getvalue() == before
else:
    raise AssertionError("request accepted after command")
"#;
            let mut child = Command::new(python)
                .args(["-S", "-c", script])
                .arg(&runner)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            if !wait_until(|| child.try_wait().unwrap().is_some()) {
                let _ = child.kill();
                let _ = child.wait();
                panic!("runner did not exit");
            }
            assert!(child.wait().unwrap().success());
        });
    }
}
