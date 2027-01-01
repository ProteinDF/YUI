//! 再生の操作のバー（architecture.md 8.10節）。分子図の下端に置く。

use iced::advanced::text::{self as advanced_text, Paragraph as _};
use iced::widget::text::Wrapping;
use iced::widget::{Space, button, column, responsive, row, slider, text};
use iced::{Alignment, Element, Length, Padding, Size};

use crate::i18n::{self, Lang, Msg, tr};
use crate::playback::{LoopMode, MAX_FPS, MIN_FPS, PlaybackAction};
use crate::ui_style::palette;

/// 操作のバーに表示するもの
pub struct PlaybackBarInput {
    /// フレームの総数
    pub total: usize,
    /// 今のフレーム（全モデル表示のときは `None`）
    pub current: Option<usize>,
    /// 今のフレームの名前（例: `model_3`、`step 30`）
    pub label: Option<String>,
    /// 今のフレームがないとき（全モデル表示）に、「All models」と出すか
    pub all_label: bool,
    pub playing: bool,
    pub fps: u32,
    pub loop_mode: LoopMode,
}

/// フレームが 2 つ以上あるときだけ、バーを出す。1 つ以下なら `None`。
pub fn view_playback_bar<'a, Message: Clone + 'a>(
    input: &PlaybackBarInput,
    lang: Lang,
    on_action: impl Fn(PlaybackAction) -> Message + Copy + 'a,
) -> Option<Element<'a, Message>> {
    if input.total < 2 {
        return None;
    }
    let frame_text = match (input.current, &input.label) {
        (Some(i), Some(label)) => format!("{label} ({}/{})", i + 1, input.total),
        (Some(i), None) => i18n::frame_position_label(lang, i + 1, input.total),
        _ if input.all_label => i18n::playback_all_models_label(lang, input.total),
        _ => i18n::frames_count_label(lang, input.total),
    };
    let (total, current, playing) = (input.total, input.current, input.playing);
    let (fps, loop_mode) = (input.fps, input.loop_mode);

    // 使える幅は、配置のときに分かるので、`responsive` で段の数を決める（高さは中身の分だけ）
    let bar = responsive(move |size| {
        let btn = |label: &'static str, action: PlaybackAction| {
            button(text(label).size(TEXT_SIZE).wrapping(Wrapping::None))
                .padding(Padding::from([2.0, BUTTON_PADDING]))
                .style(crate::ui_style::secondary_button)
                .on_press(on_action(action))
        };
        let play_msg = if playing { Msg::Pause } else { Msg::Play };
        let nav: [Element<'a, Message>; 5] = [
            btn("|◀", PlaybackAction::First).into(),
            btn("◀", PlaybackAction::Prev).into(),
            btn(tr(lang, play_msg), PlaybackAction::PlayPause).into(),
            btn("▶", PlaybackAction::Next).into(),
            btn("▶|", PlaybackAction::Last).into(),
        ];
        let frame_slider = slider(
            0..=(total - 1) as u32,
            current.unwrap_or(0) as u32,
            move |v| on_action(PlaybackAction::SetFrame(v as usize)),
        )
        .on_release(on_action(PlaybackAction::ScrubEnd))
        .width(Length::Fill);
        let frame_label = text(frame_text.clone())
            .size(TEXT_SIZE)
            .wrapping(Wrapping::None)
            .color(palette().text);
        let fps_slider = slider(MIN_FPS..=MAX_FPS, fps, move |v| {
            on_action(PlaybackAction::SetFps(v))
        })
        .width(Length::Fixed(FPS_SLIDER_WIDTH));
        let fps_label = text(format!("{fps} fps"))
            .size(TEXT_SIZE)
            .wrapping(Wrapping::None)
            .color(palette().text_secondary);
        let loop_button = button(
            text(i18n::loop_label(lang, loop_mode))
                .size(TEXT_SIZE)
                .wrapping(Wrapping::None),
        )
        .padding(Padding::from([2.0, BUTTON_PADDING]))
        .style(crate::ui_style::secondary_button)
        .on_press(on_action(PlaybackAction::SetLoopMode(loop_mode.next())));

        let widths = widths(lang, total, &frame_text);
        if size.width >= widths.one_row() {
            return row(nav)
                .push(frame_slider)
                .push(frame_label)
                .push(Space::new().width(Length::Fixed(GROUP_GAP)))
                .push(fps_slider)
                .push(fps_label)
                .push(loop_button)
                .spacing(SPACING)
                .align_y(Alignment::Center)
                .padding(Padding::from([4.0, BAR_PADDING]))
                .into();
        }
        let frames: Element<'a, Message> = if size.width >= widths.frame_row() {
            row(nav)
                .push(frame_slider)
                .push(frame_label)
                .spacing(SPACING)
                .align_y(Alignment::Center)
                .into()
        } else {
            // さらに狭ければ、スライダーを別の行にする
            column![
                row(nav).spacing(SPACING).align_y(Alignment::Center).wrap(),
                row![frame_slider, frame_label]
                    .spacing(SPACING)
                    .align_y(Alignment::Center),
            ]
            .spacing(4)
            .into()
        };
        let speed = row![fps_slider, fps_label, loop_button]
            .spacing(SPACING)
            .align_y(Alignment::Center)
            .wrap();
        column![frames, speed]
            .spacing(4)
            .padding(Padding::from([4.0, BAR_PADDING]))
            .into()
    })
    .height(Length::Shrink);

    Some(bar.into())
}

const TEXT_SIZE: f32 = 11.0;
const BUTTON_PADDING: f32 = 8.0;
const BAR_PADDING: f32 = 8.0;
const SPACING: f32 = 6.0;
const GROUP_GAP: f32 = 8.0;
const FPS_SLIDER_WIDTH: f32 = 80.0;
/// これより短くなるなら、段を分ける
const MIN_FRAME_SLIDER_WIDTH: f32 = 40.0;

/// 段の数を決めるのに使う、部品の幅
struct Widths {
    /// 移動と再生のボタン（間隔を含む）
    nav: f32,
    frame_label: f32,
    fps_label: f32,
    loop_button: f32,
}

impl Widths {
    /// ボタン、フレームのスライダー、フレームの表示を 1 行に並べる幅
    fn frame_row(&self) -> f32 {
        BAR_PADDING * 2.0 + self.nav + MIN_FRAME_SLIDER_WIDTH + self.frame_label + SPACING * 2.0
    }

    /// すべてを 1 行に並べる幅
    fn one_row(&self) -> f32 {
        self.frame_row()
            + GROUP_GAP
            + FPS_SLIDER_WIDTH
            + self.fps_label
            + self.loop_button
            + SPACING * 4.0
    }
}

/// 部品の幅。再生中に段の数が行き来しないように、文字が変わる部品は、いちばん広い場合で測る
fn widths(lang: Lang, total: usize, frame_text: &str) -> Widths {
    let button = |label: &str| text_width(label) + BUTTON_PADDING * 2.0;
    let play = button(tr(lang, Msg::Play)).max(button(tr(lang, Msg::Pause)));
    let arrows: f32 = ["|◀", "◀", "▶", "▶|"].into_iter().map(button).sum();
    let nav = arrows + play + SPACING * 4.0;
    let loop_button = [LoopMode::Once, LoopMode::Repeat, LoopMode::PingPong]
        .into_iter()
        .map(|mode| button(&i18n::loop_label(lang, mode)))
        .fold(0.0, f32::max);
    Widths {
        nav,
        frame_label: text_width(&widest_frame_text(frame_text, total)),
        fps_label: text_width(&format!("{MAX_FPS} fps")),
        loop_button,
    }
}

/// フレームの表示の数字を、総数の桁数まで 0 で広げたもの（番号が進んでも、幅が変わらないように）
fn widest_frame_text(frame_text: &str, total: usize) -> String {
    let digits = total.to_string().len();
    let mut out = String::new();
    let mut run = 0;
    for c in frame_text.chars() {
        if c.is_ascii_digit() {
            run += 1;
            out.push('0');
            continue;
        }
        if run > 0 {
            out.extend(std::iter::repeat_n('0', digits.saturating_sub(run)));
            run = 0;
        }
        out.push(c);
    }
    if run > 0 {
        out.extend(std::iter::repeat_n('0', digits.saturating_sub(run)));
    }
    out
}

/// 画面と同じフォントで、1 行に書いたときの幅
fn text_width(content: &str) -> f32 {
    type Paragraph = <iced::Renderer as advanced_text::Renderer>::Paragraph;
    Paragraph::with_text(advanced_text::Text {
        content,
        bounds: Size::INFINITE,
        size: TEXT_SIZE.into(),
        line_height: advanced_text::LineHeight::default(),
        font: iced::Font::with_name(crate::fonts::UI_FONT_NAME),
        align_x: advanced_text::Alignment::Default,
        align_y: iced::alignment::Vertical::Top,
        shaping: advanced_text::Shaping::default(),
        wrapping: Wrapping::None,
    })
    .min_width()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(total: usize) -> PlaybackBarInput {
        PlaybackBarInput {
            total,
            current: Some(0),
            label: Some("model_1".to_string()),
            all_label: true,
            playing: false,
            fps: 5,
            loop_mode: LoopMode::Repeat,
        }
    }

    #[test]
    fn test_bar_is_shown_only_with_two_or_more_frames() {
        for lang in [Lang::En, Lang::Ja] {
            assert!(view_playback_bar::<PlaybackAction>(&input(0), lang, |a| a).is_none());
            assert!(view_playback_bar::<PlaybackAction>(&input(1), lang, |a| a).is_none());
            assert!(view_playback_bar::<PlaybackAction>(&input(2), lang, |a| a).is_some());
            assert!(view_playback_bar::<PlaybackAction>(&input(20), lang, |a| a).is_some());
        }
    }

    #[test]
    fn test_the_frame_text_is_measured_with_the_widest_numbers() {
        assert_eq!(widest_frame_text("model_1 (1/20)", 20), "model_00 (00/00)");
        assert_eq!(widest_frame_text("step 30000", 5), "step 00000");
    }

    #[test]
    fn test_bar_builds_in_every_state() {
        for (current, label, playing) in [
            (None, None, false),
            (Some(19), Some("model_20".to_string()), true),
            (Some(3), None, false),
        ] {
            let mut i = input(20);
            i.current = current;
            i.label = label;
            i.playing = playing;
            assert!(view_playback_bar::<PlaybackAction>(&i, Lang::En, |a| a).is_some());
        }
    }
}
