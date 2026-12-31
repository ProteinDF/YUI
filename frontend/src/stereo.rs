//! 立体視（左右並び: Side-by-Side）の画像・動画書き出しのための視点計算と画像合成。
//!
//! 1 つのカメラから注視点を保ったまま左右の視点（toe-in）を作り、
//! それぞれで描いた RGBA 画像を Full SBS または Half SBS で 1 枚に並べる。

use iced::widget::{row, text};
use iced::{Alignment, Element};

use crate::canvas::dialog_label_width;
use crate::i18n::{Lang, Msg, stereo_notice_label, tr};
use crate::viewport::camera::{TurnAxis, turn_camera};
use crate::viewport::offscreen::{linear_to_srgb, srgb_to_linear};
use yui_core::state::CameraState;

/// 左右の収束角（度）の候補
pub const ANGLE_PRESETS: [f32; 3] = [2.0, 4.0, 6.0];

/// 立体視で描く目
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Eye {
    Left,
    Right,
}

/// 分子図（`ViewportProgram`）へ渡す片目分の立体視設定
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EyeView {
    pub eye: Eye,
    pub angle_deg: f32,
    pub swap_eyes: bool,
}

/// 立体視の書き出し方式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StereoMode {
    /// 通常の単眼出力
    #[default]
    Off,
    /// 各目を横に 1/2 に縮めて並べる（出力幅は 1 眼と同じ幅を偶数に切り下げた値）
    HalfSbs,
    /// 各目をそのまま横に並べる（出力幅は 1 眼の 2 倍）
    FullSbs,
}

impl StereoMode {
    pub const ALL: [StereoMode; 3] = [StereoMode::Off, StereoMode::HalfSbs, StereoMode::FullSbs];

    pub fn label(self) -> &'static str {
        match self {
            StereoMode::Off => "Off",
            StereoMode::HalfSbs => "Half SBS",
            StereoMode::FullSbs => "Full SBS",
        }
    }
}

/// 立体視の書き出し設定
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StereoOptions {
    pub mode: StereoMode,
    /// 左右の視点の間の角度（度）
    pub angle_deg: f32,
    /// 左右を入れ替える（交差法や左右逆入力向け）
    pub swap_eyes: bool,
}

impl Default for StereoOptions {
    fn default() -> Self {
        Self {
            mode: StereoMode::Off,
            angle_deg: 4.0,
            swap_eyes: false,
        }
    }
}

/// ダイアログでの立体視設定の操作
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StereoAction {
    Mode(StereoMode),
    Angle(f32),
    SwapEyes(bool),
}

impl StereoOptions {
    /// ダイアログの操作を設定に反映する。候補にない角度は無視する。
    pub fn apply(&mut self, action: StereoAction) {
        match action {
            StereoAction::Mode(m) => self.mode = m,
            StereoAction::Angle(a) if ANGLE_PRESETS.contains(&a) => self.angle_deg = a,
            StereoAction::SwapEyes(s) => self.swap_eyes = s,
            _ => {}
        }
    }
}

/// ダイアログに並べる立体視設定の行。`Off` のときはモード選択の 1 行だけを返す。
pub fn view_stereo_rows<'a, Message: Clone + 'a>(
    options: StereoOptions,
    lang: Lang,
    chip: impl Fn(String, bool, Message) -> Element<'a, Message> + Copy,
    on_action: impl Fn(StereoAction) -> Message + Copy + 'a,
) -> Vec<Element<'a, Message>> {
    let label = |m: Msg| text(tr(lang, m)).size(12).width(dialog_label_width(lang));
    let mut mode_row = row![label(Msg::Stereo)]
        .spacing(6)
        .align_y(Alignment::Center);
    for m in StereoMode::ALL {
        let name = match m {
            StereoMode::Off => tr(lang, Msg::Off),
            StereoMode::HalfSbs | StereoMode::FullSbs => m.label(),
        };
        mode_row = mode_row.push(chip(
            name.to_string(),
            options.mode == m,
            on_action(StereoAction::Mode(m)),
        ));
    }
    let mut rows: Vec<Element<'a, Message>> = vec![mode_row.into()];
    if options.mode != StereoMode::Off {
        let mut angle_row = row![label(Msg::Angle)]
            .spacing(6)
            .align_y(Alignment::Center);
        for a in ANGLE_PRESETS {
            angle_row = angle_row.push(chip(
                format!("{a:.0}°"),
                options.angle_deg == a,
                on_action(StereoAction::Angle(a)),
            ));
        }
        rows.push(angle_row.into());
        rows.push(
            row![
                label(Msg::SwapEyes),
                chip(
                    tr(lang, Msg::EyesNormal).to_string(),
                    !options.swap_eyes,
                    on_action(StereoAction::SwapEyes(false)),
                ),
                chip(
                    tr(lang, Msg::EyesSwapped).to_string(),
                    options.swap_eyes,
                    on_action(StereoAction::SwapEyes(true)),
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
        );
    }
    rows
}

/// 注視点（`target`）を中心に、カメラのローカル上軸まわりに左右 ±`angle_deg / 2` 回した
/// 2 つの視点（左目、右目）を返す。
///
/// - 左目は画面の左（`-cross(forward, up)`）へ、右目は画面の右（`+cross(forward, up)`）へ動く。
/// - `target`・注視点までの距離・`fov` は変えない。
/// - `swap_eyes` が `true` のときは左右を入れ替えて返す。
pub fn eye_cameras(
    cam: &CameraState,
    angle_deg: f32,
    swap_eyes: bool,
) -> (CameraState, CameraState) {
    let mut left = cam.clone();
    let mut right = cam.clone();
    if angle_deg.is_finite() && angle_deg != 0.0 {
        let half_rad = (angle_deg * 0.5).to_radians();
        // `turn_camera(..., ScreenY, +angle)` は分子を反時計回りに回すため、カメラは左方向へ動く
        turn_camera(&mut left, TurnAxis::ScreenY, half_rad);
        turn_camera(&mut right, TurnAxis::ScreenY, -half_rad);
    }
    if swap_eyes {
        (right, left)
    } else {
        (left, right)
    }
}

/// ライブ立体視の各ペインで投影に使う縦横比の上書き値。
///
/// - `HalfSbs`: ウィンドウ全体の縦横比（`window_w / window_h`）。各半分はこの縦横比で投影し、半分の幅に縮めて描く。
/// - `FullSbs` / `Off`: `None`（各ペイン自身の縦横比のまま）。
/// - 幅・高さのいずれかが 0 以下、または有限でないときは `None`。
pub fn stereo_view_aspect(
    mode: StereoMode,
    window_w: f32,
    window_h: f32,
    pane_w: f32,
    pane_h: f32,
) -> Option<f32> {
    let valid = |w: f32, h: f32| w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0;
    if !valid(window_w, window_h) || !valid(pane_w, pane_h) {
        return None;
    }
    match mode {
        StereoMode::HalfSbs => {
            let aspect = window_w / window_h;
            (aspect.is_finite() && aspect > 0.0).then_some(aspect)
        }
        StereoMode::FullSbs | StereoMode::Off => None,
    }
}

/// ライブ Stereo View の画面上の通知を表示する時間（3 秒）
pub const STEREO_NOTICE_DURATION: std::time::Duration = std::time::Duration::from_secs(3);

/// ライブ Stereo View の設定（メモリ上のみ、既定 Half SBS / 4° / Normal）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StereoViewOptions {
    /// `HalfSbs` または `FullSbs` のみ
    pub mode: StereoMode,
    /// 左右の視点の間の角度（度）
    pub angle_deg: f32,
    /// 左右を入れ替える
    pub swap_eyes: bool,
}

impl Default for StereoViewOptions {
    fn default() -> Self {
        Self {
            mode: StereoMode::HalfSbs,
            angle_deg: 4.0,
            swap_eyes: false,
        }
    }
}

impl StereoViewOptions {
    /// 角度を `ANGLE_PRESETS` の範囲で 1 段階ずつ変える（端で止まる）
    pub fn step_angle(&mut self, delta: isize) {
        let cur = ANGLE_PRESETS
            .iter()
            .position(|&a| a == self.angle_deg)
            .unwrap_or(1);
        let next = cur
            .saturating_add_signed(delta)
            .min(ANGLE_PRESETS.len() - 1);
        self.angle_deg = ANGLE_PRESETS[next];
    }

    /// Swap eyes を切り替える
    pub fn toggle_swap_eyes(&mut self) {
        self.swap_eyes = !self.swap_eyes;
    }

    /// Half SBS と Full SBS を切り替える
    pub fn toggle_mode(&mut self) {
        self.mode = match self.mode {
            StereoMode::HalfSbs => StereoMode::FullSbs,
            StereoMode::FullSbs | StereoMode::Off => StereoMode::HalfSbs,
        };
    }

    /// 画面左下に一時表示する 1 行の案内文字列
    pub fn notice_text(&self, lang: Lang) -> String {
        stereo_notice_label(lang, self.mode.label(), self.angle_deg, self.swap_eyes)
    }

    /// 指定した目の `EyeView` を返す
    pub fn eye_view(&self, eye: Eye) -> EyeView {
        EyeView {
            eye,
            angle_deg: self.angle_deg,
            swap_eyes: self.swap_eyes,
        }
    }
}

/// Stereo View 中のキーボード操作
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StereoViewKey {
    Exit,
    AngleDecrease,
    AngleIncrease,
    SwapEyes,
    ToggleMode,
}

/// Stereo View 中のキー入力を対応する操作へ変換する（修飾キーが押されていないときだけ）
pub fn stereo_view_key_action(
    key: &iced::keyboard::Key,
    modifiers: iced::keyboard::Modifiers,
) -> Option<StereoViewKey> {
    use iced::keyboard::{Key, key::Named};
    if !modifiers.is_empty() {
        return None;
    }
    match key.as_ref() {
        Key::Named(Named::Escape) => Some(StereoViewKey::Exit),
        Key::Character("[") => Some(StereoViewKey::AngleDecrease),
        Key::Character("]") => Some(StereoViewKey::AngleIncrease),
        Key::Character("x") => Some(StereoViewKey::SwapEyes),
        Key::Character("m") => Some(StereoViewKey::ToggleMode),
        _ => None,
    }
}

/// 1 行ぶんの RGBA 列を横方向に 1/2 に縮めて `out` へ追記する（隣り合う 2 画素の線形光平均）。
/// 透明背景でも暗い縁が出ないよう、各画素の透明度で重み付けして平均する。
fn push_half_row(out: &mut Vec<u8>, row: &[u8], half_w: usize, lut: &[f32]) {
    for x in 0..half_w {
        let i0 = x * 8;
        let i1 = i0 + 4;
        let a0 = row[i0 + 3] as f32 / 255.0;
        let a1 = row[i1 + 3] as f32 / 255.0;
        let a_sum = a0 + a1;
        if a_sum == 0.0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            for c in 0..3 {
                let avg = (lut[row[i0 + c] as usize] * a0 + lut[row[i1 + c] as usize] * a1) / a_sum;
                out.push(linear_to_srgb(avg));
            }
            out.push(((a_sum * 0.5) * 255.0).round() as u8);
        }
    }
}

/// 左右の RGBA（各 `width` x `height`）を横に並べて 1 枚の RGBA 画像と大きさを返す。
///
/// - `FullSbs`: 幅 `2 * width` で左右をそのまま並べる。
/// - `HalfSbs`: 各目を横方向に 1/2（線形光での 2 画素平均）に縮め、幅 `width`（偶数に切り下げ）で並べる。
/// - 左右の入れ替えは `eye_cameras` 側で行い、本関数は渡された順（左、右）に並べる。
pub fn compose_sbs(
    left: &[u8],
    right: &[u8],
    width: u32,
    height: u32,
    mode: StereoMode,
) -> Result<(Vec<u8>, u32, u32), String> {
    if mode == StereoMode::Off {
        return Err("StereoMode::Off cannot be composed as side-by-side.".to_string());
    }
    if width == 0 || height == 0 {
        return Err(format!(
            "Invalid image size {width} x {height} for stereo composition."
        ));
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "Image size overflow.".to_string())?;
    if left.len() != expected || right.len() != expected {
        return Err(format!(
            "Expected {expected} RGBA bytes for {width}x{height}, got {} and {}.",
            left.len(),
            right.len()
        ));
    }

    let row_bytes = (width as usize) * 4;
    match mode {
        StereoMode::Off => unreachable!(),
        StereoMode::FullSbs => {
            let out_w = width
                .checked_mul(2)
                .ok_or_else(|| "Output width overflow.".to_string())?;
            let out_cap = expected
                .checked_mul(2)
                .ok_or_else(|| "Output buffer size overflow.".to_string())?;
            let mut out = Vec::with_capacity(out_cap);
            for y in 0..height as usize {
                let start = y * row_bytes;
                let end = start + row_bytes;
                out.extend_from_slice(&left[start..end]);
                out.extend_from_slice(&right[start..end]);
            }
            Ok((out, out_w, height))
        }
        StereoMode::HalfSbs => {
            let half_w = width / 2;
            if half_w == 0 {
                return Err(format!("Width {width} is too small for Half SBS."));
            }
            let out_w = half_w * 2;
            let lut: Vec<f32> = (0..=255u8).map(srgb_to_linear).collect();
            let mut out = Vec::with_capacity((out_w as usize) * (height as usize) * 4);
            for y in 0..height as usize {
                let start = y * row_bytes;
                let end = start + row_bytes;
                push_half_row(&mut out, &left[start..end], half_w as usize, &lut);
                push_half_row(&mut out, &right[start..end], half_w as usize, &lut);
            }
            Ok((out, out_w, height))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{vec3_add, vec3_cross, vec3_dot, vec3_length, vec3_normalize, vec3_sub};

    fn sample_camera() -> CameraState {
        let mut cam = CameraState {
            eye: [3.0, 4.0, 20.0],
            target: [1.0, -2.0, 0.5],
            up: [0.0, 1.0, 0.0],
            fov: 45.0,
        };
        let f = vec3_normalize(vec3_sub(cam.target, cam.eye));
        let r = vec3_normalize(vec3_cross(f, cam.up));
        cam.up = vec3_cross(r, f);
        cam
    }

    fn assert_close3(a: [f32; 3], b: [f32; 3]) {
        for k in 0..3 {
            assert!((a[k] - b[k]).abs() < 1e-4, "{a:?} != {b:?}");
        }
    }

    #[test]
    fn test_stereo_options_default_and_apply() {
        let mut o = StereoOptions::default();
        assert_eq!(o.mode, StereoMode::Off);
        assert_eq!(o.angle_deg, 4.0);
        assert!(!o.swap_eyes);

        o.apply(StereoAction::Mode(StereoMode::HalfSbs));
        o.apply(StereoAction::Angle(6.0));
        o.apply(StereoAction::SwapEyes(true));
        assert_eq!(o.mode, StereoMode::HalfSbs);
        assert_eq!(o.angle_deg, 6.0);
        assert!(o.swap_eyes);

        // 候補にない角度は無視する
        let before = o;
        for invalid in [0.0, 1.0, 3.5, -4.0, f32::NAN] {
            o.apply(StereoAction::Angle(invalid));
            assert_eq!(o, before);
        }
    }

    #[test]
    fn test_eye_cameras_symmetry_direction_distance_and_swap() {
        for cam in [
            CameraState::default(),
            sample_camera(),
            CameraState {
                eye: [0.0, 30.0, 0.0],
                target: [0.0, 0.0, 0.0],
                up: [0.0, 0.0, -1.0],
                fov: 35.0,
            },
        ] {
            let (l, r) = eye_cameras(&cam, 4.0, false);
            assert_eq!(l.target, cam.target);
            assert_eq!(r.target, cam.target);
            assert_eq!(l.fov, cam.fov);
            assert_eq!(r.fov, cam.fov);

            let dist = vec3_length(vec3_sub(cam.eye, cam.target));
            let dist_l = vec3_length(vec3_sub(l.eye, l.target));
            let dist_r = vec3_length(vec3_sub(r.eye, r.target));
            assert!((dist_l - dist).abs() < 1e-4);
            assert!((dist_r - dist).abs() < 1e-4);

            // 左右の eye が元の視線に対して鏡映対称（中点が元の視線上にあり、差が右方向と平行）
            let forward = vec3_normalize(vec3_sub(cam.target, cam.eye));
            let right_dir = vec3_normalize(vec3_cross(forward, cam.up));
            let mid = [
                0.5 * (l.eye[0] + r.eye[0]),
                0.5 * (l.eye[1] + r.eye[1]),
                0.5 * (l.eye[2] + r.eye[2]),
            ];
            let expected_mid = vec3_add(
                cam.target,
                crate::math::vec3_scale(vec3_sub(cam.eye, cam.target), 2.0_f32.to_radians().cos()),
            );
            assert_close3(mid, expected_mid);

            let diff = vec3_sub(r.eye, l.eye);
            // 右目は +right 方向、左目は -right 方向
            let r_dot = vec3_dot(vec3_sub(r.eye, cam.eye), right_dir);
            let l_dot = vec3_dot(vec3_sub(l.eye, cam.eye), right_dir);
            assert!(r_dot > 0.0, "right dot={r_dot}, cam={cam:?}, r={r:?}");
            assert!(l_dot < 0.0, "left dot={l_dot}, cam={cam:?}, l={l:?}");
            // 差ベクトルが right_dir に平行（他成分が 0）
            let proj = crate::math::vec3_scale(right_dir, vec3_dot(diff, right_dir));
            assert_close3(diff, proj);

            // swap_eyes で左右が入れ替わる
            let (sl, sr) = eye_cameras(&cam, 4.0, true);
            assert_eq!(sl, r);
            assert_eq!(sr, l);

            // angle_deg = 0 で左右とも元と同じ
            let (zl, zr) = eye_cameras(&cam, 0.0, false);
            assert_eq!(zl, cam);
            assert_eq!(zr, cam);
        }

        // 水平・up=[0,1,0] のカメラでは、orbit_camera(yaw = +half) が左目、(-half) が右目と一致する
        let base = CameraState::default();
        let (l, r) = eye_cameras(&base, 4.0, false);
        let half_rad = 2.0_f32.to_radians();
        let mut orbit_l = base.clone();
        let mut orbit_r = base;
        crate::viewport::camera::orbit_camera(&mut orbit_l, half_rad, 0.0);
        crate::viewport::camera::orbit_camera(&mut orbit_r, -half_rad, 0.0);
        assert_close3(l.eye, orbit_l.eye);
        assert_close3(r.eye, orbit_r.eye);
    }

    #[test]
    fn test_compose_sbs_full_half_linear_light_and_errors() {
        // FullSbs: 2w x h, 左半分が left, 右半分が right
        let left_2x2 = vec![
            10, 20, 30, 255, 40, 50, 60, 255, // row 0
            70, 80, 90, 255, 100, 110, 120, 255, // row 1
        ];
        let right_2x2 = vec![
            110, 120, 130, 255, 140, 150, 160, 255, // row 0
            170, 180, 190, 255, 200, 210, 220, 255, // row 1
        ];
        let (full, fw, fh) = compose_sbs(&left_2x2, &right_2x2, 2, 2, StereoMode::FullSbs).unwrap();
        assert_eq!((fw, fh), (4, 2));
        assert_eq!(&full[0..8], &left_2x2[0..8]);
        assert_eq!(&full[8..16], &right_2x2[0..8]);
        assert_eq!(&full[16..24], &left_2x2[8..16]);
        assert_eq!(&full[24..32], &right_2x2[8..16]);

        // HalfSbs: 線形光の平均（黒 0 と白 255 で 188）
        let left_bw = vec![0, 100, 200, 255, 255, 100, 200, 255];
        let right_bw = vec![255, 50, 100, 255, 0, 50, 100, 255];
        let (half, hw, hh) = compose_sbs(&left_bw, &right_bw, 2, 1, StereoMode::HalfSbs).unwrap();
        assert_eq!((hw, hh), (2, 1));
        assert_eq!(&half[0..4], &[188, 100, 200, 255]);
        assert_eq!(&half[4..8], &[188, 50, 100, 255]);

        // HalfSbs: 奇数幅 (5) は偶数 (4) に切り下げ
        let odd_l = vec![10u8; 5 * 2 * 4];
        let odd_r = vec![20u8; 5 * 2 * 4];
        let (odd_out, ow, oh) = compose_sbs(&odd_l, &odd_r, 5, 2, StereoMode::HalfSbs).unwrap();
        assert_eq!((ow, oh), (4, 2));
        assert_eq!(odd_out.len(), 4 * 2 * 4);

        // 透明背景のエッジ画素でも暗い縁が出ない
        let trans_l = vec![255, 0, 0, 255, 0, 0, 0, 0];
        let trans_r = vec![0, 0, 0, 0, 0, 0, 0, 0];
        let (trans_out, _, _) = compose_sbs(&trans_l, &trans_r, 2, 1, StereoMode::HalfSbs).unwrap();
        assert_eq!(&trans_out[0..4], &[255, 0, 0, 128]);
        assert_eq!(&trans_out[4..8], &[0, 0, 0, 0]);

        // エラー系: 長さ不一致、Off、サイズ 0、HalfSbs で幅 1
        assert!(compose_sbs(&left_2x2[..4], &right_2x2, 2, 2, StereoMode::FullSbs).is_err());
        assert!(compose_sbs(&left_2x2, &right_2x2[..4], 2, 2, StereoMode::FullSbs).is_err());
        assert!(compose_sbs(&left_2x2, &right_2x2, 2, 2, StereoMode::Off).is_err());
        assert!(compose_sbs(&[], &[], 0, 2, StereoMode::FullSbs).is_err());
        assert!(compose_sbs(&[0; 4], &[0; 4], 1, 1, StereoMode::HalfSbs).is_err());
    }

    #[test]
    fn test_stereo_view_aspect_modes_and_invalid_sizes() {
        let half = stereo_view_aspect(StereoMode::HalfSbs, 1920.0, 1080.0, 960.0, 1080.0);
        assert_eq!(half, Some(1920.0 / 1080.0));

        assert_eq!(
            stereo_view_aspect(StereoMode::FullSbs, 1920.0, 1080.0, 960.0, 1080.0),
            None
        );
        assert_eq!(
            stereo_view_aspect(StereoMode::Off, 1920.0, 1080.0, 1920.0, 1080.0),
            None
        );

        // 不正な大きさ（0 以下・有限でない値）はすべて None
        for bad in [
            0.0,
            -1.0,
            -100.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            assert_eq!(
                stereo_view_aspect(StereoMode::HalfSbs, bad, 1080.0, 960.0, 1080.0),
                None
            );
            assert_eq!(
                stereo_view_aspect(StereoMode::HalfSbs, 1920.0, bad, 960.0, 1080.0),
                None
            );
            assert_eq!(
                stereo_view_aspect(StereoMode::HalfSbs, 1920.0, 1080.0, bad, 1080.0),
                None
            );
            assert_eq!(
                stereo_view_aspect(StereoMode::HalfSbs, 1920.0, 1080.0, 960.0, bad),
                None
            );
        }
    }

    #[test]
    fn test_stereo_view_options_angle_swap_mode_and_notice() {
        let mut opts = StereoViewOptions::default();
        assert_eq!(opts.mode, StereoMode::HalfSbs);
        assert_eq!(opts.angle_deg, 4.0);
        assert!(!opts.swap_eyes);
        assert_eq!(
            opts.notice_text(Lang::En),
            "Half SBS  4°  Normal   Esc: exit  [ ]: angle  x: swap  m: mode"
        );
        assert_eq!(
            opts.notice_text(Lang::Ja),
            "Half SBS  4°  通常   Esc: 終了  [ ]: 角度  x: 左右の入れ替え  m: 方式"
        );

        // 角度: 4 -> 2 -> 2 (下端で止まる) -> 4 -> 6 -> 6 (上端で止まる)
        opts.step_angle(-1);
        assert_eq!(opts.angle_deg, 2.0);
        opts.step_angle(-1);
        assert_eq!(opts.angle_deg, 2.0);
        opts.step_angle(1);
        assert_eq!(opts.angle_deg, 4.0);
        opts.step_angle(1);
        assert_eq!(opts.angle_deg, 6.0);
        opts.step_angle(1);
        assert_eq!(opts.angle_deg, 6.0);

        opts.toggle_swap_eyes();
        assert!(opts.swap_eyes);
        opts.toggle_mode();
        assert_eq!(opts.mode, StereoMode::FullSbs);
        assert_eq!(
            opts.notice_text(Lang::En),
            "Full SBS  6°  Swapped   Esc: exit  [ ]: angle  x: swap  m: mode"
        );

        opts.toggle_mode();
        assert_eq!(opts.mode, StereoMode::HalfSbs);
        opts.toggle_swap_eyes();
        assert!(!opts.swap_eyes);
    }

    #[test]
    fn test_stereo_view_key_action_mapping_and_modifiers() {
        use iced::keyboard::{Key, Modifiers, key::Named};

        let none = Modifiers::empty();
        assert_eq!(
            stereo_view_key_action(&Key::Named(Named::Escape), none),
            Some(StereoViewKey::Exit)
        );
        assert_eq!(
            stereo_view_key_action(&Key::Character("[".into()), none),
            Some(StereoViewKey::AngleDecrease)
        );
        assert_eq!(
            stereo_view_key_action(&Key::Character("]".into()), none),
            Some(StereoViewKey::AngleIncrease)
        );
        assert_eq!(
            stereo_view_key_action(&Key::Character("x".into()), none),
            Some(StereoViewKey::SwapEyes)
        );
        assert_eq!(
            stereo_view_key_action(&Key::Character("m".into()), none),
            Some(StereoViewKey::ToggleMode)
        );
        assert_eq!(
            stereo_view_key_action(&Key::Character("a".into()), none),
            None
        );
        assert_eq!(
            stereo_view_key_action(&Key::Named(Named::Space), none),
            None
        );

        // 修飾キーが押されているときはすべて無視する
        for mods in [Modifiers::CTRL, Modifiers::SHIFT, Modifiers::ALT] {
            assert_eq!(
                stereo_view_key_action(&Key::Named(Named::Escape), mods),
                None
            );
            assert_eq!(
                stereo_view_key_action(&Key::Character("x".into()), mods),
                None
            );
            assert_eq!(
                stereo_view_key_action(&Key::Character("m".into()), mods),
                None
            );
            assert_eq!(
                stereo_view_key_action(&Key::Character("[".into()), mods),
                None
            );
            assert_eq!(
                stereo_view_key_action(&Key::Character("]".into()), mods),
                None
            );
        }
    }
}
