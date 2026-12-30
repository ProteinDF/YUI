//! 画面の言語（日本語・英語）の切り替え。
//!
//! 訳は `Msg` ごとに `en` / `ja` の `match` で持つ。`_` の腕は使わないので、項目を足して訳を書き忘れると
//! コンパイルできない。日本語が無い項目（`ja` が `None`）は、英語を表示する。

use crate::playback::LoopMode;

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
    ExplorerPlaybook,
    Inspector,
    BottomPanels,
    Editor,
    Viewport3d,
    Viewport3d2,
    NamedSelections,
    LogViewer,
    PythonConsole,
    Terminal,
    AiChat,
    Document,
    TextEditor,
    Project,
    PlotPytools,
    ClosedTab,
    Save,
    SaveAs,
    NoStructureHint,
    NoFileOpenHint,
    EmptyDockHint,
    FileClosed,
    PythonConsoleComingSoon,
    AiChatComingSoon,
    Representations,
    AddRepresentation,
    NoRepresentations,
    NoRepresentationsHintAdd,
    NoRepresentationsHintRightClick,
    SelectionLabel,
    KindLabel,
    ColorLabel,
    TypesLabel,
    OpacityLabel,
    Interactions,
    AllInteractionKinds,
    HydrogenBond,
    SaltBridge,
    Disulfide,
    Element,
    Chain,
    Residue,
    SecondaryStructure,
    Uniform,
    Helix,
    Sheet,
    LoopRegion,
    StructureTree,
    NoStructureLoaded,
    LoadStructureHint,
    ModelLabel,
    AllModels,
    NoNamedSelections,
    NamedSelectionHint,
    SelectionNamePlaceholder,
    Apply,
    AllAtoms,
    NoAtoms,
    AtomIds,
    AtomName,
    Range,
    Wildcard,
    Regex,
    Connecting,
    BackendFs,
    LocalFolder,
    LocalNoFolder,
    Unavailable,
    Refresh,
    OpenFolder,
    OpenFolderEllipsis,
    ProjectTreeUnavailable,
    ConnectingToBackend,
    NoFolderOpen,
    EmptyDirectory,
    Loading,
    LogPathLabel,
    LogPathPlaceholder,
    LogFilterLabel,
    LogFilterPlaceholder,
    Connect,
    Disconnect,
    AutoScrollOn,
    AutoScrollOff,
    Clear,
    LogIdle,
    Disconnected,
    LogStreamClosed,
    ConnectHost,
    ConnectLocalShell,
    HideInputLine,
    ShowInputLine,
    CommandPlaceholder,
    SendCommand,
    CopyText,
    PasteText,
    TerminalIdle,
    ConnectingPty,
    StartingLocalShell,
    ConnectedLocalShell,
    ConnectedHostPty,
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
        Msg::ExplorerPlaybook => "Explorer / Playbook",
        Msg::Inspector => "Inspector",
        Msg::BottomPanels => "Bottom Panels",
        Msg::Editor => "Editor",
        Msg::Viewport3d => "3D Viewport",
        Msg::Viewport3d2 => "3D Viewport 2",
        Msg::NamedSelections => "Named Selections",
        Msg::LogViewer => "Log Viewer",
        Msg::PythonConsole => "Python Console",
        Msg::Terminal => "Terminal",
        Msg::AiChat => "AI Chat",
        Msg::Document => "Document",
        Msg::TextEditor => "Text Editor",
        Msg::Project => "Project",
        Msg::PlotPytools => "Plot (pytools)",
        Msg::ClosedTab => "(closed)",
        Msg::Save => "Save",
        Msg::SaveAs => "Save As",
        Msg::NoStructureHint => {
            "No structure loaded. Open a file from the Project tab or File > Open."
        }
        Msg::NoFileOpenHint => {
            "No file open. Use File > Open Text File... or open a file from the Project tab."
        }
        Msg::EmptyDockHint => "Drag a tab here.",
        Msg::FileClosed => "This file has been closed.",
        Msg::PythonConsoleComingSoon => {
            "Python Console (Phase 3 Native / WASM-ready Console - Coming soon)"
        }
        Msg::AiChatComingSoon => "AI Chat (Phase 6b Assistant - Coming soon)",
        Msg::Representations => "Representations",
        Msg::AddRepresentation => "+ Add",
        Msg::NoRepresentations => "No representations",
        Msg::NoRepresentationsHintAdd => "Click '+ Add' above to create one,",
        Msg::NoRepresentationsHintRightClick => "or right-click objects in 3D Viewport / Tree",
        Msg::SelectionLabel => "Selection:",
        Msg::KindLabel => "Kind:",
        Msg::ColorLabel => "Color:",
        Msg::TypesLabel => "Types:",
        Msg::OpacityLabel => "Opacity:",
        Msg::Interactions => "Interactions",
        Msg::AllInteractionKinds => "All (4 kinds)",
        Msg::HydrogenBond => "H-bond",
        Msg::SaltBridge => "Salt bridge",
        Msg::Disulfide => "Disulfide",
        Msg::Element => "Element",
        Msg::Chain => "Chain",
        Msg::Residue => "Residue",
        Msg::SecondaryStructure => "SecondaryStructure",
        Msg::Uniform => "Uniform",
        Msg::Helix => "Helix",
        Msg::Sheet => "Sheet",
        Msg::LoopRegion => "Loop",
        Msg::StructureTree => "Structure Tree",
        Msg::NoStructureLoaded => "No structure loaded",
        Msg::LoadStructureHint => "Load a peptide or structure to explore",
        Msg::ModelLabel => "Model:",
        Msg::AllModels => "All",
        Msg::NoNamedSelections => "No named selections yet.",
        // 右クリックのメニューは英語のままなので、項目名はどちらの言語でも英語で書く
        Msg::NamedSelectionHint => {
            "Right-click a structure tree node or 3D atom and choose \"Save as Named Selection\" to create one."
        }
        Msg::SelectionNamePlaceholder => "Selection name...",
        Msg::Apply => "Apply",
        Msg::AllAtoms => "All atoms",
        Msg::NoAtoms => "No atoms",
        Msg::AtomIds => "Atom IDs",
        Msg::AtomName => "Name",
        Msg::Range => "Range",
        Msg::Wildcard => "Wildcard",
        Msg::Regex => "Regex",
        Msg::Connecting => "Connecting...",
        Msg::BackendFs => "Backend FS",
        Msg::LocalFolder => "Local",
        Msg::LocalNoFolder => "Local (No folder)",
        Msg::Unavailable => "Unavailable",
        Msg::Refresh => "Refresh",
        Msg::OpenFolder => "Open Folder",
        Msg::OpenFolderEllipsis => "Open Folder...",
        Msg::ProjectTreeUnavailable => {
            "The project tree is not available in the WebAssembly build because the backend cannot be reached."
        }
        Msg::ConnectingToBackend => "Connecting to the backend...",
        Msg::NoFolderOpen => "No folder is open.",
        Msg::EmptyDirectory => "(Empty directory)",
        Msg::Loading => "Loading...",
        Msg::LogPathLabel => "Path:",
        Msg::LogPathPlaceholder => "e.g. job.log",
        Msg::LogFilterLabel => "Filter:",
        Msg::LogFilterPlaceholder => "Search/filter lines...",
        Msg::Connect => "Connect",
        Msg::Disconnect => "Disconnect",
        Msg::AutoScrollOn => "Auto Scroll: ON",
        Msg::AutoScrollOff => "Auto Scroll: OFF",
        Msg::Clear => "Clear",
        Msg::LogIdle => "Idle (enter log file path and click Connect)",
        Msg::Disconnected => "Disconnected",
        Msg::LogStreamClosed => "Stream closed / Disconnected",
        Msg::ConnectHost => "Connect (Host)",
        Msg::ConnectLocalShell => "Connect (Local shell)",
        Msg::HideInputLine => "Hide input line",
        Msg::ShowInputLine => "Show input line",
        Msg::CommandPlaceholder => "Type command here and press Enter...",
        Msg::SendCommand => "Send",
        Msg::CopyText => "Copy",
        Msg::PasteText => "Paste",
        Msg::TerminalIdle => "Disconnected (click Connect to start Host shell)",
        Msg::ConnectingPty => "Connecting to PTY session...",
        Msg::StartingLocalShell => "Starting the local shell...",
        Msg::ConnectedLocalShell => "Connected (local shell)",
        Msg::ConnectedHostPty => "Connected (Host PTY Active)",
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
        Msg::ExplorerPlaybook => Some("エクスプローラー / Playbook"),
        Msg::Inspector => Some("インスペクター"),
        Msg::BottomPanels => Some("下のパネル"),
        Msg::Editor => Some("エディター"),
        Msg::Viewport3d => Some("3D ビュー"),
        Msg::Viewport3d2 => Some("3D ビュー 2"),
        Msg::NamedSelections => Some("名前付き選択"),
        Msg::LogViewer => Some("ログビューアー"),
        Msg::PythonConsole => Some("Python コンソール"),
        Msg::Terminal => Some("ターミナル"),
        Msg::AiChat => Some("AI チャット"),
        Msg::Document => Some("ドキュメント"),
        Msg::TextEditor => Some("テキストエディター"),
        Msg::Project => Some("プロジェクト"),
        Msg::PlotPytools => Some("グラフ (pytools)"),
        Msg::ClosedTab => Some("(閉じたファイル)"),
        Msg::Save => Some("保存"),
        Msg::SaveAs => Some("名前を付けて保存"),
        Msg::NoStructureHint => Some(
            "構造が読み込まれていません。\n「プロジェクト」タブか「ファイル > 開く」から開いてください。",
        ),
        Msg::NoFileOpenHint => Some(
            "ファイルが開かれていません。「ファイル > テキストファイルを開く...」または「プロジェクト」タブからファイルを開いてください。",
        ),
        Msg::EmptyDockHint => Some("ここにタブをドラッグ"),
        Msg::FileClosed => Some("このファイルは閉じられています。"),
        Msg::PythonConsoleComingSoon => {
            Some("Python コンソール (フェーズ 3 ネイティブ / WASM 対応コンソール - 準備中)")
        }
        Msg::AiChatComingSoon => Some("AI チャット (フェーズ 6b アシスタント - 準備中)"),
        Msg::Representations => Some("表示形式"),
        Msg::AddRepresentation => Some("+ 追加"),
        Msg::NoRepresentations => Some("表示形式がありません"),
        Msg::NoRepresentationsHintAdd => Some("上の「+ 追加」を押すほか、"),
        Msg::NoRepresentationsHintRightClick => Some("右クリックでも作れます"),
        Msg::SelectionLabel => Some("選択:"),
        Msg::KindLabel => Some("形式:"),
        Msg::ColorLabel => Some("色分け:"),
        Msg::TypesLabel => Some("種類:"),
        Msg::OpacityLabel => Some("不透明度:"),
        Msg::Interactions => Some("相互作用"),
        Msg::AllInteractionKinds => Some("すべて (4 種類)"),
        Msg::HydrogenBond => Some("水素結合"),
        Msg::SaltBridge => Some("塩橋"),
        Msg::Disulfide => Some("ジスルフィド結合"),
        Msg::Element => Some("元素"),
        Msg::Chain => Some("鎖"),
        Msg::Residue => Some("残基"),
        Msg::SecondaryStructure => Some("二次構造"),
        Msg::Uniform => Some("単色"),
        Msg::Helix => Some("ヘリックス"),
        Msg::Sheet => Some("シート"),
        Msg::LoopRegion => Some("ループ"),
        Msg::StructureTree => Some("構造ツリー"),
        Msg::NoStructureLoaded => Some("構造が読み込まれていません"),
        Msg::LoadStructureHint => Some("ペプチドや構造を読み込むと表示されます"),
        Msg::ModelLabel => Some("モデル:"),
        Msg::AllModels => Some("すべて"),
        Msg::NoNamedSelections => Some("名前付き選択はありません。"),
        Msg::NamedSelectionHint => Some(
            "構造ツリーの項目か 3D の原子を右クリックし、「Save as Named Selection」を選ぶと作成できます。",
        ),
        Msg::SelectionNamePlaceholder => Some("選択の名前..."),
        Msg::Apply => Some("適用"),
        Msg::AllAtoms => Some("すべての原子"),
        Msg::NoAtoms => Some("原子なし"),
        Msg::AtomIds => Some("原子 ID"),
        Msg::AtomName => Some("名前"),
        Msg::Range => Some("範囲"),
        Msg::Wildcard => Some("ワイルドカード"),
        Msg::Regex => Some("正規表現"),
        Msg::Connecting => Some("接続中..."),
        Msg::BackendFs => Some("バックエンドのファイル"),
        Msg::LocalFolder => Some("ローカル"),
        Msg::LocalNoFolder => Some("ローカル (フォルダーなし)"),
        Msg::Unavailable => Some("利用不可"),
        Msg::Refresh => Some("更新"),
        Msg::OpenFolder => Some("フォルダーを開く"),
        Msg::OpenFolderEllipsis => Some("フォルダーを開く..."),
        Msg::ProjectTreeUnavailable => Some(
            "backendに接続できないため、WebAssembly環境ではプロジェクトツリーを利用できません。",
        ),
        Msg::ConnectingToBackend => Some("バックエンドに接続中..."),
        Msg::NoFolderOpen => Some("フォルダーが開かれていません。"),
        Msg::EmptyDirectory => Some("(空のディレクトリ)"),
        Msg::Loading => Some("読み込み中..."),
        Msg::LogPathLabel => Some("パス:"),
        Msg::LogPathPlaceholder => Some("例: job.log"),
        Msg::LogFilterLabel => Some("絞り込み:"),
        Msg::LogFilterPlaceholder => Some("行を検索・絞り込み..."),
        Msg::Connect => Some("接続"),
        Msg::Disconnect => Some("切断"),
        Msg::AutoScrollOn => Some("自動スクロール: ON"),
        Msg::AutoScrollOff => Some("自動スクロール: OFF"),
        Msg::Clear => Some("消去"),
        Msg::LogIdle => Some("待機中 (パスを入力して「接続」)"),
        Msg::Disconnected => Some("切断しました"),
        Msg::LogStreamClosed => Some("ストリーム終了 / 切断しました"),
        Msg::ConnectHost => Some("接続 (ホスト)"),
        Msg::ConnectLocalShell => Some("接続 (ローカルのシェル)"),
        Msg::HideInputLine => Some("入力欄を隠す"),
        Msg::ShowInputLine => Some("入力欄を表示する"),
        Msg::CommandPlaceholder => Some("コマンドを入力して Enter..."),
        Msg::SendCommand => Some("送信"),
        Msg::CopyText => Some("コピー"),
        Msg::PasteText => Some("貼り付け"),
        Msg::TerminalIdle => Some("未接続 (「接続 (ホスト)」でホストのシェルを起動)"),
        Msg::ConnectingPty => Some("PTY セッションに接続中..."),
        Msg::StartingLocalShell => Some("ローカルのシェルを起動中..."),
        Msg::ConnectedLocalShell => Some("接続済み (ローカルのシェル)"),
        Msg::ConnectedHostPty => Some("接続済み (ホストの PTY が動作中)"),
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

/// 表示形式の一覧の件数
pub fn items_count_label(lang: Lang, n: usize) -> String {
    match lang {
        Lang::En => format!("({n} items)"),
        Lang::Ja => format!("({n} 件)"),
    }
}

/// 選択の要約に、その原子を隠す旨を添える
pub fn hides_atoms_label(lang: Lang, selection: &str) -> String {
    match lang {
        Lang::En => format!("{selection} (hides these atoms)"),
        Lang::Ja => format!("{selection} (これらの原子を隠す)"),
    }
}

/// 絞り込み中の、有効な相互作用の種類の数
pub fn active_kinds_label(lang: Lang, n: usize) -> String {
    match lang {
        Lang::En => format!("{n} active"),
        Lang::Ja => format!("{n} 種類が有効"),
    }
}

/// 構造ツリーのモデルの数
pub fn models_count_label(lang: Lang, n: usize) -> String {
    match lang {
        Lang::En => format!("{n} models"),
        Lang::Ja => format!("{n} モデル"),
    }
}

/// モデル切り替えバーで、全モデルを表示しているときの文字
pub fn all_models_label(lang: Lang, n: usize) -> String {
    format!("{} ({n})", tr(lang, Msg::AllModels))
}

/// 構造ツリーのモデルの行
pub fn model_node_label(lang: Lang, key: &str) -> String {
    match lang {
        Lang::En => format!("Model {key}"),
        Lang::Ja => format!("モデル {key}"),
    }
}

/// 構造ツリーの鎖の行
pub fn chain_node_label(lang: Lang, key: &str) -> String {
    format!("{} {key}", tr(lang, Msg::Chain))
}

/// 鎖の数
pub fn chains_count_label(lang: Lang, n: usize) -> String {
    match lang {
        Lang::En => format!("({n} chains)"),
        Lang::Ja => format!("({n} 鎖)"),
    }
}

/// 残基の数
pub fn residues_count_label(lang: Lang, n: usize) -> String {
    match lang {
        Lang::En => format!("({n} res)"),
        Lang::Ja => format!("({n} 残基)"),
    }
}

/// 原子の数
pub fn atoms_count_label(lang: Lang, n: impl std::fmt::Display) -> String {
    match lang {
        Lang::En => format!("({n} atoms)"),
        Lang::Ja => format!("({n} 原子)"),
    }
}

/// 原子 ID が多いときの要約（`head` は先頭の ID の並び）
pub fn many_atom_ids_label(lang: Lang, n: usize, head: &[u32]) -> String {
    match lang {
        Lang::En => format!("Atom IDs: {n} atoms ({head:?}...)"),
        Lang::Ja => format!("原子 ID: {n} 原子 ({head:?}...)"),
    }
}

/// AND / OR の条件の要約
pub fn rules_label(lang: Lang, operator: &str, n: usize) -> String {
    match lang {
        Lang::En => format!("{operator} ({n} rules)"),
        Lang::Ja => format!("{operator} ({n} 条件)"),
    }
}

/// ループの方法の名前（メニューと再生バーで同じ訳を使う）
pub fn loop_mode_msg(mode: LoopMode) -> Msg {
    match mode {
        LoopMode::Once => Msg::LoopOnce,
        LoopMode::Repeat => Msg::LoopRepeat,
        LoopMode::PingPong => Msg::LoopPingPong,
    }
}

/// ループの方法の項目（「Loop: Repeat」など）
pub fn loop_label(lang: Lang, mode: LoopMode) -> String {
    format!("{} {}", tr(lang, Msg::Loop), tr(lang, loop_mode_msg(mode)))
}

/// 軌跡のステップの名前
pub fn step_label(lang: Lang, step: impl std::fmt::Display) -> String {
    match lang {
        Lang::En => format!("step {step}"),
        Lang::Ja => format!("ステップ {step}"),
    }
}

/// 再生バーの、今のフレームの番号（`number` は 1 始まり）
pub fn frame_position_label(lang: Lang, number: usize, total: usize) -> String {
    match lang {
        Lang::En => format!("frame {number}/{total}"),
        Lang::Ja => format!("フレーム {number}/{total}"),
    }
}

/// 再生バーで、全モデルを表示しているときの文字
pub fn playback_all_models_label(lang: Lang, n: usize) -> String {
    match lang {
        Lang::En => format!("All models ({n})"),
        Lang::Ja => format!("すべてのモデル ({n})"),
    }
}

/// フレームの数
pub fn frames_count_label(lang: Lang, n: usize) -> String {
    match lang {
        Lang::En => format!("{n} frames"),
        Lang::Ja => format!("{n} フレーム"),
    }
}

/// ログの接続中の状態
pub fn log_connecting_label(lang: Lang, path: &str) -> String {
    match lang {
        Lang::En => format!("Connecting to '{path}'..."),
        Lang::Ja => format!("'{path}' に接続中..."),
    }
}

/// ログのファイルを監視している状態
pub fn log_connected_label(lang: Lang, path: &str) -> String {
    match lang {
        Lang::En => format!("Connected: watching '{path}'"),
        Lang::Ja => format!("接続済み: '{path}' を監視中"),
    }
}

/// ログのファイルがまだ無い状態で監視を始めた
pub fn log_watching_missing_label(lang: Lang, path: &str) -> String {
    match lang {
        Lang::En => format!("Watching '{path}' (waiting for file creation)"),
        Lang::Ja => format!("'{path}' を監視中 (ファイルの作成待ち)"),
    }
}

/// ログのファイルが作られるのを待っている状態
pub fn log_waiting_label(lang: Lang, path: &str) -> String {
    match lang {
        Lang::En => format!("Waiting for '{path}' to be created..."),
        Lang::Ja => format!("'{path}' の作成を待っています..."),
    }
}

/// ログを受け取っている状態（`n` は保持している行数）
pub fn log_buffered_label(lang: Lang, path: &str, n: usize) -> String {
    match lang {
        Lang::En => format!("Watching '{path}' ({n} lines in buffer)"),
        Lang::Ja => format!("'{path}' を監視中 (バッファーに {n} 行)"),
    }
}

/// ターミナルで履歴を見ているときの案内
pub fn terminal_history_label(lang: Lang, n: usize) -> String {
    match lang {
        Lang::En => format!("History: {n} lines up (type, or Shift+PageDown, to return)"),
        Lang::Ja => format!("履歴: {n} 行前を表示中 (入力か Shift+PageDown で戻る)"),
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
        assert_eq!(tr(Lang::En, Msg::Viewport3d), "3D Viewport");
        assert_eq!(tr(Lang::Ja, Msg::Viewport3d), "3D ビュー");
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
        for n in [1234567, 890] {
            texts.extend([
                items_count_label(Lang::Ja, n),
                hides_atoms_label(Lang::Ja, ""),
                active_kinds_label(Lang::Ja, n),
                models_count_label(Lang::Ja, n),
                all_models_label(Lang::Ja, n),
                model_node_label(Lang::Ja, ""),
                chain_node_label(Lang::Ja, ""),
                chains_count_label(Lang::Ja, n),
                residues_count_label(Lang::Ja, n),
                atoms_count_label(Lang::Ja, n),
                many_atom_ids_label(Lang::Ja, n, &[1, 2, 3]),
                rules_label(Lang::Ja, "AND", n),
                step_label(Lang::Ja, n),
                frame_position_label(Lang::Ja, n, n),
                playback_all_models_label(Lang::Ja, n),
                frames_count_label(Lang::Ja, n),
                log_connecting_label(Lang::Ja, ""),
                log_connected_label(Lang::Ja, ""),
                log_watching_missing_label(Lang::Ja, ""),
                log_waiting_label(Lang::Ja, ""),
                log_buffered_label(Lang::Ja, "", n),
                terminal_history_label(Lang::Ja, n),
            ]);
        }
        for text in &texts {
            // 改行 '\n' は描画しないので、字形の確認から除く
            for c in text.chars().filter(|&c| c != '\n') {
                assert!(
                    face.glyph_index(c).is_some(),
                    "no glyph for {c:?} in {text}"
                );
            }
        }
    }
}
