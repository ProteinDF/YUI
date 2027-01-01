//! 画面の下の状態の表示と、エラーの文の訳。
//!
//! 文は `Status` の種類と値で持ち、`en` / `ja` の `match` で作る。`_` の腕は使わないので、種類を足して訳を
//! 書き忘れるとコンパイルできない。エラーの本文（`core`・`backend`・OS・外部ライブラリ・プラグインの文）は、
//! 訳した前置きの後ろに、そのまま付ける。

use yui_core::representation::RepresentationKind;

use super::error::UiError;
use super::{Lang, LanguageSetting, Msg, tr};
use crate::menu::command::CommandError;
use crate::representation_inspector::kind_button_label;
use crate::selection::HighlightStyle;
use crate::ui_style::ThemeKind;

/// 状態の表示の文（値を含む）
#[derive(Debug, Clone, Copy)]
pub enum Status<'a> {
    CommandFailed {
        error: &'a CommandError,
    },
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // プラグインはネイティブ版だけ
    PluginDisabled {
        plugin: &'a str,
        reason: &'a str,
    },
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // プラグインはネイティブ版だけ
    PluginCommandFailed {
        plugin: &'a str,
        reason: &'a str,
    },
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // 今の呼び出し元はネイティブ版だけ
    CouldNotSave {
        error: &'a str,
    },
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // ローカルのフォルダーはネイティブ版だけ
    NoLocalFolder,
    FilesystemUnavailable,
    FetchFailed {
        path: &'a str,
        error: &'a str,
    },
    WorkspaceOpenFailed {
        error: &'a str,
    },
    LoadedWorkspace {
        file: &'a str,
    },
    WorkspaceParseFailed {
        error: &'a str,
    },
    SavedWorkspace {
        file: &'a str,
    },
    ExportedStructure {
        target: &'a str,
    },
    ExportedImage {
        target: &'a str,
    },
    ExportCancelled,
    Selected {
        path: &'a str,
    },
    LoadedStructure {
        file: &'a str,
        atoms: usize,
        bonds: usize,
    },
    StructureLoadFailed {
        file: &'a str,
        error: &'a str,
    },
    ImportedWorkspaceState {
        file: &'a str,
    },
    WorkspaceStateParseFailed {
        error: &'a str,
    },
    NewState,
    NoStructureToExport,
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // ブラウザ版だけ
    QuitUnavailableInBrowser,
    CameraReset {
        has_structure: bool,
    },
    /// `error` は、設定を保存できなかった理由
    ThemeChanged {
        theme: ThemeKind,
        error: Option<&'a str>,
    },
    HighlightChanged {
        style: HighlightStyle,
        error: Option<&'a str>,
    },
    LanguageChanged {
        setting: LanguageSetting,
        error: Option<&'a str>,
    },
    HiddenAtom {
        atom_id: usize,
    },
    AtomRepresentationChanged {
        atom_id: usize,
        kind: RepresentationKind,
    },
    AtomColorChanged {
        atom_id: usize,
    },
    AtomSaved {
        atom_id: usize,
        name: &'a str,
    },
    ResidueSaved {
        residue_id: i32,
        chain_id: &'a str,
        name: &'a str,
    },
    SelectedFromTree {
        label: &'a str,
        atoms: usize,
    },
    /// `None` は全モデルの表示
    SwitchedModel {
        model: Option<&'a str>,
    },
    Hidden {
        label: &'a str,
    },
    RepresentationChanged {
        label: &'a str,
        kind: RepresentationKind,
    },
    ColorSchemeChanged {
        label: &'a str,
    },
    SavedAsNamedSelection {
        label: &'a str,
        name: &'a str,
    },
    RepresentationAdded,
    VisibilityToggled {
        id: &'a str,
        visible: bool,
    },
    RepresentationKindChanged {
        id: &'a str,
        kind: RepresentationKind,
    },
    InteractionFiltersUpdated {
        id: &'a str,
    },
    RepresentationDeleted {
        id: &'a str,
    },
    SelectionNameEmpty,
    SelectionExists {
        name: &'a str,
    },
    SelectionRenamed {
        old: &'a str,
        new: &'a str,
    },
    NamedSelectionDeleted {
        name: &'a str,
    },
    NamedSelectionApplied {
        name: &'a str,
    },
    CubeClosed,
    /// `orbital` は軌道の番号（軌道でないデータは `None`）
    CubeNoSurface {
        file: &'a str,
        orbital: Option<&'a str>,
        isolevel: f32,
    },
    CubeOpened {
        file: &'a str,
        orbital: Option<&'a str>,
        isolevel: f32,
    },
    ChooseFileForPng,
    GeneratingSurface,
    AtomBondCounts {
        atoms: usize,
        bonds: usize,
    },
    /// 再生中の、モデルや軌跡の欄（`label` は訳した文字）
    Playing {
        label: &'a str,
    },
    Online,
    Offline {
        error: &'a str,
    },
    TitleOnline,
    TitleRestError {
        error: &'a str,
    },
    TitleConnecting,
    TitleStandalone,
    // ファイルを開く・保存する・書き出すのに失敗した（英語は、前置きが共通のものがある）
    WorkspaceSaveFailed {
        error: &'a str,
    },
    /// ワークスペースを YAML にできず、保存まで進めなかった
    WorkspaceSerializeFailed {
        error: &'a UiError,
    },
    StructureSaveFailed {
        error: &'a UiError,
    },
    ImageSaveFailed {
        error: &'a str,
    },
    /// 画像を作る前の段階で失敗した
    ImageExportFailed {
        error: &'a UiError,
    },
    CubeOpenFailed {
        error: &'a str,
    },
    CubeSurfaceFailed {
        error: &'a str,
    },
    CubeAtomsFailed {
        error: &'a str,
    },
    TextOpenFailed {
        error: &'a str,
    },
    TextSaveFailed {
        file: &'a str,
        error: &'a UiError,
    },
    WorkspaceStateReadFailed {
        error: &'a str,
    },
    /// 起動時の設定の警告（`user_settings` の文を並べたもの）
    SettingsWarnings {
        warnings: &'a str,
    },
    // テキストエディター
    OpenedText {
        file: &'a str,
    },
    TextAlreadyOpen {
        file: &'a str,
    },
    CreatedText {
        file: &'a str,
    },
    SavedText {
        file: &'a str,
    },
    QuitCancelledNotSaved,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // ネイティブ版だけ
    NoSettingsFolder,
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // ブラウザ版だけ
    SettingsUnavailableInBrowser,
    OpenedSettings {
        file: &'a str,
    },
    SettingsOpenFailed {
        path: &'a str,
        error: &'a str,
    },
    // 視点の動き
    PlayMotionFailed {
        error: &'a str,
    },
    PlayMotionUnsupportedSteps,
    PlayingMotion {
        file: &'a str,
        seconds: f32,
    },
    ZoomingToSelection {
        atoms: usize,
    },
    CamerasLinked {
        linked: bool,
    },
    // 選択
    NothingSelected,
    SelectionCleared,
    AtomsSelected {
        atoms: usize,
    },
    SelectionSavedAsNamed {
        atoms: usize,
        name: &'a str,
    },
    // 立体視
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // ブラウザ版だけ
    StereoUnavailableInBrowser,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // ネイティブ版だけ
    NoStructureForStereo,
    // 再生と軌跡
    NothingToPlay,
    FrameReadFailed {
        frame: usize,
        error: &'a str,
    },
    TrajectoryOpenFailed {
        error: &'a str,
    },
    TrajectoryNeedsStructure,
    TrajectoryAtomMismatch {
        file: &'a str,
        atoms: usize,
        structure_atoms: usize,
    },
    TrajectoryFirstFrameFailed {
        file: &'a str,
        error: &'a str,
    },
    LoadedTrajectory {
        file: &'a str,
        frames: usize,
        atoms: usize,
    },
    ClosedTrajectory,
    NoTrajectoryOpen,
    NoStructureLoaded,
    // pytools のグラフ。`file` は、解析に失敗したファイルの名前（読み込みの失敗では `None`）
    PlotOpenFailed {
        file: Option<&'a str>,
        error: &'a str,
    },
    PlotOpened {
        file: &'a str,
        points: usize,
    },
    PlotNotLinked {
        error: &'a str,
    },
    PlotNeedsStructure,
    // アニメーションの書き出し
    AnimationAlreadyExporting,
    /// 書き出しを始められなかった
    AnimationNotStarted {
        error: &'a str,
    },
    ChooseMotionFileFirst,
    MotionFrameOutOfRange {
        frame: usize,
        frames: usize,
    },
    AnimationImageTooSmall,
    NoFramesToExport,
    PreparingAnimationRenderer,
    AnimationTooLarge {
        frames: usize,
        mb: usize,
        max_mb: usize,
    },
    AnimationJobIncomplete,
    ExportingFrame {
        frame: usize,
        total: usize,
    },
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // ネイティブ版だけ
    MemorySavingOnlyInBrowser,
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // ブラウザ版だけ
    SavingZip {
        file: &'a str,
        mb: usize,
    },
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // ブラウザ版だけ
    AnimationDownloaded {
        file: &'a str,
        total: usize,
        fps: u32,
    },
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // ブラウザ版だけ
    AnimationNotSaved,
    AnimationFailed {
        error: &'a str,
    },
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // ネイティブ版だけ
    MakingMp4,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // ネイティブ版だけ
    FfmpegNotRun {
        error: &'a str,
    },
    /// PNG は書き出せたが、MP4 にできなかった
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // ネイティブ版だけ
    Mp4Failed {
        dir: Option<&'a str>,
        error: &'a str,
    },
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // ネイティブ版だけ
    ExportedMp4 {
        total: usize,
        path: &'a str,
        fps: u32,
    },
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // ネイティブ版だけ
    ExportedFramesNoFfmpeg {
        total: usize,
        dir: &'a str,
        command: &'a str,
    },
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // ネイティブ版だけ
    ExportedFrames {
        total: usize,
        dir: &'a str,
        command: &'a str,
    },
    AnimationCancelled {
        written: usize,
    },
}

impl Status<'_> {
    /// 指定した言語の文
    pub fn text(self, lang: Lang) -> String {
        match lang {
            Lang::En => self.en(),
            Lang::Ja => self.ja(),
        }
    }

    fn en(self) -> String {
        match self {
            Status::CommandFailed { error } => format!("Command failed: {error}"),
            Status::PluginDisabled { plugin, reason } => {
                format!("Plugin {plugin} failed and was disabled: {reason}")
            }
            Status::PluginCommandFailed { plugin, reason } => {
                format!("Plugin {plugin}: the command failed: {reason}")
            }
            Status::CouldNotSave { error } => format!("Could not save: {error}"),
            Status::NoLocalFolder => "No local folder opened".to_string(),
            Status::FilesystemUnavailable => "Filesystem is unavailable".to_string(),
            Status::FetchFailed { path, error } => format!("Failed to fetch '{path}': {error}"),
            Status::LoadedWorkspace { file } => format!("Loaded workspace from '{file}'"),
            Status::WorkspaceParseFailed { error } => {
                format!("Failed to parse workspace: {error}")
            }
            Status::SavedWorkspace { file } => format!("Saved workspace to '{file}'"),
            Status::ExportedStructure { target } => format!("Exported structure to '{target}'"),
            Status::ExportedImage { target } => format!("Exported image to '{target}'"),
            Status::ExportCancelled => "Export cancelled.".to_string(),
            Status::Selected { path } => format!("Selected: {path}"),
            Status::LoadedStructure { file, atoms, bonds } => {
                format!("Loaded structure '{file}': {atoms} atoms, {bonds} bonds")
            }
            Status::StructureLoadFailed { file, error } => {
                format!("Failed to load structure '{file}': {error}")
            }
            Status::ImportedWorkspaceState { file } => {
                format!("Imported workspace state from '{file}'")
            }
            Status::WorkspaceStateParseFailed { error } => {
                format!("Failed to parse workspace state: {error}")
            }
            Status::NewState => "Created new empty AppState.".to_string(),
            Status::NoStructureToExport => "No structure loaded to export.".to_string(),
            Status::QuitUnavailableInBrowser => {
                "Quit is not available in browser environment.".to_string()
            }
            Status::CameraReset {
                has_structure: true,
            } => "Camera reset to fit the structure.".to_string(),
            Status::CameraReset {
                has_structure: false,
            } => "Camera position reset to default.".to_string(),
            Status::ThemeChanged { theme, error } => {
                let name = theme.label();
                match error {
                    None => format!("Theme: {name}"),
                    Some(e) => format!("Theme: {name} (could not save the setting: {e})"),
                }
            }
            Status::HighlightChanged { style, error } => {
                let name = style.label();
                match error {
                    None => format!("Selection highlight: {name}"),
                    Some(e) => {
                        format!("Selection highlight: {name} (could not save the setting: {e})")
                    }
                }
            }
            Status::LanguageChanged { setting, error } => {
                let name = match setting {
                    LanguageSetting::Auto => "Auto",
                    LanguageSetting::En => "English",
                    LanguageSetting::Ja => "Japanese",
                };
                match error {
                    None => format!("Language: {name}"),
                    Some(e) => format!("Language: {name} (could not save the setting: {e})"),
                }
            }
            Status::HiddenAtom { atom_id } => format!("Hidden atom #{atom_id}"),
            Status::AtomRepresentationChanged { atom_id, kind } => {
                let kind = kind_button_label(Lang::En, kind);
                format!("Changed representation of atom #{atom_id} to {kind}")
            }
            Status::AtomColorChanged { atom_id } => {
                format!("Changed color scheme of atom #{atom_id}")
            }
            Status::AtomSaved { atom_id, name } => {
                format!("Saved atom #{atom_id} as named selection '{name}'")
            }
            Status::ResidueSaved {
                residue_id,
                chain_id,
                name,
            } => format!(
                "Saved residue {residue_id} in chain {chain_id} as named selection '{name}'"
            ),
            Status::SelectedFromTree { label, atoms } => {
                format!("Selected {label} from Structure Tree ({atoms} atom(s))")
            }
            Status::SwitchedModel { model } => {
                let label = model.unwrap_or("All");
                format!("Switched display to model '{label}'")
            }
            Status::Hidden { label } => format!("Hidden {label}"),
            Status::RepresentationChanged { label, kind } => {
                let kind = kind_button_label(Lang::En, kind);
                format!("Changed representation of {label} to {kind}")
            }
            Status::ColorSchemeChanged { label } => format!("Changed color scheme of {label}"),
            Status::SavedAsNamedSelection { label, name } => {
                format!("Saved {label} as named selection '{name}'")
            }
            Status::RepresentationAdded => "Added new representation".to_string(),
            Status::VisibilityToggled { id, visible } => {
                format!("Toggled visibility of {id} to {visible}")
            }
            Status::RepresentationKindChanged { id, kind } => {
                let kind = kind_button_label(Lang::En, kind);
                format!("Changed representation kind of {id} to {kind}")
            }
            Status::InteractionFiltersUpdated { id } => {
                format!("Updated interaction filters for {id}")
            }
            Status::RepresentationDeleted { id } => format!("Deleted representation {id}"),
            Status::SelectionNameEmpty => "Selection name cannot be empty".to_string(),
            Status::SelectionExists { name } => format!("Selection '{name}' already exists"),
            Status::SelectionRenamed { old, new } => format!("Renamed '{old}' to '{new}'"),
            Status::NamedSelectionDeleted { name } => format!("Deleted named selection '{name}'"),
            Status::NamedSelectionApplied { name } => {
                format!("Applied named selection '{name}' as representation")
            }
            Status::CubeClosed => "Closed the CUBE file".to_string(),
            Status::CubeNoSurface {
                file,
                orbital,
                isolevel,
            } => {
                let what = cube_data_name(Lang::En, orbital);
                format!(
                    "CUBE '{file}' ({what}) has no surface at ±{isolevel:.4}; lower the isolevel"
                )
            }
            Status::CubeOpened {
                file,
                orbital,
                isolevel,
            } => {
                let what = cube_data_name(Lang::En, orbital);
                format!("Opened CUBE '{file}' ({what}), isosurface at ±{isolevel:.4}")
            }
            Status::ChooseFileForPng => {
                "Choose a file for the PNG; the image is rendered after that...".to_string()
            }
            Status::GeneratingSurface => "Generating surface...".to_string(),
            Status::AtomBondCounts { atoms, bonds } => format!("{atoms} atoms, {bonds} bonds"),
            Status::Playing { label } => format!("Playing {label}"),
            Status::Online => "Online".to_string(),
            Status::Offline { error } => format!("Offline: {error}"),
            Status::TitleOnline => "YUI [Online / Collab Connected]".to_string(),
            Status::TitleRestError { error } => format!("YUI [Offline / REST Error: {error}]"),
            Status::TitleConnecting => "YUI [Connecting to Backend...]".to_string(),
            Status::TitleStandalone => "YUI [Local Standalone]".to_string(),
            Status::WorkspaceOpenFailed { error }
            | Status::WorkspaceSaveFailed { error }
            | Status::ImageSaveFailed { error }
            | Status::CubeOpenFailed { error }
            | Status::CubeSurfaceFailed { error }
            | Status::TextOpenFailed { error } => format!("Error: {error}"),
            Status::StructureSaveFailed { error } | Status::TextSaveFailed { error, .. } => {
                format!("Error: {error}")
            }
            Status::WorkspaceSerializeFailed { error } | Status::ImageExportFailed { error } => {
                format!("Export failed: {error}")
            }
            Status::AnimationNotStarted { error } => format!("Export failed: {error}"),
            Status::CubeAtomsFailed { error } | Status::WorkspaceStateReadFailed { error } => {
                error.to_string()
            }
            Status::SettingsWarnings { warnings } => warnings.to_string(),
            Status::OpenedText { file } => format!("Opened '{file}'"),
            Status::TextAlreadyOpen { file } => format!("'{file}' is already open"),
            Status::CreatedText { file } => format!("Created '{file}'"),
            Status::SavedText { file } => format!("Saved '{file}'"),
            Status::QuitCancelledNotSaved => "Quit canceled: a file was not saved.".to_string(),
            Status::NoSettingsFolder => {
                "Could not find the settings folder of this OS.".to_string()
            }
            Status::SettingsUnavailableInBrowser => {
                "The settings file is not available in the browser.".to_string()
            }
            Status::OpenedSettings { file } => {
                format!("Opened '{file}'. Settings are read at startup: restart YUI after saving.")
            }
            Status::SettingsOpenFailed { path, error } => {
                format!("Could not open the settings file '{path}': {error}")
            }
            Status::PlayMotionFailed { error } => format!("Play Motion failed: {error}"),
            Status::PlayMotionUnsupportedSteps => {
                "Play Motion failed: show_frame and set steps cannot be played on the screen yet \
                 (they work in Export Animation)."
                    .to_string()
            }
            Status::PlayingMotion { file, seconds } => format!("Playing {file} ({seconds:.1} s)"),
            Status::ZoomingToSelection { atoms } => {
                format!("Zooming to {atoms} selected atom(s)")
            }
            Status::CamerasLinked { linked: true } => "Viewport cameras are linked.".to_string(),
            Status::CamerasLinked { linked: false } => "Viewport cameras are unlinked.".to_string(),
            Status::NothingSelected => "Nothing is selected".to_string(),
            Status::SelectionCleared => "Selection cleared".to_string(),
            Status::AtomsSelected { atoms } => format!("{atoms} atom(s) selected"),
            Status::SelectionSavedAsNamed { atoms, name } => {
                format!("Saved {atoms} selected atom(s) as named selection '{name}'")
            }
            Status::StereoUnavailableInBrowser => {
                "Stereo View is not available in browser environment.".to_string()
            }
            Status::NoStructureForStereo => "No structure loaded for Stereo View.".to_string(),
            Status::NothingToPlay => {
                "Nothing to play: the structure has fewer than two models".to_string()
            }
            Status::FrameReadFailed { frame, error } => {
                format!("Failed to read frame {frame}: {error}")
            }
            Status::TrajectoryOpenFailed { error } => {
                format!("Failed to open the trajectory: {error}")
            }
            Status::TrajectoryNeedsStructure => {
                "Open a structure first: a trajectory is opened for the structure that is shown"
                    .to_string()
            }
            Status::TrajectoryAtomMismatch {
                file,
                atoms,
                structure_atoms,
            } => format!(
                "The trajectory '{file}' has {atoms} atoms, but the structure has {structure_atoms}"
            ),
            Status::TrajectoryFirstFrameFailed { file, error } => {
                format!("Failed to read the first frame of '{file}': {error}")
            }
            Status::LoadedTrajectory {
                file,
                frames,
                atoms,
            } => format!("Loaded trajectory '{file}': {frames} frames, {atoms} atoms"),
            Status::ClosedTrajectory => "Closed the trajectory".to_string(),
            Status::NoTrajectoryOpen => "No trajectory is open".to_string(),
            Status::NoStructureLoaded => "No structure is loaded".to_string(),
            Status::PlotOpenFailed { file: None, error } => {
                format!("Failed to open the plot: {error}")
            }
            Status::PlotOpenFailed {
                file: Some(file),
                error,
            } => format!("Failed to open the plot '{file}': {error}"),
            Status::PlotOpened { file, points } => {
                format!("Opened the plot '{file}' ({points} points)")
            }
            Status::PlotNotLinked { error } => format!("Not linked to the structure: {error}"),
            Status::PlotNeedsStructure => {
                "Open a structure that matches the plot to select atoms".to_string()
            }
            Status::AnimationAlreadyExporting => {
                "An animation is already being exported.".to_string()
            }
            Status::ChooseMotionFileFirst => "choose a valid motion file first.".to_string(),
            Status::MotionFrameOutOfRange { frame, frames } => {
                format!("the motion shows frame {frame}, but this structure has {frames}.")
            }
            Status::AnimationImageTooSmall => {
                "The image size is too small for a movie.".to_string()
            }
            Status::NoFramesToExport => "there are no frames to export.".to_string(),
            Status::PreparingAnimationRenderer => {
                "Preparing the renderer for the animation...".to_string()
            }
            Status::AnimationTooLarge { frames, mb, max_mb } => format!(
                "{frames} frames already take {mb} MB, more than the browser can hold ({max_mb} MB). Use a smaller width or fewer frames, or the desktop app."
            ),
            Status::AnimationJobIncomplete => "The animation job is incomplete.".to_string(),
            Status::ExportingFrame { frame, total } => {
                format!("Exporting the animation: frame {frame}/{total} (Cancel in the bar above)")
            }
            Status::MemorySavingOnlyInBrowser => {
                "Saving to memory is only used by the browser build.".to_string()
            }
            Status::SavingZip { file, mb } => format!("Saving '{file}' ({mb} MB)..."),
            Status::AnimationDownloaded { file, total, fps } => format!(
                "Downloaded '{file}': {total} PNG frames ({fps} fps). To make a video, unzip it and run: ffmpeg -framerate {fps} -i frame_%04d.png -c:v libx264 -pix_fmt yuv420p movie.mp4"
            ),
            Status::AnimationNotSaved => "The animation was not saved.".to_string(),
            Status::AnimationFailed { error } => format!("Animation export failed: {error}"),
            Status::MakingMp4 => "Making the MP4 with ffmpeg...".to_string(),
            Status::FfmpegNotRun { error } => format!("ffmpeg could not be run: {error}"),
            Status::Mp4Failed { dir, error } => {
                let to = dir.map(|d| format!(" to '{d}'")).unwrap_or_default();
                format!("The frames were written{to}, but the MP4 failed: {error}")
            }
            Status::ExportedMp4 { total, path, fps } => {
                format!("Exported {total} frames and the MP4 '{path}' ({fps} fps)")
            }
            Status::ExportedFramesNoFfmpeg {
                total,
                dir,
                command,
            } => format!(
                "Exported {total} frames to '{dir}'. ffmpeg was not found, so there is no MP4; with ffmpeg: {command}"
            ),
            Status::ExportedFrames {
                total,
                dir,
                command,
            } => format!("Exported {total} frames to '{dir}'. To make an MP4: {command}"),
            Status::AnimationCancelled { written } => {
                format!("The animation export was cancelled ({written} frames were written).")
            }
        }
    }

    fn ja(self) -> String {
        match self {
            Status::CommandFailed { error } => match error {
                CommandError::Unknown(id) => {
                    format!("コマンドを実行できませんでした: 登録されていないコマンド '{id}' です")
                }
                CommandError::BadArgs { id, reason } => format!(
                    "コマンドを実行できませんでした: コマンド '{id}' の引数が正しくありません: {reason}"
                ),
            },
            Status::PluginDisabled { plugin, reason } => {
                format!("プラグイン {plugin} は失敗したため、無効にしました: {reason}")
            }
            Status::PluginCommandFailed { plugin, reason } => {
                format!("プラグイン {plugin}: コマンドに失敗しました: {reason}")
            }
            Status::CouldNotSave { error } => format!("保存できませんでした: {error}"),
            Status::NoLocalFolder => "ローカルのフォルダーが開かれていません".to_string(),
            Status::FilesystemUnavailable => "ファイルシステムを利用できません".to_string(),
            Status::FetchFailed { path, error } => {
                format!("'{path}' を取得できませんでした: {error}")
            }
            Status::WorkspaceOpenFailed { error } => {
                format!("ワークスペースを開けませんでした: {error}")
            }
            Status::LoadedWorkspace { file } => {
                format!("'{file}' からワークスペースを読み込みました")
            }
            Status::WorkspaceParseFailed { error } => {
                format!("ワークスペースを解析できませんでした: {error}")
            }
            Status::SavedWorkspace { file } => format!("ワークスペースを '{file}' に保存しました"),
            Status::ExportedStructure { target } => format!("構造を '{target}' に書き出しました"),
            Status::ExportedImage { target } => format!("画像を '{target}' に書き出しました"),
            Status::ExportCancelled => "書き出しをキャンセルしました。".to_string(),
            Status::Selected { path } => format!("選択: {path}"),
            Status::LoadedStructure { file, atoms, bonds } => {
                format!("構造 '{file}' を読み込みました: {atoms} 原子、{bonds} 結合")
            }
            Status::StructureLoadFailed { file, error } => {
                format!("構造 '{file}' を読み込めませんでした: {error}")
            }
            Status::ImportedWorkspaceState { file } => {
                format!("'{file}' からワークスペースの状態を取り込みました")
            }
            Status::WorkspaceStateParseFailed { error } => {
                format!("ワークスペースの状態を解析できませんでした: {error}")
            }
            Status::NewState => "空のワークスペースを新規作成しました。".to_string(),
            Status::NoStructureToExport => "書き出す構造が読み込まれていません。".to_string(),
            Status::QuitUnavailableInBrowser => "ブラウザ版では終了できません。".to_string(),
            Status::CameraReset {
                has_structure: true,
            } => "構造に合わせて視点をリセットしました。".to_string(),
            Status::CameraReset {
                has_structure: false,
            } => "視点の位置を既定に戻しました。".to_string(),
            Status::ThemeChanged { theme, error } => {
                let name = tr(Lang::Ja, theme_msg(theme));
                match error {
                    None => format!("テーマ: {name}"),
                    Some(e) => format!("テーマ: {name} (設定を保存できませんでした: {e})"),
                }
            }
            Status::HighlightChanged { style, error } => {
                let name = tr(Lang::Ja, highlight_msg(style));
                match error {
                    None => format!("選択の強調: {name}"),
                    Some(e) => format!("選択の強調: {name} (設定を保存できませんでした: {e})"),
                }
            }
            Status::LanguageChanged { setting, error } => {
                let name = match setting {
                    LanguageSetting::Auto => tr(Lang::Ja, Msg::LanguageAuto),
                    LanguageSetting::En => super::ENGLISH_NAME,
                    LanguageSetting::Ja => super::JAPANESE_NAME,
                };
                match error {
                    None => format!("言語: {name}"),
                    Some(e) => format!("言語: {name} (設定を保存できませんでした: {e})"),
                }
            }
            Status::HiddenAtom { atom_id } => format!("原子 #{atom_id} を隠しました"),
            Status::AtomRepresentationChanged { atom_id, kind } => {
                let kind = kind_button_label(Lang::Ja, kind);
                format!("原子 #{atom_id} の表示形式を {kind} に変更しました")
            }
            Status::AtomColorChanged { atom_id } => {
                format!("原子 #{atom_id} の色分けを変更しました")
            }
            Status::AtomSaved { atom_id, name } => {
                format!("原子 #{atom_id} を名前付き選択 '{name}' として保存しました")
            }
            Status::ResidueSaved {
                residue_id,
                chain_id,
                name,
            } => format!(
                "鎖 {chain_id} の残基 {residue_id} を名前付き選択 '{name}' として保存しました"
            ),
            Status::SelectedFromTree { label, atoms } => {
                format!("構造ツリーから {label} を選択しました ({atoms} 原子)")
            }
            Status::SwitchedModel { model: Some(key) } => {
                format!("モデル '{key}' の表示に切り替えました")
            }
            Status::SwitchedModel { model: None } => {
                "すべてのモデルの表示に切り替えました".to_string()
            }
            Status::Hidden { label } => format!("{label} を隠しました"),
            Status::RepresentationChanged { label, kind } => {
                let kind = kind_button_label(Lang::Ja, kind);
                format!("{label} の表示形式を {kind} に変更しました")
            }
            Status::ColorSchemeChanged { label } => format!("{label} の色分けを変更しました"),
            Status::SavedAsNamedSelection { label, name } => {
                format!("{label} を名前付き選択 '{name}' として保存しました")
            }
            Status::RepresentationAdded => "表示形式を追加しました".to_string(),
            Status::VisibilityToggled { id, visible: true } => format!("{id} を表示しました"),
            Status::VisibilityToggled { id, visible: false } => format!("{id} を隠しました"),
            Status::RepresentationKindChanged { id, kind } => {
                let kind = kind_button_label(Lang::Ja, kind);
                format!("{id} の表示形式を {kind} に変更しました")
            }
            Status::InteractionFiltersUpdated { id } => {
                format!("{id} の相互作用の絞り込みを更新しました")
            }
            Status::RepresentationDeleted { id } => format!("表示形式 {id} を削除しました"),
            Status::SelectionNameEmpty => "選択の名前は空にできません".to_string(),
            Status::SelectionExists { name } => format!("選択 '{name}' はすでにあります"),
            Status::SelectionRenamed { old, new } => {
                format!("'{old}' の名前を '{new}' に変更しました")
            }
            Status::NamedSelectionDeleted { name } => {
                format!("名前付き選択 '{name}' を削除しました")
            }
            Status::NamedSelectionApplied { name } => {
                format!("名前付き選択 '{name}' を表示形式として適用しました")
            }
            Status::CubeClosed => "CUBE ファイルを閉じました".to_string(),
            Status::CubeNoSurface {
                file,
                orbital,
                isolevel,
            } => {
                let what = cube_data_name(Lang::Ja, orbital);
                format!(
                    "CUBE '{file}' ({what}) には ±{isolevel:.4} の面がありません。等値レベルを下げてください"
                )
            }
            Status::CubeOpened {
                file,
                orbital,
                isolevel,
            } => {
                let what = cube_data_name(Lang::Ja, orbital);
                format!("CUBE '{file}' ({what}) を開きました。等値面は ±{isolevel:.4} です")
            }
            Status::ChooseFileForPng => {
                "PNG の保存先を選んでください。画像は、そのあとに描画します...".to_string()
            }
            Status::GeneratingSurface => "分子表面を生成中...".to_string(),
            Status::AtomBondCounts { atoms, bonds } => format!("{atoms} 原子、{bonds} 結合"),
            Status::Playing { label } => format!("再生中 {label}"),
            Status::Online => "オンライン".to_string(),
            Status::Offline { error } => format!("オフライン: {error}"),
            Status::TitleOnline => "YUI [オンライン / 協調編集に接続中]".to_string(),
            Status::TitleRestError { error } => format!("YUI [オフライン / REST エラー: {error}]"),
            Status::TitleConnecting => "YUI [バックエンドに接続中...]".to_string(),
            Status::TitleStandalone => "YUI [ローカル (単体動作)]".to_string(),
            Status::WorkspaceSaveFailed { error } => {
                format!("ワークスペースを保存できませんでした: {error}")
            }
            // 次の 4 つ（これと、`ImageExportFailed`、`TextSaveFailed`）は、ここで「保存されていません」と
            // 書くので、エラーの文の同じ注記は付けない
            Status::WorkspaceSerializeFailed { error } => format!(
                "ワークスペースを保存できませんでした (保存されていません): {}",
                error.text_without_unsaved_note(Lang::Ja)
            ),
            Status::StructureSaveFailed { error } => format!(
                "構造を書き出せませんでした (保存されていません): {}",
                error.text_without_unsaved_note(Lang::Ja)
            ),
            Status::ImageSaveFailed { error } => {
                format!("画像を保存できませんでした: {error}")
            }
            Status::ImageExportFailed { error } => format!(
                "画像の書き出しに失敗しました (保存されていません): {}",
                error.text_without_unsaved_note(Lang::Ja)
            ),
            Status::CubeOpenFailed { error } => {
                format!("CUBE ファイルを開けませんでした: {error}")
            }
            Status::CubeSurfaceFailed { error } => {
                format!("CUBE の等値面を作れませんでした: {error}")
            }
            Status::CubeAtomsFailed { error } => {
                format!("CUBE の原子を読み込めませんでした: {error}")
            }
            Status::TextOpenFailed { error } => {
                format!("テキストファイルを開けませんでした: {error}")
            }
            Status::TextSaveFailed { file, error } => format!(
                "'{file}' を保存できませんでした (変更は保存されていません): {}",
                error.text_without_unsaved_note(Lang::Ja)
            ),
            Status::WorkspaceStateReadFailed { error } => {
                format!("ワークスペースの状態を読み込めませんでした: {error}")
            }
            Status::SettingsWarnings { warnings } => format!("設定の警告: {warnings}"),
            Status::OpenedText { file } => format!("'{file}' を開きました"),
            Status::TextAlreadyOpen { file } => format!("'{file}' はすでに開いています"),
            Status::CreatedText { file } => format!("'{file}' を作成しました"),
            Status::SavedText { file } => format!("'{file}' を保存しました"),
            Status::QuitCancelledNotSaved => {
                "終了をキャンセルしました: 保存されていないファイルがあります。".to_string()
            }
            Status::NoSettingsFolder => {
                "この OS の設定フォルダーが見つかりませんでした。".to_string()
            }
            Status::SettingsUnavailableInBrowser => {
                "ブラウザ版では設定ファイルを利用できません。".to_string()
            }
            Status::OpenedSettings { file } => format!(
                "'{file}' を開きました。設定は起動時に読むので、保存したあと YUI を再起動してください。"
            ),
            Status::SettingsOpenFailed { path, error } => {
                format!("設定ファイル '{path}' を開けませんでした: {error}")
            }
            Status::PlayMotionFailed { error } => format!("動きを再生できませんでした: {error}"),
            Status::PlayMotionUnsupportedSteps => {
                "動きを再生できませんでした: show_frame と set の手順は、画面ではまだ再生できません (アニメーションの書き出しでは使えます)。"
                    .to_string()
            }
            Status::PlayingMotion { file, seconds } => {
                format!("{file} を再生中 ({seconds:.1} 秒)")
            }
            Status::ZoomingToSelection { atoms } => {
                format!("選択した {atoms} 原子にズームします")
            }
            Status::CamerasLinked { linked: true } => {
                "2 つの画面の視点を連動しました。".to_string()
            }
            Status::CamerasLinked { linked: false } => {
                "2 つの画面の視点の連動を解除しました。".to_string()
            }
            Status::NothingSelected => "何も選択されていません".to_string(),
            Status::SelectionCleared => "選択を解除しました".to_string(),
            Status::AtomsSelected { atoms } => format!("{atoms} 原子を選択中"),
            Status::SelectionSavedAsNamed { atoms, name } => {
                format!("選択した {atoms} 原子を名前付き選択 '{name}' として保存しました")
            }
            Status::StereoUnavailableInBrowser => {
                "ブラウザ版ではステレオ表示を利用できません。".to_string()
            }
            Status::NoStructureForStereo => {
                "ステレオ表示する構造が読み込まれていません。".to_string()
            }
            Status::NothingToPlay => {
                "再生するものがありません: 構造のモデルが 2 つ未満です".to_string()
            }
            Status::FrameReadFailed { frame, error } => {
                format!("フレーム {frame} を読み込めませんでした: {error}")
            }
            Status::TrajectoryOpenFailed { error } => {
                format!("軌跡を開けませんでした: {error}")
            }
            Status::TrajectoryNeedsStructure => {
                "先に構造を開いてください: 軌跡は、表示中の構造に対して開きます".to_string()
            }
            Status::TrajectoryAtomMismatch {
                file,
                atoms,
                structure_atoms,
            } => format!(
                "軌跡 '{file}' は {atoms} 原子ですが、構造は {structure_atoms} 原子です"
            ),
            Status::TrajectoryFirstFrameFailed { file, error } => {
                format!("'{file}' の最初のフレームを読み込めませんでした: {error}")
            }
            Status::LoadedTrajectory {
                file,
                frames,
                atoms,
            } => format!("軌跡 '{file}' を読み込みました: {frames} フレーム、{atoms} 原子"),
            Status::ClosedTrajectory => "軌跡を閉じました".to_string(),
            Status::NoTrajectoryOpen => "軌跡が開かれていません".to_string(),
            Status::NoStructureLoaded => "構造が読み込まれていません".to_string(),
            Status::PlotOpenFailed { file: None, error } => {
                format!("グラフを開けませんでした: {error}")
            }
            Status::PlotOpenFailed {
                file: Some(file),
                error,
            } => format!("グラフ '{file}' を開けませんでした: {error}"),
            Status::PlotOpened { file, points } => {
                format!("グラフ '{file}' を開きました ({points} 点)")
            }
            Status::PlotNotLinked { error } => format!("構造に結びついていません: {error}"),
            Status::PlotNeedsStructure => {
                "原子を選択するには、グラフに合う構造を開いてください".to_string()
            }
            Status::AnimationAlreadyExporting => {
                "アニメーションはすでに書き出し中です。".to_string()
            }
            Status::AnimationNotStarted { error } => {
                format!("アニメーションは書き出されていません: {error}")
            }
            Status::ChooseMotionFileFirst => {
                "先に、正しい動きのファイルを選んでください。".to_string()
            }
            Status::MotionFrameOutOfRange { frame, frames } => format!(
                "動きのファイルはフレーム {frame} を表示しますが、この構造のフレーム数は {frames} です。"
            ),
            Status::AnimationImageTooSmall => "動画にするには画像が小さすぎます。".to_string(),
            Status::NoFramesToExport => "書き出すフレームがありません。".to_string(),
            Status::PreparingAnimationRenderer => {
                "アニメーションの描画を準備中...".to_string()
            }
            Status::AnimationTooLarge { frames, mb, max_mb } => format!(
                "{frames} フレームで {mb} MB になり、ブラウザで保持できる上限 ({max_mb} MB) を超えました。幅を小さくするか、フレームを減らすか、デスクトップ版を使ってください。"
            ),
            Status::AnimationJobIncomplete => {
                "アニメーションの書き出しの情報が不足しています。".to_string()
            }
            Status::ExportingFrame { frame, total } => format!(
                "アニメーションを書き出し中: {frame}/{total} フレーム目 (上の帯でキャンセルできます)"
            ),
            Status::MemorySavingOnlyInBrowser => {
                "メモリへの保存は、ブラウザ版だけで使います。".to_string()
            }
            Status::SavingZip { file, mb } => format!("'{file}' ({mb} MB) を保存中..."),
            Status::AnimationDownloaded { file, total, fps } => format!(
                "'{file}' をダウンロードしました: PNG {total} フレーム ({fps} fps)。動画にするには、展開して次を実行してください: ffmpeg -framerate {fps} -i frame_%04d.png -c:v libx264 -pix_fmt yuv420p movie.mp4"
            ),
            Status::AnimationNotSaved => "アニメーションは保存されていません。".to_string(),
            Status::AnimationFailed { error } => {
                format!("アニメーションの書き出しに失敗しました: {error}")
            }
            Status::MakingMp4 => "ffmpeg で MP4 を作成中...".to_string(),
            Status::FfmpegNotRun { error } => format!("ffmpeg を実行できませんでした: {error}"),
            Status::Mp4Failed { dir: Some(d), error } => format!(
                "フレームは '{d}' に書き出しましたが、MP4 は作れませんでした: {error}"
            ),
            Status::Mp4Failed { dir: None, error } => {
                format!("フレームは書き出しましたが、MP4 は作れませんでした: {error}")
            }
            Status::ExportedMp4 { total, path, fps } => {
                format!("{total} フレームと MP4 '{path}' を書き出しました ({fps} fps)")
            }
            Status::ExportedFramesNoFfmpeg {
                total,
                dir,
                command,
            } => format!(
                "{total} フレームを '{dir}' に書き出しました。ffmpeg が見つからないため、MP4 はありません。ffmpeg がある場合のコマンド: {command}"
            ),
            Status::ExportedFrames {
                total,
                dir,
                command,
            } => format!(
                "{total} フレームを '{dir}' に書き出しました。MP4 にするコマンド: {command}"
            ),
            Status::AnimationCancelled { written } => format!(
                "アニメーションの書き出しをキャンセルしました ({written} フレームは書き出し済みです)。"
            ),
        }
    }
}

/// backend から最初の状態を取得できなかった理由。画面の欄は、描画のたびに訳す。
///
/// `Display` は英語（ログに使う）。中の文字列はエラーの本文で、訳さない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    Request(String),
    Status(String),
    Body(String),
    Decode(String),
}

impl FetchError {
    /// 指定した言語の文
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::En => self.en(),
            Lang::Ja => self.ja(),
        }
    }

    fn en(&self) -> String {
        match self {
            FetchError::Request(e) => format!("HTTP request failed: {e}"),
            FetchError::Status(e) => format!("HTTP status error: {e}"),
            FetchError::Body(e) => format!("Failed to read response body: {e}"),
            FetchError::Decode(e) => format!("Failed to decode AppState from MsgPack: {e}"),
        }
    }

    fn ja(&self) -> String {
        match self {
            FetchError::Request(e) => format!("HTTP の要求に失敗しました: {e}"),
            FetchError::Status(e) => format!("HTTP のステータスがエラーです: {e}"),
            FetchError::Body(e) => format!("応答の本文を読み取れませんでした: {e}"),
            FetchError::Decode(e) => {
                format!("MsgPack から AppState を復元できませんでした: {e}")
            }
        }
    }
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.en())
    }
}

/// CUBE の表示中のデータの呼び方
fn cube_data_name(lang: Lang, orbital: Option<&str>) -> String {
    match (lang, orbital) {
        (Lang::En, Some(o)) => format!("orbital {o}"),
        (Lang::En, None) => "the data".to_string(),
        (Lang::Ja, Some(o)) => format!("軌道 {o}"),
        (Lang::Ja, None) => "データ".to_string(),
    }
}

/// テーマの名前（メニューと同じ訳を使う）
fn theme_msg(theme: ThemeKind) -> Msg {
    match theme {
        ThemeKind::Dark => Msg::ThemeDark,
        ThemeKind::Light => Msg::ThemeLight,
    }
}

/// 選択の強調の方法の名前（メニューと同じ訳を使う）
fn highlight_msg(style: HighlightStyle) -> Msg {
    match style {
        HighlightStyle::Glow => Msg::HighlightGlow,
        HighlightStyle::Halo => Msg::HighlightHalo,
        HighlightStyle::Off => Msg::HighlightOff,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// このファイルの（コメント以外の）文字が、すべて同梱のフォントにあること。
    /// ソースを読むので、文を足したときも、検査の対象から漏れない。
    #[test]
    fn test_bundled_font_has_glyphs_for_status_texts() {
        let face = ttf_parser::Face::parse(include_bytes!("../../assets/NotoSansJP.ttf"), 0)
            .expect("parse the bundled font");
        let code = include_str!("status.rs")
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"));
        for line in code {
            for c in line.chars().filter(|c| !c.is_ascii()) {
                assert!(
                    face.glyph_index(c).is_some(),
                    "no glyph for {c:?} in {line}"
                );
            }
        }
    }

    #[test]
    fn test_representation_kinds_are_shown_like_the_inspector_buttons() {
        use RepresentationKind as K;
        for (kind, en, ja) in [
            (K::BallAndStick, "Ball&Stick", "Ball&Stick"),
            (K::Cartoon, "Cartoon", "Cartoon"),
            (K::Cpk, "Spacefill", "Spacefill"),
            (K::Licorice, "Licorice", "Licorice"),
            (K::Line, "Line", "Line"),
            (K::Surface, "Surface", "Surface"),
            (K::Interaction, "Interactions", "相互作用"),
        ] {
            for (status, en_text, ja_text) in [
                (
                    Status::AtomRepresentationChanged { atom_id: 3, kind },
                    format!("Changed representation of atom #3 to {en}"),
                    format!("原子 #3 の表示形式を {ja} に変更しました"),
                ),
                (
                    Status::RepresentationChanged { label: "x", kind },
                    format!("Changed representation of x to {en}"),
                    format!("x の表示形式を {ja} に変更しました"),
                ),
                (
                    Status::RepresentationKindChanged { id: "r", kind },
                    format!("Changed representation kind of r to {en}"),
                    format!("r の表示形式を {ja} に変更しました"),
                ),
            ] {
                assert_eq!(status.text(Lang::En), en_text);
                assert_eq!(status.text(Lang::Ja), ja_text);
            }
        }
    }

    #[test]
    fn test_the_unsaved_note_appears_exactly_once() {
        const NOTE: &str = "保存されていません";
        let body = || "denied".to_string();
        let writes = [
            UiError::SaveFile(body()),
            UiError::WriteFile(body()),
            UiError::WriteStructureFile(body()),
            UiError::WritePngFile(body()),
            UiError::WriteSvgFile(body()),
            UiError::SaveZip(body()),
        ];
        let mut errors = vec![];
        for error in writes {
            // 入れ子の内側の注記も、同じように扱う
            errors.push(UiError::LoadFolder {
                path: "d".to_string(),
                error: Box::new(error.clone()),
            });
            errors.push(UiError::WithAdapter {
                error: Box::new(error.clone()),
                adapter: "a".to_string(),
            });
            errors.push(error);
        }
        // 注記のないエラーでも、外側の注記は残る
        errors.push(UiError::External(body()));

        for error in &errors {
            for status in [
                Status::WorkspaceSerializeFailed { error },
                Status::StructureSaveFailed { error },
                Status::ImageExportFailed { error },
                Status::TextSaveFailed {
                    file: "a.txt",
                    error,
                },
            ] {
                let text = status.text(Lang::Ja);
                assert_eq!(text.matches(NOTE).count(), 1, "{text}");
                assert!(text.contains("denied"), "{text}");
            }
        }
        // 外側に注記のない文と、エラーだけの表示では、内側の注記を残す
        for error in &errors[..errors.len() - 1] {
            let shown = error.text(Lang::Ja);
            assert_eq!(shown.matches(NOTE).count(), 1, "{shown}");
            for status in [
                Status::ImageSaveFailed { error: &shown },
                Status::CouldNotSave { error: &shown },
            ] {
                let text = status.text(Lang::Ja);
                assert_eq!(text.matches(NOTE).count(), 1, "{text}");
            }
        }
        assert_eq!(
            Status::StructureSaveFailed {
                error: &UiError::WriteStructureFile(body())
            }
            .text(Lang::Ja),
            "構造を書き出せませんでした (保存されていません): 構造ファイルに書き込めませんでした: denied"
        );
    }

    #[test]
    fn test_status_texts_follow_the_language() {
        let saved = Status::SavedWorkspace { file: "a.yaml" };
        assert_eq!(saved.text(Lang::En), "Saved workspace to 'a.yaml'");
        assert_eq!(
            saved.text(Lang::Ja),
            "ワークスペースを 'a.yaml' に保存しました"
        );
        let theme = Status::ThemeChanged {
            theme: ThemeKind::Dark,
            error: Some("denied"),
        };
        assert_eq!(
            theme.text(Lang::En),
            "Theme: Dark (could not save the setting: denied)"
        );
        assert_eq!(
            theme.text(Lang::Ja),
            "テーマ: ダーク (設定を保存できませんでした: denied)"
        );
        let error = FetchError::Request("timeout".to_string());
        assert_eq!(error.to_string(), "HTTP request failed: timeout");
        assert_eq!(error.text(Lang::Ja), "HTTP の要求に失敗しました: timeout");
    }
}
