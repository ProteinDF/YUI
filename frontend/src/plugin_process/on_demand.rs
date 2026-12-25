//! 呼び出しごとにプロセスを起動するプラグイン（`mode: on_demand`、architecture.md §6.4）。
//!
//! コマンドを呼ぶたびに、新しいプロセスを起動し、`resident` と同じ `ChildPlugin` で `initialize`、`initialized`、
//! `command/execute` を 1 つ送り、応答が届いたら止める。待つのは呼び出しごとのスレッドで、UI は待たない。
//! 失敗は、その呼び出しだけの失敗（`CommandError::Rejected`）である。
//!
//! 動いている呼び出しは `Calls` に登録する。アプリを終えるとき、プロセスを止め、一時フォルダーが消えるまで
//! （上限の時間つきで）待つため。

use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use serde_json::Value;

use super::child::{ChildPlugin, CommandError, CommandOutcome};
use crate::plugins::{Launch, STOP_GRACE, append_log};

/// アプリが終わりかけているときの、呼び出しの失敗の理由
const QUITTING: &str = "YUI is quitting";
/// 失敗の理由に使う標準エラーの最後の行を、待つ時間
const STDERR_WAIT: Duration = Duration::from_millis(500);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
struct CallsState {
    /// アプリを終えるところ。新しい呼び出しを受けない。
    closed: bool,
    next_id: u64,
    /// 終わっていない呼び出し（番号 → プロセス。起動するまでは `None`）
    active: BTreeMap<u64, Option<Arc<ChildPlugin>>>,
}

/// 終わっていない呼び出しの一覧。呼び出しは、プロセスが止まり、一時フォルダーが消えるまで残る。
#[derive(Default)]
pub struct Calls {
    state: Mutex<CallsState>,
    changed: Condvar,
}

/// アプリの呼び出しの一覧
pub fn calls() -> Arc<Calls> {
    static CALLS: LazyLock<Arc<Calls>> = LazyLock::new(Arc::default);
    CALLS.clone()
}

impl Calls {
    /// 呼び出しを 1 つ登録する。アプリを終えるところなら `None`。
    fn begin(self: &Arc<Self>) -> Option<Call> {
        let mut state = lock(&self.state);
        if state.closed {
            return None;
        }
        let id = state.next_id;
        state.next_id += 1;
        state.active.insert(id, None);
        Some(Call {
            calls: self.clone(),
            id,
        })
    }

    /// 終わっていない呼び出しがなくなるまで、最大 `limit` 待つ。なくなれば真。
    pub(crate) fn wait_until_idle(&self, limit: Duration) -> bool {
        let (state, _) = self
            .changed
            .wait_timeout_while(lock(&self.state), limit, |s| !s.active.is_empty())
            .unwrap_or_else(PoisonError::into_inner);
        state.active.is_empty()
    }

    /// 新しい呼び出しを断り、動いているプロセスをすべて止めて、終わるのを最大 `limit` 待つ。
    /// すべて終われば真。
    pub fn stop(&self, limit: Duration) -> bool {
        let running: Vec<Arc<ChildPlugin>> = {
            let mut state = lock(&self.state);
            state.closed = true;
            state.active.values().flatten().cloned().collect()
        };
        for plugin in running {
            // 1 つずつ待つと、数だけ時間がかかる。スレッドが作れなければ、ここで止める。
            let shared = plugin.clone();
            let started = thread::Builder::new()
                .name("plugin-stop".into())
                .spawn(move || shared.shutdown(STOP_GRACE));
            if started.is_err() {
                plugin.shutdown(Duration::ZERO);
            }
        }
        self.wait_until_idle(limit)
    }
}

/// 登録した呼び出し。捨てると、一覧から消える。
struct Call {
    calls: Arc<Calls>,
    id: u64,
}

impl Call {
    /// 起動したプロセスを、止められるように登録する。アプリを終えるところなら偽。
    fn attach(&self, plugin: &Arc<ChildPlugin>) -> bool {
        let mut state = lock(&self.calls.state);
        if state.closed {
            return false;
        }
        state.active.insert(self.id, Some(plugin.clone()));
        true
    }

    /// アプリを終えるところか
    fn is_quitting(&self) -> bool {
        lock(&self.calls.state).closed
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        // `ChildPlugin` を捨てると、プロセスが止まるのを待つことがある。ロックを放してから捨てる。
        let removed = lock(&self.calls.state).active.remove(&self.id);
        self.calls.changed.notify_all();
        drop(removed);
    }
}

/// 呼び出しごとにプロセスを起動するプラグイン
pub struct OnDemandPlugin {
    launch: Arc<Launch>,
    calls: Arc<Calls>,
}

impl OnDemandPlugin {
    pub fn new(launch: Launch, calls: Arc<Calls>) -> Self {
        Self {
            launch: Arc::new(launch),
            calls,
        }
    }

    /// 新しいプロセスで、コマンドを 1 回実行する。結果は、返した受け口に 1 回だけ届く（待つのは別のスレッド）。
    pub fn call(&self, command: &str, target: Value, args: Value) -> Receiver<CommandOutcome> {
        let (tx, rx) = mpsc::channel();
        let refuse = |reason: String| {
            let _ = tx.send(Err(CommandError::Rejected(reason)));
        };
        let Some(call) = self.calls.begin() else {
            refuse(QUITTING.into());
            return rx;
        };
        let (launch, command, reply) = (self.launch.clone(), command.to_string(), tx.clone());
        let started = thread::Builder::new()
            .name("plugin-call".into())
            .spawn(move || run_call(&call, &launch, &command, target, args, &reply));
        if let Err(e) = started {
            refuse(format!("cannot start a thread for the plugin ({e})"));
        }
        rx
    }
}

/// 呼び出し 1 つ。結果を `reply` に渡してから、プロセスを止める（結果を、止まるまで待たせない）。
/// `call` は、プロセスが止まるまで呼び出し側が持つ。
fn run_call(
    call: &Call,
    launch: &Launch,
    command: &str,
    target: Value,
    args: Value,
    reply: &mpsc::Sender<CommandOutcome>,
) {
    let fail = |reason: String| {
        append_log(
            &launch.log,
            &format!("{}: {command} failed: {reason}", launch.manifest.name),
        );
        let _ = reply.send(Err(CommandError::Rejected(reason)));
    };
    let plugin = match launch.spawn() {
        Ok(plugin) => Arc::new(plugin),
        Err(reason) => return fail(reason),
    };
    if !call.attach(&plugin) {
        fail(QUITTING.into());
        plugin.shutdown(Duration::ZERO);
        return;
    }
    // 能力（コマンドとメニュー項目）は使わない。`plugin.yaml` に書かれたものを、起動時に登録してある。
    let ready = launch
        .initialize(&plugin)
        .and_then(|_| launch.confirm(&plugin));
    match ready {
        // アプリを終えるために止めたときは、プロセスの側の理由ではない
        Err(_) if call.is_quitting() => fail(QUITTING.into()),
        Err(reason) => fail(reason),
        // コマンドに時間制限はない。プロセスが終わるか、止められるか、通信が切れれば、失敗が届く。プロセスが
        // 残した別のプロセスが標準出力を持っていても、終わったことは `ChildPlugin` が見つける。
        Ok(()) => match plugin.invoke(command, target, args).recv() {
            Ok(Err(CommandError::Lost(_))) | Err(_) if call.is_quitting() => fail(QUITTING.into()),
            Ok(Err(CommandError::Lost(_))) | Err(_) => fail(lost_reason(&plugin)),
            // エラー応答は、`ChildPlugin` がログに書いている
            Ok(outcome) => {
                let _ = reply.send(outcome);
            }
        },
    }
    plugin.shutdown(STOP_GRACE);
}

/// 応答の前に、プロセスが終わったか、通信が切れたときの理由（標準エラーの最後の行を添える）
fn lost_reason(plugin: &ChildPlugin) -> String {
    let reason = "the connection to the plugin process ended before it answered";
    match plugin.stderr_tail(STDERR_WAIT).last() {
        Some(line) => format!("{reason} ({line})"),
        None => reason.into(),
    }
}

#[cfg(test)]
/// テスト用のプラグイン（`examples/yui_test_plugin.rs`）を、`mode` のふるまいで動かす `on_demand` のプラグイン
pub(crate) fn test_plugin(
    dir: &std::path::Path,
    name: &str,
    mode: &str,
    calls: &Arc<Calls>,
) -> OnDemandPlugin {
    let command = [super::child::test_plugin_path(), mode.into(), name.into()];
    plugin_with_command(dir, name, &command, calls)
}

#[cfg(test)]
fn plugin_with_command(
    dir: &std::path::Path,
    name: &str,
    command: &[String],
    calls: &Arc<Calls>,
) -> OnDemandPlugin {
    OnDemandPlugin::new(test_launch(dir, name, command), calls.clone())
}

#[cfg(test)]
/// `dir` を作業フォルダーとし、`dir/plugin.log` に書く、テスト用の起動のしかた
pub(crate) fn test_launch(dir: &std::path::Path, name: &str, command: &[String]) -> Launch {
    let text = serde_json::json!({
        "name": name, "version": "0.1.0", "api_version": 1, "mode": "on_demand", "command": command,
    });
    let manifest = crate::plugins::parse_manifest(&text.to_string(), name).expect("a manifest");
    Launch::new(dir.to_path_buf(), manifest, None, &dir.join("plugin.log")).expect("a launch")
}

#[cfg(test)]
/// その番号のプロセスが残っていないこと（`/proc` のある OS だけで確かめる）
pub(crate) fn assert_process_is_gone(pid: u64) {
    if cfg!(target_os = "linux") {
        let entry = std::path::PathBuf::from(format!("/proc/{pid}"));
        assert!(!entry.exists(), "process {pid} is still there");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin_process::private_files::PrivateDir;
    use serde_json::json;
    use std::collections::BTreeSet;
    use std::fs;
    use std::time::Instant;

    /// 来るはずのものを待つ時間（混んだ計算機でも足りる長さ。普段はすぐ来る）
    const WAIT: Duration = Duration::from_secs(30);

    /// 1 つのテストの、一時フォルダーと呼び出しの一覧（ほかのテストの呼び出しとは別）
    struct Setup {
        dir: PrivateDir,
        calls: Arc<Calls>,
    }

    impl Setup {
        fn new() -> Self {
            Self {
                dir: PrivateDir::create("on-demand-test").expect("a folder"),
                calls: Arc::default(),
            }
        }

        fn plugin(&self, name: &str, mode: &str) -> OnDemandPlugin {
            test_plugin(self.dir.path(), name, mode, &self.calls)
        }

        fn log(&self) -> String {
            fs::read_to_string(self.dir.path().join("plugin.log")).unwrap_or_default()
        }

        /// `hang` を始めて、動いているプロセスの番号と、結果の受け口を返す
        fn hang(&self, plugin: &OnDemandPlugin) -> (u64, Receiver<CommandOutcome>) {
            self.start(plugin, "hang", "hanging in ")
        }

        /// コマンドを始めて、ログに `mark` と番号が出るまで待つ。番号と、結果の受け口を返す
        fn start(
            &self,
            plugin: &OnDemandPlugin,
            command: &str,
            mark: &str,
        ) -> (u64, Receiver<CommandOutcome>) {
            let before = self.log().matches(mark).count();
            let rx = plugin.call(&format!("plugin.x.{command}"), Value::Null, Value::Null);
            let deadline = Instant::now() + WAIT;
            loop {
                let log = self.log();
                // 行の途中まで書かれたときに読まないように、番号の後の点まで待つ
                if let Some(found) = log.split(mark).nth(before + 1)
                    && let Some((pid, _)) = found.split_once('.')
                {
                    return (pid.parse().expect("a process id"), rx);
                }
                assert!(Instant::now() < deadline, "the call never started: {log}");
                thread::sleep(Duration::from_millis(10));
            }
        }
    }

    fn run(plugin: &OnDemandPlugin, command: &str) -> CommandOutcome {
        plugin
            .call(&format!("plugin.x.{command}"), Value::Null, Value::Null)
            .recv_timeout(WAIT)
            .expect("an answer")
    }

    fn number(outcome: CommandOutcome) -> u64 {
        outcome.unwrap().unwrap().as_u64().expect("a number")
    }

    fn rejected(outcome: CommandOutcome) -> String {
        match outcome {
            Err(CommandError::Rejected(reason)) => reason,
            other => panic!("expected a failure of this call only, got {other:?}"),
        }
    }

    #[test]
    fn a_call_passes_the_target_and_the_args_and_returns_the_result() {
        let setup = Setup::new();
        let plugin = setup.plugin("od-values", "");
        let args = json!({"greeting": "hi"});
        let rx = plugin.call("plugin.od-values.echo", Value::Null, args.clone());
        assert_eq!(rx.recv_timeout(WAIT).unwrap(), Ok(Some(args)));
        let target = json!({"kind": "atom", "atom_id": 12});
        let rx = plugin.call("plugin.od-values.target", target.clone(), Value::Null);
        assert_eq!(rx.recv_timeout(WAIT).unwrap(), Ok(Some(target)));
        assert_eq!(run(&plugin, "log"), Ok(None));
        assert!(setup.log().contains("od-values: a log line"));
    }

    #[test]
    fn each_call_has_a_new_process_and_nothing_is_kept_from_the_last_one() {
        let setup = Setup::new();
        let plugin = setup.plugin("od-fresh", "");
        let pids: BTreeSet<u64> = (0..3).map(|_| number(run(&plugin, "pid"))).collect();
        assert_eq!(pids.len(), 3, "{pids:?}");
        for _ in 0..3 {
            assert_eq!(number(run(&plugin, "count")), 1);
        }
        assert!(setup.calls.wait_until_idle(WAIT));
        pids.into_iter().for_each(assert_process_is_gone);
    }

    #[test]
    fn a_call_made_while_another_runs_has_its_own_process_and_answers() {
        let setup = Setup::new();
        let plugin = setup.plugin("od-together", "");
        // 1 つ目は終わらない。2 つ目が答えるので、待たされていない。
        let (first, waiting) = setup.hang(&plugin);
        assert_ne!(number(run(&plugin, "pid")), first);
        let answers: Vec<_> = (0..6)
            .map(|i| plugin.call("plugin.x.echo", Value::Null, json!(i)))
            .collect();
        for (i, rx) in answers.into_iter().enumerate() {
            assert_eq!(rx.recv_timeout(WAIT).unwrap(), Ok(Some(json!(i))));
        }
        assert!(waiting.try_recv().is_err(), "the first call still runs");
        assert!(setup.calls.stop(WAIT));
    }

    #[test]
    fn the_capabilities_of_the_process_are_ignored() {
        let setup = Setup::new();
        let plugin = setup.plugin("od-caps", "badcaps");
        assert!(run(&plugin, "pid").is_ok());
    }

    /// 起動と `initialize` の失敗。どれも、その呼び出しだけの失敗で、理由がログに残る。
    #[test]
    fn a_process_that_does_not_start_or_initialize_fails_only_that_call() {
        let setup = Setup::new();
        for (mode, reason) in [
            ("dieinit", "ended before it initialized"),
            ("garbage", "ended before it initialized"),
            ("badinit", "unsupported protocol"),
            ("newapi", "needs API 1.9, but this app has"),
            ("wrongname", "says its name is 'someone-else'"),
            ("silent", "did not answer initialize within 5 seconds"),
        ] {
            let plugin = setup.plugin("od-start", mode);
            let got = rejected(run(&plugin, "echo"));
            assert!(got.contains(reason), "{mode}: {got}");
            let line = format!("od-start: plugin.x.echo failed: {got}");
            assert!(setup.log().contains(&line), "{mode}: {}", setup.log());
        }
        let missing = ["yui-no-such-program-xyz".to_string()];
        let plugin = plugin_with_command(setup.dir.path(), "od-nobin", &missing, &setup.calls);
        for _ in 0..2 {
            let got = rejected(run(&plugin, "echo"));
            assert!(got.contains("cannot start"), "{got}");
        }
        assert!(setup.log().contains("od-nobin: plugin.x.echo failed:"));
        assert!(setup.calls.wait_until_idle(WAIT));
    }

    /// コマンドの失敗。次の呼び出しは、新しいプロセスで動く。
    #[test]
    fn a_command_that_fails_or_breaks_the_connection_fails_only_that_call() {
        let setup = Setup::new();
        let plugin = setup.plugin("od-fail", "");
        for (command, reason) in [
            ("fail", "boom"),
            ("nothing", "unknown command"),
            ("exit", "ended before it answered (goodbye from exit)"),
            ("garble", "ended before it answered"),
        ] {
            let got = rejected(run(&plugin, command));
            assert!(got.contains(reason), "{command}: {got}");
            let line = format!("od-fail: plugin.x.{command} failed: {got}");
            let log = setup.log();
            assert_eq!(log.matches(&line).count(), 1, "{command}: {log}");
            assert!(run(&plugin, "pid").is_ok());
        }
        assert!(setup.log().contains("od-fail: protocol error:"));
        assert!(setup.calls.wait_until_idle(WAIT));
    }

    /// プロセスが、標準出力を持ち続ける別のプロセス（30 秒）を残して終わっても、すぐ気づく。
    /// 終わる直前に書いた答えは、大きくても届く。
    #[cfg(unix)]
    #[test]
    fn a_background_process_that_keeps_the_output_does_not_hold_the_call() {
        let setup = Setup::new();
        let program = crate::plugin_process::child::test_plugin_path();
        let script = "sleep 30 & exec \"$0\" \"$1\" \"$2\"";
        let command = ["sh", "-c", script, &program, "", "od-background"].map(str::to_string);
        let plugin = plugin_with_command(setup.dir.path(), "od-background", &command, &setup.calls);
        let soon = Duration::from_secs(10);

        let rx = plugin.call("plugin.x.exit", Value::Null, Value::Null);
        let reason = rejected(rx.recv_timeout(soon).expect("an answer"));
        assert!(reason.contains("goodbye from exit"), "{reason}");
        for size in [1, 8 * 1024 * 1024] {
            let rx = plugin.call("plugin.x.bye", Value::Null, json!(size));
            let answer = rx.recv_timeout(soon).expect("an answer").expect("ok");
            assert_eq!(answer.unwrap().as_str().map(str::len), Some(size));
        }
        assert!(setup.calls.wait_until_idle(soon));
    }

    #[test]
    fn a_process_that_goes_on_after_its_answer_is_stopped() {
        let setup = Setup::new();
        let plugin = setup.plugin("od-linger", "");
        // 答えは、プロセスが止まるのを待たずに届く
        let pid = number(run(&plugin, "linger"));
        assert!(setup.calls.wait_until_idle(WAIT));
        assert_process_is_gone(pid);
    }

    #[test]
    fn stopping_ends_every_call_and_refuses_new_ones() {
        let setup = Setup::new();
        let plugin = setup.plugin("od-stop", "");
        let mut running: Vec<_> = (0..3).map(|_| setup.hang(&plugin)).collect();
        // `initialize` の答えを待っているプロセスも止める
        let silent = setup.plugin("od-silent", "silent");
        running.push(setup.start(&silent, "echo", "silent in "));
        assert!(setup.calls.stop(WAIT));
        // 戻った時点で、結果は届き、プロセスは残っていない
        for (pid, rx) in running {
            assert_eq!(rejected(rx.try_recv().expect("an answer")), QUITTING);
            assert_process_is_gone(pid);
        }
        let line = format!("od-silent: plugin.x.echo failed: {QUITTING}");
        assert!(setup.log().contains(&line), "{}", setup.log());
        assert_eq!(rejected(run(&plugin, "echo")), QUITTING);
    }

    #[test]
    fn stopping_waits_no_longer_than_its_limit() {
        let setup = Setup::new();
        let plugin = setup.plugin("od-limit", "");
        let (pid, _waiting) = setup.hang(&plugin);
        // `hang` は標準入力が閉じても終わらないので、`STOP_GRACE` までは動いている
        assert!(!setup.calls.stop(Duration::ZERO));
        // 待つのをやめても、止める処理は続く
        assert!(setup.calls.wait_until_idle(WAIT));
        assert_process_is_gone(pid);
    }
}
