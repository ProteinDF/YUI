//! ログファイルの tail -f 風ファイル監視および差分行ストリーミングモジュール
//!
//! architecture.md 13.3節に基づき、`notify` クレートによるファイル変更検知と
//! バイトオフセット管理による差分行抽出を提供します。

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::mpsc;
use yui_core::log_tail::LogFileTailer;

/// クライアントへ送信するログストリームメッセージ
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum LogStreamMessage {
    /// 接続成功およびファイル存在状態
    Connected { path: String, file_exists: bool },
    /// 新規追記された行リスト（差分のみ）
    Lines(Vec<String>),
    /// ファイル未作成による待機状態
    Waiting { path: String },
    /// エラー通知
    Error(String),
}

type WatchReceiver = mpsc::Receiver<notify::Result<notify::Event>>;

/// ファイルの変更・作成だけを伝える watcher を作る。
fn change_watcher() -> notify::Result<(RecommendedWatcher, WatchReceiver)> {
    let (notify_tx, notify_rx) = mpsc::channel(100);
    let watcher = RecommendedWatcher::new(
        move |res: notify::Result<notify::Event>| {
            // Linux の inotify はファイルを開くだけでもイベントを出すため、
            // 読むだけのアクセスは捨てて read_new_lines() の自己ループを防ぐ。
            if res.as_ref().is_ok_and(|event| event.kind.is_access()) {
                return;
            }
            let _ = notify_tx.blocking_send(res);
        },
        notify::Config::default().with_poll_interval(Duration::from_millis(200)),
    )?;
    Ok((watcher, notify_rx))
}

/// バックグラウンドタスクでファイル変更を監視し、非同期チャンネルへ `LogStreamMessage` を配信する
pub fn spawn_log_stream(
    path: PathBuf,
    initial_tail_lines: usize,
) -> mpsc::Receiver<LogStreamMessage> {
    let (tx, rx) = mpsc::channel(100);

    tokio::spawn(async move {
        let mut tailer = LogFileTailer::new(path.clone(), initial_tail_lines);

        // 初期読み出し
        match tailer.read_initial() {
            Ok((true, lines)) => {
                let _ = tx
                    .send(LogStreamMessage::Connected {
                        path: path.to_string_lossy().to_string(),
                        file_exists: true,
                    })
                    .await;
                if !lines.is_empty() {
                    let _ = tx.send(LogStreamMessage::Lines(lines)).await;
                }
            }
            Ok((false, _)) => {
                let _ = tx
                    .send(LogStreamMessage::Waiting {
                        path: path.to_string_lossy().to_string(),
                    })
                    .await;
            }
            Err(e) => {
                let _ = tx
                    .send(LogStreamMessage::Error(format!("Failed to open file: {e}")))
                    .await;
                return;
            }
        }

        // notify によるファイル・ディレクトリ監視のセットアップ
        let (mut watcher, mut notify_rx) = match change_watcher() {
            Ok(pair) => pair,
            Err(e) => {
                let _ = tx
                    .send(LogStreamMessage::Error(format!(
                        "Failed to initialize file watcher: {e}"
                    )))
                    .await;
                return;
            }
        };

        // 監視対象パスまたは親ディレクトリを登録
        let watch_target = if path.exists() {
            path.clone()
        } else {
            path.parent()
                .unwrap_or_else(|| Path::new("."))
                .to_path_buf()
        };

        let _ = watcher.watch(&watch_target, RecursiveMode::NonRecursive);

        // 監視ループ（非同期イベント駆動 + フォールバック定期ポーリング）
        let mut interval = tokio::time::interval(Duration::from_millis(300));

        loop {
            tokio::select! {
                _ = interval.tick() => {
                    // 定期ポーリングによる検知（ファイル未存在から作成された場合や安全弁）
                    if tailer.path().exists() {
                        match tailer.read_new_lines() {
                            Ok(lines) => {
                                if !lines.is_empty() && tx.send(LogStreamMessage::Lines(lines)).await.is_err() {
                                    break;
                                }
                            }
                            Err(e) => {
                                let _ = tx.send(LogStreamMessage::Error(e.to_string())).await;
                                break;
                            }
                        }
                    }
                }
                Some(_event) = notify_rx.recv() => {
                    // notify からのファイル更新・作成通知
                    if tailer.path().exists() {
                        match tailer.read_new_lines() {
                            Ok(lines) => {
                                if !lines.is_empty() && tx.send(LogStreamMessage::Lines(lines)).await.is_err() {
                                    break;
                                }
                            }
                            Err(e) => {
                                let _ = tx.send(LogStreamMessage::Error(e.to_string())).await;
                                break;
                            }
                        }
                    }
                }
            }

            if tx.is_closed() {
                break;
            }
        }
    });

    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[tokio::test]
    async fn test_spawn_log_stream_streaming() {
        let temp_dir = tempfile::tempdir().unwrap();
        let log_file = temp_dir.path().join("stream.log");

        // 初期ファイル作成
        {
            let mut f = std::fs::File::create(&log_file).unwrap();
            writeln!(f, "Init line 1").unwrap();
        }

        let mut rx = spawn_log_stream(log_file.clone(), 10);

        // 最初のメッセージは Connected
        let msg1 = rx.recv().await.expect("Expected connected message");
        match msg1 {
            LogStreamMessage::Connected { file_exists, .. } => {
                assert!(file_exists);
            }
            other => panic!("Unexpected message: {:?}", other),
        }

        // 初期行の受信
        let msg2 = rx.recv().await.expect("Expected initial lines");
        match msg2 {
            LogStreamMessage::Lines(lines) => {
                assert_eq!(lines, vec!["Init line 1".to_string()]);
            }
            other => panic!("Unexpected message: {:?}", other),
        }

        // 追記テスト
        {
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .open(&log_file)
                .unwrap();
            writeln!(f, "Append line 2").unwrap();
            writeln!(f, "Append line 3").unwrap();
        }

        // ストリームから受信
        let msg3 = rx.recv().await.expect("Expected appended lines");
        match msg3 {
            LogStreamMessage::Lines(lines) => {
                assert_eq!(lines, vec!["Append line 2", "Append line 3"]);
            }
            other => panic!("Unexpected message: {:?}", other),
        }
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn test_change_watcher_ignores_read_only_access() {
        let temp_dir = tempfile::tempdir().unwrap();
        let log_file = temp_dir.path().join("access.log");
        std::fs::write(&log_file, "initial line\n").unwrap();

        let (mut watcher, mut rx) = change_watcher().unwrap();
        watcher
            .watch(&log_file, RecursiveMode::NonRecursive)
            .unwrap();

        for _ in 0..5 {
            let text = std::fs::read_to_string(&log_file).unwrap();
            assert_eq!(text, "initial line\n");
        }

        let quiet = tokio::time::timeout(Duration::from_millis(500), rx.recv()).await;
        assert!(
            quiet.is_err(),
            "Read-only open/read must not emit events: {quiet:?}"
        );

        {
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .open(&log_file)
                .unwrap();
            writeln!(f, "appended line").unwrap();
        }

        let received = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await;
        let event = received
            .expect("Timed out waiting for write event")
            .expect("Watcher channel closed")
            .expect("Watcher error");
        assert!(!event.kind.is_access());
    }
}
