//! ライブ Stereo View（全画面の左右並び表示）の入退出・キー操作・通知タイマー。
//!
//! `architecture.md` 8.14 節に基づくアプリ側の状態管理。

use super::{Message, Yui};
#[cfg(not(target_arch = "wasm32"))]
use super::{StereoViewState, has_structure};
use crate::i18n::status::Status;
use crate::status_bar::StatusMessage;
use crate::stereo::{STEREO_NOTICE_DURATION, StereoViewKey};
use iced::Task;

impl Yui {
    /// Stereo View に入る。構造が読み込まれていないとき・ブラウザ版では入らず、ステータスバーに案内を出す。
    pub(super) fn enter_stereo_view(&mut self) -> Task<Message> {
        #[cfg(target_arch = "wasm32")]
        {
            self.status_message = Some(StatusMessage::warning(
                Status::StereoUnavailableInBrowser.text(self.lang),
            ));
            Task::none()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if !has_structure(&self.state) {
                self.status_message = Some(StatusMessage::warning(
                    Status::NoStructureForStereo.text(self.lang),
                ));
                return Task::none();
            }
            if self.stereo_view.is_some() {
                return Task::none();
            }
            // 開いているメニューを閉じ、ターミナルがキー入力を奪っていれば外す
            self.active_menu = None;
            self.context_menu = None;
            self.tree_context_menu = None;
            self.rep_context_menu = None;
            self.file_context_menu = None;
            if self.terminal_has_keyboard() {
                self.terminal_pane.clear_focus();
            }

            let notice = (
                self.stereo_view_options.notice_text(self.lang),
                iced::time::Instant::now(),
            );
            self.stereo_view = Some(StereoViewState {
                previous_mode: iced::window::Mode::Windowed,
                notice: Some(notice),
            });

            iced::window::latest().and_then(|id| {
                iced::window::mode(id).map(move |mode| Message::StereoViewWindowMode { id, mode })
            })
        }
    }

    /// 取得した元のウィンドウモードを控え、ウィンドウを全画面にする。
    pub(super) fn apply_stereo_window_mode(
        &mut self,
        id: iced::window::Id,
        mode: iced::window::Mode,
    ) -> Task<Message> {
        let Some(sv) = &mut self.stereo_view else {
            return Task::none();
        };
        sv.previous_mode = mode;
        iced::window::set_mode(id, iced::window::Mode::Fullscreen)
    }

    /// Stereo View から出て、控えていたウィンドウモードに戻す。
    pub(super) fn exit_stereo_view(&mut self) -> Task<Message> {
        let Some(sv) = self.stereo_view.take() else {
            return Task::none();
        };
        let previous = sv.previous_mode;
        iced::window::latest().and_then(move |id| iced::window::set_mode(id, previous))
    }

    /// Stereo View 中のキー入力を反映し、左下の通知を更新する。
    pub(super) fn handle_stereo_view_key(&mut self, key: StereoViewKey) -> Task<Message> {
        if self.stereo_view.is_none() {
            return Task::none();
        }
        match key {
            StereoViewKey::Exit => return self.exit_stereo_view(),
            StereoViewKey::AngleDecrease => self.stereo_view_options.step_angle(-1),
            StereoViewKey::AngleIncrease => self.stereo_view_options.step_angle(1),
            StereoViewKey::SwapEyes => self.stereo_view_options.toggle_swap_eyes(),
            StereoViewKey::ToggleMode => self.stereo_view_options.toggle_mode(),
        }
        if let Some(sv) = &mut self.stereo_view {
            sv.notice = Some((
                self.stereo_view_options.notice_text(self.lang),
                iced::time::Instant::now(),
            ));
        }
        Task::none()
    }

    /// 画面左下の通知の期限を確認し、3 秒を過ぎていれば消す。
    pub(super) fn handle_stereo_notice_tick(&mut self, now: iced::time::Instant) {
        let Some(sv) = &mut self.stereo_view else {
            return;
        };
        if let Some((_, shown_at)) = &sv.notice
            && now.saturating_duration_since(*shown_at) >= STEREO_NOTICE_DURATION
        {
            sv.notice = None;
        }
    }
}

/// Stereo View 中のキーボードイベントを、アプリのメッセージに変換する（購読から呼ぶ純粋関数）。
///
/// Esc は選択解除ではなく Stereo View の終了に割り当て、再生キー（Space / ← / →）はそのまま使える。
pub(super) fn stereo_view_subscription_message(
    key: &iced::keyboard::Key,
    modifiers: iced::keyboard::Modifiers,
) -> Option<Message> {
    if let Some(action) = crate::stereo::stereo_view_key_action(key, modifiers) {
        return Some(match action {
            StereoViewKey::Exit => Message::StereoViewExit,
            other => Message::StereoViewKey(other),
        });
    }
    if modifiers.is_empty() {
        return super::playback_key_action(key).map(Message::PlaybackControl);
    }
    None
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::menu_bar::MenuAction;
    use crate::pane_view::ViewId;
    use crate::stereo::StereoMode;
    use crate::viewport::ViewportId;
    use std::time::Duration;
    use yui_core::state::CameraState;
    use yui_core::structure_loader::load_structure_into_state;

    fn app_with_structure() -> Yui {
        let mut app = Yui::default();
        let pdb_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/data/1hls.pdb");
        let bytes = std::fs::read(pdb_path).expect("failed to read 1hls.pdb");
        load_structure_into_state(&mut app.state, &bytes, "1hls.pdb").expect("load 1hls.pdb");
        app.update_model_atom_ranges();
        app
    }

    fn cam(x: f32) -> CameraState {
        CameraState {
            eye: [x, 0.0, 50.0],
            target: [x, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov: 45.0,
        }
    }

    #[test]
    fn test_stereo_view_menu_requires_structure_and_toggles() {
        let mut app = Yui::default();
        // 構造がないときは入らず、ステータスバーに案内が出る
        let _ = app.update(Message::MenuAction(MenuAction::ViewStereoView));
        assert!(app.stereo_view.is_none());
        assert!(
            app.status_message
                .as_ref()
                .is_some_and(|m| m.text.contains("No structure loaded"))
        );

        // 構造があるときは入り、もう一度（または StereoViewExit）で出る
        let mut app = app_with_structure();
        let _ = app.update(Message::MenuAction(MenuAction::ViewStereoView));
        assert!(app.stereo_view.is_some());
        assert!(
            app.stereo_view
                .as_ref()
                .is_some_and(|sv| sv.notice.is_some())
        );

        // 元のウィンドウモードを控えられる
        let _ = app.update(Message::StereoViewWindowMode {
            id: iced::window::Id::unique(),
            mode: iced::window::Mode::Windowed,
        });
        assert_eq!(
            app.stereo_view.as_ref().unwrap().previous_mode,
            iced::window::Mode::Windowed
        );

        // もう一度メニューアクションを送ると出る
        let _ = app.update(Message::MenuAction(MenuAction::ViewStereoView));
        assert!(app.stereo_view.is_none());

        // StereoViewEnter -> StereoViewExit でも出入りできる
        let _ = app.update(Message::StereoViewEnter);
        assert!(app.stereo_view.is_some());
        let _ = app.update(Message::StereoViewExit);
        assert!(app.stereo_view.is_none());
    }

    #[test]
    fn test_stereo_view_entering_clears_terminal_keyboard_focus() {
        let mut app = app_with_structure();
        app.pane_views
            .get_mut(&crate::app::PaneKind::Bottom)
            .unwrap()
            .select_view(ViewId::Terminal);
        app.terminal_pane.connected = true;
        app.terminal_pane.focused = true;
        assert!(app.terminal_has_keyboard());

        let _ = app.update(Message::MenuAction(MenuAction::ViewStereoView));
        assert!(app.stereo_view.is_some());
        assert!(!app.terminal_has_keyboard());
        assert!(!app.terminal_pane.focused);
    }

    #[test]
    fn test_stereo_view_keys_update_options_notice_and_expire_on_tick() {
        let mut app = app_with_structure();
        let _ = app.update(Message::MenuAction(MenuAction::ViewStereoView));
        assert_eq!(app.stereo_view_options.angle_deg, 4.0);
        assert_eq!(app.stereo_view_options.mode, StereoMode::HalfSbs);
        assert!(!app.stereo_view_options.swap_eyes);

        // 期限前の tick では通知が消えない、3 秒後は消える
        let shown_at = app.stereo_view.as_ref().unwrap().notice.as_ref().unwrap().1;
        app.handle_stereo_notice_tick(shown_at + Duration::from_secs(2));
        assert!(app.stereo_view.as_ref().unwrap().notice.is_some());
        app.handle_stereo_notice_tick(shown_at + STEREO_NOTICE_DURATION);
        assert!(app.stereo_view.as_ref().unwrap().notice.is_none());

        // [ と ] で ANGLE_PRESETS の範囲を動き、端で止まる
        let _ = app.update(Message::StereoViewKey(StereoViewKey::AngleDecrease));
        assert_eq!(app.stereo_view_options.angle_deg, 2.0);
        assert!(app.stereo_view.as_ref().unwrap().notice.is_some());

        let _ = app.update(Message::StereoViewKey(StereoViewKey::AngleDecrease));
        assert_eq!(app.stereo_view_options.angle_deg, 2.0);

        let _ = app.update(Message::StereoViewKey(StereoViewKey::AngleIncrease));
        assert_eq!(app.stereo_view_options.angle_deg, 4.0);
        let _ = app.update(Message::StereoViewKey(StereoViewKey::AngleIncrease));
        assert_eq!(app.stereo_view_options.angle_deg, 6.0);
        let _ = app.update(Message::StereoViewKey(StereoViewKey::AngleIncrease));
        assert_eq!(app.stereo_view_options.angle_deg, 6.0);

        // x で Swap eyes 切り替え
        let _ = app.update(Message::StereoViewKey(StereoViewKey::SwapEyes));
        assert!(app.stereo_view_options.swap_eyes);
        let _ = app.update(Message::StereoViewKey(StereoViewKey::SwapEyes));
        assert!(!app.stereo_view_options.swap_eyes);

        // m で Half SBS <-> Full SBS 切り替え
        let _ = app.update(Message::StereoViewKey(StereoViewKey::ToggleMode));
        assert_eq!(app.stereo_view_options.mode, StereoMode::FullSbs);
        let text = &app.stereo_view.as_ref().unwrap().notice.as_ref().unwrap().0;
        assert!(text.contains("Full SBS"), "{text}");
        assert!(text.contains("6°"), "{text}");

        // 出たあと入り直しても、メモリ上の設定は保たれる
        let _ = app.update(Message::StereoViewKey(StereoViewKey::Exit));
        assert!(app.stereo_view.is_none());
        let _ = app.update(Message::StereoViewEnter);
        assert_eq!(app.stereo_view_options.mode, StereoMode::FullSbs);
        assert_eq!(app.stereo_view_options.angle_deg, 6.0);
    }

    #[test]
    fn test_stereo_view_routes_all_camera_changes_to_primary_without_touching_secondary() {
        let mut app = app_with_structure();
        // 通常時: Secondary の変更は secondary_camera を変える
        let _ = app.update(Message::MenuAction(MenuAction::ViewToggleEditorSplit));
        let _ = app.update(Message::ViewportCameraChanged {
            id: ViewportId::Primary,
            camera: cam(1.0),
            fitted: false,
        });
        let _ = app.update(Message::ViewportCameraChanged {
            id: ViewportId::Secondary,
            camera: cam(9.0),
            fitted: false,
        });
        assert_eq!(app.state.camera, cam(1.0));
        assert_eq!(app.secondary_camera, Some(cam(9.0)));
        assert_eq!(app.camera_of(ViewportId::Primary), &cam(1.0));
        assert_eq!(app.camera_of(ViewportId::Secondary), &cam(9.0));

        // Stereo View 中: Primary も Secondary も中心のカメラ（state.camera）を返し、
        // Secondary からの変更も state.camera を更新し、secondary_camera は変えない（camera_link がオンでも同様）
        app.camera_link = true;
        let _ = app.update(Message::MenuAction(MenuAction::ViewStereoView));
        assert_eq!(app.camera_of(ViewportId::Primary), &cam(1.0));
        assert_eq!(app.camera_of(ViewportId::Secondary), &cam(1.0));

        let _ = app.update(Message::ViewportCameraChanged {
            id: ViewportId::Secondary,
            camera: cam(4.0),
            fitted: false,
        });
        assert_eq!(app.state.camera, cam(4.0));
        assert_eq!(app.secondary_camera, Some(cam(9.0)));

        let _ = app.update(Message::ViewportCameraChanged {
            id: ViewportId::Primary,
            camera: cam(5.0),
            fitted: false,
        });
        assert_eq!(app.state.camera, cam(5.0));
        assert_eq!(app.secondary_camera, Some(cam(9.0)));

        // Stereo View を抜けると、控えていた secondary_camera がそのまま使える
        let _ = app.update(Message::StereoViewExit);
        assert_eq!(app.camera_of(ViewportId::Primary), &cam(5.0));
        assert_eq!(app.camera_of(ViewportId::Secondary), &cam(9.0));
    }

    #[test]
    fn test_stereo_view_subscription_replaces_escape_and_keeps_playback() {
        use iced::keyboard::{Key, Modifiers, key::Named};
        let none = Modifiers::empty();

        assert!(matches!(
            stereo_view_subscription_message(&Key::Named(Named::Escape), none),
            Some(Message::StereoViewExit)
        ));
        assert!(matches!(
            stereo_view_subscription_message(&Key::Character("[".into()), none),
            Some(Message::StereoViewKey(StereoViewKey::AngleDecrease))
        ));
        assert!(matches!(
            stereo_view_subscription_message(&Key::Character("]".into()), none),
            Some(Message::StereoViewKey(StereoViewKey::AngleIncrease))
        ));
        assert!(matches!(
            stereo_view_subscription_message(&Key::Character("x".into()), none),
            Some(Message::StereoViewKey(StereoViewKey::SwapEyes))
        ));
        assert!(matches!(
            stereo_view_subscription_message(&Key::Character("m".into()), none),
            Some(Message::StereoViewKey(StereoViewKey::ToggleMode))
        ));
        assert!(matches!(
            stereo_view_subscription_message(&Key::Named(Named::Space), none),
            Some(Message::PlaybackControl(
                crate::playback::PlaybackAction::PlayPause
            ))
        ));
        assert!(
            stereo_view_subscription_message(&Key::Named(Named::Escape), Modifiers::CTRL).is_none()
        );
        assert!(
            stereo_view_subscription_message(&Key::Character("x".into()), Modifiers::SHIFT)
                .is_none()
        );
    }

    #[test]
    fn test_stereo_view_builds_view_without_panic() {
        let mut app = app_with_structure();
        let _ = app.update(Message::MenuAction(MenuAction::ViewStereoView));
        assert!(app.stereo_view.is_some());
        let _ = app.view();

        // 通知が消えた後もパニックしない
        app.stereo_view.as_mut().unwrap().notice = None;
        let _ = app.view();
    }
}
