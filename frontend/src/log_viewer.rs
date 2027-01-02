//! ログビューワー UI および状態管理モジュール
//!
//! architecture.md 13.3節・13.4節に基づき、tail -f 風の自動スクロール、
//! リングバッファ（上限行数）、部分文字列フィルタリング、ファイル監視接続を提供します。

use std::cell::Cell;

use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Element, Fill, Length};
use serde::{Deserialize, Serialize};

use crate::i18n::error::UiError;
use crate::i18n::{self, Lang, Msg, tr};
use crate::log_follow::{Anchor, LogFollow};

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
#[derive(Debug, Clone, PartialEq)]
pub enum LogViewerMessage {
    PathInputChanged(String),
    ConnectPressed,
    DisconnectPressed,
    FilterChanged(String),
    ToggleAutoScroll,
    ClearPressed,
    Scrolled {
        offset_y: f32,
        max_y: f32,
    },
    StreamMessageReceived(LogStreamMessage),
    /// この端末の側の失敗（ファイルを開けない、接続できない）
    StreamFailed(UiError),
    ConnectionClosed,
}

/// クライアント側で保持する最大行数
pub const DEFAULT_MAX_LOG_LINES: usize = 5000;

/// ツールバーに出す状態。文字は保存せず、表示するときに言語に合わせて作る
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogViewerStatus {
    /// まだ何も開いていない
    Idle,
    Connecting(String),
    Disconnected,
    /// 接続でき、ファイルを監視している
    Watching(String),
    /// 接続できたが、ファイルがまだ無い
    WatchingMissing(String),
    /// ファイルが作られるのを待っている
    Waiting(String),
    /// 行を受け取った（`lines` は保持している行数）
    Buffered {
        path: String,
        lines: usize,
    },
    /// エラー。種類で持ち、表示するときに訳す（`backend` や OS の本文は訳さない）
    Error(UiError),
    StreamClosed,
}

impl LogViewerStatus {
    /// 指定した言語の表示
    pub fn label(&self, lang: Lang) -> String {
        match self {
            Self::Idle => tr(lang, Msg::LogIdle).to_string(),
            Self::Connecting(path) => i18n::log_connecting_label(lang, path),
            Self::Disconnected => tr(lang, Msg::Disconnected).to_string(),
            Self::Watching(path) => i18n::log_connected_label(lang, path),
            Self::WatchingMissing(path) => i18n::log_watching_missing_label(lang, path),
            Self::Waiting(path) => i18n::log_waiting_label(lang, path),
            Self::Buffered { path, lines } => i18n::log_buffered_label(lang, path, *lines),
            Self::Error(err) => i18n::error_prefix_label(lang, &err.text(lang)),
            Self::StreamClosed => tr(lang, Msg::LogStreamClosed).to_string(),
        }
    }
}

/// ログビューワーの状態
#[derive(Debug, Clone)]
pub struct LogViewerState {
    pub lines: Vec<String>,
    pub max_lines: usize,
    pub filter: String,
    pub auto_scroll: bool,
    pub scroll_offset_y: f32,
    pub path_input: String,
    pub active_log_path: Option<String>,
    pub status: LogViewerStatus,
    /// これまでに先頭から消えた行数。行の通し番号の起点
    dropped_lines: u64,
    /// Auto Scroll が OFF のときに読んでいる行。画面を作り直しても残す
    anchor: Cell<Option<Anchor>>,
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
            scroll_offset_y: 0.0,
            path_input: String::from("job.log"),
            active_log_path: None,
            status: LogViewerStatus::Idle,
            dropped_lines: 0,
            anchor: Cell::new(None),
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
        self.status = LogViewerStatus::Connecting(display.clone());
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
            self.dropped_lines += overflow as u64;
        }
    }

    pub fn clear(&mut self) {
        // 通し番号を使い回さないため、消す前の行数も dropped_lines に足す
        self.dropped_lines += self.lines.len() as u64;
        self.lines.clear();
        self.anchor.set(None);
        self.scroll_offset_y = 0.0;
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
                    self.status = LogViewerStatus::Connecting(trimmed.clone());
                    self.active_log_path = Some(trimmed);
                }
            }
            LogViewerMessage::DisconnectPressed => {
                self.active_log_path = None;
                self.status = LogViewerStatus::Disconnected;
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
            LogViewerMessage::Scrolled { offset_y, max_y } => {
                self.scroll_offset_y = offset_y.max(0.0);
                if self.auto_scroll && max_y.max(0.0) - self.scroll_offset_y > 1.0 {
                    self.auto_scroll = false;
                }
            }
            LogViewerMessage::StreamMessageReceived(stream_msg) => match stream_msg {
                LogStreamMessage::Connected { path, file_exists } => {
                    self.status = if file_exists {
                        LogViewerStatus::Watching(path)
                    } else {
                        LogViewerStatus::WatchingMissing(path)
                    };
                }
                LogStreamMessage::Waiting { path } => {
                    self.status = LogViewerStatus::Waiting(path);
                }
                LogStreamMessage::Lines(lines) => {
                    self.push_lines(lines);
                    if let Some(ref path) = self.active_log_path {
                        self.status = LogViewerStatus::Buffered {
                            path: path.clone(),
                            lines: self.lines.len(),
                        };
                    }
                }
                LogStreamMessage::Error(err) => {
                    self.status = LogViewerStatus::Error(UiError::External(err));
                }
            },
            LogViewerMessage::StreamFailed(error) => {
                self.status = LogViewerStatus::Error(error);
            }
            LogViewerMessage::ConnectionClosed => {
                self.status = LogViewerStatus::StreamClosed;
            }
        }
    }

    /// ログビューワー UI の描画
    pub fn view<'a>(&'a self, lang: Lang) -> Element<'a, LogViewerMessage> {
        // ツールバー
        let is_connected = self.active_log_path.is_some();
        let connect_button = if is_connected {
            button(text(tr(lang, Msg::Disconnect)).size(12))
                .padding([3, 10])
                .style(crate::ui_style::secondary_button)
                .on_press(LogViewerMessage::DisconnectPressed)
        } else {
            button(text(tr(lang, Msg::Connect)).size(12))
                .padding([3, 10])
                .style(crate::ui_style::secondary_button)
                .on_press(LogViewerMessage::ConnectPressed)
        };

        let auto_scroll_label = tr(
            lang,
            if self.auto_scroll {
                Msg::AutoScrollOn
            } else {
                Msg::AutoScrollOff
            },
        );

        let toolbar = row![
            text(tr(lang, Msg::LogPathLabel))
                .size(12)
                .color(crate::ui_style::palette().text_subtle),
            text_input(tr(lang, Msg::LogPathPlaceholder), &self.path_input)
                .on_input(LogViewerMessage::PathInputChanged)
                .size(12)
                .width(Length::Fixed(200.0)),
            connect_button,
            text(tr(lang, Msg::LogFilterLabel))
                .size(12)
                .color(crate::ui_style::palette().text_subtle),
            text_input(tr(lang, Msg::LogFilterPlaceholder), &self.filter)
                .on_input(LogViewerMessage::FilterChanged)
                .size(12)
                .width(Length::Fixed(180.0)),
            button(text(auto_scroll_label).size(12))
                .padding([3, 10])
                .style(crate::ui_style::secondary_button)
                .on_press(LogViewerMessage::ToggleAutoScroll),
            button(text(tr(lang, Msg::Clear)).size(12))
                .padding([3, 10])
                .style(crate::ui_style::secondary_button)
                .on_press(LogViewerMessage::ClearPressed),
            text(self.status.label(lang))
                .size(12)
                .color(crate::ui_style::palette().text_subtle),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        // 幅が足りないときは、ボタンや状態の表示を潰さずに、次の行へ送る
        .wrap()
        .vertical_spacing(4);

        // ログテキスト表示
        let mut log_column = column![].spacing(2);
        let mut rows = Vec::new();
        for (idx, line) in self.filtered_lines() {
            rows.push(self.dropped_lines + idx as u64);
            log_column = log_column.push(text(line.to_string()).size(12));
        }

        let log_content = container(log_column).width(Fill).padding(6);

        let scroll_view = scrollable(log_content)
            .width(Fill)
            .height(Fill)
            .on_scroll(|viewport| {
                let offset_y = viewport.absolute_offset().y;
                let content_h = viewport.content_bounds().height;
                let bounds_h = viewport.bounds().height;
                let max_y = (content_h - bounds_h).max(0.0);
                LogViewerMessage::Scrolled { offset_y, max_y }
            });

        let follow_view = LogFollow::new(
            scroll_view,
            self.auto_scroll,
            self.scroll_offset_y,
            rows,
            self.dropped_lines,
            &self.anchor,
        );

        column![container(toolbar).padding([6, 8]), follow_view]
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
        assert!(viewer.status.label(Lang::En).contains("test.log"));
        assert!(viewer.status.label(Lang::Ja).contains("test.log"));

        viewer.handle_message(LogViewerMessage::StreamMessageReceived(
            LogStreamMessage::Lines(vec!["Test line 1".to_string()]),
        ));
        assert_eq!(viewer.lines.len(), 1);
        assert_eq!(viewer.lines[0], "Test line 1");
    }

    #[test]
    fn test_status_is_kept_as_a_state_and_labelled_per_language() {
        let mut viewer = LogViewerState::new();
        assert_eq!(
            viewer.status.label(Lang::En),
            "Idle (enter log file path and click Connect)"
        );
        let mut send = |m| {
            viewer.handle_message(m);
            (viewer.status.label(Lang::En), viewer.status.label(Lang::Ja))
        };
        let stream = LogViewerMessage::StreamMessageReceived;
        let path = || "a.log".to_string();
        for (message, en, ja) in [
            (
                LogViewerMessage::ConnectPressed,
                "Connecting to 'job.log'...",
                "'job.log' に接続中...",
            ),
            (
                stream(LogStreamMessage::Connected {
                    path: path(),
                    file_exists: true,
                }),
                "Connected: watching 'a.log'",
                "接続済み: 'a.log' を監視中",
            ),
            (
                stream(LogStreamMessage::Connected {
                    path: path(),
                    file_exists: false,
                }),
                "Watching 'a.log' (waiting for file creation)",
                "'a.log' を監視中 (ファイルの作成待ち)",
            ),
            (
                stream(LogStreamMessage::Waiting { path: path() }),
                "Waiting for 'a.log' to be created...",
                "'a.log' の作成を待っています...",
            ),
            (
                stream(LogStreamMessage::Lines(vec!["x".to_string()])),
                "Watching 'job.log' (1 lines in buffer)",
                "'job.log' を監視中 (バッファーに 1 行)",
            ),
            // 受け取った本文は訳さず、前置きだけ訳す
            (
                stream(LogStreamMessage::Error("boom".to_string())),
                "Error: boom",
                "エラー: boom",
            ),
            // YUI 自身の失敗は、本文も訳す
            (
                LogViewerMessage::StreamFailed(UiError::OpenLogFile("denied".to_string())),
                "Error: Failed to open file: denied",
                "エラー: ファイルを開けませんでした: denied",
            ),
            (
                LogViewerMessage::ConnectionClosed,
                "Stream closed / Disconnected",
                "ストリーム終了 / 切断しました",
            ),
            (
                LogViewerMessage::DisconnectPressed,
                "Disconnected",
                "切断しました",
            ),
        ] {
            assert_eq!(send(message), (en.to_string(), ja.to_string()));
        }
    }

    #[test]
    fn test_handle_scrolled_and_clear() {
        let mut viewer = LogViewerState::new();
        let lines = vec!["line 1".to_string(), "line 2".to_string()];
        viewer.push_lines(lines);
        assert!(viewer.auto_scroll);
        assert_eq!(viewer.scroll_offset_y, 0.0);

        // 下端（差が 1.0 以下）にいるままの通知では Auto Scroll ON を保つ
        viewer.handle_message(LogViewerMessage::Scrolled {
            offset_y: 400.0,
            max_y: 400.0,
        });
        assert!(viewer.auto_scroll);
        assert_eq!(viewer.scroll_offset_y, 400.0);

        viewer.handle_message(LogViewerMessage::Scrolled {
            offset_y: 399.2,
            max_y: 400.0,
        });
        assert!(viewer.auto_scroll);
        assert_eq!(viewer.scroll_offset_y, 399.2);

        // 上へスクロール（max_y - offset_y > 1.0）すると自動で OFF になり、offset が保存される
        viewer.handle_message(LogViewerMessage::Scrolled {
            offset_y: 250.0,
            max_y: 400.0,
        });
        assert!(!viewer.auto_scroll);
        assert_eq!(viewer.scroll_offset_y, 250.0);

        // 下端へ戻しても自動では ON に戻らない
        viewer.handle_message(LogViewerMessage::Scrolled {
            offset_y: 400.0,
            max_y: 400.0,
        });
        assert!(!viewer.auto_scroll);
        assert_eq!(viewer.scroll_offset_y, 400.0);

        // トグルで ON に戻り、Clear で保存済み offset が 0 に戻る
        viewer.handle_message(LogViewerMessage::ToggleAutoScroll);
        assert!(viewer.auto_scroll);
        viewer.handle_message(LogViewerMessage::ClearPressed);
        assert!(viewer.lines.is_empty());
        assert_eq!(viewer.scroll_offset_y, 0.0);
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

#[cfg(all(test, not(target_arch = "wasm32")))]
mod ui_tests {
    use iced::advanced::renderer::Headless;
    use iced::advanced::widget::{Operation, operation};
    use iced_test::Selector;
    use iced_test::runtime::user_interface::{Cache, UserInterface};
    use iced_test::selector::Candidate;

    use super::*;

    fn make_lines(start: usize, end: usize) -> Vec<String> {
        (start..end).map(|i| format!("line {i}")).collect()
    }

    fn scrollable_metrics(
        candidate: Candidate<'_>,
    ) -> Option<(iced::Rectangle, iced::Rectangle, iced::Vector)> {
        match candidate {
            Candidate::Scrollable {
                bounds,
                content_bounds,
                translation,
                ..
            } => Some((bounds, content_bounds, translation)),
            _ => None,
        }
    }

    fn find_scrollable(
        ui: &mut iced_test::Simulator<'_, LogViewerMessage>,
    ) -> (iced::Rectangle, iced::Rectangle, iced::Vector) {
        ui.find(scrollable_metrics).expect("scrollable exists")
    }

    fn wheel_lines_event(y: f32) -> iced::Event {
        use iced::mouse::{Event as MouseEvent, ScrollDelta};
        let delta = ScrollDelta::Lines { x: 0.0, y };
        iced::Event::Mouse(MouseEvent::WheelScrolled { delta })
    }

    struct UiHarness {
        renderer: iced::Renderer,
        cache: Cache,
        size: iced::Size,
    }

    impl UiHarness {
        fn new(size: iced::Size) -> Self {
            use iced::futures::executor::block_on;
            let settings = iced::Settings::default();
            let font = iced::Font::with_name("Fira Sans");
            let text_size = settings.default_text_size;
            let backend = std::env::var("ICED_TEST_BACKEND").ok();
            let future = iced::Renderer::new(font, text_size, backend.as_deref());
            let renderer = block_on(future).expect("headless renderer");
            Self {
                renderer,
                cache: Cache::new(),
                size,
            }
        }

        fn inspect(&mut self, viewer: &LogViewerState, probe: &str) -> (f32, bool) {
            let cache = std::mem::take(&mut self.cache);
            let view = viewer.view(Lang::En);
            let mut ui = UserInterface::build(view, self.size, cache, &mut self.renderer);

            let mut scroll_op = Selector::find(scrollable_metrics);
            let mut boxed = operation::black_box(&mut scroll_op);
            ui.operate(&self.renderer, &mut boxed);
            drop(boxed);
            let translation_y = match scroll_op.finish() {
                operation::Outcome::Some(Some((_, _, translation))) => translation.y,
                other => panic!("scrollable not found: {other:?}"),
            };

            let mut text_op = Selector::find(probe);
            let mut boxed = operation::black_box(&mut text_op);
            ui.operate(&self.renderer, &mut boxed);
            drop(boxed);
            let line_visible = match text_op.finish() {
                operation::Outcome::Some(Some(found)) => found.visible_bounds().is_some(),
                _ => false,
            };

            self.cache = ui.into_cache();
            (translation_y, line_visible)
        }

        // probe 行の画面上の y（見えていなければ None）
        fn line_screen_y(&mut self, viewer: &LogViewerState, probe: &str) -> Option<f32> {
            let cache = std::mem::take(&mut self.cache);
            let view = viewer.view(Lang::En);
            let mut ui = UserInterface::build(view, self.size, cache, &mut self.renderer);

            let mut text_op = Selector::find(probe);
            let mut boxed = operation::black_box(&mut text_op);
            ui.operate(&self.renderer, &mut boxed);
            drop(boxed);
            let result = match text_op.finish() {
                operation::Outcome::Some(Some(found)) => found.visible_bounds().map(|b| b.y),
                _ => None,
            };

            self.cache = ui.into_cache();
            result
        }

        // ホイールで lines 分だけスクロールし、出たメッセージを viewer に渡す
        fn scroll(&mut self, viewer: &mut LogViewerState, lines: f32) {
            let cache = std::mem::take(&mut self.cache);
            let view = viewer.view(Lang::En);
            let mut ui = UserInterface::build(view, self.size, cache, &mut self.renderer);

            let cursor = iced::mouse::Cursor::Available(iced::Point::new(
                self.size.width / 2.0,
                self.size.height / 2.0,
            ));
            let mut messages = Vec::new();
            ui.update(
                &[wheel_lines_event(lines)],
                cursor,
                &mut self.renderer,
                &mut iced::advanced::clipboard::Null,
                &mut messages,
            );
            self.cache = ui.into_cache();
            for msg in messages {
                viewer.handle_message(msg);
            }
        }
    }

    // candidates のうち画面の中ほど（y 150〜250）に見える最初の行を探す
    fn find_middle_probe(
        harness: &mut UiHarness,
        viewer: &LogViewerState,
        candidates: &[String],
    ) -> (String, f32) {
        for probe in candidates {
            if let Some(y) = harness.line_screen_y(viewer, probe)
                && (150.0..=250.0).contains(&y)
            {
                return (probe.clone(), y);
            }
        }
        panic!("no probe line in middle of screen");
    }

    #[test]
    fn test_simulator_500_lines_auto_scroll_on_shows_bottom_and_off_shows_top() {
        let _gpu = crate::test_gpu::lock();

        let mut viewer = LogViewerState::new();
        viewer.push_lines(make_lines(0, 500));
        assert!(viewer.auto_scroll);

        let mut ui_on = iced_test::simulator(viewer.view(Lang::En));
        let first_on = ui_on.find("line 0").expect("line 0 exists");
        let last_on = ui_on.find("line 499").expect("line 499 exists");
        assert!(
            last_on.visible_bounds().is_some(),
            "last line must be visible when Auto Scroll is ON"
        );
        assert!(
            first_on.visible_bounds().is_none(),
            "first line must be scrolled out of view when Auto Scroll is ON"
        );
        // ui_on は viewer を借用しているので、以降で viewer を書き換える前に解放する
        drop(ui_on);

        viewer.auto_scroll = false;
        viewer.scroll_offset_y = 0.0;
        let mut ui_off = iced_test::simulator(viewer.view(Lang::En));
        let first_off = ui_off.find("line 0").expect("line 0 exists");
        let last_off = ui_off.find("line 499").expect("line 499 exists");
        assert!(
            first_off.visible_bounds().is_some(),
            "first line must be visible when Auto Scroll is OFF at offset 0"
        );
        assert!(
            last_off.visible_bounds().is_none(),
            "last line must not be visible when Auto Scroll is OFF at offset 0"
        );
    }

    #[test]
    fn test_wheel_scroll_up_disables_auto_scroll_and_recreate_restores_offset() {
        let _gpu = crate::test_gpu::lock();

        let mut viewer = LogViewerState::new();
        viewer.push_lines(make_lines(0, 500));

        // 1. 下端にいるまま下向きにホイールを回しても ON のまま
        let mut ui = iced_test::simulator(viewer.view(Lang::En));
        let (bounds, content_bounds, initial) = find_scrollable(&mut ui);
        let max_y = (content_bounds.height - bounds.height).max(0.0);
        assert!((initial.y - max_y.round()).abs() <= 1.0);

        ui.point_at(bounds.center());
        let _ = ui.simulate([wheel_lines_event(-3.0)]);
        for msg in ui.into_messages() {
            viewer.handle_message(msg);
        }
        assert!(viewer.auto_scroll);

        // 2. 上向きにホイールを回すと Scrolled が出て自動で OFF になる
        let mut ui = iced_test::simulator(viewer.view(Lang::En));
        ui.point_at(bounds.center());
        let _ = ui.simulate([wheel_lines_event(5.0)]);
        let messages: Vec<LogViewerMessage> = ui.into_messages().collect();
        let saw_scrolled = messages.iter().any(|m| match m {
            LogViewerMessage::Scrolled { offset_y, max_y } => *max_y - *offset_y > 200.0,
            _ => false,
        });
        assert!(saw_scrolled);
        for msg in messages {
            viewer.handle_message(msg);
        }
        assert!(!viewer.auto_scroll);
        let saved_y = viewer.scroll_offset_y;
        assert!(saved_y > 0.0 && max_y - saved_y > 200.0);

        // 3. 画面を作り直したとき（タブ移動や再表示）、OFF 表示と直前の offset が復元される
        let mut ui_recreated = iced_test::simulator(viewer.view(Lang::En));
        assert!(ui_recreated.find("Auto Scroll: OFF").is_ok());
        let (_, _, restored) = find_scrollable(&mut ui_recreated);
        assert!((restored.y - saved_y.round()).abs() <= 1.0);
        let last = ui_recreated.find("line 499").expect("line 499 exists");
        assert!(last.visible_bounds().is_none());

        // 4. 下端へ戻しても自動で ON には戻らない
        ui_recreated.point_at(bounds.center());
        let _ = ui_recreated.simulate([wheel_lines_event(-20.0)]);
        for msg in ui_recreated.into_messages() {
            viewer.handle_message(msg);
        }
        assert!(!viewer.auto_scroll);
    }

    #[test]
    fn test_persistent_tree_follow_pause_append_and_resume() {
        let _gpu = crate::test_gpu::lock();
        let mut harness = UiHarness::new(iced::Size::new(800.0, 400.0));

        let mut viewer = LogViewerState::new();
        viewer.max_lines = 350;
        viewer.push_lines(make_lines(0, 200));

        // 初期状態（ON）: 末尾が見える
        let (y_initial, vis) = harness.inspect(&viewer, "line 199");
        assert!(vis);
        assert!(y_initial > 0.0);

        // ON のまま行追加 → 末尾へ追従する
        viewer.push_lines(make_lines(200, 300));
        let (y_followed, vis) = harness.inspect(&viewer, "line 299");
        assert!(vis);
        assert!(y_followed > y_initial);

        // ON → OFF の切り替え自体では位置が動かない
        viewer.handle_message(LogViewerMessage::ToggleAutoScroll);
        assert!(!viewer.auto_scroll);
        let (y_paused, vis) = harness.inspect(&viewer, "line 299");
        assert!(vis);
        assert!((y_paused - y_followed).abs() < 1e-3);

        // OFF のまま行追加（上限 350 以内で古い行の削除なし）→ スクロール位置が同じ
        viewer.push_lines(make_lines(300, 340));
        assert_eq!(viewer.lines.len(), 340);
        let (y_after_append, line299_vis) = harness.inspect(&viewer, "line 299");
        assert!(line299_vis);
        assert!((y_after_append - y_paused).abs() < 1e-3);
        let (_, line339_vis) = harness.inspect(&viewer, "line 339");
        assert!(!line339_vis);

        // OFF → ON で末尾へ移動する
        viewer.handle_message(LogViewerMessage::ToggleAutoScroll);
        assert!(viewer.auto_scroll);
        let (y_resumed, line339_vis) = harness.inspect(&viewer, "line 339");
        assert!(line339_vis);
        assert!(y_resumed > y_after_append);

        // ON のまま上限超過（古い行の削除）・フィルタ変更・サイズ変更でも末尾が見える
        viewer.push_lines(make_lines(340, 420));
        assert_eq!(viewer.lines.len(), 350);
        let (_, vis_overflow) = harness.inspect(&viewer, "line 419");
        assert!(vis_overflow);

        viewer.handle_message(LogViewerMessage::FilterChanged("line 3".to_string()));
        let (_, vis_filtered) = harness.inspect(&viewer, "line 399");
        assert!(vis_filtered);

        viewer.handle_message(LogViewerMessage::FilterChanged(String::new()));
        harness.size = iced::Size::new(800.0, 240.0);
        let (_, vis_resized) = harness.inspect(&viewer, "line 419");
        assert!(vis_resized);
    }

    #[test]
    fn test_trim_keeps_reading_line_in_place() {
        let _gpu = crate::test_gpu::lock();
        let mut harness = UiHarness::new(iced::Size::new(800.0, 400.0));
        let mut viewer = LogViewerState::new();
        viewer.max_lines = 300;
        viewer.push_lines(make_lines(0, 300));
        harness.inspect(&viewer, "line 0");
        harness.scroll(&mut viewer, 5.0);
        assert!(!viewer.auto_scroll);
        let candidates: Vec<String> = (0..300).map(|i| format!("line {i}")).collect();
        let (probe, y0) = find_middle_probe(&mut harness, &viewer, &candidates);

        for next in 300..360 {
            viewer.push_lines(make_lines(next, next + 1));
            let y = harness
                .line_screen_y(&viewer, &probe)
                .expect("probe line visible");
            assert!((y - y0).abs() <= 1.0, "probe moved: {y0} -> {y}");
        }
    }

    #[test]
    fn test_trim_with_wrapped_lines_keeps_reading_line_in_place() {
        let _gpu = crate::test_gpu::lock();
        let mut harness = UiHarness::new(iced::Size::new(800.0, 400.0));
        let mut viewer = LogViewerState::new();
        viewer.max_lines = 300;
        viewer.push_lines(make_lines(0, 300));
        let long = "long ".repeat(200);
        for line in &mut viewer.lines[..20] {
            *line = long.clone();
        }
        harness.inspect(&viewer, "line 0");
        harness.scroll(&mut viewer, 5.0);
        assert!(!viewer.auto_scroll);
        let candidates: Vec<String> = (0..300).map(|i| format!("line {i}")).collect();
        let (probe, y0) = find_middle_probe(&mut harness, &viewer, &candidates);

        viewer.push_lines(make_lines(300, 320));
        let y = harness
            .line_screen_y(&viewer, &probe)
            .expect("probe line visible");
        assert!((y - y0).abs() <= 1.0, "probe moved: {y0} -> {y}");
    }

    #[test]
    fn test_trim_with_filter_keeps_reading_line_in_place() {
        let _gpu = crate::test_gpu::lock();
        let mut harness = UiHarness::new(iced::Size::new(800.0, 400.0));
        let mut viewer = LogViewerState::new();
        viewer.max_lines = 300;
        viewer.push_lines(make_lines(0, 300));
        for (i, line) in viewer.lines.iter_mut().enumerate() {
            *line = if i % 2 == 0 {
                format!("keep {i}")
            } else {
                format!("skip {i}")
            };
        }
        viewer.handle_message(LogViewerMessage::FilterChanged("keep".to_string()));
        harness.inspect(&viewer, "line 0");
        harness.scroll(&mut viewer, 5.0);
        assert!(!viewer.auto_scroll);
        let candidates: Vec<String> = (0..300)
            .filter(|i| i % 2 == 0)
            .map(|i| format!("keep {i}"))
            .collect();
        let (probe, y0) = find_middle_probe(&mut harness, &viewer, &candidates);

        let added: Vec<String> = (300..330)
            .map(|i| {
                if i % 2 == 0 {
                    format!("keep {i}")
                } else {
                    format!("skip {i}")
                }
            })
            .collect();
        viewer.push_lines(added);
        let y = harness
            .line_screen_y(&viewer, &probe)
            .expect("probe line visible");
        assert!((y - y0).abs() <= 1.0, "probe moved: {y0} -> {y}");
    }

    #[test]
    fn test_trim_of_reading_line_moves_to_top() {
        let _gpu = crate::test_gpu::lock();
        let mut harness = UiHarness::new(iced::Size::new(800.0, 400.0));
        let mut viewer = LogViewerState::new();
        viewer.max_lines = 300;
        viewer.push_lines(make_lines(0, 300));
        harness.inspect(&viewer, "line 0");
        harness.scroll(&mut viewer, 5.0);
        assert!(!viewer.auto_scroll);
        let candidates: Vec<String> = (0..300).map(|i| format!("line {i}")).collect();
        let _probe = find_middle_probe(&mut harness, &viewer, &candidates);

        // 300 行以上追加して、読んでいた行をすべて上限で消す
        viewer.push_lines(make_lines(300, 601));
        // 残る最初の行は line 301
        let (y, visible) = harness.inspect(&viewer, "line 301");
        assert_eq!(y, 0.0);
        assert!(visible);
    }

    #[test]
    fn test_trim_while_hidden_restores_reading_line() {
        let _gpu = crate::test_gpu::lock();
        let mut harness = UiHarness::new(iced::Size::new(800.0, 400.0));
        let mut viewer = LogViewerState::new();
        viewer.max_lines = 300;
        viewer.push_lines(make_lines(0, 300));
        harness.inspect(&viewer, "line 0");
        harness.scroll(&mut viewer, 5.0);
        assert!(!viewer.auto_scroll);
        let candidates: Vec<String> = (0..300).map(|i| format!("line {i}")).collect();
        let (probe, y0) = find_middle_probe(&mut harness, &viewer, &candidates);

        // 隠れている間に画面を作り直してから追加する
        harness.cache = Cache::new();
        viewer.push_lines(make_lines(300, 310));
        let y = harness
            .line_screen_y(&viewer, &probe)
            .expect("probe line visible");
        assert!((y - y0).abs() <= 1.0, "probe moved: {y0} -> {y}");
    }
}
