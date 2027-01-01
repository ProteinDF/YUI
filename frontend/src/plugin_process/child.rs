//! プラグインの子プロセス（architecture.md §6.4）。
//!
//! YUI が親、プラグインが子である。`plugin.yaml` の `command` で起動し、標準入力と標準出力で
//! `protocol` の JSON-RPC 2.0 のメッセージをやり取りする。標準エラーは `plugin.log` に書く。
//! プラグインが落ちても、止まっても、YUI は止まらない。そのプラグインの呼び出しが失敗になるだけである。
//!
//! YUI から送る要求は `initialize` と `command/execute`、通知は `initialized`。プラグインからの要求は、
//! `ApiHandler`（プラグイン API。architecture.md §6.4）が答える。通知 `log/message` は `plugin.log` に書く。
//!
//! プラグインごとに、標準出力を読むスレッド、要求に届いた順に答えるスレッド、標準入力に書くスレッドを 1 本ずつ
//! 持つ。書くのは `Outbox` に入れるだけなので、標準入力を読まないプラグインがいても、頼む側（UI）と `shutdown` は
//! 止まらない。もう 1 本のスレッドが、プロセスの終了を見張る。プラグインが起動した別のプロセスが標準出力を
//! 引き継いでいると、プラグインが終わっても標準出力は閉じないため。

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
#[cfg(test)]
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::protocol::{
    self, ExecuteParams, InitializeParams, InitializeResult, LogParams, Message, RpcError,
};
use crate::i18n::error::PluginReason;
use crate::plugins::append_log;

/// コマンドが失敗した理由
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandError {
    /// プラグインがエラー応答を返した、または、混んでいるか大きすぎて頼めなかった
    /// （そのコマンドだけの失敗。プロセスは使える）
    Rejected(PluginReason),
    /// 通信が切れた、またはプロセスが終わった（そのプラグインは使えない）
    Lost(PluginReason),
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.reason(), f)
    }
}

impl CommandError {
    pub fn reason(&self) -> &PluginReason {
        match self {
            CommandError::Rejected(reason) | CommandError::Lost(reason) => reason,
        }
    }
}

/// コマンドの結果。成功なら値（`null` と、値がないときは `None`）、失敗なら理由。
pub type CommandOutcome = Result<Option<Value>, CommandError>;

/// プラグインの要求（プラグイン API）に答えるもの
pub trait ApiHandler: Send + Sync + 'static {
    /// `plugin` からの要求 `method` に答える。プラグインごとに 1 本のスレッドが、届いた順に呼ぶ。待ってよい
    /// （待つ間、同じプラグインの次の要求は待つ）。
    fn handle(&self, plugin: &str, method: &str, params: Value) -> Result<Value, RpcError>;
    /// コマンドを頼むとき（送る前）
    fn command_started(&self) {}
    /// コマンドの結果が決まったとき（応答が届いた、または失敗した。結果を渡す前）
    fn command_finished(&self) {}
    /// プラグインとの通信が終わったとき。2 回以上呼ばれることがある。
    fn stopped(&self) {}
}

/// 標準入力に書くのを待つメッセージの数の上限
const OUTBOX_LIMIT: usize = 64;
/// 答えるのを待つ、プラグインからの要求の数の上限。超えたら、減るまで標準出力を読むのを待つ。
const REQUEST_LIMIT: usize = 64;

/// プロセスが終わった（または落ちた）あとに残った呼び出しの理由
const EXITED: PluginReason = PluginReason::ProcessExited;
/// `Drop` で、標準入力を閉じたあとに終了を待つ時間
const DROP_GRACE: Duration = Duration::from_millis(500);

/// プロセスが終わったかを調べる間隔
const EXIT_POLL: Duration = Duration::from_millis(200);
/// プロセスが終わったあと、標準出力に何も届かない時間がこれだけ続いたら、通信を終わりにする
const EXIT_GRACE: Duration = Duration::from_millis(500);
/// プロセスが終わったあと、残った出力を読むのを待つ時間の上限（ほかのプロセスが書き続けていても、終わりにする）
const EXIT_LIMIT: Duration = Duration::from_secs(5);

/// `initialize` が済まなかった理由
#[derive(Debug, PartialEq, Eq)]
pub enum InitializeError {
    /// 時間内に答えなかった
    Timeout,
    /// 答える前に、プロセスが終わった
    Exited,
    /// エラーを返した、または答えが読めなかった
    Failed(PluginReason),
}

/// 標準エラーの最後の行を、いくつ残すか（失敗の理由を知らせるため）
const STDERR_TAIL_LINES: usize = 8;

/// 標準エラーの読み取りの状態
#[derive(Default)]
struct StderrTail {
    /// 最後の数行
    lines: Mutex<VecDeque<String>>,
    /// 読み終えた（プロセスが標準エラーを閉じた）
    done: AtomicBool,
}

/// 要求への答え。`Err` は、エラー応答か、答えが届かなかった理由
enum Failure {
    Rpc(RpcError),
    /// 送らなかった（混んでいる、大きすぎる）。プロセスは使える。
    NotSent(PluginReason),
    Lost(PluginReason),
}

type Reply = Result<Value, Failure>;
/// 答えを待っている要求の続き（`id` → 答えを受ける処理）
type Pending = Box<dyn FnOnce(Reply) + Send>;

/// 読み取りのスレッドと呼び出しの側が共有するもの
struct Shared {
    /// 答えを待っている要求
    pending: Mutex<HashMap<u64, Pending>>,
    /// プロセスと通信できている間は真
    alive: AtomicBool,
    /// プラグインの標準入力に書くメッセージ
    outbox: Outbox,
}

/// 書くのを待つ 1 行。`request` は、YUI からの要求なら、その `id`（書けなかったときに失敗にする）。
struct Outgoing {
    line: Vec<u8>,
    request: Option<u64>,
}

#[derive(Debug, PartialEq, Eq)]
enum PushError {
    Full,
    Closed,
}

#[derive(Default)]
struct OutboxState {
    queue: VecDeque<Outgoing>,
    closed: bool,
}

/// 標準入力に書くメッセージの列（長さは `OUTBOX_LIMIT` まで）。書くのは `write_loop` だけ。
#[derive(Default)]
struct Outbox {
    state: Mutex<OutboxState>,
    changed: Condvar,
}

impl Outbox {
    /// 待たずに入れる（UI から呼んでよい）
    fn try_push(&self, item: Outgoing) -> Result<(), PushError> {
        let mut state = lock(&self.state);
        if state.closed {
            return Err(PushError::Closed);
        }
        if state.queue.len() >= OUTBOX_LIMIT {
            return Err(PushError::Full);
        }
        state.queue.push_back(item);
        self.changed.notify_all();
        Ok(())
    }

    /// 空くまで待って入れる
    fn push(&self, item: Outgoing) -> Result<(), PushError> {
        let mut state = self
            .changed
            .wait_while(lock(&self.state), |s| {
                !s.closed && s.queue.len() >= OUTBOX_LIMIT
            })
            .unwrap_or_else(PoisonError::into_inner);
        if state.closed {
            return Err(PushError::Closed);
        }
        state.queue.push_back(item);
        self.changed.notify_all();
        Ok(())
    }

    /// 次の 1 つを待って取り出す。閉じていて、空なら `None`。
    fn pop(&self) -> Option<Outgoing> {
        let mut state = self
            .changed
            .wait_while(lock(&self.state), |s| !s.closed && s.queue.is_empty())
            .unwrap_or_else(PoisonError::into_inner);
        let item = state.queue.pop_front();
        self.changed.notify_all();
        item
    }

    /// これ以上入れられないようにする。入っているものは、書いてから標準入力を閉じる。
    fn close(&self) {
        lock(&self.state).closed = true;
        self.changed.notify_all();
    }

    fn is_closed(&self) -> bool {
        lock(&self.state).closed
    }
}

impl Shared {
    fn fail(&self, id: u64, failure: Failure) {
        let pending = lock(&self.pending).remove(&id);
        if let Some(pending) = pending {
            pending(Err(failure));
        }
    }

    /// 通信を終わりにする。待っている要求を失敗にし、これからの要求も断る。何度呼んでもよい。
    fn end(&self) {
        self.alive.store(false, Ordering::SeqCst);
        // もう答えを受け取れないので、残りを書いたら標準入力を閉じる
        self.outbox.close();
        self.fail_all(EXITED);
    }

    /// 答えを待っている要求を、すべて失敗にする
    fn fail_all(&self, reason: PluginReason) {
        let rest: Vec<Pending> = lock(&self.pending).drain().map(|(_, p)| p).collect();
        for pending in rest {
            pending(Err(Failure::Lost(reason.clone())));
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// 起動したプラグインの子プロセス
pub struct ChildPlugin {
    name: String,
    log: PathBuf,
    /// 止め終えるまで持ち続ける（同時に止めようとした側は、止まるのを待つ）
    child: Arc<Mutex<Child>>,
    shared: Arc<Shared>,
    stderr: Arc<StderrTail>,
    next_id: AtomicU64,
    api: Arc<dyn ApiHandler>,
}

/// 名前つきのスレッドを始める（作れなければ理由を返す）
fn start_thread(what: &str, run: impl FnOnce() + Send + 'static) -> Result<(), PluginReason> {
    thread::Builder::new()
        .name(format!("plugin-{what}"))
        .spawn(run)
        .map(|_| ())
        .map_err(|e| PluginReason::CannotStartThread(e.to_string()))
}

/// `command` の先頭（プログラム）を決める。ディレクトリを含む相対パスは、プラグインのフォルダーから
/// 見たものとして扱う（OS によって解釈が違うのを避けるため）。名前だけなら `PATH` から探す。
pub fn resolve_program(dir: &Path, program: &str) -> PathBuf {
    let path = Path::new(program);
    if path.is_absolute() || path.components().count() == 1 {
        path.to_path_buf()
    } else {
        dir.join(path)
    }
}

impl ChildPlugin {
    /// `argv`（プログラムと引数。シェルは通さない）を、`dir` を作業フォルダーとして起動する。
    /// 最初に `initialize` を呼ぶ。プラグインからの要求には `api` が答え、通知 `log/message` と標準エラーは
    /// `log` に書く。
    pub fn spawn(
        name: &str,
        argv: &[String],
        dir: &Path,
        log: &Path,
        api: Arc<dyn ApiHandler>,
    ) -> Result<Self, PluginReason> {
        let program = argv.first().ok_or(PluginReason::EmptyCommand)?;
        let mut child = Command::new(resolve_program(dir, program))
            .args(&argv[1..])
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| PluginReason::CannotStart {
                program: program.clone(),
                error: e.to_string(),
            })?;
        let stdin = child.stdin.take().expect("stdin is piped");
        let stdout = child.stdout.take().expect("stdout is piped");
        let stderr = child.stderr.take().expect("stderr is piped");

        let shared = Arc::new(Shared {
            pending: Mutex::new(HashMap::new()),
            alive: AtomicBool::new(true),
            outbox: Outbox::default(),
        });
        // 先に作る。この後で失敗したら、`Drop` がプロセスを止める。
        let plugin = Self {
            name: name.to_string(),
            log: log.to_path_buf(),
            child: Arc::new(Mutex::new(child)),
            shared: shared.clone(),
            stderr: Arc::new(StderrTail::default()),
            next_id: AtomicU64::new(1),
            api: api.clone(),
        };

        {
            let shared = shared.clone();
            start_thread("write", move || write_loop(stdin, &shared))?;
        }
        let (requests, waiting) = mpsc::sync_channel(REQUEST_LIMIT);
        {
            let (shared, api, name) = (shared.clone(), api.clone(), name.to_string());
            start_thread("api", move || answer_loop(&name, &waiting, &shared, &api))?;
        }
        let progress = Arc::new(Progress::default());
        {
            let (child, shared) = (plugin.child.clone(), shared.clone());
            let (progress, api) = (progress.clone(), api.clone());
            start_thread("exit", move || {
                watch_exit(&child, &shared, &progress);
                api.stopped();
            })?;
        }
        {
            let (name, log) = (name.to_string(), log.to_path_buf());
            let stdout = Tracked {
                inner: stdout,
                progress,
            };
            start_thread("read", move || {
                read_loop(&name, stdout, &shared, &requests, &log);
                api.stopped();
            })?;
        }
        {
            let (name, log, tail) = (name.to_string(), log.to_path_buf(), plugin.stderr.clone());
            start_thread("stderr", move || {
                for line in BufReader::new(stderr).lines() {
                    let Ok(line) = line else { break };
                    append_log(&log, &format!("{name}: {line}"));
                    let mut lines = lock(&tail.lines);
                    if lines.len() == STDERR_TAIL_LINES {
                        lines.pop_front();
                    }
                    lines.push_back(line);
                }
                tail.done.store(true, Ordering::SeqCst);
            })?;
        }
        Ok(plugin)
    }

    /// プロセスと通信できているか
    pub fn is_alive(&self) -> bool {
        self.shared.alive.load(Ordering::SeqCst)
    }

    /// 標準エラーの最後の数行。プロセスが標準エラーを閉じるまで、最大 `wait` 待つ
    /// （終わったばかりのプロセスの、最後の行を取りこぼさないため）。
    pub fn stderr_tail(&self, wait: Duration) -> Vec<String> {
        let deadline = Instant::now() + wait;
        while !self.stderr.done.load(Ordering::SeqCst) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        lock(&self.stderr.lines).iter().cloned().collect()
    }

    /// 要求を送る。答え（またはエラー、プロセスの終了）は、`on_reply` に 1 回だけ渡す。
    /// 送れなかったとき、プロセスが終わっていたときは、失敗がすぐ渡る。書き終えるのは待たない。
    fn request(&self, method: &str, params: Value, on_reply: impl FnOnce(Reply) + Send + 'static) {
        if !self.is_alive() {
            on_reply(Err(Failure::Lost(EXITED)));
            return;
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let line = match protocol::encode(&Message::request(id, method, params)) {
            Ok(line) => line,
            Err(e) => {
                on_reply(Err(Failure::NotSent(PluginReason::CannotSendRequest(
                    e.to_string(),
                ))));
                return;
            }
        };
        lock(&self.shared.pending).insert(id, Box::new(on_reply));
        // 登録の間に読み取りが終わっていたら、誰も答えを届けない。その場で失敗にする。
        if !self.is_alive() {
            self.shared.fail(id, Failure::Lost(EXITED));
            return;
        }
        let request = Some(id);
        match self.shared.outbox.try_push(Outgoing { line, request }) {
            Ok(()) => {}
            Err(PushError::Full) => self
                .shared
                .fail(id, Failure::NotSent(PluginReason::QueueFull(OUTBOX_LIMIT))),
            Err(PushError::Closed) => self.shared.fail(id, Failure::Lost(PluginReason::Stopped)),
        }
    }

    /// 通知を送る（答えは来ない）
    pub fn notify(&self, method: &str, params: Value) -> Result<(), PluginReason> {
        let line = protocol::encode(&Message::notification(method, params))
            .map_err(|e| PluginReason::External(e.to_string()))?;
        let request = None;
        self.shared
            .outbox
            .try_push(Outgoing { line, request })
            .map_err(|e| match e {
                PushError::Full => PluginReason::Busy,
                PushError::Closed => PluginReason::Stopped,
            })
    }

    /// `initialize` を送り、答えを最大 `timeout` 待つ。答えの検査と、通知 `initialized` は、呼んだ側が行う。
    pub fn initialize(
        &self,
        params: &InitializeParams,
        timeout: Duration,
    ) -> Result<InitializeResult, InitializeError> {
        let (tx, rx) = mpsc::channel();
        let params = serde_json::to_value(params).map_err(|e| {
            InitializeError::Failed(PluginReason::CannotBuildInitialize(e.to_string()))
        })?;
        self.request("initialize", params, move |reply| {
            let _ = tx.send(reply);
        });
        match rx.recv_timeout(timeout) {
            Ok(Ok(value)) => serde_json::from_value(value).map_err(|e| {
                InitializeError::Failed(PluginReason::InvalidInitializeAnswer(e.to_string()))
            }),
            Ok(Err(Failure::Rpc(error))) => Err(InitializeError::Failed(PluginReason::External(
                error.message,
            ))),
            Ok(Err(Failure::NotSent(reason))) => Err(InitializeError::Failed(reason)),
            Ok(Err(Failure::Lost(_))) | Err(RecvTimeoutError::Disconnected) => {
                Err(InitializeError::Exited)
            }
            Err(RecvTimeoutError::Timeout) => Err(InitializeError::Timeout),
        }
    }

    /// コマンドの実行（`command/execute`）を頼む。結果は、返した受け口に 1 回だけ届く
    /// （時間の制限は、呼ぶ側が決める）。送れなかったとき、プロセスが終わっていたときは、失敗がすぐ入る。
    /// そのコマンドだけの失敗（`Rejected`）は、ここで `log` に書く。`Lost` は、扱いを決める側が書く。
    pub fn invoke(&self, command: &str, target: Value, args: Value) -> Receiver<CommandOutcome> {
        let (tx, rx) = mpsc::channel();
        let params = serde_json::to_value(ExecuteParams {
            command: command.to_string(),
            target,
            args,
        })
        .unwrap_or(Value::Null);
        self.api.command_started();
        let api = self.api.clone();
        let (log, failed) = (self.log.clone(), format!("{}: {command} failed", self.name));
        self.request("command/execute", params, move |reply| {
            api.command_finished();
            let outcome = match reply {
                Ok(Value::Null) => Ok(None),
                Ok(value) => Ok(Some(value)),
                Err(Failure::Rpc(error)) => Err(CommandError::Rejected(PluginReason::External(
                    error.message,
                ))),
                Err(Failure::NotSent(reason)) => Err(CommandError::Rejected(reason)),
                Err(Failure::Lost(reason)) => Err(CommandError::Lost(reason)),
            };
            if let Err(CommandError::Rejected(reason)) = &outcome {
                append_log(&log, &format!("{failed}: {reason}"));
            }
            let _ = tx.send(outcome);
        });
        rx
    }

    /// 標準入力を閉じ、`grace` まで終わるのを待つ。それでも動いていれば止める。何度呼んでもよい。
    /// 戻ったときには、プロセスは終わり、`ApiHandler::stopped` の後片付けも済んでいる（ほかのスレッドが先に
    /// 止め始めていても、それが済むまで待つ）。
    pub fn shutdown(&self, grace: Duration) {
        // 書き終えたら標準入力を閉じるように頼む。行儀のよいプラグインは、これで終わる。書くスレッドが
        // 詰まっていても、ここでは待たない（プロセスを止めれば、書き込みは失敗して終わる）。
        self.shared.outbox.close();
        let mut child = lock(&self.child);
        let deadline = Instant::now() + grace;
        // 既に終わっていれば、`try_wait` はすぐ返る
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
            }
        }
        self.api.stopped();
        // 別のプロセスが標準出力を持ち続けると、読み取りは終わらない。`watch_exit` を待たずに、ここで失敗にする。
        self.shared.fail_all(PluginReason::Stopped);
    }
}

impl Drop for ChildPlugin {
    fn drop(&mut self) {
        self.shutdown(DROP_GRACE);
    }
}

/// `outbox` のメッセージを、標準入力に書き続ける。終わるとき、標準入力を閉じる。
fn write_loop(mut stdin: ChildStdin, shared: &Shared) {
    while let Some(item) = shared.outbox.pop() {
        let written = stdin.write_all(&item.line).and_then(|()| stdin.flush());
        let Err(e) = written else { continue };
        // 相手が標準入力を閉じた（終わった）。まだ書いていない要求には答えが来ないので、失敗にする。
        // 書き終えた要求の答えは、標準出力に残っているかもしれないので、`read_loop` に任せる。
        shared.outbox.close();
        let mut unsent = Some(item);
        while let Some(item) = unsent {
            if let Some(id) = item.request {
                let reason = PluginReason::CannotSendRequest(e.to_string());
                shared.fail(id, Failure::Lost(reason));
            }
            unsent = shared.outbox.pop();
        }
    }
}

/// プラグインからの要求（`id`、メソッド、`params`）
type IncomingRequest = (Value, String, Value);

/// プラグインの要求に、届いた順に 1 つずつ答える
fn answer_loop(
    name: &str,
    requests: &Receiver<IncomingRequest>,
    shared: &Shared,
    api: &Arc<dyn ApiHandler>,
) {
    for (id, method, params) in requests {
        // 止めたあとは、答える相手がいない
        if shared.outbox.is_closed() {
            break;
        }
        let outcome = api.handle(name, &method, params);
        let answer = Message::Response {
            id: id.clone(),
            outcome,
        };
        let line = protocol::encode(&answer).or_else(|e| {
            let error = RpcError::internal(format!("the answer cannot be sent ({e})"));
            protocol::encode(&Message::failure(id, error))
        });
        let Ok(line) = line else { continue };
        let request = None;
        if shared.outbox.push(Outgoing { line, request }).is_err() {
            break;
        }
    }
}

/// 標準出力を読み続ける。終わったら、答えを待っている要求をすべて失敗にする。
fn read_loop(
    name: &str,
    stdout: impl std::io::Read,
    shared: &Shared,
    requests: &SyncSender<IncomingRequest>,
    log: &Path,
) {
    let mut input = BufReader::new(stdout);
    loop {
        match protocol::read_message(&mut input) {
            Ok(Some(Message::Response { id, outcome })) => {
                let pending = id.as_u64().and_then(|id| lock(&shared.pending).remove(&id));
                match pending {
                    Some(pending) => pending(outcome.map_err(Failure::Rpc)),
                    None => append_log(
                        log,
                        &format!("{name}: ignored a response to an unknown request ({id})"),
                    ),
                }
            }
            Ok(Some(Message::Notification { method, params })) => {
                if method == "log/message" {
                    match serde_json::from_value::<LogParams>(params) {
                        Ok(LogParams { message }) => append_log(log, &format!("{name}: {message}")),
                        Err(e) => append_log(
                            log,
                            &format!("{name}: ignored a log/message that is not valid ({e})"),
                        ),
                    }
                } else {
                    append_log(log, &format!("{name}: ignored the notification '{method}'"));
                }
            }
            Ok(Some(Message::Request { id, method, params })) => {
                // 待っている要求が多いときは、空くまでここで待つ。相手が終われば、答えるスレッドが終わって返る。
                if requests.send((id, method, params)).is_err() {
                    break;
                }
            }
            Ok(None) => break,
            Err(e) => {
                append_log(log, &format!("{name}: protocol error: {e}"));
                // 読めない行には、`id` が分からないので null で答えてから、読むのをやめる
                if matches!(
                    e,
                    protocol::ProtocolError::Parse(_) | protocol::ProtocolError::InvalidRequest(_)
                ) {
                    let answer = Message::failure(Value::Null, e.to_rpc_error());
                    if let Ok(line) = protocol::encode(&answer) {
                        let request = None;
                        let _ = shared.outbox.try_push(Outgoing { line, request });
                    }
                }
                break;
            }
        }
    }
    shared.end();
}

/// 標準出力の読み取りの進み具合（`watch_exit` が、残った出力を読み終えたかを見る）
#[derive(Default)]
struct Progress {
    /// 出力が届くのを待っている（読んだものを処理している間は偽）
    waiting: AtomicBool,
    /// 読み終えた回数
    reads: AtomicU64,
}

/// 進み具合を記録しながら読む
struct Tracked<R> {
    inner: R,
    progress: Arc<Progress>,
}

impl<R: std::io::Read> std::io::Read for Tracked<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.progress.waiting.store(true, Ordering::SeqCst);
        let result = self.inner.read(buffer);
        self.progress.reads.fetch_add(1, Ordering::SeqCst);
        self.progress.waiting.store(false, Ordering::SeqCst);
        result
    }
}

/// プロセスが終わるのを待ち、残った出力が読まれるのを待ってから、通信を終わりにする。
///
/// ふつうは、プロセスが終わると標準出力が閉じ、`read_loop` が先に終わりにする。ここで終わりにするのは、別の
/// プロセスが標準出力を持ち続けているときである。答えを書いてすぐ終わるプラグインの答えは、パイプに残って
/// いるので、読む側が空のパイプを `EXIT_GRACE` の間待ち続けるまで（最大 `EXIT_LIMIT`）は、終わりにしない。
fn watch_exit(child: &Mutex<Child>, shared: &Shared, progress: &Progress) {
    // `shutdown` が止めている間は、`lock` で待つ。止まれば、ここも終わる。
    while matches!(lock(child).try_wait(), Ok(None)) {
        thread::sleep(EXIT_POLL);
    }
    let exited = Instant::now();
    let mut idle_since = exited;
    let mut reads = progress.reads.load(Ordering::SeqCst);
    while shared.alive.load(Ordering::SeqCst)
        && idle_since.elapsed() < EXIT_GRACE
        && exited.elapsed() < EXIT_LIMIT
    {
        thread::sleep(Duration::from_millis(10));
        let now = progress.reads.load(Ordering::SeqCst);
        if now != reads || !progress.waiting.load(Ordering::SeqCst) {
            reads = now;
            idle_since = Instant::now();
        }
    }
    shared.end();
}

#[cfg(test)]
/// `cargo build --message-format=json` の標準出力から、指定した `example` の実行ファイルパスを取り出す。
fn find_example_executable(stdout: &str, name: &str) -> Option<String> {
    for line in stdout.lines() {
        let Ok(msg) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if msg.get("reason").and_then(|v| v.as_str()) != Some("compiler-artifact") {
            continue;
        }
        let Some(target) = msg.get("target") else {
            continue;
        };
        if target.get("name").and_then(|v| v.as_str()) != Some(name) {
            continue;
        }
        let is_example = target
            .get("kind")
            .and_then(|v| v.as_array())
            .is_some_and(|kinds| kinds.iter().any(|k| k.as_str() == Some("example")));
        if !is_example {
            continue;
        }
        if let Some(exe) = msg.get("executable").and_then(|v| v.as_str()) {
            return Some(exe.to_string());
        }
    }
    None
}

#[cfg(test)]
/// テスト用のプラグイン（`examples/yui_test_plugin.rs`）の実行ファイル。`cargo test` はサンプルを
/// 検査するだけで実行ファイルは作らないので、最初に使うとき、同じ設定で `cargo build` して作る。
pub(crate) fn test_plugin_path() -> String {
    static PATH: OnceLock<String> = OnceLock::new();
    PATH.get_or_init(|| {
        let mut build = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
        build
            .args([
                "build",
                "-p",
                "yui-frontend",
                "--example",
                "yui_test_plugin",
                "--message-format=json",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        if !cfg!(debug_assertions) {
            build.arg("--release");
        }
        let output = build
            .spawn()
            .expect("run cargo build for the test plugin")
            .wait_with_output()
            .expect("wait for cargo build for the test plugin");
        assert!(
            output.status.success(),
            "cargo build --example yui_test_plugin failed"
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        let path = find_example_executable(&stdout, "yui_test_plugin").unwrap_or_else(|| {
            panic!("missing yui_test_plugin executable in cargo build output");
        });
        assert!(Path::new(&path).is_file(), "missing {path}");
        path
    })
    .clone()
}

#[cfg(test)]
/// テストの作業フォルダーを消す。止まりかけのプラグインの標準エラーをログに書いている間は、削除が失敗することが
/// あるので、消えるまで（最大 5 秒）試す。
pub(crate) fn remove_scratch(dir: &Path) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while std::fs::remove_dir_all(dir).is_err() && dir.exists() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin_process::protocol::{ApiInfo, ApiVersion, PluginInfo};
    use serde_json::json;
    use std::fs;

    const WAIT: Duration = Duration::from_secs(5);

    /// テスト用の `ApiHandler`: `test/ping` に、渡された `params` を包んで返す
    struct Ping;

    impl ApiHandler for Ping {
        fn handle(&self, plugin: &str, method: &str, params: Value) -> Result<Value, RpcError> {
            match method {
                "test/ping" => Ok(json!({"plugin": plugin, "echo": params})),
                "test/slow" => {
                    thread::sleep(Duration::from_millis(300));
                    Ok(json!("slow"))
                }
                "test/big" => Ok(json!("x".repeat(100_000))),
                "test/huge" => Ok(json!("x".repeat(protocol::MAX_MESSAGE_BYTES))),
                "test/bad" => Err(RpcError::invalid_params("no good")),
                other => Err(RpcError::method_not_found(other)),
            }
        }
    }

    /// テスト用の一時フォルダー（テストごとに別の名前。終わりに消す）
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let dir = std::env::temp_dir()
                .join(format!("yui-child-{tag}-{}-{nanos}", std::process::id()));
            fs::create_dir_all(&dir).expect("scratch folder");
            Scratch(dir)
        }

        fn log(&self) -> PathBuf {
            self.0.join("plugin.log")
        }

        fn log_text(&self) -> String {
            fs::read_to_string(self.log()).unwrap_or_default()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            remove_scratch(&self.0);
        }
    }

    fn start(scratch: &Scratch, mode: &str) -> ChildPlugin {
        ChildPlugin::spawn(
            "test-plugin",
            &[test_plugin_path(), mode.to_string()],
            &scratch.0,
            &scratch.log(),
            Arc::new(Ping),
        )
        .expect("the test plugin starts")
    }

    fn initialize_params() -> InitializeParams {
        InitializeParams {
            protocol_version: protocol::PROTOCOL_VERSION,
            app: protocol::AppInfo {
                name: "YUI".into(),
                version: "0".into(),
            },
            api: ApiInfo {
                version: ApiVersion::new(1, 0),
                methods: vec!["rpc.discover".into()],
            },
            plugin: PluginInfo {
                name: "test-plugin".into(),
            },
        }
    }

    /// 起動して、`initialize` を済ませる
    fn start_initialized(scratch: &Scratch, mode: &str) -> ChildPlugin {
        let plugin = start(scratch, mode);
        plugin
            .initialize(&initialize_params(), WAIT)
            .expect("initialize");
        plugin
            .notify("initialized", json!({}))
            .expect("initialized");
        plugin
    }

    /// 条件が成り立つまで（最大 `WAIT`）待つ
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

    fn rejected(reason: &str) -> CommandOutcome {
        Err(CommandError::Rejected(PluginReason::External(
            reason.to_string(),
        )))
    }

    #[test]
    fn initialize_returns_the_name_the_api_version_and_the_capabilities() {
        let scratch = Scratch::new("init");
        let plugin = start(&scratch, "");
        let result = plugin
            .initialize(&initialize_params(), WAIT)
            .expect("initialize");
        assert_eq!(result.name, "test-plugin");
        assert_eq!(result.api_version, ApiVersion::new(1, 0));
        assert!(
            result
                .capabilities
                .commands
                .contains(&"plugin.test-plugin.echo".to_string())
        );
        assert_eq!(result.capabilities.menu_items.len(), 1);
        assert_eq!(result.capabilities.menu_items[0].location, "menu/view");
        assert!(plugin.is_alive());
    }

    #[test]
    fn the_plugin_gets_the_versions_and_the_methods_in_initialize() {
        let scratch = Scratch::new("params");
        let plugin = start(&scratch, "stderr");
        plugin
            .initialize(&initialize_params(), WAIT)
            .expect("initialize");
        // "stderr" のプラグインは、受け取った `initialize` の内容の要点を標準エラーに書く
        assert!(
            wait_until(|| {
                scratch.log_text().contains(
                "test-plugin: initialize: protocolVersion=1 app=YUI api=1.0 methods=rpc.discover plugin=test-plugin"
            )
            }),
            "{}",
            scratch.log_text()
        );
    }

    #[test]
    fn an_error_answer_to_initialize_is_a_failure_with_its_message() {
        let scratch = Scratch::new("badinit");
        let plugin = start(&scratch, "badinit");
        assert_eq!(
            plugin.initialize(&initialize_params(), WAIT),
            Err(InitializeError::Failed("unsupported protocol".into()))
        );
    }

    #[test]
    fn a_command_returns_its_result() {
        let scratch = Scratch::new("echo");
        let plugin = start_initialized(&scratch, "");
        let args = json!({"greeting": "hi"});
        let rx = plugin.invoke("plugin.test-plugin.echo", Value::Null, args.clone());
        assert_eq!(rx.recv_timeout(WAIT).expect("a result"), Ok(Some(args)));
    }

    #[test]
    fn the_command_gets_its_target_and_args() {
        let scratch = Scratch::new("target");
        let plugin = start_initialized(&scratch, "");
        let target = json!({"kind": "atom", "atom_id": 12});
        let rx = plugin.invoke("plugin.test-plugin.target", target.clone(), Value::Null);
        assert_eq!(rx.recv_timeout(WAIT).expect("a result"), Ok(Some(target)));
    }

    #[test]
    fn a_null_result_is_no_value() {
        let scratch = Scratch::new("null");
        let plugin = start_initialized(&scratch, "");
        let rx = plugin.invoke("plugin.test-plugin.log", Value::Null, Value::Null);
        assert_eq!(rx.recv_timeout(WAIT).expect("a result"), Ok(None));
    }

    #[test]
    fn several_commands_are_matched_to_their_own_results() {
        let scratch = Scratch::new("many");
        let plugin = start_initialized(&scratch, "");
        let receivers: Vec<_> = (0..5)
            .map(|i| plugin.invoke("plugin.test-plugin.echo", Value::Null, json!(i)))
            .collect();
        for (i, rx) in receivers.into_iter().enumerate() {
            assert_eq!(rx.recv_timeout(WAIT).expect("a result"), Ok(Some(json!(i))));
        }
    }

    #[test]
    fn a_failing_command_returns_its_reason_and_the_process_stays_usable() {
        let scratch = Scratch::new("fail");
        let plugin = start_initialized(&scratch, "");
        let rx = plugin.invoke("plugin.test-plugin.fail", Value::Null, Value::Null);
        assert_eq!(rx.recv_timeout(WAIT).expect("a result"), rejected("boom"));
        // 理由はログにも残る（結果を渡す前に書く）
        let line = "test-plugin: plugin.test-plugin.fail failed: boom";
        assert!(scratch.log_text().contains(line), "{}", scratch.log_text());
        let rx = plugin.invoke("plugin.test-plugin.echo", Value::Null, json!(1));
        assert_eq!(rx.recv_timeout(WAIT).unwrap(), Ok(Some(json!(1))));
    }

    #[test]
    fn an_unknown_command_is_an_error_answer_from_the_plugin() {
        let scratch = Scratch::new("unknown");
        let plugin = start_initialized(&scratch, "");
        let rx = plugin.invoke("plugin.test-plugin.nothing", Value::Null, Value::Null);
        assert_eq!(
            rx.recv_timeout(WAIT).expect("a result"),
            rejected("unknown command 'nothing'")
        );
    }

    #[test]
    fn log_messages_and_stderr_go_to_plugin_log() {
        let scratch = Scratch::new("log");
        let plugin = start_initialized(&scratch, "stderr");
        let rx = plugin.invoke("plugin.test-plugin.log", Value::Null, Value::Null);
        rx.recv_timeout(WAIT).expect("a result").expect("ok");
        // `log/message` は、応答より先に書かれる
        assert!(
            scratch.log_text().contains("test-plugin: a log line"),
            "{}",
            scratch.log_text()
        );
        // 標準エラーは別のスレッドが書くので、少し待つ
        assert!(
            wait_until(|| scratch.log_text().contains("test-plugin: hello on stderr")),
            "{}",
            scratch.log_text()
        );
    }

    #[test]
    fn the_plugin_is_told_that_initialization_is_done() {
        let scratch = Scratch::new("initialized");
        let _plugin = start_initialized(&scratch, "stderr");
        assert!(
            wait_until(|| scratch.log_text().contains("test-plugin: got initialized")),
            "{}",
            scratch.log_text()
        );
    }

    #[test]
    fn a_request_from_the_plugin_is_answered_by_the_api_handler() {
        let scratch = Scratch::new("ask");
        let plugin = start_initialized(&scratch, "");
        let ask = |method: &str, params: Value| {
            plugin
                .invoke(
                    "plugin.test-plugin.ask",
                    Value::Null,
                    json!({"method": method, "params": params}),
                )
                .recv_timeout(WAIT)
                .expect("a result")
        };
        assert_eq!(
            ask("test/ping", json!({"a": 1})),
            Ok(Some(
                json!({"result": {"plugin": "test-plugin", "echo": {"a": 1}}})
            ))
        );
        assert_eq!(
            ask("test/bad", Value::Null),
            Ok(Some(
                json!({"error": {"code": -32602, "message": "invalid params: no good"}})
            ))
        );
        assert_eq!(
            ask("no/such", Value::Null),
            Ok(Some(
                json!({"error": {"code": -32601, "message": "method not found: 'no/such'"}})
            ))
        );
    }

    #[test]
    fn a_slow_answer_is_waited_for() {
        let scratch = Scratch::new("slow");
        let plugin = start_initialized(&scratch, "");
        let slow = plugin.invoke(
            "plugin.test-plugin.ask",
            Value::Null,
            json!({"method": "test/slow", "params": null}),
        );
        assert_eq!(
            slow.recv_timeout(WAIT).unwrap(),
            Ok(Some(json!({"result": "slow"})))
        );
        // そのあとも使える
        let rx = plugin.invoke("plugin.test-plugin.echo", Value::Null, json!("after"));
        assert_eq!(rx.recv_timeout(WAIT).unwrap(), Ok(Some(json!("after"))));
    }

    #[test]
    fn requests_are_answered_in_the_order_they_arrive() {
        let scratch = Scratch::new("order");
        let plugin = start_initialized(&scratch, "");
        // 遅い要求の後に、速い要求を送る。別々のスレッドで答えると、速いほうが先に届く。
        let mut methods = vec![
            "test/slow",
            "test/ping",
            "no/such",
            "test/slow",
            "test/ping",
        ];
        // 列の上限より多くても、待たせるだけで、失わず、順も変えない
        methods.extend(["test/ping"; 3 * REQUEST_LIMIT]);
        let rx = plugin.invoke(
            "plugin.test-plugin.burst",
            Value::Null,
            json!({ "methods": methods }),
        );
        let expected: Vec<usize> = (0..methods.len()).collect();
        assert_eq!(rx.recv_timeout(WAIT).unwrap(), Ok(Some(json!(expected))));
    }

    #[test]
    fn an_answer_that_is_too_large_is_an_internal_error() {
        let scratch = Scratch::new("huge");
        let plugin = start_initialized(&scratch, "");
        let rx = plugin.invoke(
            "plugin.test-plugin.ask",
            Value::Null,
            json!({"method": "test/huge", "params": null}),
        );
        let answer = rx.recv_timeout(WAIT).unwrap().unwrap().unwrap();
        assert_eq!(answer["error"]["code"], -32603, "{answer}");
    }

    #[test]
    fn a_command_that_is_too_large_is_refused_and_the_plugin_goes_on() {
        let scratch = Scratch::new("large-args");
        let plugin = start_initialized(&scratch, "");
        let rx = plugin.invoke(
            "plugin.test-plugin.echo",
            Value::Null,
            json!("x".repeat(protocol::MAX_MESSAGE_BYTES)),
        );
        assert!(matches!(
            rx.recv_timeout(WAIT).unwrap(),
            Err(CommandError::Rejected(reason)) if reason.contains("larger than")
        ));
        let rx = plugin.invoke("plugin.test-plugin.echo", Value::Null, json!(1));
        assert_eq!(rx.recv_timeout(WAIT).unwrap(), Ok(Some(json!(1))));
    }

    #[test]
    fn a_request_with_a_null_id_is_answered_with_invalid_request() {
        let scratch = Scratch::new("nullid");
        let _plugin = start(&scratch, "nullid");
        assert!(
            wait_until(|| scratch.log_text().contains("answer to id null: -32600")),
            "{}",
            scratch.log_text()
        );
    }

    /// 標準入力を読まないプラグインに、パイプに入りきらない量のコマンドを頼む
    #[test]
    fn a_plugin_that_does_not_read_blocks_neither_the_caller_nor_the_shutdown() {
        let scratch = Scratch::new("deaf");
        let plugin = Arc::new(start_initialized(&scratch, "stubborn"));
        let (tx, rx) = mpsc::channel();
        // 詰まる作りに戻ったとき、テストが止まらずに失敗するように、別のスレッドで動かす
        let user = plugin.clone();
        thread::spawn(move || {
            let args = json!("x".repeat(200_000));
            let waiting: Vec<_> = (0..OUTBOX_LIMIT + 10)
                .map(|_| user.invoke("plugin.test-plugin.echo", Value::Null, args.clone()))
                .collect();
            let _ = tx.send(waiting);
        });
        let mut waiting = rx.recv_timeout(WAIT).expect("invoke does not wait");
        // 列が一杯になった後のコマンドは、そのコマンドだけの失敗になる
        let refused = waiting.pop().unwrap().try_recv().expect("an answer");
        assert!(
            matches!(&refused, Err(CommandError::Rejected(reason)) if reason.contains("busy")),
            "{refused:?}"
        );
        assert!(plugin.is_alive());

        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            plugin.shutdown(Duration::from_millis(200));
            let _ = tx.send(());
        });
        rx.recv_timeout(WAIT).expect("shutdown does not wait");
        // 残っていたコマンドにも、失敗が届く
        for reply in waiting {
            assert!(reply.recv_timeout(WAIT).expect("an answer").is_err());
        }
    }

    /// 答えを読まずに要求を送り続けるプラグイン。答えた数は、列の上限とパイプに入る分で止まる。
    #[test]
    fn a_plugin_that_floods_requests_is_held_back_and_can_be_stopped() {
        struct Counting(Arc<AtomicU64>);
        impl ApiHandler for Counting {
            fn handle(&self, plugin: &str, method: &str, params: Value) -> Result<Value, RpcError> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Ping.handle(plugin, method, params)
            }
        }
        let scratch = Scratch::new("flood");
        let answered = Arc::new(AtomicU64::new(0));
        let plugin = ChildPlugin::spawn(
            "test-plugin",
            &[test_plugin_path(), "flood".to_string()],
            &scratch.0,
            &scratch.log(),
            Arc::new(Counting(answered.clone())),
        )
        .unwrap();
        plugin.initialize(&initialize_params(), WAIT).unwrap();
        let limit = OUTBOX_LIMIT as u64;
        assert!(wait_until(|| answered.load(Ordering::SeqCst) >= limit));
        // 答えは 1 つ 100 KB で、パイプには数個も入らない。列の外で増え続けないことを見る。
        thread::sleep(Duration::from_millis(300));
        let count = answered.load(Ordering::SeqCst);
        assert!(count <= limit + 20, "{count}");
        let started = Instant::now();
        plugin.shutdown(Duration::from_millis(200));
        assert!(started.elapsed() < WAIT);
        assert!(wait_until(|| !plugin.is_alive()));
    }

    #[test]
    fn the_handler_is_told_about_commands_and_the_end() {
        #[derive(Default)]
        struct Events(Mutex<Vec<&'static str>>);
        impl ApiHandler for Events {
            fn handle(&self, _: &str, method: &str, _: Value) -> Result<Value, RpcError> {
                lock(&self.0).push("request");
                Err(RpcError::method_not_found(method))
            }
            fn command_started(&self) {
                lock(&self.0).push("started");
            }
            fn command_finished(&self) {
                lock(&self.0).push("finished");
            }
            fn stopped(&self) {
                lock(&self.0).push("stopped");
            }
        }
        let scratch = Scratch::new("events");
        let events = Arc::new(Events::default());
        let plugin = ChildPlugin::spawn(
            "test-plugin",
            &[test_plugin_path()],
            &scratch.0,
            &scratch.log(),
            events.clone(),
        )
        .unwrap();
        plugin.initialize(&initialize_params(), WAIT).unwrap();
        let run = |command: &str| {
            plugin
                .invoke(
                    &format!("plugin.test-plugin.{command}"),
                    Value::Null,
                    json!({"method": "x"}),
                )
                .recv_timeout(WAIT)
                .unwrap()
        };
        run("ask").unwrap();
        // 結果を渡す前に `finished` を呼ぶので、受け取った時点で並んでいる
        assert_eq!(*lock(&events.0), ["started", "request", "finished"]);
        // エラーでも、プロセスが終わっても、`finished` は呼ばれる
        run("fail").unwrap_err();
        assert_eq!(lock(&events.0)[3..], ["started", "finished"]);
        run("exit").unwrap_err();
        assert_eq!(lock(&events.0)[5..7], ["started", "finished"]);
        assert!(wait_until(|| lock(&events.0).contains(&"stopped")));
    }

    #[test]
    fn a_plugin_that_dies_fails_the_call_and_is_no_longer_alive() {
        let scratch = Scratch::new("crash");
        let plugin = start_initialized(&scratch, "");
        let rx = plugin.invoke("plugin.test-plugin.exit", Value::Null, Value::Null);
        let error = rx
            .recv_timeout(WAIT)
            .expect("an answer")
            .expect_err("the call fails");
        assert!(
            matches!(&error, CommandError::Lost(reason) if reason.contains("exited")),
            "{error:?}"
        );
        assert!(wait_until(|| !plugin.is_alive()));
        // 終わったあとの呼び出しは、すぐ失敗になる
        let again = plugin.invoke("plugin.test-plugin.echo", Value::Null, Value::Null);
        assert!(matches!(
            again.recv_timeout(WAIT).unwrap(),
            Err(CommandError::Lost(_))
        ));
    }

    #[test]
    fn a_plugin_that_dies_during_initialize_is_reported_as_exited() {
        let scratch = Scratch::new("diesinit");
        let plugin = start(&scratch, "dieinit");
        assert_eq!(
            plugin.initialize(&initialize_params(), WAIT),
            Err(InitializeError::Exited)
        );
    }

    #[test]
    fn the_last_stderr_lines_are_kept_and_returned_once_the_process_has_ended() {
        let scratch = Scratch::new("tail");
        let plugin = start_initialized(&scratch, "stderr");
        let rx = plugin.invoke("plugin.test-plugin.exit", Value::Null, Value::Null);
        assert!(rx.recv_timeout(WAIT).unwrap().is_err());
        // プロセスが終わっているので、標準エラーが閉じるのを待って、すぐ返る
        let started = Instant::now();
        let tail = plugin.stderr_tail(WAIT);
        assert!(started.elapsed() < Duration::from_secs(3));
        assert_eq!(tail.first().map(String::as_str), Some("hello on stderr"));
        assert_eq!(tail.last().map(String::as_str), Some("goodbye from exit"));
    }

    #[test]
    fn a_plugin_that_never_answers_initialize_times_out() {
        let scratch = Scratch::new("silent");
        let plugin = start(&scratch, "silent");
        assert_eq!(
            plugin.initialize(&initialize_params(), Duration::from_millis(300)),
            Err(InitializeError::Timeout)
        );
    }

    #[test]
    fn a_line_that_is_not_json_rpc_is_answered_with_an_error_and_ends_reading() {
        let scratch = Scratch::new("garbage");
        let plugin = start(&scratch, "garbage");
        // プラグインは、最初に JSON ではない行を送る。YUI は読むのをやめるので、`initialize` は終わりになる。
        assert_eq!(
            plugin.initialize(&initialize_params(), WAIT),
            Err(InitializeError::Exited)
        );
        assert!(
            scratch.log_text().contains("test-plugin: protocol error:"),
            "{}",
            scratch.log_text()
        );
        assert!(wait_until(|| !plugin.is_alive()));
    }

    #[test]
    fn stop_closes_stdin_and_a_polite_plugin_ends_at_once() {
        let scratch = Scratch::new("polite");
        let plugin = start_initialized(&scratch, "");
        let started = Instant::now();
        plugin.shutdown(WAIT);
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn stop_kills_a_plugin_that_ignores_the_closed_stdin() {
        let scratch = Scratch::new("stubborn");
        let plugin = start_initialized(&scratch, "stubborn");
        let started = Instant::now();
        plugin.shutdown(Duration::from_millis(200));
        // 終わらないプラグインがあっても、止める側は待ち続けない
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    /// 先に止め始めたスレッドがあっても、`shutdown` は、プロセスが終わるまで戻らない
    #[test]
    fn a_second_shutdown_waits_until_the_first_is_done() {
        let scratch = Scratch::new("twice");
        let plugin = Arc::new(start_initialized(&scratch, "stubborn"));
        let first = plugin.clone();
        let stopping = thread::spawn(move || first.shutdown(Duration::from_millis(300)));
        assert!(wait_until(|| plugin.shared.outbox.is_closed()));
        plugin.shutdown(Duration::from_millis(300));
        assert!(matches!(lock(&plugin.child).try_wait(), Ok(Some(_))));
        stopping.join().unwrap();
    }

    /// 標準出力を持ち続ける別のプロセス（`sleep`）を残して、テスト用のプラグインを起動する
    #[cfg(unix)]
    fn start_with_a_background_process(scratch: &Scratch, mode: &str) -> ChildPlugin {
        let script = "sleep 30 & exec \"$0\" \"$1\"";
        let argv = ["sh", "-c", script, &test_plugin_path(), mode];
        ChildPlugin::spawn(
            "test-plugin",
            &argv.map(str::to_string),
            &scratch.0,
            &scratch.log(),
            Arc::new(Ping),
        )
        .unwrap()
    }

    /// 背景のプロセス（30 秒）が終わるより、十分に早く届くこと
    #[cfg(unix)]
    const SOON: Duration = Duration::from_secs(10);

    #[cfg(unix)]
    #[test]
    fn a_command_fails_when_the_plugin_is_stopped_even_if_its_output_stays_open() {
        let scratch = Scratch::new("grandchild");
        let plugin = start_with_a_background_process(&scratch, "");
        plugin.initialize(&initialize_params(), WAIT).unwrap();
        let rx = plugin.invoke("plugin.test-plugin.hang", Value::Null, Value::Null);
        plugin.shutdown(Duration::from_millis(200));
        assert!(matches!(
            rx.recv_timeout(WAIT).expect("an answer"),
            Err(CommandError::Lost(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn a_plugin_that_dies_is_noticed_even_if_its_output_stays_open() {
        let scratch = Scratch::new("grandchild-exit");
        let plugin = start_with_a_background_process(&scratch, "");
        plugin.initialize(&initialize_params(), WAIT).unwrap();
        let rx = plugin.invoke("plugin.test-plugin.exit", Value::Null, Value::Null);
        assert_eq!(
            rx.recv_timeout(SOON).expect("an answer"),
            Err(CommandError::Lost(EXITED))
        );
        assert!(!plugin.is_alive());

        let plugin = start_with_a_background_process(&scratch, "dieinit");
        assert_eq!(
            plugin.initialize(&initialize_params(), SOON),
            Err(InitializeError::Exited)
        );
    }

    /// 答えを書いてすぐ終わっても、その答えは届く（小さい答えと、パイプに入りきらない大きい答え）
    #[cfg(unix)]
    #[test]
    fn an_answer_written_just_before_the_end_is_read_even_if_the_output_stays_open() {
        let scratch = Scratch::new("grandchild-bye");
        for size in [1, 8 * 1024 * 1024] {
            let plugin = start_with_a_background_process(&scratch, "");
            plugin.initialize(&initialize_params(), WAIT).unwrap();
            let rx = plugin.invoke("plugin.test-plugin.bye", Value::Null, json!(size));
            let answer = rx.recv_timeout(SOON).expect("an answer").expect("ok");
            assert_eq!(answer.unwrap().as_str().map(str::len), Some(size));
            // そのあと、終わったことに気づく
            let deadline = Instant::now() + SOON;
            while plugin.is_alive() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(10));
            }
            assert!(!plugin.is_alive());
        }
    }

    #[test]
    fn a_stopped_plugin_refuses_new_calls() {
        let scratch = Scratch::new("stopped");
        let plugin = start_initialized(&scratch, "");
        plugin.shutdown(Duration::from_millis(500));
        let rx = plugin.invoke("plugin.test-plugin.echo", Value::Null, Value::Null);
        assert!(rx.recv_timeout(WAIT).unwrap().is_err());
    }

    #[test]
    fn a_missing_program_or_an_empty_command_is_an_error() {
        let scratch = Scratch::new("missing");
        let missing = ChildPlugin::spawn(
            "x",
            &["yui-no-such-program-xyz".to_string()],
            &scratch.0,
            &scratch.log(),
            Arc::new(Ping),
        );
        assert!(missing.err().expect("fails").contains("cannot start"));

        let empty = ChildPlugin::spawn("x", &[], &scratch.0, &scratch.log(), Arc::new(Ping));
        assert!(empty.err().expect("fails").contains("empty"));
    }

    #[test]
    fn a_relative_program_with_a_directory_is_resolved_from_the_plugin_folder() {
        let dir = Path::new("/plugins/sample");
        assert_eq!(resolve_program(dir, "python3"), Path::new("python3"));
        assert_eq!(
            resolve_program(dir, "/usr/bin/env"),
            Path::new("/usr/bin/env")
        );
        assert_eq!(
            resolve_program(dir, "bin/run"),
            Path::new("/plugins/sample/bin/run")
        );
        assert_eq!(
            resolve_program(dir, "./run"),
            Path::new("/plugins/sample/./run")
        );
    }

    #[test]
    fn find_example_executable_extracts_matching_artifact_path() {
        let out = [
            r#"{"reason":"compiler-message","message":{}}"#,
            r#"{"reason":"compiler-artifact","target":{"name":"other","kind":["example"]},"executable":"/tmp/other"}"#,
            r#"{"reason":"compiler-artifact","target":{"name":"yui_test_plugin","kind":["lib"]},"executable":null}"#,
            r#"{"reason":"compiler-artifact","target":{"name":"yui_test_plugin","kind":["example"]},"executable":null}"#,
            r#"{"reason":"compiler-artifact","target":{"name":"yui_test_plugin","kind":["example"]},"executable":"/tmp/target/debug/examples/yui_test_plugin"}"#,
        ]
        .join("\n");
        assert_eq!(
            find_example_executable(&out, "yui_test_plugin").as_deref(),
            Some("/tmp/target/debug/examples/yui_test_plugin")
        );
    }

    #[test]
    fn find_example_executable_skips_null_and_unescapes_path() {
        let only_null = r#"{"reason":"compiler-artifact","target":{"name":"yui_test_plugin","kind":["example"]},"executable":null}"#;
        assert_eq!(find_example_executable(only_null, "yui_test_plugin"), None);

        let escaped = r#"{"reason":"compiler-artifact","target":{"name":"yui_test_plugin","kind":["example"]},"executable":"C:\\work\\yui \"test\"\\yui_test_plugin.exe"}"#;
        assert_eq!(
            find_example_executable(escaped, "yui_test_plugin").as_deref(),
            Some(r#"C:\work\yui "test"\yui_test_plugin.exe"#)
        );
    }
}
