use crate::Message;
use crate::log_viewer;
use crate::terminal_pane;

#[allow(unused_imports)]
use iced::futures::{SinkExt, StreamExt};

/// 秘密（`Authorization: Bearer`）を付けて、WebSocket に接続する（URL には秘密を入れない）
async fn connect_authenticated(
    url: &str,
) -> Result<
    (
        tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
        tokio_tungstenite::tungstenite::handshake::client::Response,
    ),
    tokio_tungstenite::tungstenite::Error,
> {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let mut request = url.into_client_request()?;
    if let Some(auth) = crate::backend_auth::bearer()
        && let Ok(value) = auth.parse()
    {
        request.headers_mut().insert(
            tokio_tungstenite::tungstenite::http::header::AUTHORIZATION,
            value,
        );
    }
    tokio_tungstenite::connect_async(request).await
}

/// バックグラウンドの非同期WebSocket接続ストリーム（iced::Subscription）
pub(crate) fn collab_subscription(url: String) -> iced::Subscription<Message> {
    iced::Subscription::run_with(url, connect_collab_stream)
}

#[allow(clippy::ptr_arg)]
fn connect_collab_stream(url: &String) -> iced::futures::stream::BoxStream<'static, Message> {
    let url = url.clone();
    iced::stream::channel(
        100,
        |mut output: iced::futures::channel::mpsc::Sender<Message>| async move {
            use futures_util::SinkExt;
            use tokio_tungstenite::tungstenite::Message as WsMessage;
            use yui_core::packing::unpack_collab_packet;

            let Ok((ws_stream, _)) = connect_authenticated(&url).await else {
                let _ = output.send(Message::CollabDisconnected).await;
                return;
            };

            let _ = output.send(Message::CollabConnected).await;
            let (_write, mut read) = ws_stream.split();

            while let Some(Ok(msg)) = read.next().await {
                match msg {
                    WsMessage::Binary(bin) => {
                        if let Ok((_header, delta)) = unpack_collab_packet(&bin)
                            && output
                                .send(Message::CollabDeltaReceived(delta))
                                .await
                                .is_err()
                        {
                            break;
                        }
                    }
                    WsMessage::Close(_) => {
                        break;
                    }
                    _ => {}
                }
            }

            let _ = output.send(Message::CollabDisconnected).await;
        },
    )
    .boxed()
}

/// バックグラウンドのログファイル監視 WebSocket 接続ストリーム
pub(crate) fn log_stream_subscription(
    url: String,
) -> iced::Subscription<log_viewer::LogViewerMessage> {
    iced::Subscription::run_with(url, connect_log_stream)
}

/// ローカルのログファイル（`plugin.log`）が最初に読む末尾の行数（backend の既定と同じ）
const LOCAL_LOG_INITIAL_LINES: usize = 100;
/// ローカルのログファイルをポーリングする間隔
const LOCAL_LOG_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(300);

/// ローカルのログファイルを直接追う購読（backend を通さない）
pub(crate) fn local_log_subscription(
    path: std::path::PathBuf,
    generation: u64,
) -> iced::Subscription<log_viewer::LogViewerMessage> {
    iced::Subscription::run_with((path, generation), connect_local_log_stream)
}

fn connect_local_log_stream(
    target: &(std::path::PathBuf, u64),
) -> iced::futures::stream::BoxStream<'static, log_viewer::LogViewerMessage> {
    let path = target.0.clone();
    iced::stream::channel(
        100,
        move |mut output: iced::futures::channel::mpsc::Sender<
            log_viewer::LogViewerMessage,
        >| async move {
            stream_local_log_file(
                path,
                LOCAL_LOG_INITIAL_LINES,
                LOCAL_LOG_POLL_INTERVAL,
                &mut output,
            )
            .await;
        },
    )
    .boxed()
}

/// ローカルのログファイルを `LogFileTailer` で定期的に読み、`LogViewerMessage` を送る。
/// 読み取りエラーのときは `Error` だけを送って終える（`ConnectionClosed` で表示を上書きしない）。
async fn stream_local_log_file(
    path: std::path::PathBuf,
    initial_tail_lines: usize,
    poll_interval: std::time::Duration,
    output: &mut iced::futures::channel::mpsc::Sender<log_viewer::LogViewerMessage>,
) {
    use futures_util::SinkExt;
    use yui_core::log_tail::LogFileTailer;

    let path_display = path.display().to_string();
    let mut tailer = LogFileTailer::new(path, initial_tail_lines);

    match tailer.read_initial() {
        Ok((true, lines)) => {
            if output
                .send(log_viewer::LogViewerMessage::StreamMessageReceived(
                    log_viewer::LogStreamMessage::Connected {
                        path: path_display,
                        file_exists: true,
                    },
                ))
                .await
                .is_err()
            {
                return;
            }
            if !lines.is_empty()
                && output
                    .send(log_viewer::LogViewerMessage::StreamMessageReceived(
                        log_viewer::LogStreamMessage::Lines(lines),
                    ))
                    .await
                    .is_err()
            {
                return;
            }
        }
        Ok((false, _)) => {
            if output
                .send(log_viewer::LogViewerMessage::StreamMessageReceived(
                    log_viewer::LogStreamMessage::Waiting { path: path_display },
                ))
                .await
                .is_err()
            {
                return;
            }
        }
        Err(e) => {
            let _ = output
                .send(log_viewer::LogViewerMessage::StreamMessageReceived(
                    log_viewer::LogStreamMessage::Error(format!("Failed to open file: {e}")),
                ))
                .await;
            return;
        }
    }

    let mut interval = tokio::time::interval(poll_interval);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // 作成直後の即時 tick を消費し、次は poll_interval 後に読む
    interval.tick().await;

    loop {
        interval.tick().await;
        if output.is_closed() {
            break;
        }
        match tailer.read_new_lines() {
            Ok(lines) => {
                if !lines.is_empty()
                    && output
                        .send(log_viewer::LogViewerMessage::StreamMessageReceived(
                            log_viewer::LogStreamMessage::Lines(lines),
                        ))
                        .await
                        .is_err()
                {
                    break;
                }
            }
            Err(e) => {
                let _ = output
                    .send(log_viewer::LogViewerMessage::StreamMessageReceived(
                        log_viewer::LogStreamMessage::Error(e.to_string()),
                    ))
                    .await;
                break;
            }
        }
    }
}

#[allow(clippy::ptr_arg)]
fn connect_log_stream(
    url: &String,
) -> iced::futures::stream::BoxStream<'static, log_viewer::LogViewerMessage> {
    let url = url.clone();
    iced::stream::channel(
        100,
        |mut output: iced::futures::channel::mpsc::Sender<log_viewer::LogViewerMessage>| async move {
            use futures_util::SinkExt;
            use tokio_tungstenite::tungstenite::Message as WsMessage;

            let Ok((ws_stream, _)) = connect_authenticated(&url).await else {
                let _ = output
                    .send(log_viewer::LogViewerMessage::StreamMessageReceived(
                        log_viewer::LogStreamMessage::Error(format!(
                            "Failed to connect to log stream at {url}"
                        )),
                    ))
                    .await;
                let _ = output
                    .send(log_viewer::LogViewerMessage::ConnectionClosed)
                    .await;
                return;
            };

            let (_write, mut read) = ws_stream.split();

            while let Some(Ok(msg)) = read.next().await {
                match msg {
                    WsMessage::Text(text) => {
                        if let Ok(stream_msg) =
                            serde_json::from_str::<log_viewer::LogStreamMessage>(&text)
                            && output
                                .send(log_viewer::LogViewerMessage::StreamMessageReceived(
                                    stream_msg,
                                ))
                                .await
                                .is_err()
                        {
                            break;
                        }
                    }
                    WsMessage::Close(_) => {
                        break;
                    }
                    _ => {}
                }
            }

            let _ = output
                .send(log_viewer::LogViewerMessage::ConnectionClosed)
                .await;
        },
    )
    .boxed()
}

/// バックグラウンドのターミナル PTY WebSocket 接続ストリーム
pub(crate) fn terminal_stream_subscription(
    url: String,
) -> iced::Subscription<terminal_pane::TerminalPaneMessage> {
    iced::Subscription::run_with(url, connect_terminal_stream)
}

#[allow(clippy::ptr_arg)]
fn connect_terminal_stream(
    url: &String,
) -> iced::futures::stream::BoxStream<'static, terminal_pane::TerminalPaneMessage> {
    let url = url.clone();
    iced::stream::channel(
        100,
        |mut output: iced::futures::channel::mpsc::Sender<terminal_pane::TerminalPaneMessage>| async move {
            use futures_util::SinkExt;
            use tokio_tungstenite::tungstenite::Message as WsMessage;

            let Ok((ws_stream, _)) = connect_authenticated(&url).await else {
                let _ = output
                    .send(terminal_pane::TerminalPaneMessage::Error(format!(
                        "Failed to connect to terminal session at {url}"
                    )))
                    .await;
                let _ = output
                    .send(terminal_pane::TerminalPaneMessage::Disconnected)
                    .await;
                return;
            };

            let _ = output.send(terminal_pane::TerminalPaneMessage::Connected).await;
            let (mut write, mut read) = ws_stream.split();

            // クライアント側からの入力送信用チャネル
            let (input_tx, mut input_rx) =
                tokio::sync::mpsc::unbounded_channel::<terminal_pane::TerminalOut>();
            let _ = output
                .send(terminal_pane::TerminalPaneMessage::ChannelReady(input_tx))
                .await;

            // 送信タスク
            let write_task = tokio::spawn(async move {
                while let Some(out) = input_rx.recv().await {
                    let msg = match out {
                        terminal_pane::TerminalOut::Input(bytes) => WsMessage::Binary(bytes.into()),
                        terminal_pane::TerminalOut::Resize { rows, cols } => {
                            WsMessage::Text(terminal_pane::TerminalOut::resize_json(rows, cols).into())
                        }
                    };
                    if write.send(msg).await.is_err() {
                        break;
                    }
                }
            });

            // 受信ループ（PTY 出力バイト列）
            while let Some(Ok(msg)) = read.next().await {
                match msg {
                    WsMessage::Binary(bin) => {
                        if output
                            .send(terminal_pane::TerminalPaneMessage::PtyOutputReceived(
                                bin.to_vec(),
                            ))
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                    WsMessage::Text(text) => {
                        if output
                            .send(terminal_pane::TerminalPaneMessage::PtyOutputReceived(
                                text.as_bytes().to_vec(),
                            ))
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                    WsMessage::Close(_) => {
                        break;
                    }
                    _ => {}
                }
            }

            write_task.abort();
            let _ = output
                .send(terminal_pane::TerminalPaneMessage::Disconnected)
                .await;
        },
    )
    .boxed()
}

// =============================================================================

/// 同じマシンのシェル（standalone の端末）の購読。backend を使わず、`yui-pty` で PTY を開く。
pub(crate) fn local_terminal_subscription(
    rows: u16,
    cols: u16,
) -> iced::Subscription<terminal_pane::TerminalPaneMessage> {
    iced::Subscription::run_with((rows, cols), connect_local_terminal)
}

#[allow(clippy::ptr_arg)]
fn connect_local_terminal(
    size: &(u16, u16),
) -> iced::futures::stream::BoxStream<'static, terminal_pane::TerminalPaneMessage> {
    let (rows, cols) = *size;
    iced::stream::channel(
        100,
        move |mut output: iced::futures::channel::mpsc::Sender<
            terminal_pane::TerminalPaneMessage,
        >| async move {
            use futures_util::SinkExt;

            let mut session = match yui_pty::spawn_pty_session(rows, cols) {
                Ok(session) => session,
                Err(e) => {
                    let _ = output
                        .send(terminal_pane::TerminalPaneMessage::Error(format!(
                            "Failed to start the local shell: {e}"
                        )))
                        .await;
                    let _ = output
                        .send(terminal_pane::TerminalPaneMessage::Disconnected)
                        .await;
                    return;
                }
            };

            let _ = output
                .send(terminal_pane::TerminalPaneMessage::Connected)
                .await;

            // クライアント側からの入力（キー、大きさ）を、PTY の指示に変えて送る
            let (input_tx, mut input_rx) =
                tokio::sync::mpsc::unbounded_channel::<terminal_pane::TerminalOut>();
            let _ = output
                .send(terminal_pane::TerminalPaneMessage::ChannelReady(input_tx))
                .await;
            let pty_input = session.input_tx.clone();
            let write_task = tokio::spawn(async move {
                while let Some(out) = input_rx.recv().await {
                    if pty_input.send(terminal_pane_to_pty(out)).await.is_err() {
                        break;
                    }
                }
            });

            // PTY の出力を、端末の画面へ流す
            while let Some(bytes) = session.output_rx.recv().await {
                if output
                    .send(terminal_pane::TerminalPaneMessage::PtyOutputReceived(bytes))
                    .await
                    .is_err()
                {
                    break;
                }
            }

            write_task.abort();
            let _ = output
                .send(terminal_pane::TerminalPaneMessage::Disconnected)
                .await;
        },
    )
    .boxed()
}

/// 端末の画面からの送信（`TerminalOut`）を、PTY への指示（`TerminalCommand`）に変える
fn terminal_pane_to_pty(out: terminal_pane::TerminalOut) -> yui_pty::TerminalCommand {
    match out {
        terminal_pane::TerminalOut::Input(bytes) => yui_pty::TerminalCommand::Input(bytes),
        terminal_pane::TerminalOut::Resize { rows, cols } => {
            yui_pty::TerminalCommand::Resize { rows, cols }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{stream_local_log_file, terminal_pane_to_pty};
    use crate::log_viewer::{LogStreamMessage, LogViewerMessage};
    use crate::terminal_pane::TerminalOut;
    use iced::futures::StreamExt;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let name = format!("yui-local-log-{tag}-{}-{nanos}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn recv_stream_msg(
        rx: &mut iced::futures::channel::mpsc::Receiver<LogViewerMessage>,
    ) -> LogStreamMessage {
        let msg = tokio::time::timeout(Duration::from_secs(3), rx.next())
            .await
            .expect("timed out waiting for local log message")
            .expect("local log stream closed unexpectedly");
        match msg {
            LogViewerMessage::StreamMessageReceived(s) => s,
            other => panic!("unexpected LogViewerMessage: {other:?}"),
        }
    }

    #[test]
    fn test_terminal_out_becomes_the_pty_command() {
        assert!(matches!(
            terminal_pane_to_pty(TerminalOut::Input(b"ls\r".to_vec())),
            yui_pty::TerminalCommand::Input(bytes) if bytes == b"ls\r"
        ));
        assert!(matches!(
            terminal_pane_to_pty(TerminalOut::Resize {
                rows: 30,
                cols: 100
            }),
            yui_pty::TerminalCommand::Resize {
                rows: 30,
                cols: 100
            }
        ));
    }

    #[test]
    fn test_local_log_waits_for_missing_file_then_reads_without_creating_folders() {
        let temp = TempDir::new("missing");
        let missing_subdir = temp.path().join("plugins");
        let log_path = missing_subdir.join("plugin.log");

        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        rt.block_on(async {
            let (mut tx, mut rx) = iced::futures::channel::mpsc::channel(32);
            let watched = log_path.clone();
            let handle = tokio::spawn(async move {
                stream_local_log_file(watched, 100, Duration::from_millis(20), &mut tx).await;
            });

            // 1. ファイルが無いときは Waiting が届き、フォルダーもファイルも作られない
            let first = recv_stream_msg(&mut rx).await;
            assert!(
                matches!(first, LogStreamMessage::Waiting { .. }),
                "{first:?}"
            );
            assert!(!missing_subdir.exists());

            // 2. あとからフォルダーとファイルを作ると、書いた行が届く
            std::fs::create_dir_all(&missing_subdir).unwrap();
            {
                let mut f = std::fs::File::create(&log_path).unwrap();
                writeln!(f, "hello-yui 0.1.0: loaded").unwrap();
            }
            let second = recv_stream_msg(&mut rx).await;
            assert_eq!(
                second,
                LogStreamMessage::Lines(vec!["hello-yui 0.1.0: loaded".to_string()])
            );

            drop(rx);
            let _ = tokio::time::timeout(Duration::from_secs(1), handle).await;
        });
    }

    #[test]
    fn test_local_log_reads_tail_of_existing_file_and_streams_appends() {
        let temp = TempDir::new("existing");
        let log_path = temp.path().join("plugin.log");
        {
            let mut f = std::fs::File::create(&log_path).unwrap();
            for i in 1..=5 {
                writeln!(f, "line {i}").unwrap();
            }
        }

        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        rt.block_on(async {
            let (mut tx, mut rx) = iced::futures::channel::mpsc::channel(32);
            let watched = log_path.clone();
            let handle = tokio::spawn(async move {
                stream_local_log_file(watched, 3, Duration::from_millis(20), &mut tx).await;
            });

            // 1. Connected → 既存ファイルの末尾 3 行が届く
            let first = recv_stream_msg(&mut rx).await;
            assert_eq!(
                first,
                LogStreamMessage::Connected {
                    path: log_path.display().to_string(),
                    file_exists: true,
                }
            );
            let second = recv_stream_msg(&mut rx).await;
            assert_eq!(
                second,
                LogStreamMessage::Lines(vec![
                    "line 3".to_string(),
                    "line 4".to_string(),
                    "line 5".to_string(),
                ])
            );

            // 2. 追記した行が届く
            {
                let mut f = std::fs::OpenOptions::new()
                    .append(true)
                    .open(&log_path)
                    .unwrap();
                writeln!(f, "line 6").unwrap();
                writeln!(f, "line 7").unwrap();
            }
            let third = recv_stream_msg(&mut rx).await;
            assert_eq!(
                third,
                LogStreamMessage::Lines(vec!["line 6".to_string(), "line 7".to_string()])
            );

            drop(rx);
            let _ = tokio::time::timeout(Duration::from_secs(1), handle).await;
        });
    }
}
