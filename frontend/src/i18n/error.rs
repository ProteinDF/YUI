//! YUI 自身が作るエラー・警告の文の訳。
//!
//! 理由は、文字列でなく種類で持つ。`Display` は英語（ログ、`plugin.log` に使う）で、画面に出すときは
//! `text(lang)` で訳す。`en` / `ja` の `match` は `_` の腕を使わないので、訳を書き忘れるとコンパイルできない。
//! `core`・`backend`・OS・外部ライブラリ・プラグインが返す本文は、中の文字列にそのまま持ち、訳さない。

// ネイティブ版とブラウザ版の片方でしか作らない種類がある
#![allow(dead_code)]

use super::Lang;

/// `en` / `ja` を持つ型に、言語で選ぶ `text` と、英語の `Display` を付ける
macro_rules! localized {
    ($name:ty) => {
        impl $name {
            /// 指定した言語の文
            pub fn text(&self, lang: Lang) -> String {
                match lang {
                    Lang::En => self.en(),
                    Lang::Ja => self.ja(),
                }
            }

            /// テストで、英語の文の中身を調べる
            #[cfg(test)]
            pub fn contains(&self, part: &str) -> bool {
                self.en().contains(part)
            }

            /// テストで、英語の文の始まりを調べる
            #[cfg(test)]
            pub fn starts_with(&self, head: &str) -> bool {
                self.en().starts_with(head)
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&self.en())
            }
        }
    };
}

localized!(UiError);
localized!(MotionError);
localized!(PluginReason);
localized!(SettingsWarning);

/// ファイル、通信、描画などの失敗の理由
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiError {
    /// `core`・OS・ライブラリ・`backend` の本文（訳さない）
    External(String),
    Motion(MotionError),
    // ファイル
    NotUtf8 {
        name: String,
        error: String,
    },
    NotUtf8TextFile {
        name: String,
    },
    NotUtf8YamlFile {
        name: String,
    },
    InvalidUtf8(String),
    SaveFile(String),
    WriteFile(String),
    WritePath {
        path: String,
        error: String,
    },
    WriteStructureFile(String),
    WritePngFile(String),
    WriteSvgFile(String),
    SaveZip(String),
    UnsupportedStructureFormat(String),
    ReadLocalFile(String),
    OpenDirectory(String),
    LoadFolder {
        path: String,
        error: Box<UiError>,
    },
    LoadLocalFolder {
        path: String,
        error: Box<UiError>,
    },
    // ワークスペース
    WorkspaceYaml(Box<UiError>),
    YamlNeitherFormat(String),
    YamlExport(String),
    // 通信
    BackendUnreachable(Box<UiError>),
    HttpRequest(String),
    HttpStatus(String),
    ResponseBody(String),
    ParseJson(String),
    CannotReachBackend(String),
    UnexpectedAnswer(String),
    OpenLogFile(String),
    LogStreamConnect(String),
    TerminalConnect(String),
    LocalShell(String),
    // CUBE と軌跡
    CubeProcess(String),
    CubeWorkspaceRead {
        path: String,
        error: String,
    },
    CubeNotUtf8,
    TrajectoryRead(String),
    // 画像
    ViewNoUsableSize,
    ViewNoSize,
    ImageOutOfRange {
        width: u32,
        height: u32,
        min: u32,
        max: u32,
    },
    NoGraphicsAdapter(String),
    NoGraphicsDevice(String),
    ImageSizeUnsupported {
        width: u32,
        height: u32,
        max: u32,
    },
    DrawFailed(String),
    ReadbackCancelled,
    ReadbackFailed(String),
    PngEncode(String),
    ImageRender(String),
    FrameRender(String),
    RendererUnusable,
    WithAdapter {
        error: Box<UiError>,
        adapter: String,
    },
    // 立体視
    StereoOff,
    StereoSize {
        width: u32,
        height: u32,
    },
    ImageSizeOverflow,
    RgbaLength {
        expected: usize,
        width: u32,
        height: u32,
        left: usize,
        right: usize,
    },
    OutputWidthOverflow,
    OutputBufferOverflow,
    HalfSbsTooNarrow(u32),
    // 動画と zip
    FfmpegStart(String),
    FfmpegFailed(String),
    ZipTooManyFiles {
        max: u16,
        given: usize,
    },
    ZipTooLarge,
    ZipNameTooLong(String),
    // 設定の保存
    NoSettingsFolder,
    SettingsRead {
        path: String,
        error: String,
    },
    SettingsCreateFolder {
        path: String,
        error: String,
    },
    SettingsWrite {
        path: String,
        error: String,
    },
    LocalStorageUnavailable,
    LocalStorageWrite,
}

impl UiError {
    fn en(&self) -> String {
        match self {
            UiError::External(e) => e.clone(),
            UiError::Motion(e) => e.en(),
            UiError::NotUtf8 { name, error } => format!("'{name}' is not UTF-8 text: {error}"),
            UiError::NotUtf8TextFile { name } => format!("'{name}' is not a valid UTF-8 text file"),
            UiError::NotUtf8YamlFile { name } => format!("'{name}' is not a valid UTF-8 YAML file"),
            UiError::InvalidUtf8(e) => format!("Invalid UTF-8 sequence: {e}"),
            UiError::SaveFile(e) => format!("Failed to save file: {e}"),
            UiError::WriteFile(e) => format!("Failed to write file: {e}"),
            UiError::WritePath { path, error } => format!("Failed to write '{path}': {error}"),
            UiError::WriteStructureFile(e) => format!("Failed to write structure file: {e}"),
            UiError::WritePngFile(e) => format!("Failed to write PNG file: {e}"),
            UiError::WriteSvgFile(e) => format!("Failed to write SVG file: {e}"),
            UiError::SaveZip(e) => format!("Failed to save the zip: {e}"),
            UiError::UnsupportedStructureFormat(path) => format!(
                "Unsupported structure export format for '{path}'. Supported extensions: .pdb, .cif, .mmcif, .ent"
            ),
            UiError::ReadLocalFile(e) => format!("Failed to read local file: {e}"),
            UiError::OpenDirectory(e) => format!("Failed to open directory: {e}"),
            UiError::LoadFolder { path, error } => {
                format!("Failed to load '{path}': {}", error.en())
            }
            UiError::LoadLocalFolder { path, error } => {
                format!("Failed to load local '{path}': {}", error.en())
            }
            UiError::WorkspaceYaml(e) => format!("Failed to parse workspace YAML: {}", e.en()),
            UiError::YamlNeitherFormat(e) => {
                format!("Failed to parse YAML (neither new nor legacy format): {e}")
            }
            UiError::YamlExport(e) => format!("YAML export error: {e}"),
            UiError::BackendUnreachable(e) => format!("Backend unreachable: {}", e.en()),
            UiError::HttpRequest(e) => format!("HTTP request failed: {e}"),
            UiError::HttpStatus(e) => format!("HTTP status error: {e}"),
            UiError::ResponseBody(e) => format!("Failed to read response body: {e}"),
            UiError::ParseJson(e) => format!("Failed to parse JSON: {e}"),
            UiError::CannotReachBackend(e) => format!("cannot reach the backend: {e}"),
            UiError::UnexpectedAnswer(e) => format!("unexpected answer: {e}"),
            UiError::OpenLogFile(e) => format!("Failed to open file: {e}"),
            UiError::LogStreamConnect(url) => format!("Failed to connect to log stream at {url}"),
            UiError::TerminalConnect(url) => {
                format!("Failed to connect to terminal session at {url}")
            }
            UiError::LocalShell(e) => format!("Failed to start the local shell: {e}"),
            UiError::CubeProcess(e) => format!("The CUBE file could not be processed: {e}"),
            UiError::CubeWorkspaceRead { path, error } => {
                format!("The CUBE file '{path}' of the workspace could not be read: {error}")
            }
            UiError::CubeNotUtf8 => "The CUBE file is not valid UTF-8 text".to_string(),
            UiError::TrajectoryRead(e) => format!("The trajectory could not be read: {e}"),
            UiError::ViewNoUsableSize => "The view has no usable size.".to_string(),
            UiError::ViewNoSize => "The view has no size.".to_string(),
            UiError::ImageOutOfRange {
                width,
                height,
                min,
                max,
            } => format!(
                "The image size {width} x {height} is out of range ({min} to {max} px on each side)."
            ),
            UiError::NoGraphicsAdapter(e) => format!("No graphics adapter was found: {e}"),
            UiError::NoGraphicsDevice(e) => {
                format!("The graphics device could not be created: {e}")
            }
            UiError::ImageSizeUnsupported { width, height, max } => format!(
                "The image size {width} x {height} is not supported (the limit is {max} px)"
            ),
            UiError::DrawFailed(e) => format!("The graphics device failed while drawing: {e}"),
            UiError::ReadbackCancelled => "The image readback was cancelled".to_string(),
            UiError::ReadbackFailed(e) => format!("The image could not be read back: {e}"),
            UiError::PngEncode(e) => format!("The PNG could not be written: {e}"),
            UiError::ImageRender(e) => format!("The image could not be rendered: {e}"),
            UiError::FrameRender(e) => format!("The frame could not be rendered: {e}"),
            UiError::RendererUnusable => "The renderer is no longer usable".to_string(),
            UiError::WithAdapter { error, adapter } => {
                format!("{} (adapter: {adapter})", error.en())
            }
            UiError::StereoOff => "StereoMode::Off cannot be composed as side-by-side.".to_string(),
            UiError::StereoSize { width, height } => {
                format!("Invalid image size {width} x {height} for stereo composition.")
            }
            UiError::ImageSizeOverflow => "Image size overflow.".to_string(),
            UiError::RgbaLength {
                expected,
                width,
                height,
                left,
                right,
            } => format!(
                "Expected {expected} RGBA bytes for {width}x{height}, got {left} and {right}."
            ),
            UiError::OutputWidthOverflow => "Output width overflow.".to_string(),
            UiError::OutputBufferOverflow => "Output buffer size overflow.".to_string(),
            UiError::HalfSbsTooNarrow(width) => format!("Width {width} is too small for Half SBS."),
            UiError::FfmpegStart(e) => format!("ffmpeg could not be started: {e}"),
            UiError::FfmpegFailed(e) => format!("ffmpeg failed: {e}"),
            UiError::ZipTooManyFiles { max, given } => {
                format!("A zip holds at most {max} files ({given} given)")
            }
            UiError::ZipTooLarge => "The files are too large for a zip (4 GiB)".to_string(),
            UiError::ZipNameTooLong(name) => format!("The file name '{name}' is too long"),
            UiError::NoSettingsFolder => "no settings folder on this system".to_string(),
            UiError::SettingsRead { path, error } => format!("could not read '{path}': {error}"),
            UiError::SettingsCreateFolder { path, error } => {
                format!("could not create '{path}': {error}")
            }
            UiError::SettingsWrite { path, error } => format!("could not write '{path}': {error}"),
            UiError::LocalStorageUnavailable => "localStorage is not available".to_string(),
            UiError::LocalStorageWrite => "could not write to localStorage".to_string(),
        }
    }

    /// 指定した言語の文から、「保存されていません」の注記を除いたもの。
    /// 外側の文（`Status`）が同じ注記を付けるときに使う（2 回出さないため）。英語の文には注記がない
    pub fn text_without_unsaved_note(&self, lang: Lang) -> String {
        match lang {
            Lang::En => self.en(),
            Lang::Ja => self.ja_with(false),
        }
    }

    fn ja(&self) -> String {
        self.ja_with(true)
    }

    /// `note` は、保存の失敗に「保存されていません」を添えるか。入れ子のエラーにも引き継ぐ
    fn ja_with(&self, note: bool) -> String {
        let unsaved = if note {
            " (保存されていません)"
        } else {
            ""
        };
        match self {
            UiError::External(e) => e.clone(),
            UiError::Motion(e) => e.ja(),
            UiError::NotUtf8 { name, error } => {
                format!("'{name}' は UTF-8 のテキストではありません: {error}")
            }
            UiError::NotUtf8TextFile { name } => {
                format!("'{name}' は正しい UTF-8 のテキストファイルではありません")
            }
            UiError::NotUtf8YamlFile { name } => {
                format!("'{name}' は正しい UTF-8 の YAML ファイルではありません")
            }
            UiError::InvalidUtf8(e) => format!("UTF-8 として正しくないバイトの並びがあります: {e}"),
            UiError::SaveFile(e) => format!("ファイルを保存できませんでした{unsaved}: {e}"),
            UiError::WriteFile(e) => format!("ファイルに書き込めませんでした{unsaved}: {e}"),
            UiError::WritePath { path, error } => {
                format!("'{path}' に書き込めませんでした: {error}")
            }
            UiError::WriteStructureFile(e) => {
                format!("構造ファイルに書き込めませんでした{unsaved}: {e}")
            }
            UiError::WritePngFile(e) => format!("PNG ファイルに書き込めませんでした{unsaved}: {e}"),
            UiError::WriteSvgFile(e) => format!("SVG ファイルに書き込めませんでした{unsaved}: {e}"),
            UiError::SaveZip(e) => format!("zip を保存できませんでした{unsaved}: {e}"),
            UiError::UnsupportedStructureFormat(path) => format!(
                "'{path}' の形式では構造を書き出せません。対応している拡張子: .pdb, .cif, .mmcif, .ent"
            ),
            UiError::ReadLocalFile(e) => format!("ローカルのファイルを読み込めませんでした: {e}"),
            UiError::OpenDirectory(e) => format!("フォルダーを開けませんでした: {e}"),
            UiError::LoadFolder { path, error } => {
                format!("'{path}' を読み込めませんでした: {}", error.ja_with(note))
            }
            UiError::LoadLocalFolder { path, error } => {
                format!(
                    "ローカルの '{path}' を読み込めませんでした: {}",
                    error.ja_with(note)
                )
            }
            UiError::WorkspaceYaml(e) => {
                format!(
                    "ワークスペースの YAML を解析できませんでした: {}",
                    e.ja_with(note)
                )
            }
            UiError::YamlNeitherFormat(e) => {
                format!("YAML を解析できませんでした (新しい形式でも古い形式でもありません): {e}")
            }
            UiError::YamlExport(e) => format!("YAML を作れませんでした: {e}"),
            UiError::BackendUnreachable(e) => {
                format!("バックエンドに接続できません: {}", e.ja_with(note))
            }
            UiError::HttpRequest(e) => format!("HTTP の要求に失敗しました: {e}"),
            UiError::HttpStatus(e) => format!("HTTP のステータスがエラーです: {e}"),
            UiError::ResponseBody(e) => format!("応答の本文を読み取れませんでした: {e}"),
            UiError::ParseJson(e) => format!("JSON を解析できませんでした: {e}"),
            UiError::CannotReachBackend(e) => format!("バックエンドに接続できません: {e}"),
            UiError::UnexpectedAnswer(e) => format!("想定していない応答です: {e}"),
            UiError::OpenLogFile(e) => format!("ファイルを開けませんでした: {e}"),
            UiError::LogStreamConnect(url) => {
                format!("ログの配信に接続できませんでした: {url}")
            }
            UiError::TerminalConnect(url) => {
                format!("ターミナルのセッションに接続できませんでした: {url}")
            }
            UiError::LocalShell(e) => format!("ローカルのシェルを起動できませんでした: {e}"),
            UiError::CubeProcess(e) => format!("CUBE ファイルを処理できませんでした: {e}"),
            UiError::CubeWorkspaceRead { path, error } => {
                format!("ワークスペースの CUBE ファイル '{path}' を読み込めませんでした: {error}")
            }
            UiError::CubeNotUtf8 => "CUBE ファイルが UTF-8 のテキストではありません".to_string(),
            UiError::TrajectoryRead(e) => format!("軌跡を読み込めませんでした: {e}"),
            UiError::ViewNoUsableSize => "画面の大きさが使える値ではありません。".to_string(),
            UiError::ViewNoSize => "画面の大きさがありません。".to_string(),
            UiError::ImageOutOfRange {
                width,
                height,
                min,
                max,
            } => format!(
                "画像の大きさ {width} x {height} は範囲外です (各辺は {min} から {max} px)。"
            ),
            UiError::NoGraphicsAdapter(e) => {
                format!("グラフィックアダプターが見つかりませんでした: {e}")
            }
            UiError::NoGraphicsDevice(e) => {
                format!("グラフィックデバイスを作成できませんでした: {e}")
            }
            UiError::ImageSizeUnsupported { width, height, max } => {
                format!("画像の大きさ {width} x {height} には対応していません (上限は {max} px)")
            }
            UiError::DrawFailed(e) => format!("描画中にグラフィックデバイスが失敗しました: {e}"),
            UiError::ReadbackCancelled => "画像の読み戻しが中止されました".to_string(),
            UiError::ReadbackFailed(e) => format!("画像を読み戻せませんでした: {e}"),
            UiError::PngEncode(e) => format!("PNG を作れませんでした: {e}"),
            UiError::ImageRender(e) => format!("画像を描画できませんでした: {e}"),
            UiError::FrameRender(e) => format!("フレームを描画できませんでした: {e}"),
            UiError::RendererUnusable => "描画器が使えなくなりました".to_string(),
            UiError::WithAdapter { error, adapter } => {
                format!("{} (アダプター: {adapter})", error.ja_with(note))
            }
            UiError::StereoOff => "StereoMode::Off では左右並びの画像を作れません。".to_string(),
            UiError::StereoSize { width, height } => {
                format!("立体視の合成には使えない画像の大きさです: {width} x {height}")
            }
            UiError::ImageSizeOverflow => "画像が大きすぎて計算できません。".to_string(),
            UiError::RgbaLength {
                expected,
                width,
                height,
                left,
                right,
            } => format!(
                "{width}x{height} には {expected} バイトの RGBA が必要ですが、{left} と {right} バイトでした。"
            ),
            UiError::OutputWidthOverflow => "出力の幅が大きすぎます。".to_string(),
            UiError::OutputBufferOverflow => "出力の画像が大きすぎます。".to_string(),
            UiError::HalfSbsTooNarrow(width) => {
                format!("幅 {width} は Half SBS には小さすぎます。")
            }
            UiError::FfmpegStart(e) => format!("ffmpeg を起動できませんでした: {e}"),
            UiError::FfmpegFailed(e) => format!("ffmpeg が失敗しました: {e}"),
            UiError::ZipTooManyFiles { max, given } => {
                format!("zip に入れられるのは {max} ファイルまでです ({given} 個が指定されました)")
            }
            UiError::ZipTooLarge => "ファイルが大きすぎて zip にできません (4 GiB)".to_string(),
            UiError::ZipNameTooLong(name) => format!("ファイル名 '{name}' が長すぎます"),
            UiError::NoSettingsFolder => "このシステムには設定フォルダーがありません".to_string(),
            UiError::SettingsRead { path, error } => {
                format!("'{path}' を読み込めませんでした: {error}")
            }
            UiError::SettingsCreateFolder { path, error } => {
                format!("'{path}' を作成できませんでした: {error}")
            }
            UiError::SettingsWrite { path, error } => {
                format!("'{path}' に書き込めませんでした: {error}")
            }
            UiError::LocalStorageUnavailable => "localStorage を利用できません".to_string(),
            UiError::LocalStorageWrite => "localStorage に書き込めませんでした".to_string(),
        }
    }
}

/// 動きのファイルの誤り
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MotionError {
    /// 本文は YAML の解析のエラー
    NotMotionFile(String),
    UnknownSchema {
        got: String,
        expected: &'static str,
    },
    Fps {
        min: u32,
        max: u32,
        got: u32,
    },
    NoSteps,
    /// `n` は 1 始まりの手順の番号
    Step {
        n: usize,
        problem: StepProblem,
    },
    TooLong {
        total: String,
        limit: String,
    },
}

/// 1 つの手順の誤り
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepProblem {
    Seconds,
    Angle,
    Axis(AxisProblem),
    Factor,
    FrameNumbers,
    EmptyId,
    NothingToSet,
    OpacityRange,
    NoRepresentation(String),
    NoOpacity(String),
}

/// 回転の軸の誤り
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AxisProblem {
    Name(String),
    Vector,
}

impl AxisProblem {
    fn en(&self) -> String {
        match self {
            AxisProblem::Name(name) => format!("axis must be x, y, z or [x, y, z], got {name:?}"),
            AxisProblem::Vector => "axis vector must be finite and not zero".to_string(),
        }
    }

    fn ja(&self) -> String {
        match self {
            AxisProblem::Name(name) => {
                format!("axis は x、y、z、または [x, y, z] にしてください (指定は {name:?})")
            }
            AxisProblem::Vector => {
                "axis のベクトルは、有限で、ゼロでない値にしてください".to_string()
            }
        }
    }
}

impl StepProblem {
    fn en(&self) -> String {
        match self {
            StepProblem::Seconds => "seconds must be a positive number".to_string(),
            StepProblem::Angle => "angle must be a number".to_string(),
            StepProblem::Axis(problem) => problem.en(),
            StepProblem::Factor => "factor must be a positive number".to_string(),
            StepProblem::FrameNumbers => "frame numbers start at 1".to_string(),
            StepProblem::EmptyId => "id must not be empty".to_string(),
            StepProblem::NothingToSet => "set needs visible or opacity".to_string(),
            StepProblem::OpacityRange => "opacity must be between 0 and 1".to_string(),
            StepProblem::NoRepresentation(id) => format!("no representation with id {id:?}"),
            StepProblem::NoOpacity(id) => format!(
                "representation {id:?} does not use opacity (only Surface and Interaction do)"
            ),
        }
    }

    fn ja(&self) -> String {
        match self {
            StepProblem::Seconds => "seconds は正の数にしてください".to_string(),
            StepProblem::Angle => "angle は数にしてください".to_string(),
            StepProblem::Axis(problem) => problem.ja(),
            StepProblem::Factor => "factor は正の数にしてください".to_string(),
            StepProblem::FrameNumbers => "フレームの番号は 1 から始まります".to_string(),
            StepProblem::EmptyId => "id は空にできません".to_string(),
            StepProblem::NothingToSet => "set には visible か opacity が必要です".to_string(),
            StepProblem::OpacityRange => "opacity は 0 から 1 にしてください".to_string(),
            StepProblem::NoRepresentation(id) => format!("id が {id:?} の表示形式はありません"),
            StepProblem::NoOpacity(id) => format!(
                "表示形式 {id:?} は不透明度を使いません (使うのは Surface と相互作用だけです)"
            ),
        }
    }
}

impl MotionError {
    fn en(&self) -> String {
        match self {
            MotionError::NotMotionFile(e) => format!("not a motion file: {e}"),
            MotionError::UnknownSchema { got, expected } => {
                format!("unknown schema {got:?}, expected {expected:?}")
            }
            MotionError::Fps { min, max, got } => format!("fps must be {min}..={max}, got {got}"),
            MotionError::NoSteps => "the motion has no steps".to_string(),
            MotionError::Step { n, problem } => format!("step {n}: {}", problem.en()),
            MotionError::TooLong { total, limit } => {
                format!("the motion is {total} s long; the limit is {limit} s")
            }
        }
    }

    fn ja(&self) -> String {
        match self {
            MotionError::NotMotionFile(e) => format!("動きのファイルではありません: {e}"),
            MotionError::UnknownSchema { got, expected } => {
                format!("未知の schema {got:?} です ({expected:?} にしてください)")
            }
            MotionError::Fps { min, max, got } => {
                format!("fps は {min} から {max} にしてください (指定は {got})")
            }
            MotionError::NoSteps => "動きに手順がありません".to_string(),
            MotionError::Step { n, problem } => format!("手順 {n}: {}", problem.ja()),
            MotionError::TooLong { total, limit } => {
                format!("動きの長さは {total} 秒ですが、上限は {limit} 秒です")
            }
        }
    }
}

/// `plugin.yaml` の `menu_items` の項目に足りないもの
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItemField {
    Location,
    Order,
    Label,
    Command,
}

impl MenuItemField {
    fn en(self) -> &'static str {
        match self {
            MenuItemField::Location => "a 'location'",
            MenuItemField::Order => "an integer 'order'",
            MenuItemField::Label => "a 'label'",
            MenuItemField::Command => "a 'command'",
        }
    }

    fn ja(self) -> &'static str {
        match self {
            MenuItemField::Location => "'location'",
            MenuItemField::Order => "整数の 'order'",
            MenuItemField::Label => "'label'",
            MenuItemField::Command => "'command'",
        }
    }
}

/// プラグインの読み込みと実行の失敗の理由
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginReason {
    /// プラグインが返した文や、ライブラリの本文（訳さない）
    External(String),
    // plugin.yaml
    InvalidYaml(String),
    NotMapping,
    NeedsName,
    NameMismatch {
        name: String,
        folder: String,
    },
    NeedsVersion,
    ApiUnsupported {
        needed: String,
        supported: String,
    },
    OneshotRemoved,
    BadMode,
    BadCommand,
    RemovedPlaceholder(&'static str),
    BadCommands,
    MenuItemsNotList,
    OnlyOnDemand,
    NeedsApiVersion,
    ApiVersionNotQuoted,
    ApiVersionWrong(Box<PluginReason>),
    NotApiVersion(String),
    MenuItemNotMapping(usize),
    MenuItemArgs {
        index: usize,
        error: String,
    },
    MenuItemNeeds {
        index: usize,
        field: MenuItemField,
    },
    // 読み込み
    InvalidName,
    CannotReadYaml(String),
    NoFolder,
    NoEntryPoint,
    SetPythonHint(Box<PluginReason>),
    InitTimeout(u64),
    /// `line` は、標準エラーの最後の行
    ExitedBeforeInit {
        line: Option<String>,
    },
    NameClaim {
        claimed: String,
        name: String,
    },
    NeedsApi {
        needed: String,
        has: String,
    },
    CannotSendInitialized(Box<PluginReason>),
    NoDeclaredCommand,
    ListUnusable,
    NotRunning(String),
    // 登録
    CommandPrefix {
        id: String,
        prefix: String,
    },
    UnknownLocation(String),
    ItemCommandNotAdded {
        label: String,
        command: String,
    },
    OrderRange(String),
    // プロセス
    CannotStartThread(String),
    EmptyCommand,
    CannotStart {
        program: String,
        error: String,
    },
    CannotSendRequest(String),
    Busy,
    QueueFull(usize),
    Stopped,
    ProcessExited,
    CannotBuildInitialize(String),
    InvalidInitializeAnswer(String),
    Quitting,
    ConnectionEnded {
        line: Option<String>,
    },
    ProcessStopped,
    CommandLost,
}

/// テストで、本文だけのエラーを短く書くため（本体では、種類を選んで作る）
#[cfg(test)]
impl From<&str> for UiError {
    fn from(text: &str) -> Self {
        UiError::External(text.to_string())
    }
}

/// テストで、プラグインの文を短く書くため（本体では、種類を選んで作る）
#[cfg(test)]
impl From<&str> for PluginReason {
    fn from(text: &str) -> Self {
        PluginReason::External(text.to_string())
    }
}

impl PluginReason {
    fn en(&self) -> String {
        match self {
            PluginReason::External(e) => e.clone(),
            PluginReason::InvalidYaml(e) => format!("invalid plugin.yaml ({e})"),
            PluginReason::NotMapping => "plugin.yaml must be a mapping".to_string(),
            PluginReason::NeedsName => "plugin.yaml needs a 'name'".to_string(),
            PluginReason::NameMismatch { name, folder } => {
                format!("plugin.yaml name '{name}' does not match its folder '{folder}'")
            }
            PluginReason::NeedsVersion => "plugin.yaml needs a 'version'".to_string(),
            PluginReason::ApiUnsupported { needed, supported } => {
                format!("api_version {needed} is not supported (this app supports {supported})")
            }
            PluginReason::OneshotRemoved => "plugin.yaml 'mode: oneshot' was removed; use 'mode: on_demand' (a new process for each call, with the same protocol as resident)".to_string(),
            PluginReason::BadMode => "plugin.yaml 'mode' must be 'resident' or 'on_demand'".to_string(),
            PluginReason::BadCommand => {
                "plugin.yaml 'command' must be a non-empty list of strings".to_string()
            }
            PluginReason::RemovedPlaceholder(mark) => format!(
                "plugin.yaml 'command' contains {mark}, but passing files was removed; use 'mode: on_demand' and speak the plugin protocol over the standard input and output"
            ),
            PluginReason::BadCommands => {
                "plugin.yaml 'commands' must be a list of command ids".to_string()
            }
            PluginReason::MenuItemsNotList => "plugin.yaml 'menu_items' must be a list".to_string(),
            PluginReason::OnlyOnDemand => "plugin.yaml 'menu_items' and 'commands' are only for mode: on_demand (a resident plugin declares them in its answer to initialize)".to_string(),
            PluginReason::NeedsApiVersion => {
                "plugin.yaml needs an 'api_version' (major.minor, for example 1 or \"1.2\")"
                    .to_string()
            }
            PluginReason::ApiVersionNotQuoted => "plugin.yaml 'api_version' must be in quotes when it has a minor number (for example \"1.10\"), because YAML reads 1.10 as the number 1.1".to_string(),
            PluginReason::ApiVersionWrong(reason) => {
                format!("plugin.yaml 'api_version' is wrong: {}", reason.en())
            }
            PluginReason::NotApiVersion(text) => {
                format!("'{text}' is not an API version (use major.minor, for example 1.0)")
            }
            PluginReason::MenuItemNotMapping(index) => {
                format!("plugin.yaml menu_items[{index}] must be a mapping")
            }
            PluginReason::MenuItemArgs { index, error } => {
                format!("plugin.yaml menu_items[{index}] 'args' cannot be used ({error})")
            }
            PluginReason::MenuItemNeeds { index, field } => {
                format!("plugin.yaml menu_items[{index}] needs {}", field.en())
            }
            PluginReason::InvalidName => "invalid plugin name".to_string(),
            PluginReason::CannotReadYaml(e) => format!("cannot read plugin.yaml ({e})"),
            PluginReason::NoFolder => "no plugin folder with this name".to_string(),
            PluginReason::NoEntryPoint => {
                "the plugin has no 'command' and no __init__.py".to_string()
            }
            PluginReason::SetPythonHint(e) => format!(
                "{}; set 'plugins.python' in settings.yaml to the Python to use",
                e.en()
            ),
            PluginReason::InitTimeout(secs) => {
                format!("did not answer initialize within {secs} seconds")
            }
            PluginReason::ExitedBeforeInit { line: Some(line) } => {
                format!("the plugin process ended before it initialized ({line})")
            }
            PluginReason::ExitedBeforeInit { line: None } => {
                "the plugin process ended before it initialized".to_string()
            }
            PluginReason::NameClaim { claimed, name } => {
                format!("the plugin says its name is '{claimed}', not '{name}'")
            }
            PluginReason::NeedsApi { needed, has } => {
                format!("the plugin needs API {needed}, but this app has {has}")
            }
            PluginReason::CannotSendInitialized(e) => {
                format!("cannot send initialized ({})", e.en())
            }
            PluginReason::NoDeclaredCommand => "an on_demand plugin declares no command (use 'menu_items' or 'commands' in plugin.yaml)".to_string(),
            PluginReason::ListUnusable => "the plugin list is unusable".to_string(),
            PluginReason::NotRunning(plugin) => format!("plugin {plugin} is not running"),
            PluginReason::CommandPrefix { id, prefix } => {
                format!("command id '{id}' must start with '{prefix}'")
            }
            PluginReason::UnknownLocation(location) => {
                format!("unknown menu location '{location}'")
            }
            PluginReason::ItemCommandNotAdded { label, command } => format!(
                "menu item '{label}' uses command '{command}', which the plugin did not add"
            ),
            PluginReason::OrderRange(label) => {
                format!("menu item '{label}': the order is out of range")
            }
            PluginReason::CannotStartThread(e) => {
                format!("cannot start a thread for the plugin ({e})")
            }
            PluginReason::EmptyCommand => "the command is empty".to_string(),
            PluginReason::CannotStart { program, error } => {
                format!("cannot start '{program}' ({error})")
            }
            PluginReason::CannotSendRequest(e) => format!("cannot send the request ({e})"),
            PluginReason::Busy => "the plugin is busy".to_string(),
            PluginReason::QueueFull(limit) => {
                format!("the plugin is busy ({limit} messages wait for it)")
            }
            PluginReason::Stopped => "the plugin was stopped".to_string(),
            PluginReason::ProcessExited => "the plugin process exited".to_string(),
            PluginReason::CannotBuildInitialize(e) => {
                format!("cannot build the initialize request ({e})")
            }
            PluginReason::InvalidInitializeAnswer(e) => {
                format!("the answer to initialize is not valid ({e})")
            }
            PluginReason::Quitting => "YUI is quitting".to_string(),
            PluginReason::ConnectionEnded { line: Some(line) } => format!(
                "the connection to the plugin process ended before it answered ({line})"
            ),
            PluginReason::ConnectionEnded { line: None } => {
                "the connection to the plugin process ended before it answered".to_string()
            }
            PluginReason::ProcessStopped => "the plugin process stopped".to_string(),
            PluginReason::CommandLost => "the command was lost".to_string(),
        }
    }

    fn ja(&self) -> String {
        match self {
            PluginReason::External(e) => e.clone(),
            PluginReason::InvalidYaml(e) => format!("plugin.yaml が正しくありません ({e})"),
            PluginReason::NotMapping => {
                "plugin.yaml はキーと値の対応にしてください".to_string()
            }
            PluginReason::NeedsName => "plugin.yaml に 'name' が必要です".to_string(),
            PluginReason::NameMismatch { name, folder } => format!(
                "plugin.yaml の name '{name}' がフォルダー名 '{folder}' と一致しません"
            ),
            PluginReason::NeedsVersion => "plugin.yaml に 'version' が必要です".to_string(),
            PluginReason::ApiUnsupported { needed, supported } => format!(
                "api_version {needed} には対応していません (このアプリは {supported} に対応)"
            ),
            PluginReason::OneshotRemoved => "plugin.yaml の 'mode: oneshot' は廃止しました。'mode: on_demand' を使ってください (呼び出しごとに新しいプロセスを起動し、プロトコルは resident と同じです)".to_string(),
            PluginReason::BadMode => {
                "plugin.yaml の 'mode' は 'resident' か 'on_demand' にしてください".to_string()
            }
            PluginReason::BadCommand => {
                "plugin.yaml の 'command' は、空でない文字列の一覧にしてください".to_string()
            }
            PluginReason::RemovedPlaceholder(mark) => format!(
                "plugin.yaml の 'command' に {mark} がありますが、ファイル渡しは廃止しました。'mode: on_demand' を使い、標準入出力でプラグインのプロトコルをやり取りしてください"
            ),
            PluginReason::BadCommands => {
                "plugin.yaml の 'commands' はコマンド ID の一覧にしてください".to_string()
            }
            PluginReason::MenuItemsNotList => {
                "plugin.yaml の 'menu_items' は一覧にしてください".to_string()
            }
            PluginReason::OnlyOnDemand => "plugin.yaml の 'menu_items' と 'commands' は mode: on_demand だけで使えます (resident のプラグインは initialize の応答で宣言します)".to_string(),
            PluginReason::NeedsApiVersion => {
                "plugin.yaml に 'api_version' が必要です (major.minor。例: 1 や \"1.2\")"
                    .to_string()
            }
            PluginReason::ApiVersionNotQuoted => "plugin.yaml の 'api_version' に小数点以下の番号があるときは、引用符で囲んでください (例: \"1.10\")。YAML は 1.10 を数の 1.1 と読みます".to_string(),
            PluginReason::ApiVersionWrong(reason) => format!(
                "plugin.yaml の 'api_version' が正しくありません: {}",
                reason.ja()
            ),
            PluginReason::NotApiVersion(text) => {
                format!("'{text}' は API の版ではありません (major.minor の形。例: 1.0)")
            }
            PluginReason::MenuItemNotMapping(index) => {
                format!("plugin.yaml の menu_items[{index}] はキーと値の対応にしてください")
            }
            PluginReason::MenuItemArgs { index, error } => {
                format!("plugin.yaml の menu_items[{index}] の 'args' は使えません ({error})")
            }
            PluginReason::MenuItemNeeds { index, field } => format!(
                "plugin.yaml の menu_items[{index}] に {} が必要です",
                field.ja()
            ),
            PluginReason::InvalidName => "プラグインの名前が正しくありません".to_string(),
            PluginReason::CannotReadYaml(e) => format!("plugin.yaml を読み込めません ({e})"),
            PluginReason::NoFolder => "この名前のプラグインのフォルダーがありません".to_string(),
            PluginReason::NoEntryPoint => {
                "プラグインに 'command' も __init__.py もありません".to_string()
            }
            PluginReason::SetPythonHint(e) => format!(
                "{}。settings.yaml の 'plugins.python' に、使う Python を指定してください",
                e.ja()
            ),
            PluginReason::InitTimeout(secs) => {
                format!("{secs} 秒以内に initialize への応答がありませんでした")
            }
            PluginReason::ExitedBeforeInit { line: Some(line) } => {
                format!("プラグインのプロセスが初期化の前に終了しました ({line})")
            }
            PluginReason::ExitedBeforeInit { line: None } => {
                "プラグインのプロセスが初期化の前に終了しました".to_string()
            }
            PluginReason::NameClaim { claimed, name } => format!(
                "プラグインが名乗る名前は '{claimed}' で、'{name}' ではありません"
            ),
            PluginReason::NeedsApi { needed, has } => format!(
                "プラグインは API {needed} を必要としますが、このアプリは {has} です"
            ),
            PluginReason::CannotSendInitialized(e) => {
                format!("initialized を送れません ({})", e.ja())
            }
            PluginReason::NoDeclaredCommand => "on_demand のプラグインがコマンドを宣言していません (plugin.yaml の 'menu_items' か 'commands' を使ってください)".to_string(),
            PluginReason::ListUnusable => "プラグインの一覧を利用できません".to_string(),
            PluginReason::NotRunning(plugin) => {
                format!("プラグイン {plugin} は動いていません")
            }
            PluginReason::CommandPrefix { id, prefix } => {
                format!("コマンド ID '{id}' は '{prefix}' で始めてください")
            }
            PluginReason::UnknownLocation(location) => {
                format!("未知のメニューの場所です: '{location}'")
            }
            PluginReason::ItemCommandNotAdded { label, command } => format!(
                "メニュー項目 '{label}' のコマンド '{command}' は、プラグインが追加していません"
            ),
            PluginReason::OrderRange(label) => {
                format!("メニュー項目 '{label}': order が範囲外です")
            }
            PluginReason::CannotStartThread(e) => {
                format!("プラグイン用のスレッドを開始できません ({e})")
            }
            PluginReason::EmptyCommand => "コマンドが空です".to_string(),
            PluginReason::CannotStart { program, error } => {
                format!("'{program}' を起動できません ({error})")
            }
            PluginReason::CannotSendRequest(e) => format!("要求を送れません ({e})"),
            PluginReason::Busy => "プラグインが混み合っています".to_string(),
            PluginReason::QueueFull(limit) => {
                format!("プラグインが混み合っています ({limit} 件のメッセージが待っています)")
            }
            PluginReason::Stopped => "プラグインは停止されました".to_string(),
            PluginReason::ProcessExited => "プラグインのプロセスが終了しました".to_string(),
            PluginReason::CannotBuildInitialize(e) => {
                format!("initialize の要求を作れません ({e})")
            }
            PluginReason::InvalidInitializeAnswer(e) => {
                format!("initialize の応答が正しくありません ({e})")
            }
            PluginReason::Quitting => "YUI を終了しています".to_string(),
            PluginReason::ConnectionEnded { line: Some(line) } => format!(
                "応答の前に、プラグインのプロセスとの接続が切れました ({line})"
            ),
            PluginReason::ConnectionEnded { line: None } => {
                "応答の前に、プラグインのプロセスとの接続が切れました".to_string()
            }
            PluginReason::ProcessStopped => "プラグインのプロセスが停止しました".to_string(),
            PluginReason::CommandLost => "コマンドの結果が失われました".to_string(),
        }
    }
}

/// 起動時の設定の警告
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsWarning {
    /// `source` は、設定ファイルの名前
    File {
        source: String,
        problem: SettingsProblem,
    },
    Unreadable {
        path: String,
        error: String,
    },
    Plugin {
        name: String,
        reason: PluginReason,
    },
    NoPluginFolder,
}

impl SettingsWarning {
    fn en(&self) -> String {
        match self {
            // 狭い画面でも何が悪いかが見えるように、悪い内容を先、場所（長いパス）を後にする
            SettingsWarning::File { source, problem } => format!("{} ({source})", problem.en()),
            SettingsWarning::Unreadable { path, error } => {
                format!(
                    "Could not read the settings file: {error}; using default settings ({path})"
                )
            }
            SettingsWarning::Plugin { name, reason } => format!("plugin {name}: {}", reason.en()),
            SettingsWarning::NoPluginFolder => {
                "plugins: no configuration folder; no plugin is loaded".to_string()
            }
        }
    }

    fn ja(&self) -> String {
        match self {
            SettingsWarning::File { source, problem } => format!("{} ({source})", problem.ja()),
            SettingsWarning::Unreadable { path, error } => format!(
                "設定ファイルを読み込めませんでした: {error}。既定の設定を使います ({path})"
            ),
            SettingsWarning::Plugin { name, reason } => {
                format!("プラグイン {name}: {}", reason.ja())
            }
            SettingsWarning::NoPluginFolder => {
                "プラグイン: 設定フォルダーがないため、プラグインを読み込みません".to_string()
            }
        }
    }
}

/// 設定の中身の問題
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsProblem {
    InvalidYaml(String),
    NotMapping,
    ThemeName(String),
    ThemeType,
    HighlightName(String),
    HighlightType,
    MustBeMapping(&'static str),
    UiColorsMustBeMapping(String),
    FontNotFound {
        name: String,
        fallback: &'static str,
    },
    FontFamilyType {
        fallback: &'static str,
    },
    /// 値は、書かれていたとおりの表示にしてから持つ
    OutOfRange {
        key: String,
        value: String,
        min: String,
        max: String,
        fallback: String,
    },
    MustBeNumber {
        key: String,
        fallback: String,
    },
    MustBeBool {
        key: &'static str,
        fallback: bool,
    },
    PluginNameItem,
    PluginNameList,
    PluginPython,
    LanguageName(String),
    LanguageType,
    TabStyleName(String),
    TabStyleType,
    ColorKeyNotText(String),
    UnknownColorName {
        key: String,
        name: String,
        names: String,
    },
    ColorValue {
        key: String,
        name: String,
    },
    BondColor {
        fallback: String,
    },
}

impl SettingsProblem {
    fn en(&self) -> String {
        match self {
            SettingsProblem::InvalidYaml(e) => {
                format!("invalid YAML ({e}); using default settings")
            }
            SettingsProblem::NotMapping => {
                "expected a mapping of settings; using default settings".to_string()
            }
            SettingsProblem::ThemeName(name) => {
                format!("theme '{name}' is not 'dark' or 'light'; using dark")
            }
            SettingsProblem::ThemeType => "theme must be 'dark' or 'light'; using dark".to_string(),
            SettingsProblem::HighlightName(name) => {
                format!("selection_highlight '{name}' is not 'glow', 'halo' or 'off'; using glow")
            }
            SettingsProblem::HighlightType => {
                "selection_highlight must be 'glow', 'halo' or 'off'; using glow".to_string()
            }
            SettingsProblem::MustBeMapping(key) => format!("'{key}' must be a mapping; ignored"),
            SettingsProblem::UiColorsMustBeMapping(key) => {
                format!("ui.{key} must be a mapping; ignored")
            }
            SettingsProblem::FontNotFound { name, fallback } => {
                format!("font '{name}' was not found; using {fallback}")
            }
            SettingsProblem::FontFamilyType { fallback } => {
                format!("editor.font_family must be a non-empty string; using {fallback}")
            }
            SettingsProblem::OutOfRange {
                key,
                value,
                min,
                max,
                fallback,
            } => format!("{key} {value} is out of range ({min} - {max}); using {fallback}"),
            SettingsProblem::MustBeNumber { key, fallback } => {
                format!("{key} must be a number; using {fallback}")
            }
            SettingsProblem::MustBeBool { key, fallback } => {
                format!("{key} must be true or false; using {fallback}")
            }
            SettingsProblem::PluginNameItem => {
                "'plugins.enabled' items must be plugin names; item ignored".to_string()
            }
            SettingsProblem::PluginNameList => {
                "'plugins.enabled' must be a list of plugin names; ignored".to_string()
            }
            SettingsProblem::PluginPython => {
                "'plugins.python' must be a path or a command name; ignored".to_string()
            }
            SettingsProblem::LanguageName(name) => {
                format!("ui.language '{name}' is not 'auto', 'en' or 'ja'; using auto")
            }
            SettingsProblem::LanguageType => {
                "ui.language must be 'auto', 'en' or 'ja'; using auto".to_string()
            }
            SettingsProblem::TabStyleName(name) => {
                format!("ui.tab_style '{name}' is not 'underline' or 'filled'; using underline")
            }
            SettingsProblem::TabStyleType => {
                "ui.tab_style must be 'underline' or 'filled'; using underline".to_string()
            }
            SettingsProblem::ColorKeyNotText(key) => {
                format!("ui.{key} has a key that is not text; ignored")
            }
            SettingsProblem::UnknownColorName { key, name, names } => {
                format!("ui.{key}.{name} is not a color name ({names}); ignored")
            }
            SettingsProblem::ColorValue { key, name } => format!(
                "ui.{key}.{name} must be a color like \"#5b8def\" or \"#5b8def80\"; ignored"
            ),
            SettingsProblem::BondColor { fallback } => format!(
                "render.bond_color must be three numbers between 0 and 1, like [0.7, 0.7, 0.7]; using {fallback}"
            ),
        }
    }

    fn ja(&self) -> String {
        match self {
            SettingsProblem::InvalidYaml(e) => {
                format!("YAML が正しくありません ({e})。既定の設定を使います")
            }
            SettingsProblem::NotMapping => {
                "設定はキーと値の対応にしてください。既定の設定を使います".to_string()
            }
            SettingsProblem::ThemeName(name) => {
                format!("theme '{name}' は 'dark' でも 'light' でもありません。dark を使います")
            }
            SettingsProblem::ThemeType => {
                "theme は 'dark' か 'light' にしてください。dark を使います".to_string()
            }
            SettingsProblem::HighlightName(name) => format!(
                "selection_highlight '{name}' は 'glow'、'halo'、'off' のどれでもありません。glow を使います"
            ),
            SettingsProblem::HighlightType => {
                "selection_highlight は 'glow'、'halo'、'off' のどれかにしてください。glow を使います"
                    .to_string()
            }
            SettingsProblem::MustBeMapping(key) => {
                format!("'{key}' はキーと値の対応にしてください。無視します")
            }
            SettingsProblem::UiColorsMustBeMapping(key) => {
                format!("ui.{key} はキーと値の対応にしてください。無視します")
            }
            SettingsProblem::FontNotFound { name, fallback } => {
                format!("フォント '{name}' が見つかりません。{fallback} を使います")
            }
            SettingsProblem::FontFamilyType { fallback } => format!(
                "editor.font_family は空でない文字列にしてください。{fallback} を使います"
            ),
            SettingsProblem::OutOfRange {
                key,
                value,
                min,
                max,
                fallback,
            } => format!("{key} の {value} は範囲外です ({min} - {max})。{fallback} を使います"),
            SettingsProblem::MustBeNumber { key, fallback } => {
                format!("{key} は数にしてください。{fallback} を使います")
            }
            SettingsProblem::MustBeBool { key, fallback } => {
                format!("{key} は true か false にしてください。{fallback} を使います")
            }
            SettingsProblem::PluginNameItem => {
                "'plugins.enabled' の項目はプラグインの名前にしてください。その項目は無視します"
                    .to_string()
            }
            SettingsProblem::PluginNameList => {
                "'plugins.enabled' はプラグインの名前の一覧にしてください。無視します".to_string()
            }
            SettingsProblem::PluginPython => {
                "'plugins.python' はパスかコマンド名にしてください。無視します".to_string()
            }
            SettingsProblem::LanguageName(name) => format!(
                "ui.language '{name}' は 'auto'、'en'、'ja' のどれでもありません。auto を使います"
            ),
            SettingsProblem::LanguageType => {
                "ui.language は 'auto'、'en'、'ja' のどれかにしてください。auto を使います"
                    .to_string()
            }
            SettingsProblem::TabStyleName(name) => format!(
                "ui.tab_style '{name}' は 'underline' でも 'filled' でもありません。underline を使います"
            ),
            SettingsProblem::TabStyleType => {
                "ui.tab_style は 'underline' か 'filled' にしてください。underline を使います"
                    .to_string()
            }
            SettingsProblem::ColorKeyNotText(key) => {
                format!("ui.{key} に文字でないキーがあります。無視します")
            }
            SettingsProblem::UnknownColorName { key, name, names } => {
                format!("ui.{key}.{name} は色の名前ではありません ({names})。無視します")
            }
            SettingsProblem::ColorValue { key, name } => format!(
                "ui.{key}.{name} は \"#5b8def\" や \"#5b8def80\" の形の色にしてください。無視します"
            ),
            SettingsProblem::BondColor { fallback } => format!(
                "render.bond_color は [0.7, 0.7, 0.7] のように 0 から 1 の数を 3 つ指定してください。{fallback} を使います"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// このファイルの（コメント以外の）文字が、すべて同梱のフォントにあること
    #[test]
    fn test_bundled_font_has_glyphs_for_error_texts() {
        let face = ttf_parser::Face::parse(include_bytes!("../../assets/NotoSansJP.ttf"), 0)
            .expect("parse the bundled font");
        let code = include_str!("error.rs")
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
    fn test_errors_follow_the_language_and_keep_the_body() {
        let error = UiError::WriteFile("permission denied".to_string());
        assert_eq!(error.to_string(), "Failed to write file: permission denied");
        assert_eq!(
            error.text(Lang::Ja),
            "ファイルに書き込めませんでした (保存されていません): permission denied"
        );
        // 本文だけのエラーは、どちらの言語でも同じ
        let body = UiError::External("core says no".to_string());
        assert_eq!(body.text(Lang::En), body.text(Lang::Ja));

        let motion = MotionError::Step {
            n: 2,
            problem: StepProblem::Seconds,
        };
        assert_eq!(
            motion.to_string(),
            "step 2: seconds must be a positive number"
        );
        assert_eq!(
            motion.text(Lang::Ja),
            "手順 2: seconds は正の数にしてください"
        );

        let plugin = PluginReason::CannotStart {
            program: "tool".to_string(),
            error: "not found".to_string(),
        };
        assert_eq!(plugin.to_string(), "cannot start 'tool' (not found)");
        assert_eq!(plugin.text(Lang::Ja), "'tool' を起動できません (not found)");
    }

    #[test]
    fn test_settings_warnings_follow_the_language() {
        let warning = SettingsWarning::File {
            source: "s.yaml".to_string(),
            problem: SettingsProblem::ThemeName("blue".to_string()),
        };
        // 悪い内容が先、場所が後
        assert_eq!(
            warning.to_string(),
            "theme 'blue' is not 'dark' or 'light'; using dark (s.yaml)"
        );
        assert_eq!(
            warning.text(Lang::Ja),
            "theme 'blue' は 'dark' でも 'light' でもありません。dark を使います (s.yaml)"
        );
        let unreadable = SettingsWarning::Unreadable {
            path: "s.yaml".to_string(),
            error: "denied".to_string(),
        };
        assert_eq!(
            unreadable.to_string(),
            "Could not read the settings file: denied; using default settings (s.yaml)"
        );
        assert_eq!(
            unreadable.text(Lang::Ja),
            "設定ファイルを読み込めませんでした: denied。既定の設定を使います (s.yaml)"
        );
        let plugin = SettingsWarning::Plugin {
            name: "sample".to_string(),
            reason: PluginReason::InvalidName,
        };
        assert_eq!(plugin.to_string(), "plugin sample: invalid plugin name");
        assert_eq!(
            plugin.text(Lang::Ja),
            "プラグイン sample: プラグインの名前が正しくありません"
        );
    }
}
