//! 画面の言語（日本語・英語）の切り替え。
//!
//! 訳は `Msg` ごとに `en` / `ja` の `match` で持つ。`_` の腕は使わないので、項目を足して訳を書き忘れると
//! コンパイルできない。日本語が無い項目（`ja` が `None`）は、英語を表示する。

use crate::playback::LoopMode;

/// 画面の下の状態の表示と、エラーの文
pub mod error;
pub mod status;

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
    AllResidues,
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
    Cancel,
    Delete,
    Hide,
    ObjectMenu,
    SelectAtom,
    SelectResidue,
    SaveAtomAsNamedSelection,
    SaveResidueAsNamedSelection,
    HideAtom,
    ShowAs,
    ColorBy,
    UniformYellow,
    ColorBySecondaryStructure,
    TreeNodeMenu,
    SelectAndHighlight,
    SaveAsNamedSelection,
    RepresentationMenu,
    HideRepresentation,
    ShowRepresentation,
    OpenWith,
    StructureViewer,
    WorkspaceState,
    TrajectoryXyz,
    DialogExportPng,
    DialogExportSvg,
    DialogExportAnimation,
    ExportEllipsis,
    Close,
    Off,
    CanvasShapeLabel,
    CanvasPane,
    CanvasCustom,
    CanvasSizeLabel,
    CanvasWidthPlaceholder,
    CanvasHeightPlaceholder,
    CanvasFraming,
    CanvasAsOnScreen,
    CanvasFitAll,
    Width,
    Smoothing,
    Background,
    SceneColor,
    Transparent,
    SmoothingNote,
    Stereo,
    Angle,
    SwapEyes,
    EyesNormal,
    EyesSwapped,
    MotionLabel,
    MotionFile,
    NoFileChosen,
    FileLabel,
    ChooseFile,
    FrameRate,
    Length,
    MakeWithFfmpeg,
    FramesOnly,
    Start,
    ChooseFolder,
    ChooseFolderForFrames,
    ChooseMotionFileTitle,
    FilterMotionFile,
    FilterZip,
    FilterPng,
    FilterSvg,
    FilterPdb,
    FilterMmcif,
    FilterWorkspace,
    FilterTrajectory,
    FilterPytoolsPlot,
    ShareTitle,
    ShareDescription,
    ShareRole,
    ShareValidFor,
    RoleViewer,
    RoleEditor,
    LifetimeHour,
    LifetimeDay,
    LifetimeWeek,
    CreateInvitation,
    CopyLink,
    CopyToken,
    ShareDesktopHint,
    ActiveInvitations,
    NoInvitations,
    Revoke,
    UnsavedDetail,
    DontSave,
    SaveAll,
    PluginsTitle,
    NoPluginFolder,
    NoPlugins,
    OpenPluginLog,
    RestartToApply,
    PluginLoaded,
    PluginEnabled,
    PluginDisabled,
    Enable,
    Disable,
    PluginSaved,
    AboutReleaseScheme,
    AboutLicense,
    AboutDescription,
    MouseAndKeyboardTitle,
    ControlsViewportMouse,
    ControlsKeyboard,
    KeyLeftDrag,
    KeyShiftLeftDrag,
    KeyCtrlLeftDrag,
    KeyMouseWheel,
    KeyLeftClickAtom,
    KeyShiftClick,
    KeyCtrlClick,
    KeyDoubleClickAtom,
    KeyClickEmpty,
    KeyRightClick,
    KeySpace,
    KeyArrows,
    KeyEsc,
    KeySaveFile,
    KeyStereoAngle,
    KeyStereoSwap,
    KeyStereoMode,
    KeyClickScreen,
    KeyInterrupt,
    KeyCopyPaste,
    KeyShiftInsert,
    KeyScrollHistory,
    ActionOrbit,
    ActionPan,
    ActionZoomDrag,
    ActionZoom,
    ActionSelectOnly,
    ActionAddAtom,
    ActionToggleAtom,
    ActionSelectResidue,
    ActionClearSelectionClick,
    ActionContextMenu,
    ActionPlayPause,
    ActionPreviousNextFrame,
    ActionEscape,
    ActionSaveFile,
    ActionStereoAngle,
    ActionSwapEyes,
    ActionSwitchSbs,
    ActionTypeInTerminal,
    ActionInterrupt,
    ActionCopyPaste,
    ActionScrollHistory,
    IsolevelLabel,
    PositiveColorLabel,
    NegativeColorLabel,
    NoSurface,
    NoResiduesToPlot,
    NoPlotOpen,
    PlotNoStructure,
    SeriesOther,
    SeriesNoChain,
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
        // 引用する項目名は、右クリックのメニュー（`Msg::SaveAsNamedSelection`）と同じ文字にする
        Msg::NamedSelectionHint => {
            "Right-click a structure tree node or 3D atom and choose \"Save as Named Selection\" to create one."
        }
        Msg::SelectionNamePlaceholder => "Selection name...",
        Msg::Apply => "Apply",
        Msg::AllAtoms => "All atoms",
        Msg::AllResidues => "All residues",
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
        Msg::Cancel => "Cancel",
        Msg::Delete => "Delete",
        Msg::Hide => "Hide",
        Msg::ObjectMenu => "Object Menu",
        Msg::SelectAtom => "Select Atom",
        Msg::SelectResidue => "Select Residue",
        Msg::SaveAtomAsNamedSelection => "Save Atom as Named Selection",
        Msg::SaveResidueAsNamedSelection => "Save Residue as Named Selection",
        Msg::HideAtom => "Hide Atom",
        Msg::ShowAs => "Show As:",
        Msg::ColorBy => "Color By:",
        Msg::UniformYellow => "Uniform (Yellow)",
        Msg::ColorBySecondaryStructure => "Secondary Structure",
        Msg::TreeNodeMenu => "Tree Node Menu",
        Msg::SelectAndHighlight => "Select / Highlight",
        Msg::SaveAsNamedSelection => "Save as Named Selection",
        Msg::RepresentationMenu => "Representation Menu",
        Msg::HideRepresentation => "Hide Representation",
        Msg::ShowRepresentation => "Show Representation",
        Msg::OpenWith => "Open with",
        Msg::StructureViewer => "Structure Viewer",
        Msg::WorkspaceState => "Workspace State",
        Msg::TrajectoryXyz => "Trajectory (XYZ)",
        Msg::DialogExportPng => "Export Image (PNG)",
        Msg::DialogExportSvg => "Export Image (SVG)",
        Msg::DialogExportAnimation => "Export Animation",
        Msg::ExportEllipsis => "Export...",
        Msg::Close => "Close",
        Msg::Off => "Off",
        Msg::CanvasShapeLabel => "Shape",
        Msg::CanvasPane => "3D pane",
        Msg::CanvasCustom => "Custom",
        Msg::CanvasSizeLabel => "Size",
        Msg::CanvasWidthPlaceholder => "width",
        Msg::CanvasHeightPlaceholder => "height",
        Msg::CanvasFraming => "Framing",
        Msg::CanvasAsOnScreen => "As on screen",
        Msg::CanvasFitAll => "Fit all",
        Msg::Width => "Width",
        Msg::Smoothing => "Smoothing",
        Msg::Background => "Background",
        Msg::SceneColor => "Scene color",
        Msg::Transparent => "Transparent",
        Msg::SmoothingNote => {
            "Smoothing draws larger and averages down; it is lowered automatically for very large images."
        }
        Msg::Stereo => "Stereo",
        Msg::Angle => "Angle",
        Msg::SwapEyes => "Swap eyes",
        Msg::EyesNormal => "Normal",
        Msg::EyesSwapped => "Swapped",
        Msg::MotionLabel => "Motion",
        Msg::MotionFile => "Motion file",
        Msg::NoFileChosen => "No file chosen.",
        Msg::FileLabel => "File",
        Msg::ChooseFile => "Choose file...",
        Msg::FrameRate => "Frame rate",
        Msg::Length => "Length",
        Msg::MakeWithFfmpeg => "Make with ffmpeg",
        Msg::FramesOnly => "Frames only",
        Msg::Start => "Start",
        Msg::ChooseFolder => "Choose folder...",
        Msg::ChooseFolderForFrames => "Choose a folder for the frames",
        Msg::ChooseMotionFileTitle => "Choose a motion file",
        Msg::FilterMotionFile => "motion file (YAML)",
        Msg::FilterZip => "ZIP archive (*.zip)",
        Msg::FilterPng => "PNG Image (*.png)",
        Msg::FilterSvg => "SVG Image (*.svg)",
        Msg::FilterPdb => "PDB Structure (*.pdb, *.ent)",
        Msg::FilterMmcif => "PDBx/mmCIF Structure (*.cif, *.mmcif)",
        Msg::FilterWorkspace => "YAML Workspace",
        Msg::FilterTrajectory => "XYZ trajectory",
        Msg::FilterPytoolsPlot => "pytools plot",
        Msg::ShareTitle => "Share Session",
        Msg::ShareDescription => {
            "Give a collaborator an invitation. It has the chosen role only (it cannot open the terminal \
             or change the structure), expires by itself and can be revoked here."
        }
        Msg::ShareRole => "Role",
        Msg::ShareValidFor => "Valid for",
        Msg::RoleViewer => "Viewer (read only)",
        Msg::RoleEditor => "Editor",
        Msg::LifetimeHour => "1 hour",
        Msg::LifetimeDay => "1 day",
        Msg::LifetimeWeek => "7 days",
        Msg::CreateInvitation => "Create invitation",
        Msg::CopyLink => "Copy link",
        Msg::CopyToken => "Copy token",
        Msg::ShareDesktopHint => {
            "Desktop: yui-frontend --collab <backend address>/api/collab --token <token>. \
             Send it over a private channel."
        }
        Msg::ActiveInvitations => "Active invitations",
        Msg::NoInvitations => "none",
        Msg::Revoke => "Revoke",
        Msg::UnsavedDetail => "Your changes will be lost if you don't save them.",
        Msg::DontSave => "Don't Save",
        Msg::SaveAll => "Save All",
        Msg::PluginsTitle => "Plugins",
        Msg::NoPluginFolder => "(no configuration folder)",
        Msg::NoPlugins => "No plugins found. Put a plugin folder in the folder above and restart.",
        Msg::OpenPluginLog => "Open plugin.log",
        Msg::RestartToApply => "Changes take effect after restart.",
        Msg::PluginLoaded => "Loaded",
        Msg::PluginEnabled => "Enabled (restart to load)",
        Msg::PluginDisabled => "Disabled",
        Msg::Enable => "Enable",
        Msg::Disable => "Disable",
        Msg::PluginSaved => "Saved. Restart YUI to apply the change.",
        Msg::AboutReleaseScheme => "Release Scheme: CalVer (YYYY.M.PATCH)",
        Msg::AboutLicense => "License: GPLv3 (GNU General Public License v3)",
        Msg::AboutDescription => {
            "Integrated visualization platform for canonical molecular orbital calculations."
        }
        Msg::MouseAndKeyboardTitle => "Mouse & Keyboard",
        Msg::ControlsViewportMouse => "3D Viewport: mouse",
        Msg::ControlsKeyboard => "Keyboard",
        Msg::KeyLeftDrag => "Left drag",
        Msg::KeyShiftLeftDrag => "Shift + left drag",
        Msg::KeyCtrlLeftDrag => "Ctrl (Cmd on macOS) + left drag",
        Msg::KeyMouseWheel => "Mouse wheel",
        Msg::KeyLeftClickAtom => "Left click on an atom",
        Msg::KeyShiftClick => "Shift + click",
        Msg::KeyCtrlClick => "Ctrl (Cmd on macOS) + click",
        Msg::KeyDoubleClickAtom => "Double-click an atom",
        Msg::KeyClickEmpty => "Click empty space",
        Msg::KeyRightClick => "Right click",
        Msg::KeySpace => "Space",
        Msg::KeyArrows => "Left / Right arrow",
        Msg::KeyEsc => "Esc",
        Msg::KeySaveFile => "Ctrl+S (Cmd+S on macOS)",
        Msg::KeyStereoAngle => "[ / ] (Stereo View)",
        Msg::KeyStereoSwap => "x (Stereo View)",
        Msg::KeyStereoMode => "m (Stereo View)",
        Msg::KeyClickScreen => "Click the screen",
        Msg::KeyInterrupt => "Ctrl+C",
        Msg::KeyCopyPaste => "Ctrl+Shift+C / V (Cmd+C / V on macOS)",
        Msg::KeyShiftInsert => "Shift+Insert",
        Msg::KeyScrollHistory => "Mouse wheel, Shift+PageUp / PageDown",
        Msg::ActionOrbit => "Orbit around the center",
        Msg::ActionPan => "Pan",
        Msg::ActionZoomDrag => "Zoom (drag down to zoom out)",
        Msg::ActionZoom => "Zoom",
        Msg::ActionSelectOnly => "Select only that atom",
        Msg::ActionAddAtom => "Add the atom to the selection",
        Msg::ActionToggleAtom => "Toggle the atom in the selection",
        Msg::ActionSelectResidue => "Select its whole residue",
        Msg::ActionClearSelectionClick => "Clear the selection (Shift / Ctrl keep it)",
        Msg::ActionContextMenu => "Context menu",
        Msg::ActionPlayPause => "Play / pause",
        Msg::ActionPreviousNextFrame => "Previous / next frame",
        Msg::ActionEscape => "Clear the selection (or exit Stereo View)",
        Msg::ActionSaveFile => "Save the open text file",
        Msg::ActionStereoAngle => "Decrease / increase stereo angle (2° / 4° / 6°)",
        Msg::ActionSwapEyes => "Swap left and right eyes",
        Msg::ActionSwitchSbs => "Switch Half SBS / Full SBS",
        Msg::ActionTypeInTerminal => "Type into the terminal (cyan border)",
        Msg::ActionInterrupt => "Interrupt the running program",
        Msg::ActionCopyPaste => "Copy / paste",
        Msg::ActionScrollHistory => "Scroll the history",
        Msg::IsolevelLabel => "Isolevel:",
        Msg::PositiveColorLabel => "+ color:",
        Msg::NegativeColorLabel => "- color:",
        Msg::NoSurface => "No surface at this level",
        Msg::NoResiduesToPlot => "No protein residues to plot",
        Msg::NoPlotOpen => "No plot is open. Use File → Open Plot (pytools)...",
        Msg::PlotNoStructure => "No structure is open, so the points are not linked to atoms",
        Msg::SeriesOther => "Other",
        Msg::SeriesNoChain => "(no chain)",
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
        // 引用する項目名は `Msg::OpenYamlState` の訳と同じ。語の途中で折り返さないように、行を分ける
        Msg::NoStructureHint => Some(
            "構造が読み込まれていません。\n「プロジェクト」タブか、\n「ファイル > ワークスペースを開く (YAML)...」から\n開いてください。",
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
            "構造ツリーの項目か 3D の原子を右クリックし、「名前付き選択として保存」を選ぶと作成できます。",
        ),
        Msg::SelectionNamePlaceholder => Some("選択の名前..."),
        Msg::Apply => Some("適用"),
        Msg::AllAtoms => Some("すべての原子"),
        Msg::AllResidues => Some("すべての残基"),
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
        Msg::Cancel => Some("キャンセル"),
        Msg::Delete => Some("削除"),
        Msg::Hide => Some("隠す"),
        Msg::ObjectMenu => Some("オブジェクトのメニュー"),
        Msg::SelectAtom => Some("原子を選択"),
        Msg::SelectResidue => Some("残基を選択"),
        Msg::SaveAtomAsNamedSelection => Some("原子を名前付き選択として保存"),
        Msg::SaveResidueAsNamedSelection => Some("残基を名前付き選択として保存"),
        Msg::HideAtom => Some("原子を隠す"),
        Msg::ShowAs => Some("表示:"),
        Msg::ColorBy => Some("色分け:"),
        Msg::UniformYellow => Some("単色 (黄)"),
        Msg::ColorBySecondaryStructure => Some("二次構造"),
        Msg::TreeNodeMenu => Some("ツリー項目のメニュー"),
        Msg::SelectAndHighlight => Some("選択して強調"),
        Msg::SaveAsNamedSelection => Some("名前付き選択として保存"),
        Msg::RepresentationMenu => Some("表示形式のメニュー"),
        Msg::HideRepresentation => Some("表示形式を隠す"),
        Msg::ShowRepresentation => Some("表示形式を表示する"),
        Msg::OpenWith => Some("開き方"),
        Msg::StructureViewer => Some("構造ビューアー"),
        Msg::WorkspaceState => Some("ワークスペースの状態"),
        Msg::TrajectoryXyz => Some("軌跡 (XYZ)"),
        Msg::DialogExportPng => Some("画像の書き出し (PNG)"),
        Msg::DialogExportSvg => Some("画像の書き出し (SVG)"),
        Msg::DialogExportAnimation => Some("アニメーションの書き出し"),
        Msg::ExportEllipsis => Some("書き出し..."),
        Msg::Close => Some("閉じる"),
        Msg::Off => Some("なし"),
        Msg::CanvasShapeLabel => Some("形"),
        Msg::CanvasPane => Some("3D ビュー"),
        Msg::CanvasCustom => Some("指定"),
        Msg::CanvasSizeLabel => Some("大きさ"),
        Msg::CanvasWidthPlaceholder => Some("幅"),
        Msg::CanvasHeightPlaceholder => Some("高さ"),
        Msg::CanvasFraming => Some("構図"),
        Msg::CanvasAsOnScreen => Some("画面のまま"),
        Msg::CanvasFitAll => Some("全体を収める"),
        Msg::Width => Some("幅"),
        Msg::Smoothing => Some("なめらかさ"),
        Msg::Background => Some("背景"),
        Msg::SceneColor => Some("画面の背景色"),
        Msg::Transparent => Some("透明"),
        Msg::SmoothingNote => Some(
            "なめらかさは、大きく描いてから平均して縮めます。とても大きい画像では、自動で下げます。",
        ),
        Msg::Stereo => Some("立体視"),
        Msg::Angle => Some("角度"),
        Msg::SwapEyes => Some("左右の入れ替え"),
        Msg::EyesNormal => Some("通常"),
        Msg::EyesSwapped => Some("入れ替え"),
        Msg::MotionLabel => Some("動き"),
        Msg::MotionFile => Some("動きのファイル"),
        Msg::NoFileChosen => Some("ファイルは選ばれていません。"),
        Msg::FileLabel => Some("ファイル"),
        Msg::ChooseFile => Some("ファイルを選ぶ..."),
        Msg::FrameRate => Some("フレームレート"),
        Msg::Length => Some("長さ"),
        Msg::MakeWithFfmpeg => Some("ffmpeg で作る"),
        Msg::FramesOnly => Some("連番の画像のみ"),
        Msg::Start => Some("開始"),
        Msg::ChooseFolder => Some("フォルダーを選ぶ..."),
        Msg::ChooseFolderForFrames => Some("フレームを書き出すフォルダーを選ぶ"),
        Msg::ChooseMotionFileTitle => Some("動きのファイルを選ぶ"),
        Msg::FilterMotionFile => Some("動きのファイル (YAML)"),
        Msg::FilterZip => Some("ZIP アーカイブ (*.zip)"),
        Msg::FilterPng => Some("PNG 画像 (*.png)"),
        Msg::FilterSvg => Some("SVG 画像 (*.svg)"),
        Msg::FilterPdb => Some("PDB 構造 (*.pdb, *.ent)"),
        Msg::FilterMmcif => Some("PDBx/mmCIF 構造 (*.cif, *.mmcif)"),
        Msg::FilterWorkspace => Some("YAML ワークスペース"),
        Msg::FilterTrajectory => Some("XYZ 軌跡"),
        Msg::FilterPytoolsPlot => Some("pytools のグラフ"),
        Msg::ShareTitle => Some("セッションの共有"),
        Msg::ShareDescription => Some(
            "共同作業者に招待を渡します。招待には選んだロールの権限しかありません (ターミナルを開くことも、\
             構造を変えることもできません)。期限が切れると自動で無効になり、ここで取り消すこともできます。",
        ),
        Msg::ShareRole => Some("ロール"),
        Msg::ShareValidFor => Some("有効期間"),
        Msg::RoleViewer => Some("閲覧者 (読み取り専用)"),
        Msg::RoleEditor => Some("編集者"),
        Msg::LifetimeHour => Some("1 時間"),
        Msg::LifetimeDay => Some("1 日"),
        Msg::LifetimeWeek => Some("7 日"),
        Msg::CreateInvitation => Some("招待を作成"),
        Msg::CopyLink => Some("リンクをコピー"),
        Msg::CopyToken => Some("トークンをコピー"),
        Msg::ShareDesktopHint => Some(
            "デスクトップ版: yui-frontend --collab <backend のアドレス>/api/collab --token <トークン>。\
             他人に見られない方法で送ってください。",
        ),
        Msg::ActiveInvitations => Some("有効な招待"),
        Msg::NoInvitations => Some("なし"),
        Msg::Revoke => Some("取り消す"),
        Msg::UnsavedDetail => Some("保存しないと、変更は失われます。"),
        Msg::DontSave => Some("保存しない"),
        Msg::SaveAll => Some("すべて保存"),
        Msg::PluginsTitle => Some("プラグイン"),
        Msg::NoPluginFolder => Some("(設定のフォルダーなし)"),
        Msg::NoPlugins => Some(
            "プラグインがありません。上のフォルダーにプラグインのフォルダーを置いて、再起動してください。",
        ),
        Msg::OpenPluginLog => Some("plugin.log を開く"),
        Msg::RestartToApply => Some("変更は、再起動後に反映されます。"),
        Msg::PluginLoaded => Some("読み込み済み"),
        Msg::PluginEnabled => Some("有効 (再起動後に読み込み)"),
        Msg::PluginDisabled => Some("無効"),
        Msg::Enable => Some("有効にする"),
        Msg::Disable => Some("無効にする"),
        Msg::PluginSaved => Some("保存しました。反映するには YUI を再起動してください。"),
        Msg::AboutReleaseScheme => Some("リリース方式: CalVer (YYYY.M.PATCH)"),
        Msg::AboutLicense => Some("ライセンス: GPLv3 (GNU General Public License v3)"),
        Msg::AboutDescription => Some("正準分子軌道計算のための統合可視化プラットフォーム。"),
        Msg::MouseAndKeyboardTitle => Some("マウスとキーボード"),
        Msg::ControlsViewportMouse => Some("3D ビュー: マウス"),
        Msg::ControlsKeyboard => Some("キーボード"),
        // 修飾キー名（Ctrl、Shift、Cmd）は英語のまま。マウスのボタン名とホイールは日本語にする
        Msg::KeyLeftDrag => Some("左ドラッグ"),
        Msg::KeyShiftLeftDrag => Some("Shift + 左ドラッグ"),
        Msg::KeyCtrlLeftDrag => Some("Ctrl (macOS は Cmd) + 左ドラッグ"),
        Msg::KeyMouseWheel => Some("マウスホイール"),
        Msg::KeyLeftClickAtom => Some("原子を左クリック"),
        Msg::KeyShiftClick => Some("Shift + クリック"),
        Msg::KeyCtrlClick => Some("Ctrl (macOS は Cmd) + クリック"),
        Msg::KeyDoubleClickAtom => Some("原子をダブルクリック"),
        Msg::KeyClickEmpty => Some("何もない所をクリック"),
        Msg::KeyRightClick => Some("右クリック"),
        Msg::KeySpace => Some("Space"),
        Msg::KeyArrows => Some("← / → キー"),
        Msg::KeyEsc => Some("Esc"),
        Msg::KeySaveFile => Some("Ctrl+S (macOS は Cmd+S)"),
        Msg::KeyStereoAngle => Some("[ / ] (ステレオ表示)"),
        Msg::KeyStereoSwap => Some("x (ステレオ表示)"),
        Msg::KeyStereoMode => Some("m (ステレオ表示)"),
        Msg::KeyClickScreen => Some("画面をクリック"),
        Msg::KeyInterrupt => Some("Ctrl+C"),
        Msg::KeyCopyPaste => Some("Ctrl+Shift+C / V (macOS は Cmd+C / V)"),
        Msg::KeyShiftInsert => Some("Shift+Insert"),
        Msg::KeyScrollHistory => Some("マウスホイール, Shift+PageUp / PageDown"),
        Msg::ActionOrbit => Some("中心のまわりに回転"),
        Msg::ActionPan => Some("平行移動"),
        Msg::ActionZoomDrag => Some("拡大・縮小 (下へドラッグで縮小)"),
        Msg::ActionZoom => Some("拡大・縮小"),
        Msg::ActionSelectOnly => Some("その原子だけを選択"),
        Msg::ActionAddAtom => Some("原子を選択に追加"),
        Msg::ActionToggleAtom => Some("原子の選択を切り替え"),
        Msg::ActionSelectResidue => Some("その残基全体を選択"),
        Msg::ActionClearSelectionClick => Some("選択を解除 (Shift / Ctrl では保つ)"),
        Msg::ActionContextMenu => Some("コンテキストメニュー"),
        Msg::ActionPlayPause => Some("再生 / 一時停止"),
        Msg::ActionPreviousNextFrame => Some("前 / 次のフレーム"),
        Msg::ActionEscape => Some("選択を解除 (ステレオ表示では終了)"),
        Msg::ActionSaveFile => Some("開いているテキストファイルを保存"),
        Msg::ActionStereoAngle => Some("立体視の角度を小さく / 大きく (2° / 4° / 6°)"),
        Msg::ActionSwapEyes => Some("左右の目を入れ替え"),
        Msg::ActionSwitchSbs => Some("Half SBS / Full SBS を切り替え"),
        Msg::ActionTypeInTerminal => Some("ターミナルに入力 (水色の枠)"),
        Msg::ActionInterrupt => Some("実行中のプログラムを中断"),
        Msg::ActionCopyPaste => Some("コピー / 貼り付け"),
        Msg::ActionScrollHistory => Some("履歴をスクロール"),
        Msg::IsolevelLabel => Some("等値レベル:"),
        Msg::PositiveColorLabel => Some("+ の色:"),
        Msg::NegativeColorLabel => Some("- の色:"),
        Msg::NoSurface => Some("このレベルには面がありません"),
        Msg::NoResiduesToPlot => Some("プロットできるタンパク質の残基がありません"),
        // 引用する項目名は `Msg::OpenPlot` の訳と同じ
        Msg::NoPlotOpen => Some(
            "グラフは開かれていません。「ファイル > グラフを開く (pytools)...」から開いてください。",
        ),
        Msg::PlotNoStructure => Some("構造が開かれていないため、点は原子に結びついていません"),
        Msg::SeriesOther => Some("その他"),
        Msg::SeriesNoChain => Some("(鎖なし)"),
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

/// エラーの本文の前置き（本文は、呼び出し側で訳すか、英語のまま渡す）
pub fn error_prefix_label(lang: Lang, body: &str) -> String {
    match lang {
        Lang::En => format!("Error: {body}"),
        Lang::Ja => format!("エラー: {body}"),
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

/// 鎖のすべての残基を選ぶ条件の要約
pub fn chain_all_residues_label(lang: Lang, chain: &str) -> String {
    let name = chain_node_label(lang, chain);
    match lang {
        Lang::En => format!("{name} (all residues)"),
        Lang::Ja => format!("{name} (すべての残基)"),
    }
}

/// 構造ツリーの項目の名前を訳す。
///
/// `label` はアクションにも使う英語の名前。訳すのはモデル（`key` が `m:`）と鎖（`c:`）の行で、
/// 残基と原子の名前はそのまま返す。
pub fn tree_node_name(lang: Lang, key: &str, label: &str) -> String {
    let translated = if key.starts_with("m:") {
        label
            .strip_prefix("Model ")
            .map(|model| model_node_label(lang, model))
    } else if key.starts_with("c:") {
        label
            .strip_prefix("Chain ")
            .map(|chain| chain_node_label(lang, chain))
    } else {
        None
    };
    translated.unwrap_or_else(|| label.to_string())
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

/// ファイルの開き方をたずねる帯の文
pub fn open_with_prompt_label(lang: Lang, filename: &str) -> String {
    match lang {
        Lang::En => format!("Open '{filename}' with:"),
        Lang::Ja => format!("'{filename}' の開き方:"),
    }
}

/// ターミナルで履歴を見ているときの案内
pub fn terminal_history_label(lang: Lang, n: usize) -> String {
    match lang {
        Lang::En => format!("History: {n} lines up (type, or Shift+PageDown, to return)"),
        Lang::Ja => format!("履歴: {n} 行前を表示中 (入力か Shift+PageDown で戻る)"),
    }
}

/// 動画の書き出しで、再生のフレームを使う選択肢
pub fn movie_frames_label(lang: Lang, n: usize) -> String {
    match lang {
        Lang::En => format!("Frames ({n})"),
        Lang::Ja => format!("フレーム ({n})"),
    }
}

/// 秒数の選択肢
pub fn seconds_label(lang: Lang, n: u32) -> String {
    match lang {
        Lang::En => format!("{n} s"),
        Lang::Ja => format!("{n} 秒"),
    }
}

/// 読み込んだ動きのファイルの要約
pub fn motion_summary_label(lang: Lang, name: &str, frames: usize, secs: f64, fps: u32) -> String {
    match lang {
        Lang::En => format!("{name}: {frames} frames, {secs:.1} s at {fps} fps"),
        Lang::Ja => format!("{name}: {frames} フレーム、{secs:.1} 秒 ({fps} fps)"),
    }
}

/// 動画の書き出しの注意（ブラウザ版。`mb` はメモリに溜められる上限）
pub fn movie_note_web(lang: Lang, frames: usize, mb: usize) -> String {
    match lang {
        Lang::En => format!(
            "{frames} PNG frames are kept in memory and downloaded as one zip when they are all drawn (the limit is {mb} MB; use a smaller width or fewer frames if it is exceeded). To make a video, run ffmpeg on the unzipped frames. Do not use the window while it runs."
        ),
        Lang::Ja => format!(
            "{frames} 枚の PNG はメモリに溜め、すべて描き終わると 1 つの zip にしてダウンロードします (上限は {mb} MB です。超える場合は、幅を小さくするか、フレームを減らしてください)。動画にするには、展開したフレームに ffmpeg を実行してください。実行中は、ウィンドウを操作しないでください。"
        ),
    }
}

/// 動画の書き出しの注意（デスクトップ版）
pub fn movie_note_desktop(lang: Lang, frames: usize) -> String {
    match lang {
        Lang::En => format!(
            "{frames} frames of PNG go to a folder you choose; the MP4 needs ffmpeg on the PATH. Do not use the window while it runs."
        ),
        Lang::Ja => format!(
            "{frames} 枚の PNG を、選んだフォルダーに書き出します。MP4 の作成には、PATH にある ffmpeg が必要です。実行中は、ウィンドウを操作しないでください。"
        ),
    }
}

/// 動画を書き出している間の、進捗の帯の文
pub fn movie_progress_label(lang: Lang, done: usize, total: usize) -> String {
    match lang {
        Lang::En => format!("Exporting the animation: {done}/{total} frames"),
        Lang::Ja => format!("アニメーションを書き出し中: {done}/{total} フレーム"),
    }
}

/// 招待の残り時間
pub fn remaining_label(lang: Lang, secs: u64) -> String {
    let (n, en_unit, ja_unit) = match secs {
        0..=59 => {
            return match lang {
                Lang::En => "under a minute".to_string(),
                Lang::Ja => "1 分未満".to_string(),
            };
        }
        60..=3599 => (secs / 60, "min", "分"),
        3600..=86_399 => (secs / 3600, "h", "時間"),
        _ => (secs / 86_400, "d", "日"),
    };
    match lang {
        Lang::En => format!("{n} {en_unit}"),
        Lang::Ja => format!("{n} {ja_unit}"),
    }
}

/// 招待のロール名（`backend` が返す値）の表示。知らない値と英語は、値のまま
fn role_name(lang: Lang, role: &str) -> &str {
    match (lang, role) {
        (Lang::Ja, "viewer") => "閲覧者",
        (Lang::Ja, "editor") => "編集者",
        _ => role,
    }
}

/// いま作った招待の説明
pub fn invite_created_label(lang: Lang, id: &str, role: &str, remaining_secs: u64) -> String {
    let role = role_name(lang, role);
    let left = remaining_label(lang, remaining_secs);
    match lang {
        Lang::En => {
            format!("Invitation {id} ({role}, valid for {left}). The token is shown only now.")
        }
        Lang::Ja => {
            format!("招待 {id} ({role}、有効期間 {left})。トークンが表示されるのは今だけです。")
        }
    }
}

/// 有効な招待の一覧の 1 行
pub fn invite_row_label(lang: Lang, role: &str, id: &str, remaining_secs: u64) -> String {
    let role = role_name(lang, role);
    let left = remaining_label(lang, remaining_secs);
    match lang {
        Lang::En => format!("{role} {id} - {left} left"),
        Lang::Ja => format!("{role} {id} - 残り {left}"),
    }
}

/// 未保存のファイルを閉じるときの確認の見出し
pub fn close_confirm_label(lang: Lang, file_name: &str) -> String {
    match lang {
        Lang::En => format!("Do you want to save the changes to '{file_name}'?"),
        Lang::Ja => format!("'{file_name}' への変更を保存しますか?"),
    }
}

/// 終了するときの確認の見出し（`n` は未保存のファイルの数）
pub fn quit_confirm_label(lang: Lang, n: usize) -> String {
    match (lang, n) {
        (Lang::En, 1) => "1 file has unsaved changes. Save before quitting?".to_string(),
        (Lang::En, _) => format!("{n} files have unsaved changes. Save before quitting?"),
        (Lang::Ja, _) => {
            format!("{n} 個のファイルに未保存の変更があります。終了する前に保存しますか?")
        }
    }
}

/// 終了の確認で、一覧に並べきれないファイルの数
pub fn more_files_label(lang: Lang, n: usize) -> String {
    match lang {
        Lang::En => format!("  …and {n} more"),
        Lang::Ja => format!("  …ほか {n} 件"),
    }
}

/// プラグインのフォルダー
// 一覧はデスクトップ版だけで使うので、wasm32 では未使用になる
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn plugin_folder_label(lang: Lang, folder: &str) -> String {
    match lang {
        Lang::En => format!("Folder: {folder}"),
        Lang::Ja => format!("フォルダー: {folder}"),
    }
}

/// プラグインの版（`author` が空なら、版だけ）
// 一覧はデスクトップ版だけで使うので、wasm32 では未使用になる
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn plugin_meta_label(lang: Lang, version: &str, author: &str) -> String {
    let version = match lang {
        Lang::En => format!("version {version}"),
        Lang::Ja => format!("バージョン {version}"),
    };
    if author.is_empty() {
        version
    } else {
        format!("{version} · {author}")
    }
}

/// プラグインの失敗（`reason` はエラーの文なので、訳さない）
// 一覧はデスクトップ版だけで使うので、wasm32 では未使用になる
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn plugin_failed_label(lang: Lang, reason: &str) -> String {
    match lang {
        Lang::En => format!("Failed: {reason}"),
        Lang::Ja => format!("失敗: {reason}"),
    }
}

/// About の版（番号は訳さない）
pub fn about_version_label(lang: Lang, version: &str) -> String {
    match lang {
        Lang::En => format!("Version: {version}"),
        Lang::Ja => format!("バージョン: {version}"),
    }
}

/// About のビルドの識別子（識別子は訳さない）
pub fn about_build_label(lang: Lang, build: &str) -> String {
    match lang {
        Lang::En => format!("Build: {build}"),
        Lang::Ja => format!("ビルド: {build}"),
    }
}

/// CUBE の軌道の番号（`position` は 1 始まり）
pub fn orbital_label(
    lang: Lang,
    orbital: impl std::fmt::Display,
    position: usize,
    total: usize,
) -> String {
    match lang {
        Lang::En => format!("Orbital {orbital} ({position}/{total})"),
        Lang::Ja => format!("軌道 {orbital} ({position}/{total})"),
    }
}

/// CUBE のデータセットの番号（`position` は 1 始まり）
pub fn dataset_label(lang: Lang, position: usize, total: usize) -> String {
    match lang {
        Lang::En => format!("Dataset {position}/{total}"),
        Lang::Ja => format!("データセット {position}/{total}"),
    }
}

/// Ramachandran プロットの下の、描いた残基の数
pub fn residues_plotted_label(lang: Lang, plotted: usize, unplotted: usize) -> String {
    match lang {
        Lang::En => format!(
            "{plotted} residues plotted, {unplotted} without both angles (chain ends and breaks)"
        ),
        Lang::Ja => format!(
            "{plotted} 残基を表示。両方の角度がそろわない残基は {unplotted} (鎖の端と切れ目)"
        ),
    }
}

/// pytools のグラフの原子が、構造に結びついたときの説明
pub fn atoms_match_label(lang: Lang, n: usize) -> String {
    match lang {
        Lang::En => format!("{n} atoms match the structure"),
        Lang::Ja => format!("{n} 原子が構造と一致しています"),
    }
}

/// pytools のグラフが、構造に結びつかないときの説明（`reason` はエラーの文なので、訳さない）
pub fn not_linked_label(lang: Lang, reason: &str) -> String {
    match lang {
        Lang::En => format!("Not linked to the structure: {reason}"),
        Lang::Ja => format!("構造に結びついていません: {reason}"),
    }
}

/// pytools のグラフの下の 1 行（`title` はファイルの中身、`link_note` は訳した説明）
pub fn plot_note_label(lang: Lang, title: &str, points: usize, link_note: &str) -> String {
    match lang {
        Lang::En => format!("{title}: {points} points. {link_note}"),
        Lang::Ja => format!("{title}: {points} 点。{link_note}"),
    }
}

/// Stereo View の左下の案内（`mode` は "Half SBS" / "Full SBS"）
pub fn stereo_notice_label(lang: Lang, mode: &str, angle_deg: f32, swapped: bool) -> String {
    let eyes = tr(
        lang,
        if swapped {
            Msg::EyesSwapped
        } else {
            Msg::EyesNormal
        },
    );
    match lang {
        Lang::En => {
            format!("{mode}  {angle_deg:.0}°  {eyes}   Esc: exit  [ ]: angle  x: swap  m: mode")
        }
        Lang::Ja => format!(
            "{mode}  {angle_deg:.0}°  {eyes}   Esc: 終了  [ ]: 角度  x: 左右の入れ替え  m: 方式"
        ),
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
    fn test_mouse_and_keyboard_names_are_japanese_in_ja_only() {
        // 英語の表示は、従来どおり英語のまま
        assert_eq!(tr(Lang::En, Msg::KeyLeftDrag), "Left drag");
        assert_eq!(tr(Lang::En, Msg::KeyMouseWheel), "Mouse wheel");
        assert_eq!(tr(Lang::En, Msg::KeyArrows), "Left / Right arrow");
        // 日本語では、マウスのボタン名とホイールを日本語にし、修飾キー名は英語のまま
        assert_eq!(tr(Lang::Ja, Msg::KeyLeftDrag), "左ドラッグ");
        assert_eq!(tr(Lang::Ja, Msg::KeyShiftLeftDrag), "Shift + 左ドラッグ");
        assert_eq!(tr(Lang::Ja, Msg::KeyLeftClickAtom), "原子を左クリック");
        assert_eq!(tr(Lang::Ja, Msg::KeyRightClick), "右クリック");
        assert_eq!(tr(Lang::Ja, Msg::KeyMouseWheel), "マウスホイール");
        assert_eq!(tr(Lang::Ja, Msg::KeyArrows), "← / → キー");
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
                chain_all_residues_label(Lang::Ja, ""),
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
                open_with_prompt_label(Lang::Ja, ""),
                movie_frames_label(Lang::Ja, n),
                seconds_label(Lang::Ja, 12),
                motion_summary_label(Lang::Ja, "", n, 12.5, 30),
                movie_note_web(Lang::Ja, n, n),
                movie_note_desktop(Lang::Ja, n),
                movie_progress_label(Lang::Ja, n, n),
                invite_created_label(Lang::Ja, "", "viewer", 10),
                invite_row_label(Lang::Ja, "editor", "", 600),
                remaining_label(Lang::Ja, 7200),
                remaining_label(Lang::Ja, 200_000),
                close_confirm_label(Lang::Ja, ""),
                quit_confirm_label(Lang::Ja, n),
                more_files_label(Lang::Ja, n),
                plugin_folder_label(Lang::Ja, ""),
                plugin_meta_label(Lang::Ja, "", "x"),
                plugin_failed_label(Lang::Ja, ""),
                about_version_label(Lang::Ja, ""),
                about_build_label(Lang::Ja, ""),
                error_prefix_label(Lang::Ja, ""),
                orbital_label(Lang::Ja, n, n, n),
                dataset_label(Lang::Ja, n, n),
                residues_plotted_label(Lang::Ja, n, n),
                atoms_match_label(Lang::Ja, n),
                not_linked_label(Lang::Ja, ""),
                plot_note_label(Lang::Ja, "", n, ""),
                stereo_notice_label(Lang::Ja, "Half SBS", 4.0, false),
                stereo_notice_label(Lang::Ja, "Full SBS", 6.0, true),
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
