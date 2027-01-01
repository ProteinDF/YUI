//! UI の操作の自動テスト（`iced_test` で、画面なしにクリックを再現する）。
//!
//! 実際の画面（`Yui::view`）を作り、文字でウィジェットを探してクリックし、出てきたメッセージをアプリに渡す。
//! メッセージを直接送る単体テストと違い、「ボタンが画面にあり、押せて、押したらダイアログが出る」までを確かめる。
//! 3D の分子図（shader ウィジェット）は、このテスト用の描画器では描かれないが、操作の確認には要らない。

use super::*;
use crate::file_open_dispatch::FileOpenHandler;

fn app_with_structure() -> Yui {
    let mut app = Yui::default();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/data/1hls.pdb");
    let bytes = std::fs::read(path).expect("read the test structure");
    let _ = app.update(Message::FileContentFetched {
        path: "1hls.pdb".to_string(),
        handler: FileOpenHandler::StructureViewer,
        result: Ok(bytes),
    });
    app
}

/// 画面にある、`text` を含むウィジェットをクリックして、出てきたメッセージをアプリに渡す。
/// 見つからない、または押せないときは `false`。
fn click(app: &mut Yui, text: &str) -> bool {
    let _gpu = crate::test_gpu::lock();
    let mut ui = iced_test::simulator(app.view());
    if ui.click(text).is_err() {
        return false;
    }
    let messages: Vec<Message> = ui.into_messages().collect();
    for m in messages {
        let _ = app.update(m);
    }
    true
}

/// 文字が `text` のウィジェットのうち、深さ優先の順で `n` 番目（1 始まり）を選ぶ
fn nth_text(
    text: &str,
    n: usize,
) -> impl FnMut(iced_test::selector::Candidate<'_>) -> Option<iced_test::selector::Target> + Send {
    let wanted = text.to_string();
    let mut seen = 0usize;
    move |candidate| {
        if let iced_test::selector::Candidate::Text { content, .. } = &candidate
            && *content == wanted
        {
            seen += 1;
            if seen == n {
                return Some(iced_test::selector::Target::from(candidate));
            }
        }
        None
    }
}

/// 画面にある、文字が `text` のウィジェットのうち、`n` 番目をクリックする。
/// 「▶」のように、同じ文字のボタンが画面のあちこちにあるときに使う。
fn click_nth(app: &mut Yui, text: &str, n: usize) -> bool {
    let _gpu = crate::test_gpu::lock();
    let mut ui = iced_test::simulator(app.view());
    if ui.click(nth_text(text, n)).is_err() {
        return false;
    }
    let messages: Vec<Message> = ui.into_messages().collect();
    for m in messages {
        let _ = app.update(m);
    }
    true
}

/// 画面にある、文字が `text` のウィジェットの数
fn count(app: &Yui, text: &str) -> usize {
    let _gpu = crate::test_gpu::lock();
    let mut ui = iced_test::simulator(app.view());
    (1..=200)
        .take_while(|&n| ui.find(nth_text(text, n)).is_ok())
        .count()
}

/// 同じ文字のウィジェットのうち、画面の最後のもの（分子図の下の操作のバー、Right ペインのカードなど）
fn click_last(app: &mut Yui, text: &str) -> bool {
    let n = count(app, text);
    n > 0 && click_nth(app, text, n)
}

/// 画面に、`text` を含むウィジェットがあるか
fn visible(app: &Yui, text: &str) -> bool {
    let _gpu = crate::test_gpu::lock();
    // edition 2024 では、末尾の式の一時値（描画器）が、ロックより先に壊れる
    iced_test::simulator(app.view()).find(text).is_ok()
}

/// 画面（今の `Yui::view`）を、環境変数 `YUI_UI_SHOTS_DIR` があれば、そこに PNG で書く
/// （目で確かめるため。比べはしない。描画器は、テスト用のソフトウェア描画で、3D の分子図は描かれない）。
fn shot(app: &Yui, name: &str) {
    let Ok(dir) = std::env::var("YUI_UI_SHOTS_DIR") else {
        return;
    };
    let _gpu = crate::test_gpu::lock();
    let mut ui = iced_test::simulator(app.view());
    if let Ok(snapshot) = ui.snapshot(&app.theme()) {
        // 既にあれば比べるだけで書き換えないので、実行ごとに消す
        let base = std::path::Path::new(&dir).join(name);
        let _ = std::fs::create_dir_all(&dir);
        let written = base.with_file_name(format!("{name}-{}.png", "tiny-skia"));
        let _ = std::fs::remove_file(&written);
        let _ = snapshot.matches_image(&base);
    }
}

/// 複数のモデルを持つ構造（1HLS.cif）を開いたアプリ
fn app_with_models() -> Yui {
    let mut app = Yui::default();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/data/1HLS.cif");
    let bytes = std::fs::read(path).expect("read the test structure");
    let _ = app.update(Message::FileContentFetched {
        path: "1HLS.cif".to_string(),
        handler: FileOpenHandler::StructureViewer,
        result: Ok(bytes),
    });
    app
}

fn open_file_menu_item(app: &mut Yui, item: &str) {
    assert!(click(app, "File"), "the File button is on the screen");
    assert!(visible(app, item), "'{item}' is in the open File menu");
    assert!(click(app, item), "'{item}' can be clicked");
}

#[test]
fn test_document_tabs_and_both_themes_render() {
    use crate::ui_style::ThemeKind;
    let mut app = app_with_structure();
    let _ = app.update(Message::MenuAction(MenuAction::FileNewTextFile));
    let _ = app.update(Message::MenuAction(MenuAction::FileNewTextFile));
    for (kind, name) in [
        (ThemeKind::Dark, "document_tabs_dark"),
        (ThemeKind::Light, "document_tabs_light"),
    ] {
        app.theme = kind;
        // ドキュメントのタブには、閉じるボタンがある（同じ「×」は、表示形式のカードの削除にも使う）
        assert_eq!(
            count(&app, "×"),
            app.documents.ids().len() + app.state.representations.len(),
            "{name}: the close button of each document tab"
        );
        shot(&app, name);
    }
    // 明るいテーマで、メニューを開いた画面
    assert!(click(&mut app, "File"));
    shot(&app, "file_menu_light");
}

#[test]
fn test_editor_groups_and_the_drop_highlight_render_in_both_themes() {
    use crate::pane_view::{DropZone, ViewId};
    use crate::ui_style::ThemeKind;
    let mut app = app_with_structure();
    let _ = app.update(Message::MenuAction(MenuAction::FileNewTextFile));
    let _ = app.update(Message::MenuAction(MenuAction::FileNewTextFile));
    let docs = app.documents.ids();
    let (first, second) = (ViewId::Document(docs[0]), ViewId::Document(docs[1]));
    // 2 つ目のファイルを、下の端へ落として、上下に分割する
    let _ = app.update(Message::PaneTabSelected {
        pane: PaneKind::CENTER,
        view: second,
    });
    let _ = app.update(Message::TabDropTargetEntered(
        PaneKind::CENTER,
        DropZone::Bottom,
    ));
    let _ = app.update(Message::TabDragEnded);
    let lower = PaneKind::Group(crate::app::GroupId(1));
    assert_eq!(app.pane_views[&lower].views, vec![second]);
    // 1 つ目のファイルを、下のグループの右の端の上でドラッグしている途中（右半分が色付きになる）
    let _ = app.update(Message::PaneTabSelected {
        pane: PaneKind::CENTER,
        view: first,
    });
    let _ = app.update(Message::TabDropTargetEntered(lower, DropZone::Right));
    for (kind, name) in [
        (ThemeKind::Dark, "editor_groups_drag_dark"),
        (ThemeKind::Light, "editor_groups_drag_light"),
    ] {
        app.theme = kind;
        assert!(visible(&app, "Untitled-1"), "{name}");
        assert!(visible(&app, "Untitled-2"), "{name}");
        shot(&app, name);
    }
    app.theme = ThemeKind::Dark;
}

#[test]
fn test_a_dock_tab_moves_to_the_editor_and_the_empty_dock_shows_a_hint() {
    use crate::pane_view::{DropZone, ViewId};
    use crate::ui_style::ThemeKind;
    let mut app = app_with_structure();
    assert!(!visible(&app, "Drag a tab here."));
    // 右のパネルの唯一のタブ（Inspector）を、エディタの本体へ落とす
    let _ = app.update(Message::PaneTabSelected {
        pane: PaneKind::Right,
        view: ViewId::RepresentationInspector,
    });
    let _ = app.update(Message::TabDropTargetEntered(
        PaneKind::CENTER,
        DropZone::Center,
    ));
    let _ = app.update(Message::TabDragEnded);
    assert_eq!(
        app.pane_views[&PaneKind::CENTER].active_view(),
        Some(ViewId::RepresentationInspector)
    );
    assert!(app.pane_views[&PaneKind::Right].views.is_empty());
    assert!(
        visible(&app, "Drag a tab here."),
        "the empty dock shows a hint"
    );
    // 下のパネルの Terminal を、空になった右のパネルへ落とす
    let _ = app.update(Message::PaneTabSelected {
        pane: PaneKind::Bottom,
        view: ViewId::Terminal,
    });
    let _ = app.update(Message::TabDropTargetEntered(
        PaneKind::Right,
        DropZone::Center,
    ));
    let _ = app.update(Message::TabDragEnded);
    assert_eq!(
        app.pane_views[&PaneKind::Right].views,
        vec![ViewId::Terminal]
    );
    assert!(!visible(&app, "Drag a tab here."));
    // もう一度、右を空にして、両方のテーマで撮る
    let _ = app.update(Message::PaneTabSelected {
        pane: PaneKind::Right,
        view: ViewId::Terminal,
    });
    let _ = app.update(Message::TabDropTargetEntered(
        PaneKind::Bottom,
        DropZone::Center,
    ));
    let _ = app.update(Message::TabDragEnded);
    for (kind, name) in [
        (ThemeKind::Dark, "dock_empty_dark"),
        (ThemeKind::Light, "dock_empty_light"),
    ] {
        app.theme = kind;
        assert!(visible(&app, "Drag a tab here."), "{name}");
        shot(&app, name);
    }
    app.theme = ThemeKind::Dark;
}

#[test]
fn test_hide_empty_docks_hides_a_dock_left_without_tabs() {
    use crate::pane_view::{DropZone, ViewId};
    let drag_inspector_to_editor = |app: &mut Yui| {
        let _ = app.update(Message::PaneTabSelected {
            pane: PaneKind::Right,
            view: ViewId::RepresentationInspector,
        });
        let _ = app.update(Message::TabDropTargetEntered(
            PaneKind::CENTER,
            DropZone::Center,
        ));
        let _ = app.update(Message::TabDragEnded);
    };
    // 既定（オフ）: 空になっても残す
    let mut app = Yui::default();
    assert!(!app.hide_empty_docks);
    drag_inspector_to_editor(&mut app);
    assert!(app.show_right);
    assert!(app.panes.iter().any(|(_, k)| *k == PaneKind::Right));

    // オン: 空になったら隠す。View で表示すると、空のパネルと案内が出る
    let mut app = Yui {
        hide_empty_docks: true,
        ..Yui::default()
    };
    drag_inspector_to_editor(&mut app);
    assert!(!app.show_right, "the empty right dock is hidden");
    assert!(!app.panes.iter().any(|(_, k)| *k == PaneKind::Right));
    assert!(app.show_left && app.show_bottom, "the other docks stay");
    let _ = app.update(Message::MenuAction(MenuAction::ViewTogglePane(
        PaneKind::Right,
    )));
    assert!(app.show_right);
    assert!(visible(&app, "Drag a tab here."));
    // タブを戻すと、そのまま表示される
    let _ = app.update(Message::PaneTabSelected {
        pane: PaneKind::CENTER,
        view: ViewId::RepresentationInspector,
    });
    let _ = app.update(Message::TabDropTargetEntered(
        PaneKind::Right,
        DropZone::Center,
    ));
    let _ = app.update(Message::TabDragEnded);
    assert!(app.show_right);
    assert_eq!(
        app.pane_views[&PaneKind::Right].views,
        vec![ViewId::RepresentationInspector]
    );
}

#[test]
fn test_a_dragged_tab_follows_the_mouse() {
    use crate::pane_view::ViewId;
    use crate::ui_style::ThemeKind;
    let mut app = app_with_structure();
    let _ = app.update(Message::CursorMoved([300.0, 64.0]));
    let _ = app.update(Message::PaneTabSelected {
        pane: PaneKind::Bottom,
        view: ViewId::Terminal,
    });
    // 押しただけ、少しだけ動かしただけでは、出さない（クリックで、一瞬だけ出ないように）
    assert_eq!(app.tab_drag_ghost_label(), None);
    let _ = app.update(Message::CursorMoved([302.0, 66.0]));
    assert_eq!(app.tab_drag_ghost_label(), None);
    // 動かすと、マウスと一緒に動く四角形に、タブの名前を出す
    let _ = app.update(Message::CursorMoved([520.0, 300.0]));
    assert_eq!(app.tab_drag_ghost_label().as_deref(), Some("Terminal"));
    for (kind, name) in [
        (ThemeKind::Dark, "tab_drag_ghost_dark"),
        (ThemeKind::Light, "tab_drag_ghost_light"),
    ] {
        app.theme = kind;
        shot(&app, name);
    }
    app.theme = ThemeKind::Dark;
    // 離すと消える
    let _ = app.update(Message::TabDragEnded);
    assert_eq!(app.tab_drag_ghost_label(), None);
}

/// `subscription` に、まとめて届いたイベントを流して、出てくるメッセージを集める。
///
/// プラグイン API の購読はイベントを使わず、動かすと呼び出しの受け口（プロセスで 1 つ）を取ってしまうので、除く。
fn deliver(subscription: iced::Subscription<Message>, events: &[iced::Event]) -> Vec<Message> {
    use iced::advanced::subscription::{Event, Hasher, Recipe, into_recipes};
    use iced::futures::{FutureExt, StreamExt};
    use std::hash::Hasher as _;

    fn id(recipe: &dyn Recipe<Output = Message>) -> u64 {
        let mut hasher = Hasher::default();
        recipe.hash(&mut hasher);
        hasher.finish()
    }
    let skipped: Vec<u64> = into_recipes(crate::plugin_api::subscription())
        .iter()
        .map(|recipe| id(recipe.as_ref()))
        .collect();
    let window = iced::window::Id::unique();
    let mut messages = Vec::new();
    for recipe in into_recipes(subscription) {
        if skipped.contains(&id(recipe.as_ref())) {
            continue;
        }
        let input: Vec<Event> = events
            .iter()
            .map(|event| Event::Interaction {
                window,
                event: event.clone(),
                status: iced::event::Status::Ignored,
            })
            .collect();
        let mut stream = recipe.stream(iced::futures::stream::iter(input).boxed());
        // 終わらない購読もあるので、待たずに、いま取り出せる分だけ受け取る
        while let Some(Some(message)) = stream.next().now_or_never() {
            messages.push(message);
        }
    }
    messages
}

#[test]
fn test_a_tab_released_in_the_same_batch_as_the_press_does_not_stay_dragged() {
    use iced::mouse::{Button, Event as Mouse};
    let mut app = Yui::default();
    // iced は「画面が処理する → その時点の購読に配る → update」の順なので、押す前の購読に、押すと離すが届く
    let released = deliver(
        app.subscription(),
        &[
            iced::Event::Mouse(Mouse::ButtonPressed(Button::Left)),
            iced::Event::Mouse(Mouse::ButtonReleased(Button::Left)),
        ],
    );
    let _ = app.update(Message::PaneTabSelected {
        pane: PaneKind::Bottom,
        view: ViewId::Terminal,
    });
    assert!(app.tab_drag.is_some(), "pressing a tab starts a drag");
    for message in released {
        let _ = app.update(message);
    }
    assert_eq!(app.tab_drag, None, "the release is not lost");
}

#[test]
fn test_file_menu_lists_the_export_items_and_disables_them_without_a_structure() {
    let mut app = Yui::default();
    assert!(click(&mut app, "File"));
    for item in [
        "Export Structure... (No structure)",
        "Export Image (SVG)... (No structure)",
        "Export Image (PNG)... (No structure)",
        "Export Animation... (No structure)",
        "Open CUBE (Isosurface)...",
    ] {
        assert!(visible(&app, item), "'{item}' is in the File menu");
    }
    shot(&app, "file_menu_without_structure");
    // 構造がなければ、押しても、ダイアログは開かない
    let _ = click(&mut app, "Export Image (PNG)... (No structure)");
    assert!(!app.png_dialog);
    let _ = click(&mut app, "Export Animation... (No structure)");
    assert!(!app.movie_dialog);

    let mut app = app_with_structure();
    assert!(click(&mut app, "File"));
    shot(&app, "file_menu_with_structure");
    for item in [
        "Export Image (SVG)...",
        "Export Image (PNG)...",
        "Export Animation...",
    ] {
        assert!(visible(&app, item));
    }
}

#[test]
fn test_png_dialog_choices_cancel_and_export_by_clicking() {
    let mut app = app_with_structure();
    open_file_menu_item(&mut app, "Export Image (PNG)...");
    assert!(app.png_dialog);
    shot(&app, "png_dialog_default");
    for label in [
        "Width",
        "Smoothing",
        "Background",
        "Shape",
        "Framing",
        "Export...",
        "Cancel",
    ] {
        assert!(visible(&app, label), "'{label}' is in the PNG dialog");
    }
    // 選択肢をクリックすると、設定が変わる
    assert!(click(&mut app, "4000 px"));
    assert!(click(&mut app, "3x"));
    assert!(click(&mut app, "Transparent"));
    assert!(click(&mut app, "16:9"));
    assert!(click(&mut app, "Fit all"));
    let o = app.png_options;
    assert_eq!((o.width, o.smoothing, o.transparent), (4000, 3, true));
    assert_eq!(o.canvas.shape, crate::canvas::CanvasShape::R16x9);
    assert!(o.canvas.fit_all);
    shot(&app, "png_dialog_changed");
    // Custom にすると、大きさの入力欄が出て、幅の候補は消える
    assert!(click(&mut app, "Custom"));
    assert!(visible(&app, "Size"));
    assert!(
        !visible(&app, "4000 px"),
        "the width choices are hidden for Custom"
    );
    shot(&app, "png_dialog_custom");
    // 取り消すと閉じる。選んだ設定は残る
    assert!(click(&mut app, "Cancel"));
    assert!(!app.png_dialog);
    assert!(!visible(&app, "Transparent"));
    assert_eq!(app.png_options.width, 4000);
    // 開き直すと、前回の選択のまま。「Export...」で閉じて、描画を始める
    open_file_menu_item(&mut app, "Export Image (PNG)...");
    assert!(click(&mut app, "Scene color"));
    assert!(click(&mut app, "3D pane"));
    assert!(click(&mut app, "Export..."));
    assert!(!app.png_dialog);
    assert!(
        app.status_message
            .as_ref()
            .is_some_and(|m| m.text.contains("Choose a file"))
    );
}

#[test]
fn test_svg_dialog_by_clicking() {
    let mut app = app_with_structure();
    open_file_menu_item(&mut app, "Export Image (SVG)...");
    assert!(app.svg_dialog);
    shot(&app, "svg_dialog");
    assert!(click(&mut app, "3200 px"));
    assert!(click(&mut app, "4:3"));
    assert!(click(&mut app, "Fit all"));
    assert_eq!(app.svg_options.width, 3200);
    assert_eq!(
        app.svg_options.canvas.shape,
        crate::canvas::CanvasShape::R4x3
    );
    assert!(click(&mut app, "Cancel"));
    assert!(!app.svg_dialog);
}

#[test]
fn test_share_dialog_creates_lists_and_revokes_invitations() {
    use crate::share_dialog::{CreatedInvite, InviteInfo, InviteRole, ShareAction as A};
    let mut app = Yui::default();
    open_file_menu_item(&mut app, "Share Session...");
    assert!(app.share_dialog.is_some());
    assert!(visible(&app, "Create invitation"));
    // ロールと有効な長さを選ぶ
    assert!(click(&mut app, "Editor"));
    assert!(click(&mut app, "1 day"));
    let st = app.share_dialog.as_ref().unwrap();
    assert_eq!(st.role, InviteRole::Editor);
    assert_eq!(st.lifetime.secs(), 86_400);
    // 作れた（結果は、要求の応答として戻る）。秘密とアドレスが出る
    let _ = app.update(Message::Share(A::Created(Ok(CreatedInvite {
        token: "f".repeat(64),
        id: "abc123def456".into(),
        role: "editor".into(),
        expires_in_secs: 86_400,
    }))));
    let _ = app.update(Message::Share(A::Listed(Ok(vec![InviteInfo {
        id: "abc123def456".into(),
        role: "editor".into(),
        expires_in_secs: 86_390,
    }]))));
    assert!(visible(&app, "Copy link"));
    assert!(visible(&app, "Revoke"));
    assert!(visible(&app, "Active invitations"));
    shot(&app, "share_dialog");
    // 取り消すと、一覧と、いま作った招待の表示が消える
    let _ = app.update(Message::Share(A::Revoked(Ok("abc123def456".into()))));
    assert!(!visible(&app, "Copy link"));
    assert!(!visible(&app, "Revoke"));
    // 失敗（Host の秘密でないとき）は、文が出る
    let _ = app.update(Message::Share(A::Created(Err(
        "403 Forbidden: this action requires the Host role".into(),
    ))));
    assert!(visible(
        &app,
        "403 Forbidden: this action requires the Host role"
    ));
    // 閉じる。閉じたあとに届いた結果は、何も起こさない
    assert!(click(&mut app, "Close"));
    assert!(app.share_dialog.is_none());
    let _ = app.update(Message::Share(A::Listed(Ok(vec![]))));
    assert!(app.share_dialog.is_none());
}

#[test]
fn test_animation_dialog_offers_frames_only_for_a_multi_model_structure() {
    // モデルが 1 つ: 「Frames (1)」は押しても選べない
    let mut app = app_with_structure();
    open_file_menu_item(&mut app, "Export Animation...");
    assert!(app.movie_dialog);
    shot(&app, "animation_dialog_single_model");
    let _ = click(&mut app, "Frames (1)");
    assert_ne!(
        app.movie_options.source,
        crate::movie_export::MovieSource::Playback
    );
    assert!(click(&mut app, "Rock"));
    assert!(click(&mut app, "30 fps"));
    assert!(click(&mut app, "12 s"));
    assert!(click(&mut app, "Frames only"));
    let o = app.movie_options;
    assert_eq!((o.fps, o.seconds, o.make_mp4), (30, 12, false));
    assert!(click(&mut app, "Cancel"));
    assert!(!app.movie_dialog);

    // 20 モデル: 「Frames (20)」を選べて、長さの候補は押せなくなる
    let mut app = app_with_models();
    open_file_menu_item(&mut app, "Export Animation...");
    assert!(click(&mut app, "Frames (20)"));
    assert_eq!(
        app.movie_options.source,
        crate::movie_export::MovieSource::Playback
    );
    shot(&app, "animation_dialog_frames");
    let before = app.movie_options.seconds;
    let _ = click(&mut app, "4 s");
    assert_eq!(
        app.movie_options.seconds, before,
        "the length does not apply to Frames"
    );
    // 「Choose folder...」でフォルダの選択に進む（ダイアログは閉じ、書き出しの仕事ができる）
    assert!(click(&mut app, "Choose folder..."));
    assert!(!app.movie_dialog);
    assert_eq!(
        app.movie
            .as_ref()
            .expect("a job waits for the folder")
            .total,
        20
    );
}

#[test]
fn test_stereo_options_in_png_and_animation_dialogs() {
    use crate::stereo::StereoMode;

    // PNG ダイアログ: Off では Angle / Swap eyes は出ない。Half SBS / Full SBS で出て操作できる。
    let mut app = app_with_structure();
    open_file_menu_item(&mut app, "Export Image (PNG)...");
    assert!(visible(&app, "Stereo"));
    assert!(!visible(&app, "Angle"));
    assert!(!visible(&app, "Swap eyes"));

    assert!(click(&mut app, "Half SBS"));
    assert_eq!(app.png_options.stereo.mode, StereoMode::HalfSbs);
    assert!(visible(&app, "Angle"));
    assert!(visible(&app, "Swap eyes"));
    shot(&app, "png_dialog_stereo_sbs");

    assert!(click(&mut app, "6°"));
    assert!(click(&mut app, "Swapped"));
    assert_eq!(app.png_options.stereo.angle_deg, 6.0);
    assert!(app.png_options.stereo.swap_eyes);

    assert!(click(&mut app, "Full SBS"));
    assert_eq!(app.png_options.stereo.mode, StereoMode::FullSbs);
    assert!(visible(&app, "Angle"));

    // Smoothing にも "Off" があるため、末尾の Stereo 行の "Off" を押す
    assert!(click_last(&mut app, "Off"));
    assert_eq!(app.png_options.stereo.mode, StereoMode::Off);
    assert!(!visible(&app, "Angle"));
    assert!(!visible(&app, "Swap eyes"));
    assert!(click(&mut app, "Cancel"));

    // Animation ダイアログでも同様
    open_file_menu_item(&mut app, "Export Animation...");
    assert!(visible(&app, "Stereo"));
    assert!(!visible(&app, "Angle"));
    assert!(!visible(&app, "Swap eyes"));

    assert!(click(&mut app, "Full SBS"));
    assert_eq!(app.movie_options.stereo.mode, StereoMode::FullSbs);
    assert!(visible(&app, "Angle"));
    assert!(visible(&app, "Swap eyes"));
    assert!(click(&mut app, "2°"));
    assert!(click(&mut app, "Swapped"));
    assert_eq!(app.movie_options.stereo.angle_deg, 2.0);
    assert!(app.movie_options.stereo.swap_eyes);

    assert!(click_last(&mut app, "Off"));
    assert_eq!(app.movie_options.stereo.mode, StereoMode::Off);
    assert!(!visible(&app, "Angle"));
    assert!(!visible(&app, "Swap eyes"));
    assert!(click(&mut app, "Cancel"));
}

#[test]
fn test_representation_card_controls() {
    let mut app = app_with_structure();
    let before = app.state.representations.len();
    assert!(visible(&app, "+ Add"));
    assert!(click(&mut app, "+ Add"));
    assert_eq!(app.state.representations.len(), before + 1);
    let last = app.state.representations.len() - 1;
    // 種類のボタンで、最後のカードの種類が替わる。Surface と Interaction のときだけ、Opacity が出る
    assert!(!visible(&app, "Opacity:"));
    shot(&app, "representation_cards");
    let find_button = |app: &Yui, label: &str| visible(app, label);
    assert!(find_button(&app, "Surface"));
    // 同じ名前のボタンが複数のカードにあるので、最後のカードだけが対象になる状態にしてから確かめる
    app.state.representations = vec![app.state.representations[last].clone()];
    assert!(click(&mut app, "Surface"));
    assert_eq!(
        app.state.representations[0].kind,
        yui_core::representation::RepresentationKind::Surface
    );
    assert!(
        visible(&app, "Opacity:"),
        "the opacity slider appears for a Surface card"
    );
    shot(&app, "representation_surface_card_with_opacity");
    assert!(click(&mut app, "Cartoon"));
    assert!(!visible(&app, "Opacity:"));
    // 目のアイコン: そのカードだけが、非表示になる
    assert!(click(&mut app, "●"));
    assert!(!app.state.representations[0].visible);
    assert!(visible(&app, "○"));
    assert!(click(&mut app, "○"));
    assert!(app.state.representations[0].visible);
    // 削除（ドキュメントは開いていないので、「×」はこのカードのものだけ）
    assert_eq!(count(&app, "×"), 1);
    assert!(click(&mut app, "×"));
    assert!(app.state.representations.is_empty());
}

#[test]
fn test_playback_bar_buttons_move_through_the_models() {
    let mut app = app_with_models();
    assert!(
        visible(&app, "Play"),
        "the playback bar is shown for 20 models"
    );
    shot(&app, "playback_bar");
    assert_eq!(app.state.active_model.as_deref(), Some("model_1"));
    assert!(click_last(&mut app, "▶"));
    assert_eq!(app.state.active_model.as_deref(), Some("model_2"));
    assert!(click(&mut app, "▶|"));
    assert_eq!(app.state.active_model.as_deref(), Some("model_20"));
    assert!(click(&mut app, "|◀"));
    assert_eq!(app.state.active_model.as_deref(), Some("model_1"));
    // 再生と一時停止
    assert!(click(&mut app, "Play"));
    assert!(app.playback.playing);
    assert!(visible(&app, "Pause"));
    assert!(click(&mut app, "Pause"));
    assert!(!app.playback.playing);
}

#[test]
fn test_cube_card_buttons() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../core/tests/data/orbitals.cube"
    ))
    .unwrap();
    let set = std::sync::Arc::new(yui_core::cube_iso::CubeSet::parse(&text).unwrap());
    let mut app = Yui::default();
    let _ = app.update(Message::CubeOpened(Ok(Some((
        "orbitals.cube".into(),
        set,
        None,
    )))));
    // 計算の結果を、同期的に渡す（画面では、非同期で届く）
    let cube = app.cube.as_ref().unwrap();
    let job = crate::cube_view::CubeJob {
        set: cube.set.clone(),
        dataset: 0,
        grid: None,
        isolevel: None,
    };
    let _ = app.update(Message::CubeJobDone(crate::cube_view::run_job(job)));
    assert!(visible(&app, "CUBE"));
    assert!(visible(&app, "Isolevel:"));
    assert!(
        visible(&app, "Opacity:"),
        "the CUBE card has its own opacity slider"
    );
    assert!(visible(&app, "Orbital 1 (1/2)"));
    shot(&app, "cube_card");
    // 次の軌道へ（◀ は、先頭では押せない）
    let _ = click_last(&mut app, "◀");
    assert_eq!(app.state.cube_view.dataset, 0);
    assert!(click_last(&mut app, "▶"));
    assert_eq!(app.state.cube_view.dataset, 1);
    assert!(
        app.cube.as_ref().unwrap().busy,
        "the new orbital is being computed"
    );
    // 閉じる（CUBE のカードは、表示形式のカードより上にあるので、最初の「×」）
    assert!(click(&mut app, "×"));
    assert!(app.cube.is_none());
    assert!(!visible(&app, "Isolevel:"));
}

#[test]
fn test_view_menu_commands_work_by_clicking() {
    let mut app = app_with_structure();
    assert!(click(&mut app, "View"));
    shot(&app, "view_menu");
    // カメラのアニメーションを入れる（View のメニューの項目）
    // チェックの印のある項目は、表示名の先頭に印（なければ空白）が付く
    assert!(visible(&app, "  Spin"), "the View menu has the Spin item");
    assert!(click(&mut app, "  Spin"));
    assert!(app.is_spinning(), "Spin starts");
    // 項目を選んだら、メニューは閉じる（Spin などのコマンドでも）
    assert!(
        app.active_menu.is_none(),
        "the menu closes after choosing an item"
    );
    assert!(!visible(&app, "✓ Spin"));
    // もう一度開くと、印が付いている。押すと止まる
    assert!(click(&mut app, "View"));
    assert!(visible(&app, "✓ Spin"));
    assert!(click(&mut app, "✓ Spin"));
    assert!(!app.is_spinning(), "Spin stops");
}

/// 実際の画面と同じフォントの設定（日本語の文字の幅が、実際と同じになる）
fn real_font_settings() -> iced::Settings {
    iced::Settings {
        fonts: vec![
            include_bytes!("../../assets/NotoSansJP.ttf")
                .as_slice()
                .into(),
        ],
        default_font: iced::Font::with_name(crate::fonts::UI_FONT_NAME),
        ..iced::Settings::default()
    }
}

/// 画面の文字と、その大きさ（`bounds`）、見えている範囲（`visible_bounds`）を集める
fn texts(
    ui: &mut iced_test::Simulator<'_, Message>,
) -> Vec<(String, iced::Rectangle, Option<iced::Rectangle>)> {
    let mut found = Vec::new();
    // 何も選ばない選び方で、画面の文字をすべて見る
    let _ = ui.find(|candidate: iced_test::selector::Candidate<'_>| {
        if let iced_test::selector::Candidate::Text {
            content,
            bounds,
            visible_bounds,
            ..
        } = candidate
        {
            found.push((content.to_string(), bounds, visible_bounds));
        }
        None::<()>
    });
    found
}

#[test]
fn test_long_status_message_stays_in_one_line_left_of_the_fields() {
    use crate::i18n::Lang;
    use crate::status_bar::{STATUS_BAR_HEIGHT, StatusMessage};
    let message = "a long status message ".repeat(30);
    for (lang, connection) in [(Lang::En, "atoms"), (Lang::Ja, "原子")] {
        let mut app = app_with_structure();
        app.lang = lang;
        app.status_message = Some(StatusMessage::error(message.clone()));
        let _gpu = crate::test_gpu::lock();
        let mut ui =
            iced_test::Simulator::with_size(real_font_settings(), app.window_size, app.view());
        let found = texts(&mut ui);
        let bar_top = app.window_size.height - STATUS_BAR_HEIGHT;
        let shown = found
            .iter()
            .find(|t| t.0 == message)
            .expect("the message is on the screen");
        // 右側の原子数・結合数の欄（帯の中にあるもの）
        let counts = found
            .iter()
            .find(|t| t.1.y >= bar_top && t.0.contains(connection) && t.0 != message)
            .expect("the atom counts are on the screen");
        let visible = shown.2.expect("the message is visible");
        assert!(
            visible.x + visible.width <= counts.1.x,
            "{visible:?} {counts:?}"
        );
        assert!(shown.1.y >= bar_top, "{:?}", shown.1);
        // 折り返さない（行の高さは、文字の大きさの 1.3 倍）
        assert!(shown.1.height < 12.0 * 1.3 + 0.5, "{:?}", shown.1);
    }
}

#[test]
fn test_every_menu_item_fits_in_one_line_in_both_languages() {
    use crate::i18n::Lang;
    use crate::menu::MenuItem;
    for lang in [Lang::En, Lang::Ja] {
        // 構造がないときは、理由が付いて表示名が長くなる
        for mut app in [Yui::default(), app_with_structure()] {
            app.lang = lang;
            for category in [MenuCategory::File, MenuCategory::View, MenuCategory::Help] {
                app.active_menu = Some(category);
                let items = app
                    .menus
                    .build(menu_location(category), &app.menu_context(None));
                let _gpu = crate::test_gpu::lock();
                let mut ui = iced_test::Simulator::with_size(
                    real_font_settings(),
                    app.window_size,
                    app.view(),
                );
                let found = texts(&mut ui);
                let mut labels = vec![(category.label(lang).to_string(), 12.0)];
                for item in &items {
                    match item {
                        MenuItem::Command(c) => {
                            labels.push((c.display_label(), f32::from(c.style.size)));
                        }
                        MenuItem::Heading(h) => labels.push((h.clone(), 11.0)),
                        _ => {}
                    }
                }
                for (label, size) in labels {
                    let heights: Vec<f32> = found
                        .iter()
                        .filter(|t| t.0 == label)
                        .map(|t| t.1.height)
                        .collect();
                    assert!(!heights.is_empty(), "'{label}' is on the screen");
                    // 行の高さは、文字の大きさの 1.3 倍。折り返すと 2 倍になる
                    assert!(
                        heights.iter().all(|h| *h < size * 1.3 + 0.5),
                        "'{label}' wraps: {heights:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn test_the_view_menu_scrolls_to_its_last_item_at_the_default_size() {
    use crate::i18n::Lang;
    use crate::menu::MenuItem;
    /// `label` の文字の全体が見えているか
    fn fully_visible(ui: &mut iced_test::Simulator<'_, Message>, label: &str) -> bool {
        texts(ui)
            .iter()
            .any(|t| t.0 == label && t.2.is_some_and(|v| v.height >= t.1.height - 0.5))
    }
    for lang in [Lang::En, Lang::Ja] {
        let mut app = app_with_structure();
        app.lang = lang;
        app.active_menu = Some(MenuCategory::View);
        let last = app
            .menus
            .build(menu::location::VIEW, &app.menu_context(None))
            .iter()
            .rev()
            .find_map(|item| match item {
                MenuItem::Command(c) => Some(c.display_label()),
                _ => None,
            })
            .expect("the View menu has items");
        let _gpu = crate::test_gpu::lock();
        let mut ui =
            iced_test::Simulator::with_size(real_font_settings(), app.window_size, app.view());
        assert!(!fully_visible(&mut ui, &last), "{last}: needs scrolling");
        // メニューの上で、ホイールを下へ回す
        ui.point_at(iced::Point::new(
            menu_bar::dropdown_left(MenuCategory::View) + 100.0,
            300.0,
        ));
        let _ = ui.simulate([iced::Event::Mouse(iced::mouse::Event::WheelScrolled {
            delta: iced::mouse::ScrollDelta::Pixels { x: 0.0, y: -5000.0 },
        })]);
        assert!(fully_visible(&mut ui, &last), "{last}: can be reached");
    }
}

#[test]
fn test_view_set_language_switches_the_menu_and_saves_it() {
    use crate::i18n::{Lang, LanguageSetting};
    use crate::menu::CommandInvocation;
    let dir = std::env::temp_dir().join(format!("yui-language-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create the test folder");
    let path = dir.join("settings.yaml");
    std::fs::write(
        &path,
        "# mine\ntheme: light\nui:\n  tab_style: filled  # keep\n",
    )
    .expect("write the settings");

    let mut app = Yui {
        language_store: LanguageStore::File(path.clone()),
        ..Yui::default()
    };
    // 既定は英語（OS の言語は読まない）
    assert_eq!(
        (app.language, app.lang, app.os_lang),
        (LanguageSetting::Auto, Lang::En, None)
    );
    assert!(visible(&app, "File"));

    // View → Language の「日本語」を押すと、再起動なしで変わる
    assert!(click(&mut app, "View"));
    assert!(visible(&app, "✓   Auto"));
    assert!(click(&mut app, "    日本語"));
    assert_eq!((app.language, app.lang), (LanguageSetting::Ja, Lang::Ja));
    assert!(app.active_menu.is_none());
    assert!(!visible(&app, "File"));
    assert!(click(&mut app, "表示"));
    for text in [
        "ファイル",
        "ヘルプ",
        "言語:",
        "✓   日本語",
        "視点をリセット",
    ] {
        assert!(visible(&app, text), "{text}");
    }

    // 次の読み込みで保たれる。コメントと他の項目は残る
    let saved = std::fs::read_to_string(&path).expect("read the settings");
    let loaded = crate::user_settings::parse_settings(&saved, "s", &|_| true);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    assert_eq!(loaded.settings.language, LanguageSetting::Ja);
    assert_eq!(loaded.settings.theme, crate::ui_style::ThemeKind::Light);
    assert_eq!(
        loaded.settings.ui.tab_style,
        crate::ui_style::TabStyle::Filled
    );
    assert!(
        saved.contains("# mine") && saved.contains("# keep"),
        "{saved}"
    );

    let set = |app: &mut Yui, name: &str| {
        let _ = app.update(Message::RunCommand(CommandInvocation::new(
            "view.set_language",
            serde_json::json!({ "language": name }),
        )));
    };
    // 不正な値はエラーで、何も変えない
    set(&mut app, "fr");
    let status = app.status_message.as_ref().expect("a warning is shown");
    assert_eq!(status.level, crate::status_bar::StatusLevel::Warning);
    assert_eq!((app.language, app.lang), (LanguageSetting::Ja, Lang::Ja));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), saved);

    set(&mut app, "en");
    assert_eq!((app.language, app.lang), (LanguageSetting::En, Lang::En));
    // Auto は、起動時に判定した OS の言語を使う
    app.os_lang = Some(Lang::Ja);
    set(&mut app, "auto");
    assert_eq!((app.language, app.lang), (LanguageSetting::Auto, Lang::Ja));
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("language: auto"), "{saved}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `app` の画面を、`dir/name.png` に書く
fn menu_picture(app: &Yui, dir: &std::path::Path, name: &str) {
    let _gpu = crate::test_gpu::lock();
    let mut ui = iced_test::Simulator::with_size(real_font_settings(), app.window_size, app.view());
    let snapshot = ui.snapshot(&app.theme()).expect("draw the screen");
    // 描画器の名前がファイル名に付くので、作業用のフォルダに書いてから、名前を変える
    let work = dir.join(format!(".{name}"));
    let _ = std::fs::remove_dir_all(&work);
    snapshot
        .matches_image(work.join(name))
        .expect("write the picture");
    let written = std::fs::read_dir(&work)
        .expect("read the work folder")
        .next()
        .expect("a picture")
        .expect("a folder entry")
        .path();
    std::fs::rename(written, dir.join(format!("{name}.png"))).expect("rename the picture");
    let _ = std::fs::remove_dir_all(&work);
    // テーマはグローバルなので、ほかのテストのために、ロックを持っている間に戻す
    crate::ui_style::set_theme(crate::ui_style::ThemeKind::Dark);
}

/// File / View / Help を開いた画面を、言語とテーマごとに書く（`YUI_UI_SHOTS_DIR` があるときだけ）
#[test]
fn test_menu_pictures_in_both_languages_and_themes() {
    use crate::i18n::{Lang, LanguageSetting};
    use crate::ui_style::ThemeKind;
    let Ok(dir) = std::env::var("YUI_UI_SHOTS_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("create the picture folder");
    let mut app = app_with_structure();
    for (category, menu_name) in [
        (MenuCategory::File, "file"),
        (MenuCategory::View, "view"),
        (MenuCategory::Help, "help"),
    ] {
        for (lang, setting, lang_name) in [
            (Lang::En, LanguageSetting::En, "en"),
            (Lang::Ja, LanguageSetting::Ja, "ja"),
        ] {
            for (theme, theme_name) in [(ThemeKind::Dark, "dark"), (ThemeKind::Light, "light")] {
                app.active_menu = Some(category);
                app.lang = lang;
                app.language = setting;
                app.theme = theme;
                app.window_size = iced::Size::new(1024.0, 768.0);
                let name = format!("menu-{menu_name}-{lang_name}-{theme_name}");
                menu_picture(&app, &dir, &name);
                // View は 768 の高さに収まらないので、全体が分かる高い画面も書く
                if category == MenuCategory::View {
                    app.window_size = iced::Size::new(1024.0, 1400.0);
                    menu_picture(&app, &dir, &format!("{name}-tall"));
                }
            }
        }
    }
}

#[test]
fn test_every_pane_tab_can_be_clicked_at_the_default_window_size() {
    // 左のペインが細くても、タブが折り返して、すべて押せる（以前は「Project」が隠れて押せなかった）
    let mut app = Yui::default();
    for tab in ["Explorer / Playbook", "Named Selections", "Project"] {
        assert!(
            click(&mut app, tab),
            "the left pane tab '{tab}' can be clicked"
        );
    }
    // 選んだタブが、そのペインの表示中のビューになる（選択中は、下線と文字の色で示す）
    assert_eq!(
        app.pane_views
            .get(&PaneKind::Left)
            .and_then(|s| s.active_view()),
        Some(ViewId::ProjectTree),
        "the Project tab is now the active one"
    );
    for tab in ["Python Console", "Terminal", "AI Chat", "Log Viewer"] {
        assert!(
            click(&mut app, tab),
            "the bottom pane tab '{tab}' can be clicked"
        );
    }
    shot(&app, "pane_tabs_at_the_default_size");
}

#[test]
fn test_cancelling_the_save_dialog_does_not_leave_a_progress_message() {
    let mut app = app_with_structure();
    open_file_menu_item(&mut app, "Export Image (PNG)...");
    assert!(click(&mut app, "Export..."));
    assert!(
        app.status_message
            .as_ref()
            .is_some_and(|m| m.text.contains("Choose a file"))
    );
    // 保存のダイアログで取り消した（`Ok(None)`）
    let _ = app.update(Message::ImageExported(Ok(None)));
    assert_eq!(
        app.status_message.as_ref().unwrap().text,
        "Export cancelled."
    );
}

#[test]
fn test_editor_with_scrollbar_shows_and_follows_the_cursor() {
    let mut app = Yui::default();
    let text = (0..300).map(|i| format!("line {i}\n")).collect::<String>();
    let _ = app.update(Message::FileContentFetched {
        path: "long.txt".to_string(),
        handler: FileOpenHandler::TextEditor,
        result: Ok(text.into_bytes()),
    });
    shot(&app, "editor-scrollbar");
    assert!(visible(&app, "long.txt"));
}

#[test]
fn test_open_with_menu_opens_at_the_cursor_and_runs_a_choice() {
    use crate::project_tree_pane::ProjectTreePaneMessage as T;
    let mut app = Yui::default();
    // 左クリックは、構造ファイルをたずねずに開く
    let _ = app.update(Message::ProjectTreePaneMsg(T::FileSelected(
        "a/p.pdb".into(),
    )));
    assert!(app.pending_open_choice.is_none());
    assert!(app.file_context_menu.is_none());
    // 右クリックは、マウスのそばにメニューを出し、開き方を並べる
    let _ = app.update(Message::CursorMoved([320.0, 210.0]));
    let _ = app.update(Message::ProjectTreePaneMsg(T::FileOpenWithRequested(
        "a/p.pdb".into(),
    )));
    assert!(app.pending_open_choice.is_none());
    let (pos, target) = app.file_context_menu.clone().expect("menu");
    assert_eq!(pos, [320.0, 210.0]);
    assert_eq!(target.path, "a/p.pdb");
    assert_eq!(
        target.handlers,
        vec![
            FileOpenHandler::StructureViewer,
            FileOpenHandler::TextEditor
        ]
    );
    assert!(visible(&app, "Open with"));
    assert!(visible(&app, "Structure Viewer"));
    // メニューの外をクリックすると、開かずに閉じる
    let _ = app.update(Message::FileContextMenuClosed);
    assert!(app.file_context_menu.is_none());
    // 候補を選ぶと、メニューが閉じる
    let _ = app.update(Message::ProjectTreePaneMsg(T::FileOpenWithRequested(
        "a/p.pdb".into(),
    )));
    assert!(click(&mut app, "Text Editor"));
    assert!(app.file_context_menu.is_none());
}

#[test]
fn test_terminal_keys_go_to_the_terminal_only_while_it_has_the_keyboard() {
    use iced::keyboard::{Key, Modifiers, key::Named};
    let mut app = Yui::default();
    let enter = || Message::TerminalKey {
        key: Key::Named(Named::Enter),
        modifiers: Modifiers::empty(),
        text: None,
    };
    // 接続していない・画面を選んでいない間は、キーを受け取らない
    assert!(!app.terminal_has_keyboard());
    app.terminal_pane.focused = true;
    app.terminal_pane.connected = true;
    assert!(
        !app.terminal_has_keyboard(),
        "the Terminal tab is not shown"
    );
    let _ = app.update(Message::PaneTabSelected {
        pane: PaneKind::Bottom,
        view: ViewId::Terminal,
    });
    assert!(app.terminal_has_keyboard());
    app.terminal_pane.process_output(
        b"\x1b[32muser@host\x1b[0m:~$ ls\r\nfile1  file2\r\n\x1b[32muser@host\x1b[0m:~$ ",
    );
    shot(&app, "terminal-focused");
    // キーは、端末への入力になる
    let _ = app.update(enter());
    let _ = app.update(Message::TerminalKey {
        key: Key::Character("l".into()),
        modifiers: Modifiers::CTRL,
        text: None,
    });
    assert_eq!(
        app.terminal_pane.drain_pending_inputs(),
        vec![b"\r".to_vec(), vec![0x0c]]
    );
    // ほかのタブにすると、受け取らない
    let _ = app.update(Message::PaneTabSelected {
        pane: PaneKind::Bottom,
        view: ViewId::LogViewer,
    });
    assert!(!app.terminal_has_keyboard());
    // 画面のクリックのあと、ほかをクリックすると、受け取らなくなる
    app.terminal_pane.focused = true;
    let _ = app.update(Message::MousePressed);
    assert!(!app.terminal_pane.focused);
}

#[test]
fn test_terminal_copy_paste_keys_are_not_sent_to_the_shell() {
    use iced::keyboard::{Key, Modifiers};
    let mut app = Yui::default();
    app.terminal_pane.process_output(b"hello world");
    let at = |col: f32| iced::Point::new(6.0 + (col + 0.5) * 7.2, 10.0);
    use crate::terminal_pane::TerminalPaneMessage as T;
    let _ = app.update(Message::TerminalPaneMsg(T::Moved(at(0.0))));
    let _ = app.update(Message::TerminalPaneMsg(T::Clicked));
    let _ = app.update(Message::TerminalPaneMsg(T::Moved(at(4.0))));
    let _ = app.update(Message::TerminalPaneMsg(T::Released));
    assert_eq!(app.terminal_pane.selected_text().as_deref(), Some("hello"));
    shot(&app, "terminal-selection");
    // Ctrl+Shift+C / V は、クリップボードの操作で、端末への入力にはならない
    for c in ["C", "V"] {
        let _ = app.update(Message::TerminalKey {
            key: Key::Character(c.into()),
            modifiers: Modifiers::CTRL | Modifiers::SHIFT,
            text: None,
        });
    }
    assert!(app.terminal_pane.drain_pending_inputs().is_empty());
    // 貼り付ける文字が届くと、端末への入力になる
    let _ = app.update(Message::TerminalPasteText(Some("pwd\n".into())));
    let _ = app.update(Message::TerminalPasteText(None));
    assert_eq!(
        app.terminal_pane.drain_pending_inputs(),
        vec![b"pwd\r".to_vec()]
    );
}

#[test]
fn test_help_mouse_and_keyboard_dialog_lists_the_controls() {
    use crate::ui_style::ThemeKind;
    let mut app = app_with_structure();
    assert!(click(&mut app, "Help"), "the Help button is on the screen");
    assert!(visible(&app, "Mouse & Keyboard..."));
    assert!(
        click(&mut app, "Mouse & Keyboard..."),
        "the item can be clicked"
    );
    assert!(app.show_controls);
    for line in [
        "Mouse & Keyboard",
        "Shift + click",
        "Ctrl (Cmd on macOS) + click",
        "Ctrl+Shift+C / V (Cmd+C / V on macOS)",
        "Mouse wheel, Shift+PageUp / PageDown",
    ] {
        assert!(visible(&app, line), "'{line}' is in the dialog");
    }
    shot(&app, "controls_dialog_dark");
    app.theme = ThemeKind::Light;
    shot(&app, "controls_dialog_light");
    assert!(click(&mut app, "  OK  "), "OK closes the dialog");
    assert!(!app.show_controls);
}

#[test]
fn test_terminal_input_line_can_be_hidden_and_paste_stays() {
    use crate::terminal_pane::TerminalPaneMessage;
    let mut app = Yui::default();
    let _ = app.update(Message::PaneTabSelected {
        pane: PaneKind::Bottom,
        view: ViewId::Terminal,
    });
    app.terminal_pane.process_output(b"user@host:~$ ");
    assert!(visible(&app, "Hide input line"));
    assert!(
        visible(&app, "Send ⏎"),
        "the input line is shown by default"
    );
    let _ = app.update(Message::TerminalPaneMsg(
        TerminalPaneMessage::ToggleInputLine,
    ));
    assert!(visible(&app, "Show input line"));
    assert!(!visible(&app, "Send ⏎"), "the input line is hidden");
    assert!(visible(&app, "Paste"), "the quick keys stay");
    shot(&app, "terminal-input-hidden");
}

#[test]
fn test_terminal_shows_the_composing_text_at_the_cursor() {
    use crate::terminal_pane::TerminalPaneMessage;
    use crate::terminal_widget::ImeEvent;
    let mut app = Yui::default();
    let _ = app.update(Message::PaneTabSelected {
        pane: PaneKind::Bottom,
        view: ViewId::Terminal,
    });
    app.terminal_pane.process_output(b"user@host:~$ ");
    let _ = app.update(Message::TerminalPaneMsg(TerminalPaneMessage::Ime(
        ImeEvent::Preedit("にほんご".into()),
    )));
    assert!(app.terminal_pane.is_composing());
    shot(&app, "terminal-preedit");
}

#[test]
fn test_stereo_view_menu_hides_chrome_and_shows_notice_on_both_halves() {
    let mut app = app_with_structure();
    // View メニューは項目が多いため、スクロール領域の外に出ない十分な高さでメニュー項目をクリックする
    app.window_size = iced::Size::new(1024.0, 1400.0);
    assert!(click(&mut app, "View"), "the View button is on the screen");
    assert!(visible(&app, "Stereo View (SBS)"));
    {
        let _gpu = crate::test_gpu::lock();
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), app.window_size, app.view());
        ui.click("Stereo View (SBS)")
            .expect("the menu item enters Stereo View");
        for m in ui.into_messages().collect::<Vec<_>>() {
            let _ = app.update(m);
        }
    }
    assert!(app.stereo_view.is_some());
    // メニューバーとステータスバーは隠れ、左右両方の半分の同じ文字の通知が画面に出る
    assert!(!visible(&app, "File"));
    let notice = app
        .stereo_view
        .as_ref()
        .unwrap()
        .notice
        .as_ref()
        .unwrap()
        .0
        .clone();
    assert_eq!(count(&app, &notice), 2);
}

#[test]
fn test_opening_plugin_log_closes_modal_reveals_dock_keeps_ratios_and_selects_log_viewer() {
    use iced::widget::pane_grid::Node;

    // 左ドックと右側（中央 + 右ドック）の分割を探す
    fn left_split(app: &Yui) -> Option<(iced::widget::pane_grid::Split, f32)> {
        fn walk(app: &Yui, node: &Node) -> Option<(iced::widget::pane_grid::Split, f32)> {
            let Node::Split {
                id, ratio, a, b, ..
            } = node
            else {
                return None;
            };
            if let Node::Pane(p) = &**a
                && app.panes.get(*p).copied() == Some(PaneKind::Left)
            {
                return Some((*id, *ratio));
            }
            walk(app, a).or_else(|| walk(app, b))
        }
        walk(app, app.panes.layout())
    }

    let mut app = Yui::default();
    // Bottom ペインで別のタブ（Terminal）を選んだあと、Bottom ペインを隠す
    let _ = app.update(Message::PaneTabSelected {
        pane: PaneKind::Bottom,
        view: ViewId::Terminal,
    });
    let _ = app.update(Message::TabDragEnded);
    assert_eq!(
        app.pane_views[&PaneKind::Bottom].active_view(),
        Some(ViewId::Terminal)
    );
    let _ = app.update(Message::MenuAction(MenuAction::ViewTogglePane(
        PaneKind::Bottom,
    )));
    assert!(!app.show_bottom);
    assert!(!app.panes.iter().any(|(_, k)| *k == PaneKind::Bottom));

    // 利用者が左ペインの境界をドラッグして比率を変え、プラグインの一覧を開いている状態にする
    let (split, _) = left_split(&app).expect("left split");
    app.panes.resize(split, 0.32);
    let _ = app.update(Message::PluginsDialogOpen);
    assert!(app.show_plugins);

    // 一時のパスで plugin.log を開く
    let file_name = format!("yui-plugin-log-{}.log", std::process::id());
    let temp_log = std::env::temp_dir().join(file_name);
    let expected = temp_log.display().to_string();
    app.open_plugin_log_at(temp_log.clone());

    assert!(!app.show_plugins, "the plugins modal closes");
    assert!(app.show_bottom, "the hidden bottom dock is revealed");
    assert!(app.panes.iter().any(|(_, k)| *k == PaneKind::Bottom));
    let (_, kept_ratio) = left_split(&app).expect("left split after reveal");
    assert!(
        (kept_ratio - 0.32).abs() < 1e-6,
        "dragged split ratio is kept: {kept_ratio}"
    );
    assert_eq!(
        app.pane_views[&PaneKind::Bottom].active_view(),
        Some(ViewId::LogViewer)
    );
    assert_eq!(
        app.log_viewer.active_log_path.as_deref(),
        Some(expected.as_str())
    );
    assert_eq!(app.log_viewer.active_local_target(), Some((temp_log, 1)));
    assert!(visible(&app, "Disconnect"));
}

#[test]
fn test_panes_tabs_editor_buttons_and_hints_switch_to_japanese() {
    use crate::i18n::{Lang, LanguageSetting};
    use crate::pane_view::{DropZone, PlotKind, ViewId};

    let mut app = Yui::default();
    let set_ja = MenuAction::ViewSetLanguage(LanguageSetting::Ja);
    let _ = app.update(Message::MenuAction(set_ja));
    assert_eq!(app.lang, Lang::Ja);

    // 初期画面（構造なし）の見出し・タブ・3D ビューの案内文
    for expected in [
        "エクスプローラー / Playbook",
        "名前付き選択",
        "プロジェクト",
        "3D ビュー",
        "インスペクター",
        "下のパネル",
        "ログビューアー",
        "Python コンソール",
        "ターミナル",
        "AI チャット",
        "構造が読み込まれていません。\n「プロジェクト」タブか、\n「ファイル > ワークスペースを開く (YAML)...」から\n開いてください。",
    ] {
        assert!(visible(&app, expected), "missing '{expected}'");
    }
    let en_hint = "No structure loaded. Open a file from the Project tab or File > Open.";
    assert!(!visible(&app, en_hint));

    // 日本語のタブ名でクリックして切り替えられ、プレースホルダーも日本語になる
    assert!(click(&mut app, "名前付き選択"));
    assert_eq!(
        app.pane_views[&PaneKind::Left].active_view(),
        Some(ViewId::NamedSelections)
    );
    assert!(click(&mut app, "プロジェクト"));
    assert_eq!(
        app.pane_views[&PaneKind::Left].active_view(),
        Some(ViewId::ProjectTree)
    );
    assert!(click_last(&mut app, "エクスプローラー / Playbook"));
    assert_eq!(
        app.pane_views[&PaneKind::Left].active_view(),
        Some(ViewId::StructureTree)
    );

    assert!(click(&mut app, "Python コンソール"));
    let py_hint = "Python コンソール (フェーズ 3 ネイティブ / WASM 対応コンソール - 準備中)";
    assert!(visible(&app, py_hint));
    assert!(click(&mut app, "AI チャット"));
    let ai_hint = "AI チャット (フェーズ 6b アシスタント - 準備中)";
    assert!(visible(&app, ai_hint));
    assert!(click(&mut app, "ターミナル"));
    assert!(click(&mut app, "ログビューアー"));

    // グラフのタブ名も日本語になる（保存用のキーは変わらない）
    for kind in [PlotKind::AtomPositions, PlotKind::Ramachandran] {
        let _ = app.update(Message::MenuAction(MenuAction::ViewOpenPlot(kind)));
    }
    assert!(visible(&app, "グラフ: 原子の座標"));
    assert!(visible(&app, "Ramachandran プロット"));

    // テキストエディタ: ファイル名はそのまま、ボタンは日本語
    let _ = app.update(Message::MenuAction(MenuAction::FileNewTextFile));
    assert!(visible(&app, "Untitled-1"));
    assert!(visible(&app, "保存"));
    assert!(visible(&app, "名前を付けて保存"));
    assert!(click(&mut app, "3D ビュー"));
    assert_eq!(
        app.pane_views[&PaneKind::CENTER].active_view(),
        Some(ViewId::Viewport)
    );

    // ドラッグ中のタブの四角形も日本語名になる
    let _ = app.update(Message::CursorMoved([300.0, 64.0]));
    let _ = app.update(Message::PaneTabSelected {
        pane: PaneKind::Bottom,
        view: ViewId::Terminal,
    });
    let _ = app.update(Message::CursorMoved([520.0, 300.0]));
    assert_eq!(app.tab_drag_ghost_label().as_deref(), Some("ターミナル"));
    let _ = app.update(Message::TabDragEnded);

    // 空のドックの案内文
    let _ = app.update(Message::PaneTabSelected {
        pane: PaneKind::Right,
        view: ViewId::RepresentationInspector,
    });
    let _ = app.update(Message::TabDropTargetEntered(
        PaneKind::CENTER,
        DropZone::Center,
    ));
    let _ = app.update(Message::TabDragEnded);
    assert!(visible(&app, "ここにタブをドラッグ"));

    // 分割と、ドラッグ途中で一時的に空になったエディタグループの見出し・案内文
    let mut split_app = Yui {
        lang: Lang::Ja,
        ..Yui::default()
    };
    let _ = split_app.update(Message::MenuAction(MenuAction::ViewToggleEditorSplit));
    assert!(visible(&split_app, "3D ビュー 2"));
    let _ = split_app.update(Message::PaneTabSelected {
        pane: PaneKind::CENTER_RIGHT,
        view: ViewId::Viewport2,
    });
    let _ = split_app.update(Message::PaneTabHovered {
        pane: PaneKind::CENTER,
        view: ViewId::Viewport,
    });
    assert!(visible(&split_app, "エディター"));
    let no_file = "ファイルが開かれていません。「ファイル > テキストファイルを開く...」または「プロジェクト」タブからファイルを開いてください。";
    assert!(visible(&split_app, no_file));
    let _ = split_app.update(Message::TabDragEnded);
}

/// 画面の `labels`（文字と大きさ）が、どれも画面にあり、折り返していないことを確かめる
fn assert_fit_in_one_line(app: &Yui, labels: &[(&str, f32)]) {
    let _gpu = crate::test_gpu::lock();
    let mut ui = iced_test::Simulator::with_size(real_font_settings(), app.window_size, app.view());
    let found = texts(&mut ui);
    for &(label, size) in labels {
        let heights: Vec<f32> = found
            .iter()
            .filter(|t| t.0 == label)
            .map(|t| t.1.height)
            .collect();
        assert!(!heights.is_empty(), "'{label}' is on the screen");
        assert!(
            heights.iter().all(|h| *h < size * 1.3 + 0.5),
            "'{label}' wraps: {heights:?}"
        );
    }
}

/// ダイアログの `labels`（文字と大きさ）が、どれも画面にあり、折り返さず、切れていないことを確かめる
fn assert_dialog_fits(app: &Yui, labels: &[(String, f32)]) {
    let _gpu = crate::test_gpu::lock();
    let mut ui = iced_test::Simulator::with_size(real_font_settings(), app.window_size, app.view());
    let found = texts(&mut ui);
    for (label, size) in labels {
        let matched: Vec<_> = found.iter().filter(|t| &t.0 == label).collect();
        assert!(
            !matched.is_empty(),
            "'{label}' is on the screen ({:?})",
            app.lang
        );
        for (_, bounds, visible_bounds) in matched {
            let lines = label.lines().count() as f32;
            assert!(
                bounds.height < lines * size * 1.3 + 0.5,
                "'{label}' wraps ({:?}): {bounds:?}",
                app.lang
            );
            assert!(
                visible_bounds.is_some_and(|v| {
                    v.width >= bounds.width - 0.5 && v.height >= bounds.height - 0.5
                }),
                "'{label}' is cut off ({:?}): {bounds:?} {visible_bounds:?}",
                app.lang
            );
        }
    }
}

#[test]
fn test_export_dialogs_fit_in_both_languages() {
    use crate::canvas::CanvasShape;
    use crate::i18n::{self, Lang, Msg, tr};
    use crate::stereo::StereoMode;

    for lang in [Lang::En, Lang::Ja] {
        let at = |msg: Msg, size: f32| (tr(lang, msg).to_string(), size);
        let chips =
            |msgs: &[Msg]| -> Vec<(String, f32)> { msgs.iter().map(|&m| at(m, 12.0)).collect() };
        let canvas = [
            Msg::CanvasShapeLabel,
            Msg::CanvasPane,
            Msg::CanvasCustom,
            Msg::CanvasFraming,
            Msg::CanvasAsOnScreen,
            Msg::CanvasFitAll,
            Msg::Stereo,
            Msg::Angle,
            Msg::SwapEyes,
            Msg::EyesNormal,
            Msg::EyesSwapped,
            Msg::Cancel,
        ];
        let mut app = app_with_structure();
        app.lang = lang;

        // PNG（幅の候補がある形と、大きさを指定する形）
        app.png_dialog = true;
        app.png_options.stereo.mode = StereoMode::HalfSbs;
        let mut png = chips(&canvas);
        png.extend(chips(&[
            Msg::Smoothing,
            Msg::Off,
            Msg::Background,
            Msg::SceneColor,
            Msg::Transparent,
            Msg::ExportEllipsis,
        ]));
        png.push(at(Msg::DialogExportPng, 14.0));
        let mut with_width = png.clone();
        with_width.push(at(Msg::Width, 12.0));
        assert_dialog_fits(&app, &with_width);
        app.png_options.canvas.shape = CanvasShape::Custom;
        png.push(at(Msg::CanvasSizeLabel, 12.0));
        assert_dialog_fits(&app, &png);
        app.png_dialog = false;

        // SVG
        app.svg_dialog = true;
        let mut svg = chips(&[
            Msg::CanvasShapeLabel,
            Msg::CanvasFraming,
            Msg::Width,
            Msg::ExportEllipsis,
            Msg::Cancel,
        ]);
        svg.push(at(Msg::DialogExportSvg, 14.0));
        assert_dialog_fits(&app, &svg);
        app.svg_dialog = false;

        // アニメーション
        app.movie_dialog = true;
        app.movie_options.stereo.mode = StereoMode::HalfSbs;
        let mut movie = chips(&canvas);
        movie.extend(chips(&[
            Msg::MotionLabel,
            Msg::Spin,
            Msg::Rock,
            Msg::MotionFile,
            Msg::FileLabel,
            Msg::ChooseFile,
            Msg::FrameRate,
            Msg::Length,
            Msg::Width,
            Msg::Smoothing,
            Msg::MakeWithFfmpeg,
            Msg::FramesOnly,
            Msg::ChooseFolder,
        ]));
        movie.push(at(Msg::DialogExportAnimation, 14.0));
        movie.push((i18n::movie_frames_label(lang, app.frame_count()), 12.0));
        movie.push((i18n::seconds_label(lang, 12), 12.0));
        movie.push((tr(lang, Msg::NoFileChosen).to_string(), 11.0));
        assert_dialog_fits(&app, &movie);

        // 書き出し中の帯（保存先のフォルダーを選んでいる間も出る）
        assert!(click(&mut app, tr(lang, Msg::ChooseFolder)));
        let total = app.movie.as_ref().expect("a job").total;
        assert_dialog_fits(
            &app,
            &[
                (i18n::movie_progress_label(lang, 0, total), 13.0),
                at(Msg::Cancel, 12.0),
            ],
        );
    }
}

#[test]
fn test_share_confirm_and_plugin_dialogs_fit_in_both_languages() {
    use crate::i18n::{self, Lang, Msg, tr};
    use crate::plugin_list::{Row, State};
    use crate::share_dialog::{CreatedInvite, InviteInfo, ShareState};

    for lang in [Lang::En, Lang::Ja] {
        let at = |msg: Msg, size: f32| (tr(lang, msg).to_string(), size);
        let mut app = Yui {
            lang,
            ..Yui::default()
        };

        // Share
        app.share_dialog = Some(ShareState {
            created: Some(CreatedInvite {
                token: "f".repeat(64),
                id: "abc123def456".into(),
                role: "viewer".into(),
                expires_in_secs: 86_400,
            }),
            invites: vec![InviteInfo {
                id: "abc123def456".into(),
                role: "viewer".into(),
                expires_in_secs: 86_390,
            }],
            ..ShareState::default()
        });
        assert_dialog_fits(
            &app,
            &[
                at(Msg::ShareTitle, 14.0),
                at(Msg::ShareRole, 12.0),
                at(Msg::RoleViewer, 12.0),
                at(Msg::RoleEditor, 12.0),
                at(Msg::ShareValidFor, 12.0),
                at(Msg::LifetimeHour, 12.0),
                at(Msg::LifetimeWeek, 12.0),
                at(Msg::CreateInvitation, 12.0),
                at(Msg::CopyLink, 12.0),
                at(Msg::CopyToken, 12.0),
                at(Msg::ActiveInvitations, 12.0),
                at(Msg::Refresh, 12.0),
                (
                    i18n::invite_row_label(lang, "viewer", "abc123def456", 86_390),
                    11.0,
                ),
                at(Msg::Revoke, 11.0),
                at(Msg::Close, 12.0),
            ],
        );
        app.share_dialog = None;

        // 閉じるときと、終了するときの確認
        let _ = app.update(Message::MenuAction(MenuAction::FileNewTextFile));
        let _ = app.update(Message::MenuAction(MenuAction::FileNewTextFile));
        let ids = app.documents.ids();
        for &id in &ids {
            app.documents.get_mut(id).expect("a document").is_dirty = true;
        }
        app.pending_close = Some(ids[0]);
        assert_dialog_fits(
            &app,
            &[
                (i18n::close_confirm_label(lang, "Untitled-1"), 14.0),
                at(Msg::UnsavedDetail, 12.0),
                at(Msg::Save, 12.0),
                at(Msg::DontSave, 12.0),
                at(Msg::Cancel, 12.0),
            ],
        );
        app.pending_close = None;
        app.quit_dialog = true;
        let names = app.unsaved_file_names();
        assert_dialog_fits(
            &app,
            &[
                (i18n::quit_confirm_label(lang, 2), 14.0),
                (
                    crate::text_editor_pane::quit_dialog_detail(&names, lang),
                    12.0,
                ),
                at(Msg::SaveAll, 12.0),
                at(Msg::DontSave, 12.0),
                at(Msg::Cancel, 12.0),
            ],
        );
        app.quit_dialog = false;

        // プラグインの一覧（名前などのプラグインが出す文字は訳さない）
        app.plugin_rows = vec![Row {
            name: "hello-yui".into(),
            version: "0.1.0".into(),
            author: "YUI project".into(),
            description: "Adds View > Say hello.".into(),
            enabled: true,
            state: State::Enabled,
        }];
        app.plugin_notice = Some(tr(lang, Msg::PluginSaved).to_string());
        app.show_plugins = true;
        assert_dialog_fits(
            &app,
            &[
                at(Msg::PluginsTitle, 20.0),
                ("hello-yui".to_string(), 14.0),
                (i18n::plugin_meta_label(lang, "0.1.0", "YUI project"), 11.0),
                ("Adds View > Say hello.".to_string(), 12.0),
                at(Msg::PluginEnabled, 12.0),
                at(Msg::Disable, 12.0),
                at(Msg::PluginSaved, 12.0),
                at(Msg::RestartToApply, 11.0),
                at(Msg::OpenPluginLog, 13.0),
                at(Msg::Close, 13.0),
            ],
        );
    }
}

#[test]
fn test_inspector_switches_between_english_and_japanese() {
    use crate::i18n::Lang;
    use yui_core::representation::{ColorScheme, Representation, RepresentationKind};

    let mut app = app_with_structure();
    app.state.representations = vec![Representation::new(
        "rep_x",
        yui_core::selector::Selector::All,
        RepresentationKind::Interaction,
        ColorScheme::SecondaryStructure,
    )];
    let en = [
        "Representations",
        "(1 items)",
        "+ Add",
        "Selection:",
        "Kind:",
        "Interactions",
        "Types:",
        "All (4 kinds)",
        "H-bond",
        "Salt bridge",
        "CH-π",
        "Disulfide",
        "Color:",
        "SecondaryStructure",
        "Element",
        "Chain",
        "Residue",
        "SS",
        "Uniform",
        "Opacity:",
        "Cartoon",
        "Spacefill",
    ];
    let ja = [
        "表示形式",
        "(1 件)",
        "+ 追加",
        "選択:",
        "形式:",
        "相互作用",
        "種類:",
        "すべて (4 種類)",
        "水素結合",
        "塩橋",
        "CH-π",
        "ジスルフィド結合",
        "色分け:",
        "二次構造",
        "元素",
        "鎖",
        "残基",
        "SS",
        "単色",
        "不透明度:",
        "Cartoon",
        "Spacefill",
    ];
    for (lang, expected) in [(Lang::En, &en[..]), (Lang::Ja, &ja[..])] {
        app.lang = lang;
        for text in expected {
            assert!(visible(&app, text), "missing '{text}' ({lang:?})");
        }
    }
    assert_fit_in_one_line(
        &app,
        &[
            ("表示形式", 13.0),
            ("+ 追加", 11.0),
            ("形式:", 10.0),
            ("色分け:", 10.0),
            ("不透明度:", 10.0),
            ("相互作用", 10.0),
            ("ジスルフィド結合", 10.0),
            ("単色", 10.0),
        ],
    );

    // 日本語のボタンを押しても、保存される値は変わらない
    assert!(click(&mut app, "単色"));
    assert!(matches!(
        app.state.representations[0].color,
        ColorScheme::Uniform(_)
    ));
    assert_eq!(app.state.representations[0].id, "rep_x");

    // 1 つもないときの案内文
    app.state.representations.clear();
    for text in [
        "表示形式がありません",
        "上の「+ 追加」を押すほか、",
        "右クリックでも作れます",
    ] {
        assert!(visible(&app, text), "missing '{text}'");
    }
    app.lang = Lang::En;
    assert!(visible(&app, "No representations"));
    assert!(visible(&app, "Click '+ Add' above to create one,"));
}

#[test]
fn test_hints_quote_the_japanese_item_names_and_do_not_wrap() {
    use crate::i18n::{Lang, Msg, tr};

    let hint = tr(Lang::Ja, Msg::NoStructureHint);
    let open = tr(Lang::Ja, Msg::OpenYamlState);
    assert!(hint.contains(&format!("「ファイル > {open}」")), "{hint}");
    let save = tr(Lang::Ja, Msg::SaveAsNamedSelection);
    let named = tr(Lang::Ja, Msg::NamedSelectionHint);
    assert!(named.contains(&format!("「{save}」")), "{named}");

    // どの行も折り返さない（書いた改行の数だけの高さになる）
    let app = Yui {
        lang: Lang::Ja,
        ..Yui::default()
    };
    let _gpu = crate::test_gpu::lock();
    let mut ui = iced_test::Simulator::with_size(real_font_settings(), app.window_size, app.view());
    let found = texts(&mut ui);
    let height = found
        .iter()
        .find(|t| t.0 == hint)
        .map(|t| t.1.height)
        .expect("the hint is on the screen");
    let lines = hint.lines().count() as f32;
    assert!(
        height < lines * 14.0 * 1.3 + 0.5,
        "the hint wraps: {height}"
    );
}

#[test]
fn test_context_menus_and_open_with_bar_switch_to_japanese() {
    use crate::i18n::Lang;

    let mut app = app_with_structure();
    app.lang = Lang::Ja;

    app.tree_context_menu = Some((
        [200.0, 150.0],
        TreeContextTarget {
            key: "c:1:A".to_string(),
            label: "Chain A".to_string(),
            selector: yui_core::selector::Selector::All,
        },
    ));
    assert_fit_in_one_line(
        &app,
        &[
            ("ツリー項目のメニュー", 11.0),
            ("選択して強調", 11.0),
            ("名前付き選択として保存", 11.0),
            ("表示:", 11.0),
        ],
    );
    app.tree_context_menu = None;

    app.context_menu = Some((
        [200.0, 150.0],
        ContextMenuTarget {
            atom_id: 1,
            element: "C".to_string(),
            atom_name: "CA".to_string(),
            residue_name: "ALA".to_string(),
            residue_id: Some(1),
            chain_id: "A".to_string(),
            position: [0.0; 3],
        },
    ));
    assert_fit_in_one_line(
        &app,
        &[
            ("オブジェクトのメニュー", 11.0),
            ("原子を選択", 12.0),
            ("残基を選択", 12.0),
            ("残基を名前付き選択として保存", 11.0),
            ("原子を隠す", 12.0),
            ("単色 (黄)", 11.0),
        ],
    );
    app.context_menu = None;

    app.rep_context_menu = Some((
        [200.0, 150.0],
        RepContextTarget {
            index: 0,
            id: "rep_x".to_string(),
            kind: yui_core::RepresentationKind::Cartoon,
            visible: true,
        },
    ));
    assert_fit_in_one_line(
        &app,
        &[
            ("表示形式のメニュー", 11.0),
            ("表示形式を隠す", 11.0),
            ("削除", 11.0),
            ("二次構造", 11.0),
        ],
    );
    app.rep_context_menu = None;

    app.file_context_menu = Some((
        [200.0, 150.0],
        crate::file_open_dispatch::OpenWithTarget {
            path: "state.yaml".to_string(),
            handlers: vec![
                FileOpenHandler::WorkspaceStateImport,
                FileOpenHandler::TextEditor,
            ],
        },
    ));
    assert_fit_in_one_line(&app, &[("開き方", 11.0), ("ワークスペースの状態", 11.0)]);
    app.file_context_menu = None;

    // 画面の上に出る、開き方の帯
    app.pending_open_choice = Some((
        "a/run.xyz".to_string(),
        vec![FileOpenHandler::Trajectory, FileOpenHandler::TextEditor],
    ));
    assert_fit_in_one_line(
        &app,
        &[
            ("'run.xyz' の開き方:", 13.0),
            ("軌跡 (XYZ)", 12.0),
            ("キャンセル", 12.0),
        ],
    );
    app.lang = Lang::En;
    assert!(visible(&app, "Open 'run.xyz' with:"));
    assert!(visible(&app, "Trajectory (XYZ)"));
}

#[test]
fn test_structure_tree_switches_between_english_and_japanese() {
    use crate::i18n::Lang;
    use yui_core::atom_group::{iter_chains, iter_models};

    let mut app = app_with_models();
    let (model, chain, chains) = {
        let group = app.state.atom_group.as_ref().expect("a structure");
        let (model_key, model) = iter_models(group).next().expect("a model");
        let (chain_key, _) = iter_chains(model).next().expect("a chain");
        (
            model_key.to_string(),
            chain_key.to_string(),
            iter_chains(model).count(),
        )
    };
    app.structure_tree.expand(&format!("m:{model}"));

    assert!(visible(&app, "20 models"));
    assert!(visible(&app, "Model:"));
    assert!(visible(&app, "All"));
    assert!(visible(&app, &format!("Model {model}")));
    assert!(visible(&app, &format!("({chains} chains)")));
    assert!(visible(&app, &format!("Chain {chain}")));

    app.lang = Lang::Ja;
    assert!(visible(&app, "20 モデル"));
    assert!(visible(&app, &format!("モデル {model}")));
    assert!(visible(&app, &format!("({chains} 鎖)")));
    assert!(visible(&app, &format!("鎖 {chain}")));
    assert_fit_in_one_line(
        &app,
        &[("モデル:", 11.0), ("すべて", 10.0), ("20 モデル", 10.0)],
    );

    // 日本語の行を選ぶと、状態の表示も日本語になる（アクションに載る名前は英語のまま）
    assert!(click(&mut app, &format!("モデル {model}")));
    let status = app.status_message.as_ref().expect("a status message");
    let wanted = format!("構造ツリーから モデル {model} を選択しました");
    assert!(status.text.contains(&wanted), "{}", status.text);
    assert!(click(&mut app, "すべて"));
    assert_eq!(app.state.active_model, None);
    assert!(visible(&app, "すべて (20)"));

    // 構造がないとき
    let mut empty = Yui::default();
    assert!(visible(&empty, "Structure Tree"));
    assert!(visible(&empty, "No structure loaded"));
    empty.lang = Lang::Ja;
    assert!(visible(&empty, "構造ツリー"));
    assert!(visible(&empty, "構造が読み込まれていません"));
    assert!(visible(&empty, "ペプチドや構造を読み込むと表示されます"));
}

#[test]
fn test_named_selections_and_project_tab_switch_languages() {
    use crate::i18n::Lang;
    use crate::project_tree_pane::{FsEntryItem, ProjectTreePaneMessage as T, TreeMode};

    let mut app = Yui::default();
    let show = |app: &mut Yui, view: ViewId| {
        let _ = app.update(Message::PaneTabSelected {
            pane: PaneKind::Left,
            view,
        });
        let _ = app.update(Message::TabDragEnded);
    };
    let both = |app: &mut Yui, en: &[&str], ja: &[&str]| {
        for (lang, expected) in [(Lang::En, en), (Lang::Ja, ja)] {
            app.lang = lang;
            for text in expected {
                assert!(visible(app, text), "missing '{text}' ({lang:?})");
            }
        }
    };

    show(&mut app, ViewId::NamedSelections);
    both(
        &mut app,
        &["No named selections yet."],
        &["名前付き選択はありません。"],
    );
    app.state
        .named_selections
        .insert("site_a".to_string(), yui_core::selector::Selector::All);
    both(&mut app, &["Apply", "All atoms"], &["適用", "すべての原子"]);

    show(&mut app, ViewId::ProjectTree);
    both(
        &mut app,
        &[
            "[Connecting...]",
            "Refresh",
            "Open Folder",
            "Connecting to the backend...",
        ],
        &[
            "[接続中...]",
            "更新",
            "フォルダーを開く",
            "バックエンドに接続中...",
        ],
    );

    app.project_tree.mode = TreeMode::LocalNative;
    both(
        &mut app,
        &[
            "[Local (No folder)]",
            "No folder is open.",
            "Open Folder...",
        ],
        &[
            "[ローカル (フォルダーなし)]",
            "フォルダーが開かれていません。",
            "フォルダーを開く...",
        ],
    );
    assert_fit_in_one_line(&app, &[("更新", 11.0), ("フォルダーを開く", 11.0)]);

    app.project_tree.mode = TreeMode::Backend;
    both(
        &mut app,
        &["[Backend FS]", "(Empty directory)"],
        &["[バックエンドのファイル]", "(空のディレクトリ)"],
    );

    let _ = app.update(Message::ProjectTreePaneMsg(T::InitLoaded(Ok(vec![
        FsEntryItem {
            name: "sub".to_string(),
            is_dir: true,
        },
    ]))));
    let _ = app.update(Message::ProjectTreePaneMsg(T::ToggleExpanded(
        "sub".to_string(),
    )));
    both(&mut app, &["Loading..."], &["読み込み中..."]);
}

#[test]
fn test_log_viewer_switches_languages_including_the_shown_status() {
    use crate::i18n::LanguageSetting;
    use crate::log_viewer::{LogStreamMessage, LogViewerMessage as L};

    let mut app = Yui::default();
    let _ = app.update(Message::PaneTabSelected {
        pane: PaneKind::Bottom,
        view: ViewId::LogViewer,
    });
    let _ = app.update(Message::TabDragEnded);
    let set = |app: &mut Yui, setting| {
        let _ = app.update(Message::MenuAction(MenuAction::ViewSetLanguage(setting)));
    };

    let en = [
        "Path:",
        "Filter:",
        "Connect",
        "Auto Scroll: ON",
        "Clear",
        "Idle (enter log file path and click Connect)",
    ];
    let ja = [
        "パス:",
        "絞り込み:",
        "接続",
        "自動スクロール: ON",
        "消去",
        "待機中 (パスを入力して「接続」)",
    ];
    for text in en {
        assert!(visible(&app, text), "missing '{text}'");
    }
    set(&mut app, LanguageSetting::Ja);
    for text in ja {
        assert!(visible(&app, text), "missing '{text}'");
    }
    assert_fit_in_one_line(&app, &ja.map(|t| (t, 12.0)));

    // すでに出ている状態の表示も、言語を切り替えると変わる
    let _ = app.update(Message::LogViewerMsg(L::ConnectPressed));
    let _ = app.update(Message::LogViewerMsg(L::StreamMessageReceived(
        LogStreamMessage::Waiting {
            path: "job.log".to_string(),
        },
    )));
    let waiting_ja = "'job.log' の作成を待っています...";
    assert!(visible(&app, waiting_ja));
    assert_fit_in_one_line(&app, &[("切断", 12.0), (waiting_ja, 12.0)]);
    set(&mut app, LanguageSetting::En);
    assert!(visible(&app, "Waiting for 'job.log' to be created..."));
    assert!(!visible(&app, waiting_ja));

    set(&mut app, LanguageSetting::Ja);
    assert!(click(&mut app, "自動スクロール: ON"));
    assert!(visible(&app, "自動スクロール: OFF"));
}

#[test]
fn test_terminal_switches_languages_including_the_shown_status() {
    use crate::i18n::Lang;
    use crate::terminal_pane::TerminalPaneMessage as T;

    let mut app = Yui::default();
    let _ = app.update(Message::PaneTabSelected {
        pane: PaneKind::Bottom,
        view: ViewId::Terminal,
    });
    let _ = app.update(Message::TabDragEnded);

    let en = [
        "Connect (Host)",
        "Hide input line",
        "Disconnected (click Connect to start Host shell)",
        "Send ⏎",
        "Copy",
        "Paste",
    ];
    let ja = [
        "接続 (ホスト)",
        "入力欄を隠す",
        "未接続 (「接続 (ホスト)」でホストのシェルを起動)",
        "送信 ⏎",
        "コピー",
        "貼り付け",
    ];
    for (lang, expected) in [(Lang::En, en), (Lang::Ja, ja)] {
        app.lang = lang;
        for text in expected {
            assert!(visible(&app, text), "missing '{text}' ({lang:?})");
        }
    }
    assert!(visible(&app, "接続 (ローカルのシェル)"));
    assert_fit_in_one_line(&app, &ja.map(|t| (t, 12.0)));
    assert_fit_in_one_line(&app, &[("接続 (ローカルのシェル)", 12.0)]);

    // すでに出ている状態の表示と、履歴の案内
    let _ = app.update(Message::TerminalPaneMsg(T::Connected));
    for i in 0..60 {
        app.terminal_pane
            .process_output(format!("line{i}\r\n").as_bytes());
    }
    app.terminal_pane.scroll_back(3);
    let connected_ja = "接続済み (ホストの PTY が動作中)";
    let history_ja = "履歴: 3 行前を表示中 (入力か Shift+PageDown で戻る)";
    assert!(visible(&app, connected_ja));
    assert!(visible(&app, history_ja));
    assert_fit_in_one_line(&app, &[(connected_ja, 12.0), (history_ja, 12.0)]);
    app.lang = Lang::En;
    assert!(visible(&app, "Connected (Host PTY Active)"));
    assert!(visible(
        &app,
        "History: 3 lines up (type, or Shift+PageDown, to return)"
    ));
}

/// 再生バーのフレーム名 `label` が、1 行であることを確かめる。
/// 同じ文字はほかの場所にもあるので、再生バーにしかない `fps` の文字と同じ行にあるものを、
/// 再生バーのものとする（バーの中身は上下の中央で揃うので、折り返しても中心はずれない）
fn assert_playback_frame_fits(app: &Yui, label: &str, fps: &str) {
    let _gpu = crate::test_gpu::lock();
    let mut ui = iced_test::Simulator::with_size(real_font_settings(), app.window_size, app.view());
    let found = texts(&mut ui);
    let row_y = found
        .iter()
        .find(|t| t.0 == fps)
        .map(|t| t.1.center_y())
        .expect("the fps text is on the screen");
    let heights: Vec<f32> = found
        .iter()
        .filter(|t| t.0 == label && (t.1.center_y() - row_y).abs() < 1.0)
        .map(|t| t.1.height)
        .collect();
    assert_eq!(heights.len(), 1, "'{label}' is on the playback bar");
    assert!(
        heights[0] < 11.0 * 1.3 + 0.5,
        "'{label}' wraps on the playback bar: {heights:?}"
    );
}

#[test]
fn test_playback_bar_switches_languages_and_fits() {
    use crate::i18n::Lang;

    let mut app = app_with_models();
    for text in ["Play", "Loop: Repeat", "model_1 (1/20)"] {
        assert!(visible(&app, text), "missing '{text}'");
    }
    app.lang = Lang::Ja;
    let fps = format!("{} fps", app.playback.fps);
    assert_fit_in_one_line(
        &app,
        &[
            ("再生", 11.0),
            ("ループ: 繰り返し", 11.0),
            // 同じ文字が、構造ツリー（大きさ 11）とステータスバー（大きさ 12）にもあるので、
            // ここでは、大きい方の 1 行の高さまでを許す（2 行なら、どれでも超える）
            ("model_1 (1/20)", 12.0),
            (&fps, 11.0),
        ],
    );
    // 再生バーの側が 1 行（大きさ 11）であることは、別に確かめる
    assert_playback_frame_fits(&app, "model_1 (1/20)", &fps);
    assert!(click(&mut app, "ループ: 繰り返し"));
    assert!(visible(&app, "ループ: 往復"));
    assert!(click(&mut app, "再生"));
    assert!(app.playback.playing);
    assert_fit_in_one_line(&app, &[("一時停止", 11.0), ("ループ: 往復", 11.0)]);
}

#[test]
fn test_playback_bar_stays_inside_the_center_pane_at_narrow_widths() {
    use crate::i18n::{self, Lang, Msg, tr};

    for width in [700.0, 1024.0] {
        for lang in [Lang::En, Lang::Ja] {
            let mut app = app_with_models();
            app.lang = lang;
            app.window_size = iced::Size::new(width, 768.0);
            let loop_text = i18n::loop_label(lang, app.playback.loop_mode);
            let fps = format!("{} fps", app.playback.fps);

            let _gpu = crate::test_gpu::lock();
            let mut ui =
                iced_test::Simulator::with_size(real_font_settings(), app.window_size, app.view());
            let found = texts(&mut ui);
            // 右の区画の見出し・タブの左端と、下の区画の見出しの上端
            let right_pane = found
                .iter()
                .filter(|t| t.0 == tr(lang, Msg::Inspector))
                .map(|t| t.1.x)
                .fold(f32::INFINITY, f32::min);
            let bottom_pane = found
                .iter()
                .find(|t| t.0 == tr(lang, Msg::BottomPanels))
                .map(|t| t.1.y)
                .expect("the bottom pane title");
            for label in [
                "|◀",
                tr(lang, Msg::Play),
                "▶|",
                fps.as_str(),
                loop_text.as_str(),
            ] {
                let (_, bounds, visible_bounds) = found
                    .iter()
                    .find(|t| t.0 == label)
                    .unwrap_or_else(|| panic!("'{label}' is on the screen ({lang:?} {width})"));
                assert!(
                    bounds.height < 11.0 * 1.3 + 0.5,
                    "'{label}' wraps ({lang:?} {width}): {bounds:?}"
                );
                assert!(
                    visible_bounds.is_some_and(|v| {
                        v.width >= bounds.width - 0.5 && v.height >= bounds.height - 0.5
                    }),
                    "'{label}' is cut off ({lang:?} {width}): {bounds:?} {visible_bounds:?}"
                );
                // 見出しの左の余白 (8) の分を引いた位置が、中央の区画の右端
                assert!(
                    bounds.x + bounds.width <= right_pane - 8.0
                        && bounds.y + bounds.height <= bottom_pane,
                    "'{label}' leaves the center pane ({lang:?} {width}): {bounds:?}"
                );
            }
        }
    }
}

#[test]
fn test_the_left_heading_and_tab_wrap_inside_a_narrow_pane() {
    use crate::i18n::{Lang, Msg, tr};

    let app = Yui {
        lang: Lang::Ja,
        window_size: iced::Size::new(700.0, 768.0),
        ..Yui::default()
    };
    let _gpu = crate::test_gpu::lock();
    let mut ui = iced_test::Simulator::with_size(real_font_settings(), app.window_size, app.view());
    let found = texts(&mut ui);
    // 中央の区画の見出しの左の余白 (8) の分を引いた位置が、左の区画の右端
    let right_edge = found
        .iter()
        .filter(|t| t.0 == tr(Lang::Ja, Msg::Viewport3d))
        .map(|t| t.1.x)
        .fold(f32::INFINITY, f32::min)
        - 8.0;
    let heading: Vec<_> = found
        .iter()
        .filter(|t| t.0 == tr(Lang::Ja, Msg::ExplorerPlaybook))
        .collect();
    assert_eq!(heading.len(), 2, "the pane title and the tab");
    for (_, bounds, _) in heading {
        assert!(
            bounds.x + bounds.width <= right_edge,
            "{bounds:?} {right_edge}"
        );
        // 文字の枠は区画の幅に丸められるので、折り返していること（2 行以上）も確かめる
        assert!(bounds.height > 12.0 * 1.3 + 0.5, "{bounds:?}");
    }
}

#[test]
fn test_about_dialog_switches_languages_and_fits() {
    use crate::i18n::{self, Lang, Msg, tr};
    let build = crate::menu_bar::build_id_text(env!("YUI_GIT_HASH"), env!("YUI_GIT_DIRTY") == "1");
    for lang in [Lang::En, Lang::Ja] {
        let mut app = Yui {
            lang,
            ..Yui::default()
        };
        let _ = app.update(Message::MenuAction(MenuAction::HelpAbout));
        assert_dialog_fits(
            &app,
            &[
                (
                    i18n::about_version_label(lang, env!("CARGO_PKG_VERSION")),
                    13.0,
                ),
                (i18n::about_build_label(lang, &build), 12.0),
                (tr(lang, Msg::AboutReleaseScheme).to_string(), 12.0),
                (tr(lang, Msg::AboutLicense).to_string(), 12.0),
                ("  OK  ".to_string(), 13.0),
            ],
        );
        // 説明の文は、英語では 2 行に折り返してよい。画面にあることだけを確かめる
        assert!(visible(&app, tr(lang, Msg::AboutDescription)));
        shot(&app, &format!("about-{lang:?}"));
    }
}

#[test]
fn test_controls_dialog_does_not_wrap_and_scrolls_to_the_end_in_both_languages() {
    use crate::i18n::{Lang, Msg, tr};
    use crate::menu_bar::CONTROL_SECTIONS;
    for lang in [Lang::En, Lang::Ja] {
        let mut app = app_with_structure();
        app.lang = lang;
        app.window_size = iced::Size::new(1024.0, 768.0);
        let _ = app.update(Message::MenuAction(MenuAction::HelpControls));
        shot(&app, &format!("controls-{lang:?}"));

        let _gpu = crate::test_gpu::lock();
        let mut ui =
            iced_test::Simulator::with_size(real_font_settings(), app.window_size, app.view());
        let found = texts(&mut ui);
        let mut labels = vec![(tr(lang, Msg::MouseAndKeyboardTitle), 20.0)];
        for &(heading, rows) in CONTROL_SECTIONS {
            labels.push((tr(lang, heading), 13.0));
            for &(keys, action) in rows {
                labels.push((tr(lang, keys), 12.0));
                labels.push((tr(lang, action), 12.0));
            }
        }
        for (label, size) in labels {
            let matched: Vec<_> = found.iter().filter(|t| t.0 == label).collect();
            assert!(!matched.is_empty(), "'{label}' is in the dialog ({lang:?})");
            for (_, bounds, visible_bounds) in matched {
                assert!(
                    bounds.height < size * 1.3 + 0.5,
                    "'{label}' wraps ({lang:?}): {bounds:?}"
                );
                // 見えている行は、横に切れていない（縦は、スクロールの端で切れてよい）
                assert!(
                    visible_bounds.is_none_or(|v| v.width >= bounds.width - 0.5),
                    "'{label}' is cut off ({lang:?}): {bounds:?} {visible_bounds:?}"
                );
            }
        }

        // 下まで回すと、最後の行と OK ボタンの全体が見える
        let last = tr(lang, Msg::ActionScrollHistory);
        ui.point_at(iced::Point::new(512.0, 384.0));
        let _ = ui.simulate([iced::Event::Mouse(iced::mouse::Event::WheelScrolled {
            delta: iced::mouse::ScrollDelta::Pixels { x: 0.0, y: -5000.0 },
        })]);
        let found = texts(&mut ui);
        for label in [last, "  OK  "] {
            assert!(
                found
                    .iter()
                    .any(|t| t.0 == label && t.2.is_some_and(|v| v.height >= t.1.height - 0.5)),
                "'{label}' can be reached ({lang:?})"
            );
        }
    }
}

#[test]
fn test_cube_card_switches_languages_and_fits() {
    use crate::i18n::{self, Lang, Msg, tr};
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../core/tests/data/orbitals.cube"
    ))
    .unwrap();
    let set = std::sync::Arc::new(yui_core::cube_iso::CubeSet::parse(&text).unwrap());
    let mut app = Yui::default();
    let _ = app.update(Message::CubeOpened(Ok(Some((
        "orbitals.cube".into(),
        set,
        None,
    )))));
    for lang in [Lang::En, Lang::Ja] {
        app.lang = lang;
        // 計算が終わる前は、読み込み中
        if app.cube.as_ref().is_some_and(|c| c.shown.is_none()) {
            assert!(visible(&app, tr(lang, Msg::Loading)));
        }
    }
    let cube = app.cube.as_ref().unwrap();
    let job = crate::cube_view::CubeJob {
        set: cube.set.clone(),
        dataset: 0,
        grid: None,
        isolevel: None,
    };
    let _ = app.update(Message::CubeJobDone(crate::cube_view::run_job(job)));
    for lang in [Lang::En, Lang::Ja] {
        app.lang = lang;
        let mut labels: Vec<(String, f32)> = [
            Msg::IsolevelLabel,
            Msg::PositiveColorLabel,
            Msg::NegativeColorLabel,
            Msg::OpacityLabel,
        ]
        .iter()
        .map(|&m| (tr(lang, m).to_string(), 12.0))
        .collect();
        labels.push((i18n::orbital_label(lang, 1, 1, 2), 11.0));
        assert_dialog_fits(&app, &labels);
        shot(&app, &format!("cube_card-{lang:?}"));
    }
}

#[test]
fn test_plot_tabs_switch_languages() {
    use crate::i18n::{Lang, Msg, tr};
    use crate::pane_view::PlotKind;
    for (kind, msg) in [
        (PlotKind::Ramachandran, Msg::NoResiduesToPlot),
        (PlotKind::Pytools, Msg::NoPlotOpen),
    ] {
        for lang in [Lang::En, Lang::Ja] {
            let mut app = Yui {
                lang,
                ..Yui::default()
            };
            let _ = app.update(Message::MenuAction(MenuAction::ViewOpenPlot(kind)));
            assert!(visible(&app, tr(lang, msg)), "{kind:?} {lang:?}");
        }
    }
}

#[test]
fn test_pane_titles_tabs_and_editor_buttons_fit_in_one_line_in_both_languages() {
    use crate::i18n::{Lang, Msg, tr};

    for lang in [Lang::En, Lang::Ja] {
        let mut app = app_with_structure();
        app.lang = lang;
        let _ = app.update(Message::MenuAction(MenuAction::FileNewTextFile));
        let _ = app.update(Message::MenuAction(MenuAction::ViewToggleEditorSplit));

        let _gpu = crate::test_gpu::lock();
        let mut ui =
            iced_test::Simulator::with_size(real_font_settings(), app.window_size, app.view());
        let found = texts(&mut ui);

        let tab_size = crate::ui_style::ui_settings().tab_font_size;
        let labels = [
            (tr(lang, Msg::ExplorerPlaybook), 12.0_f32.max(tab_size)),
            (tr(lang, Msg::NamedSelections), tab_size),
            (tr(lang, Msg::Project), tab_size),
            (tr(lang, Msg::Viewport3d), 12.0_f32.max(tab_size)),
            (tr(lang, Msg::Viewport3d2), 12.0_f32.max(tab_size)),
            (tr(lang, Msg::Inspector), 12.0_f32.max(tab_size)),
            (tr(lang, Msg::BottomPanels), 12.0),
            (tr(lang, Msg::LogViewer), tab_size),
            (tr(lang, Msg::PythonConsole), tab_size),
            (tr(lang, Msg::Terminal), tab_size),
            (tr(lang, Msg::AiChat), tab_size),
            (tr(lang, Msg::Save), 12.0),
            (tr(lang, Msg::SaveAs), 12.0),
        ];

        for (label, size) in labels {
            let heights: Vec<f32> = found
                .iter()
                .filter(|t| t.0 == label)
                .map(|t| t.1.height)
                .collect();
            assert!(!heights.is_empty(), "'{label}' is on the screen ({lang:?})");
            assert!(
                heights.iter().all(|h| *h < size * 1.3 + 0.5),
                "'{label}' wraps ({lang:?}): {heights:?}"
            );
        }
    }
}
