//! 画面の言語（日本語・英語）の切り替え。
//!
//! 訳は `Msg` ごとに `en` / `ja` の `match` で持つ。`_` の腕は使わないので、項目を足して訳を書き忘れると
//! コンパイルできない。日本語が無い項目（`ja` が `None`）は、英語を表示する。

/// 表示に使う言語
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    Ja,
}

/// 利用者が選ぶ言語の設定（`ui.language`）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LanguageSetting {
    /// OS（ブラウザ）の言語に合わせる
    #[default]
    Auto,
    En,
    Ja,
}

impl LanguageSetting {
    /// 設定の文字列（"auto" / "en" / "ja"。大文字・小文字と前後の空白は無視する）を読む
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "en" => Some(Self::En),
            "ja" => Some(Self::Ja),
            _ => None,
        }
    }

    /// 設定に書く文字列
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::En => "en",
            Self::Ja => "ja",
        }
    }

    /// 実際に使う言語を決める。`Auto` のときだけ、OS（ブラウザ）の言語を読む。
    pub fn resolve(self) -> Lang {
        match self {
            Self::Auto => resolve_locales(sys_locale::get_locales()),
            Self::En => Lang::En,
            Self::Ja => Lang::Ja,
        }
    }
}

/// 優先順に並んだロケール名の一覧から、言語を決める。
///
/// 先頭から見て、言語の部分（`-`、`_`、`.`、`@` より前）が "ja" か "en" の最初のものを採る。無ければ英語。
pub fn resolve_locales<I, S>(locales: I) -> Lang
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    for locale in locales {
        let language = locale
            .as_ref()
            .split(['-', '_', '.', '@'])
            .next()
            .unwrap_or_default();
        if language.eq_ignore_ascii_case("ja") {
            return Lang::Ja;
        }
        if language.eq_ignore_ascii_case("en") {
            return Lang::En;
        }
    }
    Lang::En
}

/// 言語の項目名。各言語の名前で固定なので、訳さない
pub const ENGLISH_NAME: &str = "English";
/// 言語の項目名。各言語の名前で固定なので、訳さない
pub const JAPANESE_NAME: &str = "日本語";

/// `Msg` と、その全部の一覧 `Msg::ALL` を一緒に作る（一覧の書き漏れを防ぐ）
macro_rules! define_messages {
    ($($name:ident,)*) => {
        /// 画面に出す文字列の識別子
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Msg {
            $($name,)*
        }

        impl Msg {
            /// すべての項目
            #[cfg_attr(not(test), allow(dead_code))] // 訳の抜けの検査に使う（テストで使う）
            pub const ALL: &'static [Msg] = &[$(Msg::$name,)*];
        }
    };
}

define_messages! {
    File,
    View,
    Help,
    New,
    OpenYamlState,
    SaveYamlState,
    SaveAsYaml,
    ExportStructure,
    ExportImageSvg,
    ExportImagePng,
    ExportAnimation,
    NoStructure,
    OpenTrajectory,
    CloseTrajectory,
    OpenCube,
    CloseCube,
    OpenPlot,
    NewTextFile,
    OpenTextFile,
    OpenSettingsFile,
    ShareSession,
    Quit,
    ResetCamera,
    BackgroundColor,
    BackgroundDark,
    BackgroundBlack,
    BackgroundWhite,
    BackgroundLightGray,
    Theme,
    ThemeDark,
    ThemeLight,
    SelectionHighlight,
    HighlightGlow,
    HighlightHalo,
    HighlightOff,
    ClearSelection,
    SaveSelectionAsNamed,
    Playback,
    Play,
    Pause,
    PreviousFrame,
    NextFrame,
    Loop,
    LoopOnce,
    LoopRepeat,
    LoopPingPong,
    Camera,
    ZoomToSelection,
    Spin,
    Rock,
    PlayMotion,
    PaneLeft,
    PaneRight,
    PaneBottom,
    SplitEditorRight,
    LinkViewportCameras,
    StereoView,
    PlotAtomPositions,
    RamachandranPlot,
    Plugins,
    MouseAndKeyboard,
    About,
    Language,
    LanguageAuto,
}

/// 英語の文字列
fn en(msg: Msg) -> &'static str {
    match msg {
        Msg::File => "File",
        Msg::View => "View",
        Msg::Help => "Help",
        Msg::New => "New  (Empty AppState)",
        Msg::OpenYamlState => "Open YAML State...",
        Msg::SaveYamlState => "Save YAML State",
        Msg::SaveAsYaml => "Save As YAML...",
        Msg::ExportStructure => "Export Structure...",
        Msg::ExportImageSvg => "Export Image (SVG)...",
        Msg::ExportImagePng => "Export Image (PNG)...",
        Msg::ExportAnimation => "Export Animation...",
        Msg::NoStructure => "(No structure)",
        Msg::OpenTrajectory => "Open Trajectory (XYZ)...",
        Msg::CloseTrajectory => "Close Trajectory",
        Msg::OpenCube => "Open CUBE (Isosurface)...",
        Msg::CloseCube => "Close CUBE",
        Msg::OpenPlot => "Open Plot (pytools)...",
        Msg::NewTextFile => "New Text File",
        Msg::OpenTextFile => "Open Text File...",
        Msg::OpenSettingsFile => "Open Settings File",
        Msg::ShareSession => "Share Session...",
        Msg::Quit => "Quit",
        Msg::ResetCamera => "Reset Camera",
        Msg::BackgroundColor => "Background Color:",
        Msg::BackgroundDark => "  Dark (Default)",
        Msg::BackgroundBlack => "  Black",
        Msg::BackgroundWhite => "  White",
        Msg::BackgroundLightGray => "  Light Gray",
        Msg::Theme => "Theme:",
        Msg::ThemeDark => "Dark",
        Msg::ThemeLight => "Light",
        Msg::SelectionHighlight => "Selection Highlight:",
        Msg::HighlightGlow => "Glow",
        Msg::HighlightHalo => "Halo",
        Msg::HighlightOff => "Off",
        Msg::ClearSelection => "Clear Selection",
        Msg::SaveSelectionAsNamed => "Save Selection as Named Selection",
        Msg::Playback => "Playback:",
        Msg::Play => "Play",
        Msg::Pause => "Pause",
        Msg::PreviousFrame => "Previous Frame",
        Msg::NextFrame => "Next Frame",
        Msg::Loop => "Loop:",
        Msg::LoopOnce => "Once",
        Msg::LoopRepeat => "Repeat",
        Msg::LoopPingPong => "Ping-pong",
        Msg::Camera => "Camera:",
        Msg::ZoomToSelection => "Zoom to Selection",
        Msg::Spin => "Spin",
        Msg::Rock => "Rock",
        Msg::PlayMotion => "Play Motion...",
        Msg::PaneLeft => "Explorer / Playbook (Left)",
        Msg::PaneRight => "Inspector (Right)",
        Msg::PaneBottom => "Bottom Panels (Terminal / Logs)",
        Msg::SplitEditorRight => "Split Editor Right",
        Msg::LinkViewportCameras => "Link Viewport Cameras",
        Msg::StereoView => "Stereo View (SBS)",
        Msg::PlotAtomPositions => "Plot: Atom Positions",
        Msg::RamachandranPlot => "Ramachandran Plot",
        Msg::Plugins => "Plugins...",
        Msg::MouseAndKeyboard => "Mouse & Keyboard...",
        Msg::About => "About YUI...",
        Msg::Language => "Language:",
        Msg::LanguageAuto => "Auto",
    }
}

/// 日本語の文字列。訳が無ければ `None`
fn ja(msg: Msg) -> Option<&'static str> {
    match msg {
        Msg::File => Some("ファイル"),
        Msg::View => Some("表示"),
        Msg::Help => Some("ヘルプ"),
        Msg::New => Some("新規 (空のワークスペース)"),
        Msg::OpenYamlState => Some("ワークスペースを開く (YAML)..."),
        Msg::SaveYamlState => Some("ワークスペースを保存 (YAML)"),
        Msg::SaveAsYaml => Some("名前を付けて保存 (YAML)..."),
        Msg::ExportStructure => Some("構造を書き出し..."),
        Msg::ExportImageSvg => Some("画像を書き出し (SVG)..."),
        Msg::ExportImagePng => Some("画像を書き出し (PNG)..."),
        Msg::ExportAnimation => Some("アニメーションを書き出し..."),
        Msg::NoStructure => Some("(構造なし)"),
        Msg::OpenTrajectory => Some("軌跡を開く (XYZ)..."),
        Msg::CloseTrajectory => Some("軌跡を閉じる"),
        Msg::OpenCube => Some("CUBE を開く (等値面)..."),
        Msg::CloseCube => Some("CUBE を閉じる"),
        Msg::OpenPlot => Some("グラフを開く (pytools)..."),
        Msg::NewTextFile => Some("新規テキストファイル"),
        Msg::OpenTextFile => Some("テキストファイルを開く..."),
        Msg::OpenSettingsFile => Some("設定ファイルを開く"),
        Msg::ShareSession => Some("セッションを共有..."),
        Msg::Quit => Some("終了"),
        Msg::ResetCamera => Some("視点をリセット"),
        Msg::BackgroundColor => Some("背景色:"),
        Msg::BackgroundDark => Some("  ダーク (既定)"),
        Msg::BackgroundBlack => Some("  黒"),
        Msg::BackgroundWhite => Some("  白"),
        Msg::BackgroundLightGray => Some("  薄い灰色"),
        Msg::Theme => Some("テーマ:"),
        Msg::ThemeDark => Some("ダーク"),
        Msg::ThemeLight => Some("ライト"),
        Msg::SelectionHighlight => Some("選択の強調:"),
        Msg::HighlightGlow => Some("グロー"),
        Msg::HighlightHalo => Some("ハロー"),
        Msg::HighlightOff => Some("なし"),
        Msg::ClearSelection => Some("選択を解除"),
        Msg::SaveSelectionAsNamed => Some("選択を名前付き選択として保存"),
        Msg::Playback => Some("再生:"),
        Msg::Play => Some("再生"),
        Msg::Pause => Some("一時停止"),
        Msg::PreviousFrame => Some("前のフレーム"),
        Msg::NextFrame => Some("次のフレーム"),
        Msg::Loop => Some("ループ:"),
        Msg::LoopOnce => Some("1 回"),
        Msg::LoopRepeat => Some("繰り返し"),
        Msg::LoopPingPong => Some("往復"),
        Msg::Camera => Some("視点:"),
        Msg::ZoomToSelection => Some("選択部分を拡大"),
        Msg::Spin => Some("回転"),
        Msg::Rock => Some("首振り"),
        Msg::PlayMotion => Some("動きを再生..."),
        Msg::PaneLeft => Some("エクスプローラー / Playbook (左)"),
        Msg::PaneRight => Some("インスペクター (右)"),
        Msg::PaneBottom => Some("下のパネル (ターミナル / ログ)"),
        Msg::SplitEditorRight => Some("エディターを右に分割"),
        Msg::LinkViewportCameras => Some("2 つの画面の視点を連動"),
        Msg::StereoView => Some("ステレオ表示 (SBS)"),
        Msg::PlotAtomPositions => Some("グラフ: 原子の座標"),
        Msg::RamachandranPlot => Some("Ramachandran プロット"),
        Msg::Plugins => Some("プラグイン..."),
        Msg::MouseAndKeyboard => Some("マウスとキーボード..."),
        Msg::About => Some("YUI について..."),
        Msg::Language => Some("言語:"),
        Msg::LanguageAuto => Some("自動"),
    }
}

/// 指定した言語の文字列。日本語が無ければ英語を返す。
pub fn tr(lang: Lang, msg: Msg) -> &'static str {
    match lang {
        Lang::En => en(msg),
        Lang::Ja => ja(msg).unwrap_or_else(|| en(msg)),
    }
}

/// 回転の速さの項目（`deg_per_sec` は 1 秒あたりの角度）
pub fn spin_speed_label(lang: Lang, deg_per_sec: f32) -> String {
    match lang {
        Lang::En => format!("Spin Speed: {deg_per_sec} deg/s"),
        Lang::Ja => format!("回転の速さ: {deg_per_sec} 度/秒"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_every_message_has_japanese() {
        let missing: Vec<Msg> = Msg::ALL
            .iter()
            .copied()
            .filter(|m| ja(*m).is_none())
            .collect();
        assert!(missing.is_empty(), "no Japanese: {missing:?}");
    }

    #[test]
    fn test_tr_selects_the_language() {
        assert_eq!(tr(Lang::En, Msg::File), "File");
        assert_eq!(tr(Lang::Ja, Msg::File), "ファイル");
        assert_eq!(spin_speed_label(Lang::En, 20.0), "Spin Speed: 20 deg/s");
        assert_eq!(spin_speed_label(Lang::Ja, 20.0), "回転の速さ: 20 度/秒");
    }

    #[test]
    fn test_language_setting_round_trips() {
        for setting in [
            LanguageSetting::Auto,
            LanguageSetting::En,
            LanguageSetting::Ja,
        ] {
            assert_eq!(LanguageSetting::parse(setting.as_str()), Some(setting));
        }
        assert_eq!(LanguageSetting::parse("fr"), None);
        // 指定した言語は、OS の言語によらない
        assert_eq!(LanguageSetting::En.resolve(), Lang::En);
        assert_eq!(LanguageSetting::Ja.resolve(), Lang::Ja);
    }

    #[test]
    fn test_resolve_locales() {
        assert_eq!(resolve_locales(["ja_JP.UTF-8"]), Lang::Ja);
        assert_eq!(resolve_locales(["JA@cjk"]), Lang::Ja);
        assert_eq!(resolve_locales(["C"]), Lang::En);
        assert_eq!(resolve_locales(["POSIX"]), Lang::En);
        assert_eq!(resolve_locales(["fr", "ja"]), Lang::Ja);
        assert_eq!(resolve_locales(["fr", "ja-JP"]), Lang::Ja);
        assert_eq!(resolve_locales(["en-US", "ja"]), Lang::En);
        assert_eq!(resolve_locales(Vec::<String>::new()), Lang::En);
    }

    #[test]
    fn test_bundled_font_has_glyphs_for_japanese() {
        let face = ttf_parser::Face::parse(include_bytes!("../assets/NotoSansJP.ttf"), 0)
            .expect("parse the bundled font");
        let mut texts: Vec<String> = Msg::ALL
            .iter()
            .filter_map(|m| ja(*m))
            .map(str::to_string)
            .collect();
        texts.push(JAPANESE_NAME.to_string());
        // 数字は、どの値でも表示できること
        texts.push(spin_speed_label(Lang::Ja, 1234567.0));
        texts.push(spin_speed_label(Lang::Ja, 890.5));
        for text in &texts {
            for c in text.chars() {
                assert!(
                    face.glyph_index(c).is_some(),
                    "no glyph for {c:?} in {text}"
                );
            }
        }
    }
}
