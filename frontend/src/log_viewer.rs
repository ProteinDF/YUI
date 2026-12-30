//! ログビューワー UI および状態管理モジュール
//!
//! architecture.md 13.3節・13.4節に基づき、tail -f 風の自動スクロール、
//! リングバッファ（上限行数）、部分文字列フィルタリング、ファイル監視接続を提供します。

use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Element, Fill, Length};
use serde::{Deserialize, Serialize};

/// ログストリーミングメッセージ（backend と共通仕様）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum LogStreamMessage {
    Connected { path: String, file_exists: bool },
    Lines(Vec<String>),
    Waiting { path: String },
    Error(String),
}

/// ログビューワーの UI メッセージ
#[derive(Debug, Clone)]
pub enum LogViewerMessage {
    PathInputChanged(String),
    ConnectPressed,
    DisconnectPressed,
    FilterChanged(String),
    ToggleAutoScroll,
    ClearPressed,
    StreamMessageReceived(LogStreamMessage),
    ConnectionClosed,
}

/// クライアント側で保持する最大行数
pub const DEFAULT_MAX_LOG_LINES: usize = 5000;

/// ログビューワーの状態
#[derive(Debug, Clone)]
pub struct LogViewerState {
    pub lines: Vec<String>,
    pub max_lines: usize,
    pub filter: String,
    pub auto_scroll: bool,
    pub path_input: String,
    pub active_log_path: Option<String>,
    pub status_text: String,
    /// 最後に `open_local` で開いたローカルファイルのパス（Disconnect → Connect の再接続判定に使う）
    #[cfg(not(target_arch = "wasm32"))]
    local_log_path: Option<std::path::PathBuf>,
    /// 直近の接続（切断後も含む）がローカルの経路か
    #[cfg(not(target_arch = "wasm32"))]
    local_source: bool,
    /// ローカルの購読を作り直すための世代番号（開き直すたびに増える）
    #[cfg(not(target_arch = "wasm32"))]
    local_generation: u64,
}

impl Default for LogViewerState {
    fn default() -> Self {
        Self {
            lines: Vec::new(),
            max_lines: DEFAULT_MAX_LOG_LINES,
            filter: String::new(),
            auto_scroll: true,
            path_input: String::from("job.log"),
            active_log_path: None,
            status_text: String::from("Idle (enter log file path and click Connect)"),
            #[cfg(not(target_arch = "wasm32"))]
            local_log_path: None,
            #[cfg(not(target_arch = "wasm32"))]
            local_source: false,
            #[cfg(not(target_arch = "wasm32"))]
            local_generation: 0,
        }
    }
}

impl LogViewerState {
    pub fn new() -> Self {
        Self::default()
    }

    /// ローカルのログファイルを開く（ネイティブ版のみ）。
    /// 表示中の行を消して接続中の状態にし、同じファイルを開き直したときも末尾から読み直せるよう世代を進める。
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_local(&mut self, path: std::path::PathBuf) {
        let display = path.display().to_string();
        self.clear();
        self.status_text = format!("Connecting to '{}'...", display);
        self.path_input = display.clone();
        self.active_log_path = Some(display);
        self.local_log_path = Some(path);
        self.local_source = true;
        self.local_generation = self.local_generation.wrapping_add(1);
    }

    /// いまローカルのファイルを購読中なら、そのパスと世代番号を返す。
    #[cfg(not(target_arch = "wasm32"))]
    pub fn active_local_target(&self) -> Option<(std::path::PathBuf, u64)> {
        if self.active_log_path.is_some() && self.local_source {
            self.local_log_path
                .as_ref()
                .map(|p| (p.clone(), self.local_generation))
        } else {
            None
        }
    }

    /// 行をリングバッファに追加し、上限を超えた古い行を破棄する
    pub fn push_lines(&mut self, new_lines: Vec<String>) {
        if new_lines.is_empty() {
            return;
        }

        self.lines.extend(new_lines);
        if self.lines.len() > self.max_lines {
            let overflow = self.lines.len() - self.max_lines;
            self.lines.drain(0..overflow);
        }
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }

    /// フィルタ文字列に一致する行のイテレータ
    pub fn filtered_lines(&self) -> impl Iterator<Item = (usize, &str)> {
        let filter = self.filter.trim();
        self.lines
            .iter()
            .enumerate()
            .filter(move |(_idx, line)| {
                if filter.is_empty() {
                    true
                } else {
                    line.contains(filter)
                }
            })
            .map(|(idx, line)| (idx, line.as_str()))
    }

    /// WebSocket メッセージを受信して状態を更新
    pub fn handle_message(&mut self, message: LogViewerMessage) {
        match message {
            LogViewerMessage::PathInputChanged(p) => {
                self.path_input = p;
            }
            LogViewerMessage::ConnectPressed => {
                let trimmed = self.path_input.trim().to_string();
                if !trimmed.is_empty() {
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Some(local_path) = self
                        .local_log_path
                        .as_ref()
                        .filter(|p| p.display().to_string() == trimmed)
                        .cloned()
                    {
                        self.open_local(local_path);
                        return;
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    if self.local_source {
                        self.clear();
                        self.local_source = false;
                    }
                    self.status_text = format!("Connecting to '{}'...", trimmed);
                    self.active_log_path = Some(trimmed);
                }
            }
            LogViewerMessage::DisconnectPressed => {
                self.active_log_path = None;
                self.status_text = String::from("Disconnected");
            }
            LogViewerMessage::FilterChanged(f) => {
                self.filter = f;
            }
            LogViewerMessage::ToggleAutoScroll => {
                self.auto_scroll = !self.auto_scroll;
            }
            LogViewerMessage::ClearPressed => {
                self.clear();
            }
            LogViewerMessage::StreamMessageReceived(stream_msg) => match stream_msg {
                LogStreamMessage::Connected { path, file_exists } => {
                    self.status_text = if file_exists {
                        format!("Connected: watching '{}'", path)
                    } else {
                        format!("Watching '{}' (waiting for file creation)", path)
                    };
                }
                LogStreamMessage::Waiting { path } => {
                    self.status_text = format!("Waiting for '{}' to be created...", path);
                }
                LogStreamMessage::Lines(lines) => {
                    self.push_lines(lines);
                    if let Some(ref path) = self.active_log_path {
                        self.status_text =
                            format!("Watching '{}' ({} lines in buffer)", path, self.lines.len());
                    }
                }
                LogStreamMessage::Error(err) => {
                    self.status_text = format!("Error: {}", err);
                }
            },
            LogViewerMessage::ConnectionClosed => {
                self.status_text = String::from("Stream closed / Disconnected");
            }
        }
    }

    /// ログビューワー UI の描画
    pub fn view<'a>(&'a self) -> Element<'a, LogViewerMessage> {
        // ツールバー
        let is_connected = self.active_log_path.is_some();
        let connect_button = if is_connected {
            button(text("Disconnect").size(12))
                .padding([3, 10])
                .style(crate::ui_style::secondary_button)
                .on_press(LogViewerMessage::DisconnectPressed)
        } else {
            button(text("Connect").size(12))
                .padding([3, 10])
                .style(crate::ui_style::secondary_button)
                .on_press(LogViewerMessage::ConnectPressed)
        };

        let auto_scroll_label = if self.auto_scroll {
            "Auto Scroll: ON"
        } else {
            "Auto Scroll: OFF"
        };

        let toolbar = row![
            text("Path:")
                .size(12)
                .color(crate::ui_style::palette().text_subtle),
            text_input("e.g. job.log", &self.path_input)
                .on_input(LogViewerMessage::PathInputChanged)
                .size(12)
                .width(Length::Fixed(200.0)),
            connect_button,
            text("Filter:")
                .size(12)
                .color(crate::ui_style::palette().text_subtle),
            text_input("Search/filter lines...", &self.filter)
                .on_input(LogViewerMessage::FilterChanged)
                .size(12)
                .width(Length::Fixed(180.0)),
            button(text(auto_scroll_label).size(12))
                .padding([3, 10])
                .style(crate::ui_style::secondary_button)
                .on_press(LogViewerMessage::ToggleAutoScroll),
            button(text("Clear").size(12))
                .padding([3, 10])
                .style(crate::ui_style::secondary_button)
                .on_press(LogViewerMessage::ClearPressed),
            text(&self.status_text)
                .size(12)
                .color(crate::ui_style::palette().text_subtle),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center);

        // ログテキスト表示
        let mut log_column = column![].spacing(2);
        for (_idx, line) in self.filtered_lines() {
            log_column = log_column.push(text(line.to_string()).size(12));
        }

        let log_content = container(log_column).width(Fill).padding(6);

        let scroll_view = scrollable(log_content).width(Fill).height(Fill);

        column![container(toolbar).padding([6, 8]), scroll_view]
            .spacing(2)
            .width(Fill)
            .height(Fill)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ring_buffer_capacity() {
        let mut viewer = LogViewerState::new();
        viewer.max_lines = 5;

        let initial_lines = vec![
            "line 1".to_string(),
            "line 2".to_string(),
            "line 3".to_string(),
        ];
        viewer.push_lines(initial_lines);
        assert_eq!(viewer.lines.len(), 3);
        assert_eq!(viewer.lines[0], "line 1");

        // 追加行で上限を超過
        let more_lines = vec![
            "line 4".to_string(),
            "line 5".to_string(),
            "line 6".to_string(),
            "line 7".to_string(),
        ];
        viewer.push_lines(more_lines);
        assert_eq!(viewer.lines.len(), 5);
        // line 1, 2 が破棄され、line 3〜7 が残る
        assert_eq!(viewer.lines[0], "line 3");
        assert_eq!(viewer.lines[4], "line 7");
    }

    #[test]
    fn test_filtered_lines() {
        let mut viewer = LogViewerState::new();
        viewer.push_lines(vec![
            "INFO: Starting job".to_string(),
            "DEBUG: Iteration 1 norm=0.45".to_string(),
            "WARN: High gradient".to_string(),
            "DEBUG: Iteration 2 norm=0.12".to_string(),
            "INFO: Completed".to_string(),
        ]);

        // 1. フィルタなし
        let all: Vec<&str> = viewer.filtered_lines().map(|(_, l)| l).collect();
        assert_eq!(all.len(), 5);

        // 2. 部分一致フィルタ
        viewer.filter = "DEBUG".to_string();
        let debugs: Vec<&str> = viewer.filtered_lines().map(|(_, l)| l).collect();
        assert_eq!(debugs.len(), 2);
        assert_eq!(debugs[0], "DEBUG: Iteration 1 norm=0.45");
        assert_eq!(debugs[1], "DEBUG: Iteration 2 norm=0.12");

        // 3. 該当なし
        viewer.filter = "ERROR".to_string();
        let empty: Vec<&str> = viewer.filtered_lines().map(|(_, l)| l).collect();
        assert!(empty.is_empty());
    }

    #[test]
    fn test_handle_stream_message() {
        let mut viewer = LogViewerState::new();
        viewer.handle_message(LogViewerMessage::StreamMessageReceived(
            LogStreamMessage::Connected {
                path: "test.log".to_string(),
                file_exists: true,
            },
        ));
        assert!(viewer.status_text.contains("test.log"));

        viewer.handle_message(LogViewerMessage::StreamMessageReceived(
            LogStreamMessage::Lines(vec!["Test line 1".to_string()]),
        ));
        assert_eq!(viewer.lines.len(), 1);
        assert_eq!(viewer.lines[0], "Test line 1");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn test_local_open_reopen_disconnect_reconnect_and_switch_to_backend() {
        use std::path::PathBuf;

        let mut viewer = LogViewerState::new();
        viewer.push_lines(vec!["old backend line".to_string()]);
        let plugin_log = PathBuf::from("/tmp/yui-test-config/plugins/plugin.log");
        let plugin_log_str = plugin_log.display().to_string();

        // 1. open_local で既存の行が消えてローカル接続になる
        viewer.open_local(plugin_log.clone());
        assert!(viewer.lines.is_empty());
        assert_eq!(viewer.path_input, plugin_log_str);
        assert_eq!(
            viewer.active_log_path.as_deref(),
            Some(plugin_log_str.as_str())
        );
        assert_eq!(viewer.active_local_target(), Some((plugin_log.clone(), 1)));

        // 2. 同じファイルを開き直すと、行が消えて世代が増える
        viewer.push_lines(vec!["plugin line 1".to_string()]);
        viewer.open_local(plugin_log.clone());
        assert!(viewer.lines.is_empty());
        assert_eq!(viewer.active_local_target(), Some((plugin_log.clone(), 2)));

        // 3. Disconnect → Connect でローカルのまま開き直される
        viewer.push_lines(vec!["plugin line 2".to_string()]);
        viewer.handle_message(LogViewerMessage::DisconnectPressed);
        assert!(viewer.active_log_path.is_none());
        assert!(viewer.active_local_target().is_none());
        viewer.handle_message(LogViewerMessage::ConnectPressed);
        assert!(viewer.lines.is_empty());
        assert_eq!(
            viewer.active_log_path.as_deref(),
            Some(plugin_log_str.as_str())
        );
        assert_eq!(viewer.active_local_target(), Some((plugin_log, 3)));

        // 4. パスを書き換えて Connect すると backend の経路になり、plugin.log の行が消える
        viewer.push_lines(vec!["plugin line 3".to_string()]);
        viewer.handle_message(LogViewerMessage::DisconnectPressed);
        viewer.handle_message(LogViewerMessage::PathInputChanged("job.log".to_string()));
        viewer.handle_message(LogViewerMessage::ConnectPressed);
        assert!(viewer.lines.is_empty());
        assert_eq!(viewer.active_log_path.as_deref(), Some("job.log"));
        assert!(viewer.active_local_target().is_none());
        assert!(!viewer.local_source);

        // 5. backend どうしの切り替えでは既存の行は消えない（これまでどおり）
        viewer.push_lines(vec!["backend job line".to_string()]);
        viewer.handle_message(LogViewerMessage::DisconnectPressed);
        viewer.handle_message(LogViewerMessage::PathInputChanged("other.log".to_string()));
        viewer.handle_message(LogViewerMessage::ConnectPressed);
        assert_eq!(viewer.lines, vec!["backend job line".to_string()]);
        assert_eq!(viewer.active_log_path.as_deref(), Some("other.log"));
        assert!(viewer.active_local_target().is_none());
    }
}
