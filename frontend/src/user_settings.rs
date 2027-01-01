//! 利用者ごとの設定ファイル。
//!
//! ワークスペース（`AppState`、YAML、協調編集で共有される）とは別の、その利用者だけの設定を持つ。
//!
//! - ネイティブ版: OS の設定フォルダの `yui/settings.yaml`（Linux なら `~/.config/yui/settings.yaml`）
//! - WASM 版: ブラウザの `localStorage` のキー `yui.settings`（中身は同じ形式の YAML）
//!
//! 設定は起動時に 1 回だけ読む（変えたら再起動が必要）。ファイルがなければ既定値で動く。壊れた設定でもアプリは
//! 止めず、壊れた項目だけ既定値に戻して、ステータスバーに警告を出す。知らない項目は無視する
//! （将来、項目を足しても古い版で読めるようにするため）。

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::fonts;
use crate::i18n::error::{SettingsProblem, SettingsWarning, UiError};
use crate::i18n::{Lang, LanguageSetting};
use crate::selection::HighlightStyle;
use crate::ui_style::{self, ThemeKind, UiSettings};

/// 設定ファイルの名前
pub const SETTINGS_FILE_NAME: &str = "settings.yaml";
/// WASM 版で、設定を入れる `localStorage` のキー
#[cfg(target_arch = "wasm32")]
pub const STORAGE_KEY: &str = "yui.settings";
/// `editor.font_size` と `terminal.font_size` の下限・上限（ピクセル）
pub const FONT_SIZE_MIN: f64 = 6.0;
pub const FONT_SIZE_MAX: f64 = 72.0;

/// 設定ファイルを開く操作（File → Open Settings File）で、ファイルがなかったときに作る内容。
/// すべてコメントなので、読み込むと既定値になる。
pub const DEFAULT_SETTINGS_TEMPLATE: &str = "\
# YUI user settings.
# Applied at startup: restart YUI after editing this file.
# Unknown keys are ignored. Remove the leading '#' to enable a setting.

# UI theme: \"dark\" (default) or \"light\". Also changed by View -> Theme.
#theme: dark

# Highlight of the selected atoms: \"glow\" (default), \"halo\" or \"off\". Also changed by View -> Selection Highlight.
#selection_highlight: glow

# Drawing sizes (radii in angstroms; ball_scale is a fraction of the van der Waals radius).
# The ranges are checked; a value out of range is replaced by the default shown here.
#render:
#  ball_scale: 0.35          # Ball & Stick sphere size, 0.1 - 1.0
#  stick_radius: 0.12        # Ball & Stick stick radius, 0.02 - 0.5
#  licorice_radius: 0.2      # Licorice stick radius, 0.05 - 0.6
#  line_radius: 0.04         # Line radius, 0.01 - 0.2
#  interaction_radius: 0.08  # non-covalent interaction lines (also in the SVG export), 0.02 - 0.3
#  interaction_dash: 0.35    # length of a dash of the interaction lines, 0.05 - 2.0
#  interaction_gap: 0.25     # length of the gap between dashes (0 = solid line), 0 - 2.0
#  surface_grid_spacing: 0.5 # molecular surface grid spacing; smaller = finer but slower and heavier, 0.25 - 1.5
#  surface_probe_radius: 0.0 # molecular surface probe radius (0 = van der Waals; 1.4 = solvent-accessible), 0 - 3.0
#  bond_color: [0.7, 0.7, 0.7]  # color of the Ball & Stick sticks (RGB, each 0 - 1)
#  ribbon_helix_width: 2.6   # cartoon: helix ribbon width, 0.4 - 6.0
#  ribbon_helix_thickness: 0.7   # helix ribbon thickness, 0.1 - 2.0
#  ribbon_sheet_width: 2.4   # sheet arrow width, 0.4 - 6.0
#  ribbon_sheet_thickness: 0.3   # sheet thickness, 0.1 - 2.0
#  ribbon_loop_radius: 0.25  # loop tube radius, 0.05 - 1.0
#  selection_size: 1.0       # size of the selection glow / halo (a factor), 0.5 - 3.0
#  ssao_strength: 0.0        # ambient occlusion (SSAO) darkening of crevices; 0 = off, 0.5 - 1 is typical, 0 - 1
#  ssao_radius: 3.0          # how far (angstroms) SSAO looks for occluders, 0.3 - 10

# Look of the menus and the tabs. A value out of range is replaced by the default shown here.
#ui:
#  language: auto            # language of the menus: \"auto\" (follow the system), \"en\" or \"ja\". Also changed by View -> Language.
#  tab_style: underline      # \"underline\" (an accent line under the selected tab) or \"filled\" (a filled background)
#  tab_font_size: 12         # tab label size in pixels, 8 - 24
#  corner_radius: 8          # corner radius of menus and dialogs in pixels (items use half of it), 0 - 16
#  hide_empty_docks: false   # true: hide a side / bottom panel when its last tab is dragged away or closed
#                            # (false: keep it and show \"Drag a tab here.\"; View shows a hidden panel again)
#  # Colors as \"#rrggbb\" or \"#rrggbbaa\". `colors` applies to both themes; `dark_colors` / `light_colors`
#  # only to that theme. Names: accent, bar_bg, card_bg, card_border, text, text_muted, text_disabled,
#  # item_hover_bg, item_active_bg, separator, tab_bar_bg, tab_indicator, tab_active_text,
#  # tab_inactive_text, tab_active_bg, tab_hover_bg, status_bg, status_border, panel_bg, panel_border.
#  colors:
#    accent: \"#5b8def\"
#    tab_indicator: \"#5b8def\"
#  dark_colors: {}
#  light_colors: {}

#editor:
#  # Font family for the text editor and the terminal: the bundled \"JetBrains Mono\",
#  # or the family name of a font installed on this computer (not available in the browser).
#  font_family: \"JetBrains Mono\"
#  # Editor font size in pixels (6 - 72). The terminal keeps its own fixed size.
#  font_size: 14
#  # Show a scrollbar next to the text editor (true / false). Needs a restart.
#  scrollbar: true

#terminal:
#  # Terminal font size in pixels (6 - 72). Needs a restart. The family is `editor.font_family`.
#  font_size: 12
";

/// エディタ（とターミナル）の設定。`None` は、既定値を使うこと。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EditorSettings {
    pub font_family: Option<String>,
    pub font_size: Option<f32>,
    /// スクロールバーを出すか。`None` は、出す
    pub scrollbar: Option<bool>,
}

/// ターミナルの設定。`None` は、既定値を使うこと。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TerminalSettings {
    pub font_size: Option<f32>,
}

/// 描画の大きさの設定（検証済み。範囲外の値は既定値に戻してある）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderSettings {
    /// ボール・スティックの球の半径（ファンデルワールス半径に対する倍率）
    pub ball_scale: f32,
    /// ボール・スティックのスティックの半径（Å）
    pub stick_radius: f32,
    /// ライコリスのスティックの半径（Å）
    pub licorice_radius: f32,
    /// 線表示の太さ（円柱の半径、Å）
    pub line_radius: f32,
    /// 相互作用の線の太さ（円柱の半径、Å。SVG の書き出しも同じ）
    pub interaction_radius: f32,
    /// 相互作用の破線の、描く長さ（Å）
    pub interaction_dash: f32,
    /// 相互作用の破線の、空白の長さ（Å）
    pub interaction_gap: f32,
    /// 分子表面の格子間隔（Å）。小さいほど細かく、時間とメモリが増える
    pub surface_grid_spacing: f32,
    /// 分子表面のプローブ半径（Å）。0 はファンデルワールス面
    pub surface_probe_radius: f32,
    /// ボール・スティックのスティックの色（RGB、0.0〜1.0）
    pub bond_color: [f32; 3],
    /// リボンの幅と厚さ（Å。全体の長さ）
    pub ribbon_helix_width: f32,
    pub ribbon_helix_thickness: f32,
    pub ribbon_sheet_width: f32,
    pub ribbon_sheet_thickness: f32,
    /// ループ（細い管）の半径（Å）
    pub ribbon_loop_radius: f32,
    /// 選択の強調（グロー・ハロー）の大きさの倍率
    pub selection_size: f32,
    /// SSAO（隅や隙間を暗くする環境遮蔽）の強さ。0 でオフ
    pub ssao_strength: f32,
    /// SSAO が遮蔽を探す半径（Å）
    pub ssao_radius: f32,
}

impl Default for RenderSettings {
    fn default() -> Self {
        use crate::viewport::scene as sc;
        Self {
            ball_scale: sc::BALL_SCALE,
            stick_radius: sc::BALL_STICK_RADIUS,
            licorice_radius: sc::LICORICE_RADIUS,
            line_radius: sc::LINE_RADIUS,
            interaction_radius: sc::INTERACTION_STICK_RADIUS,
            interaction_dash: 0.35,
            interaction_gap: 0.25,
            surface_grid_spacing: yui_core::surface::SurfaceParams::default().grid_spacing,
            surface_probe_radius: yui_core::surface::SurfaceParams::default().probe_radius,
            bond_color: [0.7, 0.7, 0.7],
            ribbon_helix_width: 2.6,
            ribbon_helix_thickness: 0.7,
            ribbon_sheet_width: 2.4,
            ribbon_sheet_thickness: 0.3,
            ribbon_loop_radius: 0.25,
            selection_size: 1.0,
            ssao_strength: 0.0,
            ssao_radius: 3.0,
        }
    }
}

/// 利用者ごとの設定（検証済み。範囲外・見つからない値は `None` に戻してある）
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UserSettings {
    /// UI のテーマ（書かれていなければ暗いテーマ）
    pub theme: ThemeKind,
    /// 選択の強調の方法（書かれていなければグロー）
    pub highlight: HighlightStyle,
    pub render: RenderSettings,
    pub editor: EditorSettings,
    pub terminal: TerminalSettings,
    /// メニューとタブの見た目（`ui:`）
    pub ui: UiSettings,
    /// 画面の言語（`ui: language:`。書かれていなければ auto）
    pub language: LanguageSetting,
    /// 読み込むプラグインの名前（`plugins: enabled:`）。書かれていなければ空（何も読まない）
    pub plugins_enabled: Vec<String>,
    /// Python のプラグインを動かす Python（`plugins: python:`）。書かれていなければ `PATH` の `python3`
    pub plugins_python: Option<String>,
}

/// 読み込んだ設定と、読み込み中に見つけた問題（警告）
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LoadedSettings {
    pub settings: UserSettings,
    /// 種類で持ち、表示のときに訳す（言語は、この設定を読んだあとに決まる）
    pub warnings: Vec<SettingsWarning>,
}

impl LoadedSettings {
    /// `source`（設定ファイルの名前）の問題を、警告に足す
    fn warn(&mut self, source: &str, problem: SettingsProblem) {
        self.warnings.push(SettingsWarning::File {
            source: source.to_string(),
            problem,
        });
    }
}

/// 範囲外の値の警告（値は、書かれていたとおりの表示にする）
fn out_of_range(
    key: &str,
    value: f64,
    min: impl ToString,
    max: impl ToString,
    fallback: impl ToString,
) -> SettingsProblem {
    SettingsProblem::OutOfRange {
        key: key.to_string(),
        value: value.to_string(),
        min: min.to_string(),
        max: max.to_string(),
        fallback: fallback.to_string(),
    }
}

/// 数でない値の警告
fn must_be_number(key: &str, fallback: impl ToString) -> SettingsProblem {
    SettingsProblem::MustBeNumber {
        key: key.to_string(),
        fallback: fallback.to_string(),
    }
}

/// 実際に使うフォント（名前と大きさ）
#[derive(Debug, Clone, PartialEq)]
pub struct FontChoice {
    pub family: String,
    pub size: f32,
    /// ターミナルの文字の大きさ
    pub terminal_size: f32,
}

/// 設定から、エディタとターミナルのフォントを決める（書かれていない項目は同梱フォントと既定の大きさ）。
pub fn font_choice(settings: &UserSettings) -> FontChoice {
    FontChoice {
        family: settings
            .editor
            .font_family
            .clone()
            .unwrap_or_else(|| fonts::MONO_FONT_NAME.to_string()),
        size: settings.editor.font_size.unwrap_or(fonts::EDITOR_FONT_SIZE),
        terminal_size: settings
            .terminal
            .font_size
            .unwrap_or(fonts::TERMINAL_FONT_SIZE),
    }
}

/// 同梱のフォントのファミリー名か（大文字・小文字は区別しない）
pub fn is_bundled_family(name: &str) -> bool {
    [fonts::MONO_FONT_NAME, fonts::UI_FONT_NAME]
        .iter()
        .any(|b| b.eq_ignore_ascii_case(name.trim()))
}

/// OS の設定フォルダから、設定ファイルのパスを求める（フォルダが分からなければ `None`）。
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn settings_path_in(config_dir: Option<PathBuf>) -> Option<PathBuf> {
    config_dir.map(|d| d.join("yui").join(SETTINGS_FILE_NAME))
}

/// 設定ファイルのパス（ネイティブ版）
#[cfg(not(target_arch = "wasm32"))]
pub fn settings_path() -> Option<PathBuf> {
    settings_path_in(dirs::config_dir())
}

/// 設定の文字列（YAML）を読み、項目ごとに検証する。
///
/// - 空・コメントだけなら、既定値（警告なし）
/// - YAML として読めない、または一番外が対応表（マッピング）でないなら、すべて既定値にして警告
/// - 項目の型が違う・範囲外・見つからないフォントなら、その項目だけ既定値にして警告
/// - 知らない項目は無視する（警告も出さない）
///
/// `source` は警告に書くファイルの名前、`family_available` はフォントのファミリー名が使えるかの判定。
pub fn parse_settings(
    text: &str,
    source: &str,
    family_available: &dyn Fn(&str) -> bool,
) -> LoadedSettings {
    let mut loaded = LoadedSettings::default();
    let value: serde_yaml::Value = match serde_yaml::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            loaded.warn(source, SettingsProblem::InvalidYaml(e.to_string()));
            return loaded;
        }
    };
    let root = match &value {
        serde_yaml::Value::Null => return loaded,
        serde_yaml::Value::Mapping(m) => m,
        _ => {
            loaded.warn(source, SettingsProblem::NotMapping);
            return loaded;
        }
    };

    match root.get("theme") {
        None | Some(serde_yaml::Value::Null) => {}
        Some(serde_yaml::Value::String(name)) => match ThemeKind::parse(name) {
            Some(kind) => loaded.settings.theme = kind,
            None => loaded.warn(source, SettingsProblem::ThemeName(name.clone())),
        },
        Some(_) => loaded.warn(source, SettingsProblem::ThemeType),
    }

    match root.get("selection_highlight") {
        None | Some(serde_yaml::Value::Null) => {}
        Some(serde_yaml::Value::String(name)) => match HighlightStyle::parse(name) {
            Some(style) => loaded.settings.highlight = style,
            None => loaded.warn(source, SettingsProblem::HighlightName(name.clone())),
        },
        Some(_) => loaded.warn(source, SettingsProblem::HighlightType),
    }

    parse_render_settings(root.get("render"), source, &mut loaded);
    parse_terminal_settings(root.get("terminal"), source, &mut loaded);
    parse_ui_settings(root.get("ui"), source, &mut loaded);
    parse_plugins_settings(root.get("plugins"), source, &mut loaded);

    let Some(editor) = root.get("editor") else {
        return loaded;
    };
    let editor = match editor {
        serde_yaml::Value::Null => return loaded,
        serde_yaml::Value::Mapping(m) => m,
        _ => {
            loaded.warn(source, SettingsProblem::MustBeMapping("editor"));
            return loaded;
        }
    };

    match editor.get("font_family") {
        None | Some(serde_yaml::Value::Null) => {}
        Some(serde_yaml::Value::String(name)) if !name.trim().is_empty() => {
            let name = name.trim().to_string();
            if family_available(&name) {
                loaded.settings.editor.font_family = Some(name);
            } else {
                loaded.warn(
                    source,
                    SettingsProblem::FontNotFound {
                        name,
                        fallback: fonts::MONO_FONT_NAME,
                    },
                );
            }
        }
        Some(_) => loaded.warn(
            source,
            SettingsProblem::FontFamilyType {
                fallback: fonts::MONO_FONT_NAME,
            },
        ),
    }

    match editor.get("font_size") {
        None | Some(serde_yaml::Value::Null) => {}
        Some(v) => match v.as_f64() {
            Some(size) if (FONT_SIZE_MIN..=FONT_SIZE_MAX).contains(&size) => {
                loaded.settings.editor.font_size = Some(size as f32);
            }
            Some(size) => loaded.warn(
                source,
                out_of_range(
                    "editor.font_size",
                    size,
                    FONT_SIZE_MIN,
                    FONT_SIZE_MAX,
                    fonts::EDITOR_FONT_SIZE,
                ),
            ),
            None => loaded.warn(
                source,
                must_be_number("editor.font_size", fonts::EDITOR_FONT_SIZE),
            ),
        },
    }

    match editor.get("scrollbar") {
        None | Some(serde_yaml::Value::Null) => {}
        Some(serde_yaml::Value::Bool(b)) => loaded.settings.editor.scrollbar = Some(*b),
        Some(_) => loaded.warn(
            source,
            SettingsProblem::MustBeBool {
                key: "editor.scrollbar",
                fallback: true,
            },
        ),
    }
    loaded
}

/// `plugins:` の項目（`enabled`: 読み込むプラグインの名前の一覧、`python`: プラグインを動かす Python）。
/// 一覧でない・名前でない項目、文字列でない `python` は無視して、警告する。
fn parse_plugins_settings(
    plugins: Option<&serde_yaml::Value>,
    source: &str,
    loaded: &mut LoadedSettings,
) {
    let map = match plugins {
        None | Some(serde_yaml::Value::Null) => return,
        Some(serde_yaml::Value::Mapping(m)) => m,
        Some(_) => {
            loaded.warn(source, SettingsProblem::MustBeMapping("plugins"));
            return;
        }
    };
    match map.get("enabled") {
        None | Some(serde_yaml::Value::Null) => {}
        Some(serde_yaml::Value::Sequence(items)) => {
            for item in items {
                match item {
                    serde_yaml::Value::String(name) => {
                        loaded.settings.plugins_enabled.push(name.clone())
                    }
                    _ => loaded.warn(source, SettingsProblem::PluginNameItem),
                }
            }
        }
        Some(_) => loaded.warn(source, SettingsProblem::PluginNameList),
    }
    match map.get("python") {
        None | Some(serde_yaml::Value::Null) => {}
        Some(serde_yaml::Value::String(path)) if !path.trim().is_empty() => {
            loaded.settings.plugins_python = Some(path.trim().to_string());
        }
        // 空の文字列は「指定なし」として扱う
        Some(serde_yaml::Value::String(_)) => {}
        Some(_) => loaded.warn(source, SettingsProblem::PluginPython),
    }
}

/// `ui:` の項目（`language`、`tab_style`、`tab_font_size`、`corner_radius`、`hide_empty_docks`、`colors` /
/// `dark_colors` / `light_colors`）。
/// 型が違う・範囲外・知らない色の名前なら、その項目を既定値のままにして警告する。
fn parse_ui_settings(ui: Option<&serde_yaml::Value>, source: &str, loaded: &mut LoadedSettings) {
    let map = match ui {
        None | Some(serde_yaml::Value::Null) => return,
        Some(serde_yaml::Value::Mapping(m)) => m,
        Some(_) => {
            loaded.warn(source, SettingsProblem::MustBeMapping("ui"));
            return;
        }
    };
    match map.get("language") {
        None | Some(serde_yaml::Value::Null) => {}
        Some(serde_yaml::Value::String(name)) => match LanguageSetting::parse(name) {
            Some(language) => loaded.settings.language = language,
            None => loaded.warn(source, SettingsProblem::LanguageName(name.clone())),
        },
        Some(_) => loaded.warn(source, SettingsProblem::LanguageType),
    }
    match map.get("tab_style") {
        None | Some(serde_yaml::Value::Null) => {}
        Some(serde_yaml::Value::String(name)) => match ui_style::TabStyle::parse(name) {
            Some(style) => loaded.settings.ui.tab_style = style,
            None => loaded.warn(source, SettingsProblem::TabStyleName(name.clone())),
        },
        Some(_) => loaded.warn(source, SettingsProblem::TabStyleType),
    }
    match map.get("hide_empty_docks") {
        None | Some(serde_yaml::Value::Null) => {}
        Some(serde_yaml::Value::Bool(on)) => loaded.settings.ui.hide_empty_docks = *on,
        Some(_) => loaded.warn(
            source,
            SettingsProblem::MustBeBool {
                key: "ui.hide_empty_docks",
                fallback: false,
            },
        ),
    }
    for (key, min, max, default) in [
        (
            "tab_font_size",
            ui_style::TAB_FONT_SIZE_MIN,
            ui_style::TAB_FONT_SIZE_MAX,
            ui_style::TAB_FONT_SIZE_DEFAULT,
        ),
        (
            "corner_radius",
            ui_style::CORNER_RADIUS_MIN,
            ui_style::CORNER_RADIUS_MAX,
            ui_style::CORNER_RADIUS_DEFAULT,
        ),
    ] {
        match map.get(key) {
            None | Some(serde_yaml::Value::Null) => {}
            Some(v) => match v.as_f64() {
                Some(x) if (min..=max).contains(&x) => {
                    let slot = if key == "tab_font_size" {
                        &mut loaded.settings.ui.tab_font_size
                    } else {
                        &mut loaded.settings.ui.corner_radius
                    };
                    *slot = x as f32;
                }
                Some(x) => loaded.warn(
                    source,
                    out_of_range(&format!("ui.{key}"), x, min, max, default),
                ),
                None => loaded.warn(source, must_be_number(&format!("ui.{key}"), default)),
            },
        }
    }
    for key in ["colors", "dark_colors", "light_colors"] {
        let colors = match map.get(key) {
            None | Some(serde_yaml::Value::Null) => continue,
            Some(serde_yaml::Value::Mapping(m)) => m,
            Some(_) => {
                loaded.warn(
                    source,
                    SettingsProblem::UiColorsMustBeMapping(key.to_string()),
                );
                continue;
            }
        };
        let mut list = Vec::new();
        for (name, value) in colors {
            let Some(name) = name.as_str() else {
                loaded.warn(source, SettingsProblem::ColorKeyNotText(key.to_string()));
                continue;
            };
            if !ui_style::COLOR_NAMES.contains(&name) {
                loaded.warn(
                    source,
                    SettingsProblem::UnknownColorName {
                        key: key.to_string(),
                        name: name.to_string(),
                        names: ui_style::COLOR_NAMES.join(", "),
                    },
                );
                continue;
            }
            match value.as_str().and_then(ui_style::parse_hex_color) {
                Some(color) => list.push((name.to_string(), color)),
                None => loaded.warn(
                    source,
                    SettingsProblem::ColorValue {
                        key: key.to_string(),
                        name: name.to_string(),
                    },
                ),
            }
        }
        match key {
            "colors" => loaded.settings.ui.colors = list,
            "dark_colors" => loaded.settings.ui.dark_colors = list,
            _ => loaded.settings.ui.light_colors = list,
        }
    }
}

/// `terminal:` の項目（今は `font_size` だけ）。型が違う・範囲外なら、既定値にして警告する。
fn parse_terminal_settings(
    terminal: Option<&serde_yaml::Value>,
    source: &str,
    loaded: &mut LoadedSettings,
) {
    let map = match terminal {
        None | Some(serde_yaml::Value::Null) => return,
        Some(serde_yaml::Value::Mapping(m)) => m,
        Some(_) => {
            loaded.warn(source, SettingsProblem::MustBeMapping("terminal"));
            return;
        }
    };
    match map.get("font_size") {
        None | Some(serde_yaml::Value::Null) => {}
        Some(v) => match v.as_f64() {
            Some(size) if (FONT_SIZE_MIN..=FONT_SIZE_MAX).contains(&size) => {
                loaded.settings.terminal.font_size = Some(size as f32);
            }
            Some(size) => loaded.warn(
                source,
                out_of_range(
                    "terminal.font_size",
                    size,
                    FONT_SIZE_MIN,
                    FONT_SIZE_MAX,
                    fonts::TERMINAL_FONT_SIZE,
                ),
            ),
            None => loaded.warn(
                source,
                must_be_number("terminal.font_size", fonts::TERMINAL_FONT_SIZE),
            ),
        },
    }
}

/// `render:` の項目（数値、範囲つき）。型が違う・範囲外の項目だけ、既定値にして警告する。
fn parse_render_settings(
    render: Option<&serde_yaml::Value>,
    source: &str,
    loaded: &mut LoadedSettings,
) {
    let map = match render {
        None | Some(serde_yaml::Value::Null) => return,
        Some(serde_yaml::Value::Mapping(m)) => m,
        Some(_) => {
            loaded.warn(source, SettingsProblem::MustBeMapping("render"));
            return;
        }
    };
    let mut pick = |key: &str, min: f64, max: f64, slot: &mut f32| match map.get(key) {
        None | Some(serde_yaml::Value::Null) => {}
        Some(v) => match v.as_f64() {
            Some(x) if (min..=max).contains(&x) => *slot = x as f32,
            Some(x) => loaded.warn(
                source,
                out_of_range(&format!("render.{key}"), x, min, max, *slot),
            ),
            None => loaded.warn(source, must_be_number(&format!("render.{key}"), *slot)),
        },
    };
    let mut r = RenderSettings::default();
    pick("ball_scale", 0.1, 1.0, &mut r.ball_scale);
    pick("stick_radius", 0.02, 0.5, &mut r.stick_radius);
    pick("licorice_radius", 0.05, 0.6, &mut r.licorice_radius);
    pick("line_radius", 0.01, 0.2, &mut r.line_radius);
    pick("interaction_radius", 0.02, 0.3, &mut r.interaction_radius);
    pick("interaction_dash", 0.05, 2.0, &mut r.interaction_dash);
    pick("interaction_gap", 0.0, 2.0, &mut r.interaction_gap);
    pick(
        "surface_grid_spacing",
        0.25,
        1.5,
        &mut r.surface_grid_spacing,
    );
    pick(
        "surface_probe_radius",
        0.0,
        3.0,
        &mut r.surface_probe_radius,
    );
    pick("ribbon_helix_width", 0.4, 6.0, &mut r.ribbon_helix_width);
    pick(
        "ribbon_helix_thickness",
        0.1,
        2.0,
        &mut r.ribbon_helix_thickness,
    );
    pick("ribbon_sheet_width", 0.4, 6.0, &mut r.ribbon_sheet_width);
    pick(
        "ribbon_sheet_thickness",
        0.1,
        2.0,
        &mut r.ribbon_sheet_thickness,
    );
    pick("ribbon_loop_radius", 0.05, 1.0, &mut r.ribbon_loop_radius);
    pick("selection_size", 0.5, 3.0, &mut r.selection_size);
    pick("ssao_strength", 0.0, 1.0, &mut r.ssao_strength);
    pick("ssao_radius", 0.3, 10.0, &mut r.ssao_radius);
    match map.get("bond_color") {
        None | Some(serde_yaml::Value::Null) => {}
        Some(serde_yaml::Value::Sequence(seq)) => {
            let rgb: Vec<f64> = seq.iter().filter_map(serde_yaml::Value::as_f64).collect();
            if seq.len() == 3 && rgb.len() == 3 && rgb.iter().all(|c| (0.0..=1.0).contains(c)) {
                r.bond_color = [rgb[0] as f32, rgb[1] as f32, rgb[2] as f32];
            } else {
                loaded.warn(
                    source,
                    SettingsProblem::BondColor {
                        fallback: format!("{:?}", r.bond_color),
                    },
                );
            }
        }
        Some(_) => loaded.warn(
            source,
            SettingsProblem::BondColor {
                fallback: format!("{:?}", r.bond_color),
            },
        ),
    }
    loaded.settings.render = r;
}

/// フォントのファミリー名が使えるか。同梱のフォントは常に使える。
/// ネイティブ版では OS に入っているフォントも調べる。ブラウザ版では同梱のフォントだけ。
pub fn family_available(name: &str) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        is_bundled_family(name)
            || installed_families()
                .iter()
                .any(|f| f.eq_ignore_ascii_case(name))
    }
    #[cfg(target_arch = "wasm32")]
    {
        is_bundled_family(name)
    }
}

/// OS に入っているフォントのファミリー名（初めて必要になったときに 1 回だけ調べる）
#[cfg(not(target_arch = "wasm32"))]
fn installed_families() -> &'static Vec<String> {
    static FAMILIES: OnceLock<Vec<String>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db.faces()
            .flat_map(|f| f.families.iter().map(|(name, _)| name.clone()))
            .collect()
    })
}

/// 起動時の設定の読み込み（ファイルがなければ既定値）
#[cfg(not(target_arch = "wasm32"))]
pub fn load_startup_settings() -> LoadedSettings {
    let Some(path) = settings_path() else {
        return LoadedSettings::default();
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => parse_settings(&text, &path.display().to_string(), &family_available),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => LoadedSettings::default(),
        Err(e) => LoadedSettings {
            settings: UserSettings::default(),
            warnings: vec![SettingsWarning::Unreadable {
                path: path.display().to_string(),
                error: e.to_string(),
            }],
        },
    }
}

/// 起動時の設定の読み込み（ブラウザの `localStorage`。なければ既定値）
#[cfg(target_arch = "wasm32")]
pub fn load_startup_settings() -> LoadedSettings {
    let stored = web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(STORAGE_KEY).ok().flatten());
    match stored {
        Some(text) => parse_settings(&text, "localStorage 'yui.settings'", &family_available),
        None => LoadedSettings::default(),
    }
}

/// 設定ファイルがなければ、コメントだけの雛形を作る（親のフォルダも作る）。すでにあれば何もしない。
pub fn ensure_default_file(path: &Path) -> std::io::Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, DEFAULT_SETTINGS_TEMPLATE)
}

static STARTUP: OnceLock<LoadedSettings> = OnceLock::new();

/// 起動時に読んだ設定を、アプリ全体で参照できるように記録する（`main` で 1 回だけ呼ぶ）。
pub fn set_startup(loaded: LoadedSettings) {
    let _ = STARTUP.set(loaded);
}

/// 起動時の画面の言語
#[derive(Debug, Clone, Copy)]
pub struct StartupLanguage {
    /// 設定の値（`ui.language`）
    pub setting: LanguageSetting,
    /// 実際に使う言語
    pub lang: Lang,
    /// 起動時に判定した OS の言語（設定が `auto` でなければ判定していないので `None`）
    pub os_lang: Option<Lang>,
    /// OS の言語を判定する関数（あとで `auto` を選び、まだ判定していないときに使う）
    pub detect_os_lang: fn() -> Lang,
}

/// 記録していないとき（テスト）は英語で、OS の言語は読まない
impl Default for StartupLanguage {
    fn default() -> Self {
        Self {
            setting: LanguageSetting::Auto,
            lang: Lang::En,
            os_lang: None,
            detect_os_lang: || Lang::En,
        }
    }
}

static STARTUP_LANGUAGE: OnceLock<StartupLanguage> = OnceLock::new();

/// 起動時の言語を決めて記録する（`main` で 1 回だけ呼ぶ。OS の言語を読むのは、この経路だけ）。
pub fn set_startup_language(setting: LanguageSetting) {
    fn detect() -> Lang {
        LanguageSetting::Auto.resolve()
    }
    let os_lang = (setting == LanguageSetting::Auto).then(detect);
    let _ = STARTUP_LANGUAGE.set(StartupLanguage {
        setting,
        lang: os_lang.unwrap_or_else(|| setting.resolve()),
        os_lang,
        detect_os_lang: detect,
    });
}

/// 起動時の言語（記録していなければ英語）
pub fn startup_language() -> StartupLanguage {
    STARTUP_LANGUAGE.get().copied().unwrap_or_default()
}

/// 起動時に読んだ設定のテーマ（設定を記録していなければ暗いテーマ）
pub fn startup_theme() -> ThemeKind {
    STARTUP.get().map(|l| l.settings.theme).unwrap_or_default()
}

/// 起動時に読んだ設定の、選択の強調の方法（設定を記録していなければグロー）
pub fn startup_highlight() -> HighlightStyle {
    STARTUP
        .get()
        .map(|l| l.settings.highlight)
        .unwrap_or_default()
}

/// 起動時に読んだ設定の、描画の大きさ（設定を記録していなければ既定値）
pub fn startup_render() -> RenderSettings {
    STARTUP.get().map(|l| l.settings.render).unwrap_or_default()
}

/// 設定の文字列の `theme:` を書き換える（コメントなどの他の行は、そのまま残す）。
///
/// 値の入っている行（行頭が `theme:`）があればそれを置き換え、なければコメントアウトされた
/// `#theme:` の行を置き換え、それもなければ末尾に足す。
#[cfg(test)]
pub fn set_theme_in_text(text: &str, kind: ThemeKind) -> String {
    set_key_in_text(text, "theme", kind.as_str())
}

/// 設定の文字列の、トップレベルの `key:` を書き換える（`set_theme_in_text` と同じ規則）。
pub fn set_key_in_text(text: &str, key: &str, value: &str) -> String {
    let line = format!("{key}: {value}");
    let (active_prefix, commented_prefix) = (format!("{key}:"), format!("#{key}:"));
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let active = lines.iter().position(|l| l.starts_with(&active_prefix));
    let commented = lines.iter().position(|l| l.starts_with(&commented_prefix));
    match active.or(commented) {
        Some(i) => lines[i] = line,
        None => lines.push(line),
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// 設定の 1 項目（トップレベルの `key`）を、利用者ごとの設定に書き込む（ネイティブ版: 設定ファイル、
/// ブラウザ版: `localStorage`。なければ雛形から作る）。他の設定とコメントは残す。失敗したときは、画面に出す説明を返す。
pub fn save_setting(key: &str, value: &str) -> Result<(), UiError> {
    edit_settings_file(|current| set_key_in_text(current, key, value))
}

/// 選んだ画面の言語を、利用者ごとの設定の `ui: language:` に書き込む
pub fn save_language(setting: LanguageSetting) -> Result<(), UiError> {
    edit_settings_file(|current| set_ui_language_in_text(current, setting.as_str()))
}

/// `save_language` の、書く先を指定する版（試験で、本物の設定を使わないため）。
#[cfg(all(test, not(target_arch = "wasm32")))]
pub fn save_language_at(path: &Path, setting: LanguageSetting) -> Result<(), UiError> {
    edit_settings_file_at(path, |current| {
        set_ui_language_in_text(current, setting.as_str())
    })
}

/// 設定の文字列の、`ui:` の下の `language:` だけを書き換える。コメント、空行、他の項目は残す。
///
/// `language:` が無ければ `ui:` の直下に、`ui:` が無ければ末尾に足す。`ui: {...}` の形は、その中に書く。
pub fn set_ui_language_in_text(text: &str, value: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let join = |lines: &[String]| {
        let mut out = lines.join("\n");
        out.push('\n');
        out
    };
    let Some(ui) = lines.iter().position(|l| yaml_key_rest(l, "ui").is_some()) else {
        lines.push("ui:".to_string());
        lines.push(format!("  language: {value}"));
        return join(&lines);
    };

    let rest = yaml_key_rest(&lines[ui], "ui").unwrap_or_default();
    let comment = rest[yaml_comment_start(rest)..].to_string();
    // アンカー（`&a`）とタグ（`!x`）は読み飛ばして、値を調べる
    let mut inline = rest[..yaml_comment_start(rest)].trim();
    while inline.starts_with(['&', '!']) {
        inline = inline
            .split_once(char::is_whitespace)
            .map_or("", |(_, tail)| tail.trim_start());
    }
    // `line` 行目の `column` バイト目が、文字列全体の何バイト目か
    let offset = |line: usize, column: usize| {
        lines[..line].iter().map(|l| l.len() + 1).sum::<usize>() + column
    };

    if inline.starts_with('{') {
        let column = lines[ui].find('{').unwrap_or_default();
        let open = offset(ui, column);
        return set_language_in_flow_mapping(&join(&lines), open, value);
    }
    if !inline.is_empty() {
        // 対応表でない値（`~` など）は、残す項目がないので、節の形にする
        lines[ui] = format!("ui:{comment}");
        lines.insert(ui + 1, format!("  language: {value}"));
        return join(&lines);
    }

    let indent_of = |l: &str| l.len() - l.trim_start().len();
    let significant = |l: &str| !l.trim().is_empty() && !l.trim_start().starts_with('#');
    let first_child = (ui + 1..lines.len())
        .find(|&i| significant(&lines[i]))
        .filter(|&i| indent_of(&lines[i]) > 0);
    let Some(first_child) = first_child else {
        lines.insert(ui + 1, format!("  language: {value}"));
        return join(&lines);
    };
    let indent = indent_of(&lines[first_child]);
    if lines[first_child].trim_start().starts_with('{') {
        let open = offset(first_child, indent);
        return set_language_in_flow_mapping(&join(&lines), open, value);
    }

    // `ui:` の節の中で、直下の `language:` を探す（より深い入れ子は対象にしない）
    let found = (first_child..lines.len())
        .take_while(|&i| !significant(&lines[i]) || indent_of(&lines[i]) > 0)
        .find(|&i| {
            indent_of(&lines[i]) == indent
                && yaml_key_rest(lines[i].trim_start(), "language").is_some()
        });
    let pad = " ".repeat(indent);
    let Some(found) = found else {
        lines.insert(ui + 1, format!("{pad}language: {value}"));
        return join(&lines);
    };
    let rest = yaml_key_rest(lines[found].trim_start(), "language").unwrap_or_default();
    let comment = rest[yaml_comment_start(rest)..].to_string();
    lines[found] = format!("{pad}language: {value}{comment}");
    // 値が次の行に続いていたら、その行は捨てる（コメントと空行は残す）
    let mut next = found + 1;
    while next < lines.len() {
        if !significant(&lines[next]) {
            next += 1;
        } else if indent_of(&lines[next]) > indent {
            lines.remove(next);
        } else {
            break;
        }
    }
    join(&lines)
}

/// `line` が `key:` で始まるなら、`:` より後ろを返す（キーは引用符で囲まれていてもよい）
fn yaml_key_rest<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    [key.to_string(), format!("\"{key}\""), format!("'{key}'")]
        .iter()
        .find_map(|k| line.strip_prefix(k.as_str()))
        .and_then(|r| r.trim_start_matches(' ').strip_prefix(':'))
        .filter(|r| r.is_empty() || r.starts_with([' ', '\t']))
}

/// 1 行の値の後ろにあるコメント（前の空白を含む）の始まり。コメントがなければ行の長さ。
fn yaml_comment_start(rest: &str) -> usize {
    let value = rest.trim_start();
    let mut from = rest.len() - value.len();
    // 引用符で始まる値の中の `#` は、コメントではない
    if let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\''))
        && let Some(end) = value[1..].find(quote)
    {
        from += end + 2;
    }
    rest.char_indices()
        .find(|&(i, c)| i >= from && c == '#' && rest[..i].ends_with([' ', '\t']))
        .map_or(rest.len(), |(i, _)| rest[..i].trim_end().len())
}

/// `{ ... }` の形の対応表（`open` は `{` の位置。複数行でもよい）の、直下の `language` を書き換える。
/// なければ閉じ括弧の前に足す。括弧が閉じていなければ、何も変えない。
fn set_language_in_flow_mapping(text: &str, open: usize, value: &str) -> String {
    // 空白とコメントを除いた字句（開始位置、終了位置、文字、深さ）。引用符の文字列は 1 つにまとめる
    let mut tokens: Vec<(usize, usize, char, usize)> = Vec::new();
    let mut depth = 0;
    let mut chars = text[open..]
        .char_indices()
        .map(|(i, c)| (i + open, c))
        .peekable();
    while let Some((start, c)) = chars.next() {
        let mut end = start + c.len_utf8();
        if c.is_whitespace() {
            continue;
        }
        if c == '#' && text[..start].ends_with(char::is_whitespace) {
            while chars.next_if(|&(_, c)| c != '\n').is_some() {}
            continue;
        }
        let token_start = matches!(tokens.last(), Some((_, _, '{' | '[' | ',' | ':', _)));
        if matches!(c, '"' | '\'') && token_start {
            while let Some((i, next)) = chars.next() {
                end = i + next.len_utf8();
                if c == '"' && next == '\\' {
                    chars.next();
                } else if next == c {
                    // 単一引用符の中の `''` は、引用符 1 文字
                    if c == '\'' && chars.next_if(|&(_, n)| n == '\'').is_some() {
                        continue;
                    }
                    break;
                }
            }
        }
        if matches!(c, '{' | '[') {
            depth += 1;
        }
        tokens.push((start, end, c, depth));
        if matches!(c, '}' | ']') {
            depth -= 1;
            if depth == 0 {
                break;
            }
        }
    }
    if depth != 0 || tokens.len() < 2 {
        return text.to_string();
    }

    let mut out = text.to_string();
    for i in 1..tokens.len() - 1 {
        let (start, _, _, level) = tokens[i];
        if level != 1 || !matches!(tokens[i - 1].2, '{' | ',') {
            continue;
        }
        let Some(rest) = yaml_key_rest(&text[start..], "language") else {
            continue;
        };
        let after_colon = text.len() - rest.len();
        let mut old = tokens[i..]
            .iter()
            .skip_while(|t| t.0 < after_colon)
            .take_while(|t| !(t.3 == 1 && matches!(t.2, ',' | '}')));
        match old.next() {
            Some(first) => {
                let end = old.last().map_or(first.1, |t| t.1);
                out.replace_range(first.0..end, value);
            }
            None => out.insert_str(after_colon, &format!(" {value}")),
        }
        return out;
    }
    let (_, end, last, _) = tokens[tokens.len() - 2];
    let separator = match last {
        '{' => "",
        ',' => " ",
        _ => ", ",
    };
    out.insert_str(end, &format!("{separator}language: {value}"));
    out
}

/// 有効にしたプラグインの一覧を、設定ファイルの `plugins: enabled:` に書く（他の設定とコメントは残す）。
#[cfg(not(target_arch = "wasm32"))]
pub fn save_plugins_enabled(names: &[String]) -> Result<(), UiError> {
    let path = settings_path().ok_or(UiError::NoSettingsFolder)?;
    save_plugins_enabled_at(&path, names)
}

/// `save_plugins_enabled` の、書く先を指定する版（試験で、本物の設定を使わないため）。
#[cfg(not(target_arch = "wasm32"))]
pub fn save_plugins_enabled_at(path: &std::path::Path, names: &[String]) -> Result<(), UiError> {
    edit_settings_file_at(path, |current| set_plugins_enabled_in_text(current, names))
}

/// 設定ファイルを読み、`edit` で書き換えて書き戻す（ファイルがなければ雛形から作る）。
#[cfg(not(target_arch = "wasm32"))]
fn edit_settings_file(edit: impl FnOnce(&str) -> String) -> Result<(), UiError> {
    let path = settings_path().ok_or(UiError::NoSettingsFolder)?;
    edit_settings_file_at(&path, edit)
}

#[cfg(not(target_arch = "wasm32"))]
fn edit_settings_file_at(
    path: &std::path::Path,
    edit: impl FnOnce(&str) -> String,
) -> Result<(), UiError> {
    let current = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => DEFAULT_SETTINGS_TEMPLATE.to_string(),
        Err(e) => {
            return Err(UiError::SettingsRead {
                path: path.display().to_string(),
                error: e.to_string(),
            });
        }
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| UiError::SettingsCreateFolder {
            path: parent.display().to_string(),
            error: e.to_string(),
        })?;
    }
    std::fs::write(path, edit(&current)).map_err(|e| UiError::SettingsWrite {
        path: path.display().to_string(),
        error: e.to_string(),
    })
}

/// 設定の文字列の `plugins:` の `enabled:` の一覧だけを書き換える。他の行（コメントなど）は残す。
/// `plugins:` が無ければ末尾に足す。名前は `plugins::valid_name` を通ったものだけを渡すこと。
#[cfg(not(target_arch = "wasm32"))]
pub fn set_plugins_enabled_in_text(text: &str, names: &[String]) -> String {
    let list = format!("  enabled: [{}]", names.join(", "));
    let mut out: Vec<String> = Vec::new();
    let mut lines = text.lines().peekable();
    let mut found = false;
    while let Some(line) = lines.next() {
        if !found && line.trim_end() == "plugins:" {
            found = true;
            out.push(line.to_string());
            out.push(list.clone());
            // `plugins:` の下の行のうち、`enabled:` とその続き（`- 名前`）だけを捨てる
            while let Some(next) = lines.peek() {
                if !next.is_empty() && !next.starts_with(' ') && !next.starts_with('\t') {
                    break;
                }
                let trimmed = next.trim_start();
                let drop = trimmed.starts_with("enabled:") || trimmed.starts_with("- ");
                let next = lines.next().unwrap_or_default();
                if !drop {
                    out.push(next.to_string());
                }
            }
        } else {
            out.push(line.to_string());
        }
    }
    if !found {
        out.push("plugins:".to_string());
        out.push(list);
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// `localStorage` の設定を読み、`edit` で書き換えて書き戻す（なければ雛形から作る）。
#[cfg(target_arch = "wasm32")]
fn edit_settings_file(edit: impl FnOnce(&str) -> String) -> Result<(), UiError> {
    let storage = web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .ok_or(UiError::LocalStorageUnavailable)?;
    let current = storage
        .get_item(STORAGE_KEY)
        .ok()
        .flatten()
        .unwrap_or_else(|| DEFAULT_SETTINGS_TEMPLATE.to_string());
    storage
        .set_item(STORAGE_KEY, &edit(&current))
        .map_err(|_| UiError::LocalStorageWrite)
}

/// 選んだテーマを、利用者ごとの設定に書き込む
pub fn save_theme(kind: ThemeKind) -> Result<(), UiError> {
    save_setting("theme", kind.as_str())
}

/// 選んだ選択の強調の方法を、利用者ごとの設定に書き込む
pub fn save_highlight(style: HighlightStyle) -> Result<(), UiError> {
    save_setting("selection_highlight", style.as_str())
}

/// 起動時の設定の警告（ステータスバーに出す）。設定を記録していなければ空。
pub fn startup_warnings() -> Vec<SettingsWarning> {
    STARTUP
        .get()
        .map(|l| l.warnings.clone())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn any(_: &str) -> bool {
        true
    }
    fn none(_: &str) -> bool {
        false
    }
    fn bundled_only(name: &str) -> bool {
        is_bundled_family(name)
    }

    #[test]
    fn test_warnings_are_translated_when_shown() {
        let l = parse_settings("theme: blue\neditor:\n  font_size: 100\n", "s.yaml", &any);
        let shown = |lang| -> Vec<String> { l.warnings.iter().map(|w| w.text(lang)).collect() };
        assert_eq!(
            shown(Lang::En),
            [
                "theme 'blue' is not 'dark' or 'light'; using dark (s.yaml)",
                "editor.font_size 100 is out of range (6 - 72); using 14 (s.yaml)",
            ]
        );
        assert_eq!(
            shown(Lang::Ja),
            [
                "theme 'blue' は 'dark' でも 'light' でもありません。dark を使います (s.yaml)",
                "editor.font_size の 100 は範囲外です (6 - 72)。14 を使います (s.yaml)",
            ]
        );
        // YAML の解析のエラーは、本文を訳さずに付ける
        let l = parse_settings("a: [", "s.yaml", &any);
        let ja = l.warnings[0].text(Lang::Ja);
        assert!(ja.starts_with("YAML が正しくありません ("), "{ja}");
        assert!(ja.ends_with(" (s.yaml)"), "{ja}");
    }

    #[test]
    fn test_empty_and_comment_only_give_defaults_without_warnings() {
        for text in ["", "   \n", "# only a comment\n", DEFAULT_SETTINGS_TEMPLATE] {
            let l = parse_settings(text, "s.yaml", &any);
            assert_eq!(l, LoadedSettings::default(), "{text:?}");
        }
    }

    #[test]
    fn test_valid_settings_are_read() {
        let l = parse_settings(
            "editor:\n  font_family: \"Fira Code\"\n  font_size: 16\n",
            "s.yaml",
            &any,
        );
        assert!(l.warnings.is_empty());
        assert_eq!(l.settings.editor.font_family.as_deref(), Some("Fira Code"));
        assert_eq!(l.settings.editor.font_size, Some(16.0));
        // 小数の大きさも読める。境界の値も有効
        for size in ["6", "72", "13.5"] {
            let l = parse_settings(&format!("editor:\n  font_size: {size}\n"), "s", &any);
            assert!(l.warnings.is_empty(), "{size}");
            assert_eq!(l.settings.editor.font_size, size.parse::<f32>().ok());
        }
    }

    #[test]
    fn test_partial_settings_keep_the_rest_default() {
        let l = parse_settings("editor:\n  font_size: 20\n", "s.yaml", &any);
        assert_eq!(l.settings.editor.font_family, None);
        assert_eq!(l.settings.editor.font_size, Some(20.0));
        let l = parse_settings("editor:\n  font_family: JetBrains Mono\n", "s.yaml", &any);
        assert_eq!(
            l.settings.editor.font_family.as_deref(),
            Some("JetBrains Mono")
        );
        assert_eq!(l.settings.editor.font_size, None);
        // editor が空でも、editor がなくても警告は出ない
        assert!(parse_settings("editor:\n", "s", &any).warnings.is_empty());
        assert!(parse_settings("other: 1\n", "s", &any).warnings.is_empty());
    }

    #[test]
    fn test_broken_yaml_gives_defaults_and_names_the_file() {
        let l = parse_settings("editor: [unclosed\n  font_size: : :\n", "~/s.yaml", &any);
        assert_eq!(l.settings, UserSettings::default());
        assert_eq!(l.warnings.len(), 1);
        assert!(l.warnings[0].contains("~/s.yaml") && l.warnings[0].contains("invalid YAML"));

        // 一番外が対応表でない
        let l = parse_settings("- a\n- b\n", "s.yaml", &any);
        assert_eq!(l.settings, UserSettings::default());
        assert!(l.warnings[0].contains("mapping"));
        let l = parse_settings("editor: 5\n", "s.yaml", &any);
        assert_eq!(l.settings, UserSettings::default());
        assert!(l.warnings[0].contains("'editor' must be a mapping"));
    }

    #[test]
    fn test_type_errors_only_drop_that_item() {
        let l = parse_settings(
            "editor:\n  font_family: 12\n  font_size: big\n",
            "s.yaml",
            &any,
        );
        assert_eq!(l.settings, UserSettings::default());
        assert_eq!(l.warnings.len(), 2);

        // 片方が間違っていても、もう片方は使われる
        let l = parse_settings(
            "editor:\n  font_family: Fira Code\n  font_size: big\n",
            "s.yaml",
            &any,
        );
        assert_eq!(l.settings.editor.font_family.as_deref(), Some("Fira Code"));
        assert_eq!(l.settings.editor.font_size, None);
        assert_eq!(l.warnings.len(), 1);
        assert!(l.warnings[0].contains("font_size must be a number"));

        // 空の名前
        let l = parse_settings("editor:\n  font_family: \"  \"\n", "s", &any);
        assert_eq!(l.settings.editor.font_family, None);
        assert_eq!(l.warnings.len(), 1);
    }

    #[test]
    fn test_font_size_out_of_range_falls_back_with_warning() {
        for size in ["5.9", "0", "-3", "72.1", "1000", ".nan", ".inf"] {
            let l = parse_settings(&format!("editor:\n  font_size: {size}\n"), "s.yaml", &any);
            assert_eq!(l.settings.editor.font_size, None, "{size}");
            assert_eq!(l.warnings.len(), 1, "{size}");
            assert!(l.warnings[0].contains("out of range"), "{size}");
        }
    }

    #[test]
    fn test_render_settings_are_read_and_validated() {
        let l = parse_settings("", "s.yaml", &any);
        assert_eq!(l.settings.render, RenderSettings::default());

        let l = parse_settings(
            "render:\n  ball_scale: 0.5\n  interaction_radius: 0.15\n",
            "s.yaml",
            &any,
        );
        assert!(l.warnings.is_empty());
        assert_eq!(l.settings.render.ball_scale, 0.5);
        assert_eq!(l.settings.render.interaction_radius, 0.15);
        assert_eq!(
            l.settings.render.stick_radius,
            RenderSettings::default().stick_radius
        );

        // 範囲外・型違いは、その項目だけ既定値にして警告
        let l = parse_settings(
            "render:\n  ball_scale: 5\n  stick_radius: thick\n  line_radius: 0.05\n",
            "s.yaml",
            &any,
        );
        assert_eq!(l.warnings.len(), 2);
        assert_eq!(
            l.settings.render.ball_scale,
            RenderSettings::default().ball_scale
        );
        assert_eq!(
            l.settings.render.stick_radius,
            RenderSettings::default().stick_radius
        );
        assert_eq!(l.settings.render.line_radius, 0.05);

        // 追加の項目: 破線、分子表面、CUBE
        let l = parse_settings(
            "render:\n  interaction_dash: 0.2\n  interaction_gap: 0\n  surface_grid_spacing: 0.4\n  surface_probe_radius: 1.4\n",
            "s.yaml",
            &any,
        );
        assert!(l.warnings.is_empty());
        let r = l.settings.render;
        assert_eq!(
            (
                r.interaction_dash,
                r.interaction_gap,
                r.surface_grid_spacing
            ),
            (0.2, 0.0, 0.4)
        );
        assert_eq!(r.surface_probe_radius, 1.4);
        let l = parse_settings(
            "render:\n  surface_grid_spacing: 0.05\n  interaction_dash: 0\n",
            "s.yaml",
            &any,
        );
        assert_eq!(l.warnings.len(), 2);
        assert_eq!(l.settings.render, RenderSettings::default());

        // SSAO
        let l = parse_settings(
            "render:\n  ssao_strength: 0.7\n  ssao_radius: 5\n",
            "s.yaml",
            &any,
        );
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        assert_eq!(
            (
                l.settings.render.ssao_strength,
                l.settings.render.ssao_radius
            ),
            (0.7, 5.0)
        );
        assert_eq!(
            RenderSettings::default().ssao_strength,
            0.0,
            "off by default"
        );
        let l = parse_settings(
            "render:\n  ssao_strength: 2\n  ssao_radius: 0\n",
            "s.yaml",
            &any,
        );
        assert_eq!(l.warnings.len(), 2);
        assert_eq!(l.settings.render, RenderSettings::default());

        // リボン、結合の色、選択の強調
        let l = parse_settings(
            "render:\n  ribbon_helix_width: 4\n  ribbon_loop_radius: 0.4\n  selection_size: 2\n  bond_color: [1, 0.5, 0]\n",
            "s.yaml",
            &any,
        );
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        let r = l.settings.render;
        assert_eq!((r.ribbon_helix_width, r.ribbon_loop_radius), (4.0, 0.4));
        assert_eq!((r.selection_size, r.bond_color), (2.0, [1.0, 0.5, 0.0]));
        assert_eq!(
            r.ribbon_sheet_width,
            RenderSettings::default().ribbon_sheet_width
        );
        // 色は、3 つの 0〜1 の数でなければ、既定の色にして警告
        for bad in ["[1, 0.5]", "[1, 2, 0]", "red", "[a, b, c]", "[0, 0, 0, 0]"] {
            let l = parse_settings(&format!("render:\n  bond_color: {bad}\n"), "s.yaml", &any);
            assert_eq!(l.warnings.len(), 1, "{bad}");
            assert_eq!(
                l.settings.render.bond_color,
                RenderSettings::default().bond_color,
                "{bad}"
            );
        }
        let l = parse_settings(
            "render:\n  ribbon_sheet_thickness: 9\n  selection_size: 0\n",
            "s.yaml",
            &any,
        );
        assert_eq!(l.warnings.len(), 2);
        assert_eq!(l.settings.render, RenderSettings::default());

        let l = parse_settings("render: 3\n", "s.yaml", &any);
        assert_eq!(l.warnings.len(), 1);
    }

    #[test]
    fn test_unknown_keys_are_ignored_without_warnings() {
        let l = parse_settings(
            "theme: dark\neditor:\n  font_size: 15\n  tab_width: 4\nfuture:\n  a: [1, 2]\n",
            "s.yaml",
            &any,
        );
        assert!(l.warnings.is_empty());
        assert_eq!(l.settings.editor.font_size, Some(15.0));
    }

    #[test]
    fn test_missing_font_falls_back_with_warning() {
        let l = parse_settings(
            "editor:\n  font_family: No Such Font\n",
            "s.yaml",
            &bundled_only,
        );
        assert_eq!(l.settings.editor.font_family, None);
        assert_eq!(l.warnings.len(), 1);
        assert!(l.warnings[0].contains("'No Such Font' was not found"));
        assert!(l.warnings[0].contains("JetBrains Mono"));

        // 同梱のフォントは、大文字・小文字を区別せずに使える
        let l = parse_settings(
            "editor:\n  font_family: jetbrains mono\n",
            "s",
            &bundled_only,
        );
        assert!(l.warnings.is_empty());
        assert_eq!(
            l.settings.editor.font_family.as_deref(),
            Some("jetbrains mono")
        );
        // 何も使えない環境では警告になる
        let l = parse_settings("editor:\n  font_family: X\n", "s", &none);
        assert_eq!(l.warnings.len(), 1);
    }

    #[test]
    fn test_bundled_families_are_always_available() {
        assert!(family_available("JetBrains Mono"));
        assert!(family_available(" noto sans jp "));
        assert!(is_bundled_family("JETBRAINS MONO"));
        assert!(!is_bundled_family("Courier New"));
    }

    #[test]
    fn test_font_choice_defaults_and_overrides() {
        let default = font_choice(&UserSettings::default());
        assert_eq!(default.family, fonts::MONO_FONT_NAME);
        assert_eq!(default.size, fonts::EDITOR_FONT_SIZE);
        assert_eq!(default.terminal_size, fonts::TERMINAL_FONT_SIZE);

        let custom = font_choice(&UserSettings {
            editor: EditorSettings {
                font_family: Some("Fira Code".into()),
                font_size: Some(18.0),
                scrollbar: None,
            },
            ..UserSettings::default()
        });
        assert_eq!(custom.family, "Fira Code");
        assert_eq!(custom.size, 18.0);

        // 設定のファイルから決めたフォントが、そのまま使われる
        let l = parse_settings(
            "editor:\n  font_family: Fira Code\n  font_size: 11\n",
            "s",
            &any,
        );
        let c = font_choice(&l.settings);
        assert_eq!((c.family.as_str(), c.size), ("Fira Code", 11.0));
    }

    #[test]
    fn test_settings_path_from_config_dir() {
        let p = settings_path_in(Some(PathBuf::from("/home/u/.config"))).unwrap();
        assert_eq!(p, PathBuf::from("/home/u/.config/yui/settings.yaml"));
        // OS の設定フォルダが分からないときは、ファイルを使わない
        assert_eq!(settings_path_in(None), None);
    }

    #[test]
    fn test_ensure_default_file_creates_once_and_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("yui-settings-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("nested").join("yui").join(SETTINGS_FILE_NAME);

        ensure_default_file(&path).expect("create");
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, DEFAULT_SETTINGS_TEMPLATE);
        // 雛形は、そのまま読める（既定値、警告なし）
        assert_eq!(parse_settings(&text, "s", &any), LoadedSettings::default());

        // 利用者が書き換えたファイルは、上書きしない
        std::fs::write(&path, "editor:\n  font_size: 20\n").unwrap();
        ensure_default_file(&path).expect("keep");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "editor:\n  font_size: 20\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_ui_section_is_read_and_checked() {
        use crate::ui_style::TabStyle;
        let any = |_: &str| true;
        let l = parse_settings(
            "ui:\n  tab_style: Filled\n  tab_font_size: 14\n  corner_radius: 4\n  hide_empty_docks: true\n  colors:\n    accent: \"#ff8800\"\n  dark_colors:\n    bar_bg: \"#10121880\"\n",
            "s",
            &any,
        );
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        let ui = &l.settings.ui;
        assert_eq!(ui.tab_style, TabStyle::Filled);
        assert_eq!((ui.tab_font_size, ui.corner_radius), (14.0, 4.0));
        assert!(ui.hide_empty_docks);
        assert_eq!(ui.colors.len(), 1);
        assert_eq!(ui.colors[0].0, "accent");
        assert_eq!(ui.dark_colors[0].0, "bar_bg");
        assert!(ui.light_colors.is_empty());
        // 書かれていなければ既定値
        assert_eq!(
            parse_settings("", "s", &any).settings.ui,
            UiSettings::default()
        );
    }

    #[test]
    fn test_bad_ui_values_are_kept_at_the_default_with_warnings() {
        let any = |_: &str| true;
        let text = "ui:\n  tab_style: pill\n  tab_font_size: 99\n  corner_radius: abc\n  hide_empty_docks: yes please\n  colors:\n    accent: red\n    nope: \"#ffffff\"\n    text: \"#ffffff\"\n";
        let l = parse_settings(text, "s", &any);
        let ui = &l.settings.ui;
        assert_eq!(ui.tab_style, crate::ui_style::TabStyle::Underline);
        assert_eq!(ui.tab_font_size, crate::ui_style::TAB_FONT_SIZE_DEFAULT);
        assert_eq!(ui.corner_radius, crate::ui_style::CORNER_RADIUS_DEFAULT);
        assert!(!ui.hide_empty_docks);
        // 正しい色だけが残る
        assert_eq!(ui.colors.len(), 1);
        assert_eq!(ui.colors[0].0, "text");
        // tab_style、tab_font_size、corner_radius、hide_empty_docks、accent、nope の 6 つ
        assert_eq!(l.warnings.len(), 6, "{:?}", l.warnings);
        assert!(
            l.warnings.iter().all(|w| w.contains("ui.")),
            "{:?}",
            l.warnings
        );
        // 'ui' が mapping でない
        let l = parse_settings("ui: 3\n", "s", &any);
        assert_eq!(l.warnings.len(), 1);
        assert_eq!(l.settings.ui, UiSettings::default());
    }

    #[test]
    fn test_ui_language_is_read_and_checked() {
        assert_eq!(
            parse_settings("", "s", &any).settings.language,
            LanguageSetting::Auto
        );
        for (name, want) in [
            ("auto", LanguageSetting::Auto),
            ("en", LanguageSetting::En),
            ("ja", LanguageSetting::Ja),
        ] {
            let l = parse_settings(&format!("ui:\n  language: {name}\n"), "s", &any);
            assert!(l.warnings.is_empty(), "{name}: {:?}", l.warnings);
            assert_eq!(l.settings.language, want, "{name}");
        }
        for bad in ["fr", "3", "[ja]"] {
            let l = parse_settings(&format!("ui:\n  language: {bad}\n"), "s", &any);
            assert_eq!(l.settings.language, LanguageSetting::Auto, "{bad}");
            assert_eq!(l.warnings.len(), 1, "{bad}");
            assert!(l.warnings[0].contains("ui.language"), "{bad}");
        }
    }

    /// 書き換えて、読み直すと警告がなく、言語が ja になることを確かめる
    fn set_ja(text: &str) -> (String, UserSettings) {
        let out = set_ui_language_in_text(text, "ja");
        let l = parse_settings(&out, "s", &any);
        assert!(l.warnings.is_empty(), "{out:?}: {:?}", l.warnings);
        assert_eq!(l.settings.language, LanguageSetting::Ja, "{out:?}");
        (out, l.settings)
    }

    #[test]
    fn test_set_ui_language_in_a_block() {
        // 節に足す（字下げは既存のものに合わせる）。行末コメントのある `ui:` も同じ
        let (out, _) = set_ja("# mine\nui:  # x\n\n    tab_style: filled\ntheme: light\n");
        assert_eq!(
            out,
            "# mine\nui:  # x\n    language: ja\n\n    tab_style: filled\ntheme: light\n"
        );
        // 既にある行は、行末コメントを残して置き換える
        let (out, _) = set_ja("ui:\n  tab_style: filled\n  language: en  # keep\n# end\n");
        assert_eq!(
            out,
            "ui:\n  tab_style: filled\n  language: ja  # keep\n# end\n"
        );
        // 値が次の行にある
        let (out, _) = set_ja("ui:\n  language:\n    en\n  corner_radius: 4\n");
        assert_eq!(out, "ui:\n  language: ja\n  corner_radius: 4\n");
        // より深い入れ子の language は触らない
        let (out, _) = set_ja("ui:\n  extra:\n    language: en\nother:\n  language: en\n");
        assert_eq!(
            out,
            "ui:\n  language: ja\n  extra:\n    language: en\nother:\n  language: en\n"
        );
        // 中身のない `ui:`
        let (out, _) = set_ja("ui:\ntheme: light\n");
        assert_eq!(out, "ui:\n  language: ja\ntheme: light\n");
        let (out, _) = set_ja("ui: ~  # x\n");
        assert_eq!(out, "ui:  # x\n  language: ja\n");
    }

    #[test]
    fn test_set_ui_language_without_a_ui_section() {
        let (out, _) = set_ja("#ui:\n#  language: en\ntheme: light");
        assert_eq!(
            out,
            "#ui:\n#  language: en\ntheme: light\nui:\n  language: ja\n"
        );
        let (out, _) = set_ja("");
        assert_eq!(out, "ui:\n  language: ja\n");
        // 雛形
        let (out, settings) = set_ja(DEFAULT_SETTINGS_TEMPLATE);
        assert!(out.starts_with(DEFAULT_SETTINGS_TEMPLATE));
        assert_eq!(
            settings,
            UserSettings {
                language: LanguageSetting::Ja,
                ..UserSettings::default()
            }
        );
    }

    #[test]
    fn test_set_ui_language_in_a_flow_mapping() {
        for (text, want) in [
            ("ui: {}\n", "ui: {language: ja}\n"),
            (
                "ui: {tab_style: filled}  # x\n",
                "ui: {tab_style: filled, language: ja}  # x\n",
            ),
            (
                "ui: {language: en, tab_style: filled}\n",
                "ui: {language: ja, tab_style: filled}\n",
            ),
            (
                "ui: {colors: {accent: \"#ff8800\"}, language: \"en\"}\n",
                "ui: {colors: {accent: \"#ff8800\"}, language: ja}\n",
            ),
            (
                "ui: {\n  tab_style: filled, # }\n}\ntheme: light\n",
                "ui: {\n  tab_style: filled, language: ja # }\n}\ntheme: light\n",
            ),
            (
                "ui:\n  {tab_style: filled}\n",
                "ui:\n  {tab_style: filled, language: ja}\n",
            ),
        ] {
            assert_eq!(set_ja(text).0, want, "{text:?}");
        }
        let (_, settings) = set_ja("ui: {tab_style: filled}\n");
        assert_eq!(settings.ui.tab_style, ui_style::TabStyle::Filled);
    }

    #[test]
    fn test_plugins_enabled_is_a_list_of_names() {
        let l = parse_settings(
            "plugins:\n  enabled:\n    - sample\n    - my-plugin\n",
            "s",
            &any,
        );
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        assert_eq!(l.settings.plugins_enabled, ["sample", "my-plugin"]);

        // 名前でない項目と、一覧でない値は無視して、警告する
        let l = parse_settings("plugins:\n  enabled:\n    - 3\n", "s", &any);
        assert!(l.settings.plugins_enabled.is_empty());
        assert_eq!(l.warnings.len(), 1, "{:?}", l.warnings);

        let l = parse_settings("plugins:\n  enabled: sample\n", "s", &any);
        assert!(l.settings.plugins_enabled.is_empty());
        assert_eq!(l.warnings.len(), 1, "{:?}", l.warnings);

        // 無ければ何も読まない
        assert!(
            parse_settings("", "s", &any)
                .settings
                .plugins_enabled
                .is_empty()
        );
    }

    #[test]
    fn test_plugins_python_is_a_command_or_a_path() {
        let l = parse_settings("plugins:\n  python: /opt/py/bin/python3\n", "s", &any);
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        assert_eq!(
            l.settings.plugins_python.as_deref(),
            Some("/opt/py/bin/python3")
        );

        // 空の文字列と、無いときは「指定なし」。警告は出さない
        for text in ["plugins:\n  python: ''\n", "plugins:\n  enabled: []\n", ""] {
            let l = parse_settings(text, "s", &any);
            assert_eq!(l.settings.plugins_python, None, "{text:?}");
            assert!(l.warnings.is_empty(), "{text:?}: {:?}", l.warnings);
        }

        // 文字列でなければ無視して、警告する
        let l = parse_settings("plugins:\n  python: 3\n", "s", &any);
        assert_eq!(l.settings.plugins_python, None);
        assert_eq!(l.warnings.len(), 1, "{:?}", l.warnings);
    }

    #[test]
    fn test_plugins_python_survives_toggling_a_plugin() {
        let text = "plugins:\n  python: /opt/py/bin/python3\n  enabled: [a]\n";
        let out = set_plugins_enabled_in_text(text, &["a".to_string(), "b".to_string()]);
        assert!(out.contains("python: /opt/py/bin/python3"), "{out}");
        assert!(
            out.contains("enabled: [a, b]") || out.contains("- b"),
            "{out}"
        );
    }

    #[test]
    fn test_theme_is_read_and_defaults_to_dark() {
        assert_eq!(
            parse_settings("", "s", &any).settings.theme,
            ThemeKind::Dark
        );
        for (text, want) in [
            ("theme: light\n", ThemeKind::Light),
            ("theme: Dark\n", ThemeKind::Dark),
            ("theme: \" LIGHT \"\n", ThemeKind::Light),
        ] {
            let l = parse_settings(text, "s", &any);
            assert!(l.warnings.is_empty(), "{text:?}");
            assert_eq!(l.settings.theme, want, "{text:?}");
        }
        // 他の項目と一緒でも読める
        let l = parse_settings("theme: light\neditor:\n  font_size: 15\n", "s", &any);
        assert_eq!(l.settings.theme, ThemeKind::Light);
        assert_eq!(l.settings.editor.font_size, Some(15.0));
    }

    #[test]
    fn test_bad_theme_falls_back_to_dark_with_warning() {
        for text in ["theme: blue\n", "theme: 3\n", "theme: [a]\n"] {
            let l = parse_settings(text, "s.yaml", &any);
            assert_eq!(l.settings.theme, ThemeKind::Dark, "{text:?}");
            assert_eq!(l.warnings.len(), 1, "{text:?}");
            assert!(l.warnings[0].contains("theme"), "{text:?}");
        }
        // 壊れたテーマでも、他の項目は使われる
        let l = parse_settings("theme: blue\neditor:\n  font_size: 15\n", "s", &any);
        assert_eq!(l.settings.editor.font_size, Some(15.0));
    }

    #[test]
    fn test_set_theme_in_text_keeps_the_rest() {
        // 雛形のコメントアウトされた行を置き換える
        let out = set_theme_in_text(DEFAULT_SETTINGS_TEMPLATE, ThemeKind::Light);
        assert!(out.contains("\ntheme: light\n"));
        assert!(!out.contains("#theme:"));
        assert!(out.contains("#editor:") && out.contains("# YUI user settings."));
        assert_eq!(
            parse_settings(&out, "s", &any).settings.theme,
            ThemeKind::Light
        );

        // 値の入っている行を置き換える。コメントと他の項目は残る
        let text = "# mine\ntheme: light\neditor:\n  font_size: 20\n";
        let out = set_theme_in_text(text, ThemeKind::Dark);
        assert_eq!(out, "# mine\ntheme: dark\neditor:\n  font_size: 20\n");

        // ない場合は末尾に足す（空でも、改行で終わらなくても）
        assert_eq!(set_theme_in_text("", ThemeKind::Light), "theme: light\n");
        assert_eq!(
            set_theme_in_text("editor:\n  font_size: 9", ThemeKind::Light),
            "editor:\n  font_size: 9\ntheme: light\n"
        );

        // 2 回続けても 1 行のまま
        let twice = set_theme_in_text(
            &set_theme_in_text("a: 1\n", ThemeKind::Light),
            ThemeKind::Dark,
        );
        assert_eq!(twice, "a: 1\ntheme: dark\n");
    }

    #[test]
    fn test_selection_highlight_is_read_and_defaults_to_glow() {
        assert_eq!(
            parse_settings("", "s", &any).settings.highlight,
            HighlightStyle::Glow
        );
        for (text, want) in [
            ("selection_highlight: halo\n", HighlightStyle::Halo),
            ("selection_highlight: Off\n", HighlightStyle::Off),
            ("selection_highlight: \" GLOW \"\n", HighlightStyle::Glow),
        ] {
            let l = parse_settings(text, "s", &any);
            assert!(l.warnings.is_empty(), "{text:?}");
            assert_eq!(l.settings.highlight, want, "{text:?}");
        }
        // 壊れた値は、警告して既定（グロー）。他の項目は使われる
        for text in ["selection_highlight: blur\n", "selection_highlight: 3\n"] {
            let l = parse_settings(&format!("{text}theme: light\n"), "s.yaml", &any);
            assert_eq!(l.settings.highlight, HighlightStyle::Glow, "{text:?}");
            assert_eq!(l.settings.theme, ThemeKind::Light, "{text:?}");
            assert_eq!(l.warnings.len(), 1, "{text:?}");
            assert!(l.warnings[0].contains("selection_highlight"), "{text:?}");
        }
    }

    #[test]
    fn test_editor_scrollbar_setting() {
        let any = |_: &str| true;
        assert_eq!(
            parse_settings("editor:\n  scrollbar: false\n", "s", &any)
                .settings
                .editor
                .scrollbar,
            Some(false)
        );
        assert_eq!(
            parse_settings("editor:\n  scrollbar: true\n", "s", &any)
                .settings
                .editor
                .scrollbar,
            Some(true)
        );
        // 書かれていなければ None（出す）。真偽値でなければ警告して None
        assert_eq!(
            parse_settings("editor:\n", "s", &any)
                .settings
                .editor
                .scrollbar,
            None
        );
        let l = parse_settings("editor:\n  scrollbar: maybe\n", "s.yaml", &any);
        assert_eq!(l.settings.editor.scrollbar, None);
        assert!(l.warnings[0].contains("editor.scrollbar"));
    }

    #[test]
    fn test_set_key_in_text_handles_several_keys() {
        // 雛形の、コメントアウトされた 2 つの行を、それぞれ置き換える
        let out = set_key_in_text(DEFAULT_SETTINGS_TEMPLATE, "selection_highlight", "halo");
        let out = set_key_in_text(&out, "theme", "light");
        assert!(out.contains("\nselection_highlight: halo\n"));
        assert!(out.contains("\ntheme: light\n"));
        assert!(!out.contains("#selection_highlight:") && !out.contains("#theme:"));
        let l = parse_settings(&out, "s", &any);
        assert!(l.warnings.is_empty());
        assert_eq!(l.settings.highlight, HighlightStyle::Halo);
        assert_eq!(l.settings.theme, ThemeKind::Light);

        // 名前が前方一致する別のキーは、書き換えない
        let out = set_key_in_text("theme_extra: 1\n", "theme", "dark");
        assert_eq!(out, "theme_extra: 1\ntheme: dark\n");
    }

    #[test]
    fn test_terminal_font_size_is_read_and_validated() {
        let l = parse_settings("terminal:\n  font_size: 16\n", "s", &any);
        assert_eq!(l.settings.terminal.font_size, Some(16.0));
        assert!(l.warnings.is_empty());
        assert_eq!(font_choice(&l.settings).terminal_size, 16.0);
        // editor の大きさとは別
        let l = parse_settings(
            "editor:\n  font_size: 20\nterminal:\n  font_size: 9\n",
            "s",
            &any,
        );
        let c = font_choice(&l.settings);
        assert_eq!((c.size, c.terminal_size), (20.0, 9.0));
        // 範囲外・型違い・形違いは、既定値に戻して警告する（ほかの項目は読む）
        for bad in ["2", "100", "big"] {
            let l = parse_settings(&format!("terminal:\n  font_size: {bad}\n"), "s", &any);
            assert_eq!(l.settings.terminal.font_size, None, "{bad}");
            assert_eq!(l.warnings.len(), 1, "{bad}");
            assert!(l.warnings[0].contains("terminal.font_size"));
        }
        let l = parse_settings("terminal: 5\neditor:\n  font_size: 15\n", "s", &any);
        assert!(l.warnings[0].contains("'terminal' must be a mapping"));
        assert_eq!(l.settings.editor.font_size, Some(15.0));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn test_plugins_enabled_is_rewritten_and_comments_are_kept() {
        let names = vec!["alpha".to_string(), "beta-2".to_string()];
        let text = "# my settings\neditor:\n  font_size: 15\nplugins:\n  # keep me\n  enabled: [old]\n  - old2\nui:\n  theme: dark\n";
        let out = set_plugins_enabled_in_text(text, &names);
        assert_eq!(
            out,
            "# my settings\neditor:\n  font_size: 15\nplugins:\n  enabled: [alpha, beta-2]\n  # keep me\nui:\n  theme: dark\n"
        );

        // `plugins:` が無いときは末尾に足す。空の一覧も書ける。
        let added = set_plugins_enabled_in_text("editor:\n  font_size: 15\n", &[]);
        assert_eq!(added, "editor:\n  font_size: 15\nplugins:\n  enabled: []\n");

        // 書き換えた結果は、そのまま読める
        let any = |_: &str| true;
        let loaded = parse_settings(&out, "s", &any);
        assert_eq!(loaded.settings.plugins_enabled, names);
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    }

    /// 書く先を指定して、ファイルに書かれた内容を読み返す（本物の設定には触れない）。
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn test_save_plugins_enabled_at_writes_only_the_plugins_entry() {
        let dir = std::env::temp_dir().join(format!("yui-settings-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.yaml");
        std::fs::write(
            &path,
            "# keep\neditor:\n  font_size: 15\nplugins:\n  enabled: [old]\n",
        )
        .unwrap();

        save_plugins_enabled_at(&path, &["hello-yui".to_string()]).expect("write");

        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            text,
            "# keep\neditor:\n  font_size: 15\nplugins:\n  enabled: [hello-yui]\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
