//! ログビューワーの `scrollable` を包み、自動スクロール追従とスクロール位置の固定・復元を行うウィジェット。

use iced::advanced::widget::operation::Scrollable;
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Id, Operation};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer};
use iced::widget::scrollable::{AbsoluteOffset, RelativeOffset};
use iced::{Element, Event, Length, Rectangle, Size, Vector};

/// `layout()` の直後に子の `scrollable` へ適用する操作
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum FollowAction {
    /// 末尾（`y = 1.0`）へ追従する
    SnapToEnd,
    /// 指定した上端からのオフセット（ピクセル）へ位置を固定または復元する
    ScrollTo(f32),
    /// 何もしない
    Keep,
}

/// 前回の `follow`（新規作成・作り直し直後は `None`）と今回の `follow` から、
/// `scrollable` に行う操作を決める純粋関数。
pub(crate) fn decide_follow_action(
    prev_follow: Option<bool>,
    follow: bool,
    current_translation_y: f32,
    saved_offset_y: f32,
) -> FollowAction {
    match (prev_follow, follow) {
        (_, true) => FollowAction::SnapToEnd,
        (Some(true), false) => FollowAction::ScrollTo(current_translation_y),
        (None, false) => FollowAction::ScrollTo(saved_offset_y),
        (Some(false), false) => FollowAction::Keep,
    }
}

/// 読んでいる行（画面の上端にある行）の記録
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Anchor {
    /// 行の通し番号（消えた行も数えるので、行が消えても変わらない）
    pub seq: u64,
    /// 行の上端から画面の上端までの距離（ピクセル）
    pub offset_in_row: f32,
    /// 記録したときまでに消えていた行数
    pub dropped: u64,
    /// 最後に見たスクロール位置（利用者が動かしたかの判定に使う）
    pub translation_y: f32,
}

/// アンカーの行を画面の同じ場所に置くスクロール位置。行が消えていたら先頭、フィルタで隠れていたら None
pub(crate) fn anchored_offset(
    anchor: &Anchor,
    rows: &[u64],
    tops: &[f32],
    dropped: u64,
) -> Option<f32> {
    if anchor.seq < dropped {
        return Some(0.0);
    }
    match rows.binary_search(&anchor.seq) {
        Ok(i) => tops.get(i).map(|top| (top + anchor.offset_in_row).max(0.0)),
        Err(_) => None,
    }
}

/// 画面の上端にある行を選ぶ
pub(crate) fn anchor_at(
    translation_y: f32,
    rows: &[u64],
    tops: &[f32],
    dropped: u64,
) -> Option<Anchor> {
    if rows.is_empty() || rows.len() != tops.len() {
        return None;
    }
    let count = tops.partition_point(|&top| top <= translation_y);
    let i = if count == 0 { 0 } else { count - 1 };
    Some(Anchor {
        seq: rows[i],
        offset_in_row: translation_y - tops[i],
        dropped,
        translation_y,
    })
}

/// 各行の上端の位置（スクロールしていない状態で、表示領域の上端を 0 とする）
fn row_tops(layout: Layout<'_>) -> Vec<f32> {
    let Some(container) = layout.children().next() else {
        return Vec::new();
    };
    let Some(column) = container.children().next() else {
        return Vec::new();
    };
    let base = layout.bounds().y;
    column.children().map(|row| row.bounds().y - base).collect()
}

#[derive(Debug, Default)]
struct State {
    prev_follow: Option<bool>,
}

struct FollowOperation {
    prev_follow: Option<bool>,
    follow: bool,
    saved_offset_y: f32,
    target: Option<f32>,
}

impl Operation for FollowOperation {
    fn traverse(&mut self, _operate: &mut dyn FnMut(&mut dyn Operation)) {}

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        _bounds: Rectangle,
        _content_bounds: Rectangle,
        translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        if let Some(y) = self.target {
            state.scroll_to(AbsoluteOffset {
                x: None,
                y: Some(y),
            });
            return;
        }
        match decide_follow_action(
            self.prev_follow,
            self.follow,
            translation.y,
            self.saved_offset_y,
        ) {
            FollowAction::SnapToEnd => {
                state.snap_to(RelativeOffset {
                    x: None,
                    y: Some(1.0),
                });
            }
            FollowAction::ScrollTo(y) => {
                state.scroll_to(AbsoluteOffset {
                    x: None,
                    y: Some(y),
                });
            }
            FollowAction::Keep => {}
        }
    }
}

/// 位置を読むだけの操作
struct ReadTranslation {
    y: Option<f32>,
}

impl Operation for ReadTranslation {
    fn traverse(&mut self, _operate: &mut dyn FnMut(&mut dyn Operation)) {}

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        _bounds: Rectangle,
        _content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        self.y = Some(translation.y);
    }
}

/// `scrollable` だけを子に持ち、`layout()` 後にスクロール追従・固定・復元を行う薄いラッパー
pub(crate) struct LogFollow<'a, Message, Theme = iced::Theme, Renderer = iced::Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    follow: bool,
    saved_offset_y: f32,
    rows: Vec<u64>,
    dropped: u64,
    anchor: &'a std::cell::Cell<Option<Anchor>>,
}

impl<'a, Message, Theme, Renderer> LogFollow<'a, Message, Theme, Renderer> {
    pub(crate) fn new(
        content: impl Into<Element<'a, Message, Theme, Renderer>>,
        follow: bool,
        saved_offset_y: f32,
        rows: Vec<u64>,
        dropped: u64,
        anchor: &'a std::cell::Cell<Option<Anchor>>,
    ) -> Self {
        Self {
            content: content.into(),
            follow,
            saved_offset_y,
            rows,
            dropped,
            anchor,
        }
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for LogFollow<'_, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_mut::<State>();
        let prev_follow = state.prev_follow;
        state.prev_follow = Some(self.follow);

        let tree = &mut tree.children[0];
        let widget = self.content.as_widget_mut();
        let node = widget.layout(tree, renderer, limits);

        let child_layout = Layout::new(&node);
        let tops = row_tops(child_layout);
        let target = if !self.follow
            && prev_follow != Some(true)
            && let Some(anchor) = self.anchor.get()
            && self.rows.len() == tops.len()
            && (prev_follow.is_none() || anchor.dropped != self.dropped)
        {
            anchored_offset(&anchor, &self.rows, &tops, self.dropped)
        } else {
            None
        };
        let mut op = FollowOperation {
            prev_follow,
            follow: self.follow,
            saved_offset_y: self.saved_offset_y,
            target,
        };
        widget.operate(tree, child_layout, renderer, &mut op);

        if self.follow {
            self.anchor.set(None);
        } else {
            let mut read = ReadTranslation { y: None };
            widget.operate(tree, child_layout, renderer, &mut read);
            if let Some(t) = read.y {
                let anchor = self.anchor.get();
                if target.is_some()
                    && let Some(anchor) = anchor
                    && anchor.seq >= self.dropped
                {
                    // seq と offset_in_row はそのままにする（計算し直すと丸めの誤差がたまるため）
                    self.anchor.set(Some(Anchor {
                        dropped: self.dropped,
                        translation_y: t,
                        ..anchor
                    }));
                } else if (anchor.is_none()
                    || anchor.is_some_and(|a| a.dropped != self.dropped)
                    || prev_follow == Some(true))
                    && let Some(new_anchor) = anchor_at(t, &self.rows, &tops, self.dropped)
                {
                    self.anchor.set(Some(new_anchor));
                }
            }
        }

        node
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let tree = &mut tree.children[0];
        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let tree = &mut tree.children[0];
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
        if !self.follow {
            let mut read = ReadTranslation { y: None };
            self.content
                .as_widget_mut()
                .operate(tree, layout, renderer, &mut read);
            if let Some(t) = read.y
                && (self.anchor.get().is_none()
                    || self
                        .anchor
                        .get()
                        .is_some_and(|a| (a.translation_y - t).abs() > 0.01))
                && let Some(new_anchor) = anchor_at(t, &self.rows, &row_tops(layout), self.dropped)
            {
                self.anchor.set(Some(new_anchor));
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let tree = &tree.children[0];
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let tree = &tree.children[0];
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let tree = &mut tree.children[0];
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}

impl<'a, Message, Theme, Renderer> From<LogFollow<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(follow: LogFollow<'a, Message, Theme, Renderer>) -> Self {
        Element::new(follow)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decide_follow_action_cases() {
        // follow が true なら、前回の状態に関わらず毎回末尾へ snap する
        assert_eq!(
            decide_follow_action(None, true, 120.0, 340.0),
            FollowAction::SnapToEnd
        );
        assert_eq!(
            decide_follow_action(Some(true), true, 120.0, 340.0),
            FollowAction::SnapToEnd
        );
        assert_eq!(
            decide_follow_action(Some(false), true, 120.0, 340.0),
            FollowAction::SnapToEnd
        );

        // follow が false で前回の layout が true なら、現在の translation.y に位置を固定する
        assert_eq!(
            decide_follow_action(Some(true), false, 120.0, 340.0),
            FollowAction::ScrollTo(120.0)
        );

        // follow が false で新規（タブ移動や再表示による作り直し直後）なら、保存済みの offset を復元する
        assert_eq!(
            decide_follow_action(None, false, 0.0, 340.0),
            FollowAction::ScrollTo(340.0)
        );

        // follow が false のまま継続しているときは何もしない
        assert_eq!(
            decide_follow_action(Some(false), false, 120.0, 340.0),
            FollowAction::Keep
        );
    }

    #[test]
    fn test_anchored_offset() {
        let anchor = Anchor {
            seq: 12,
            offset_in_row: 5.0,
            dropped: 0,
            translation_y: 0.0,
        };
        // 行が残る: top + offset_in_row
        assert_eq!(
            anchored_offset(&anchor, &[10, 12, 13], &[0.0, 20.0, 40.0], 0),
            Some(25.0)
        );
        // 行が消えた: 先頭
        assert_eq!(
            anchored_offset(&anchor, &[10, 12], &[0.0, 20.0], 13),
            Some(0.0)
        );
        // フィルタで隠れた: None
        assert_eq!(anchored_offset(&anchor, &[10, 13], &[0.0, 20.0], 0), None);
    }

    #[test]
    fn test_anchor_at() {
        // 行の途中
        assert_eq!(
            anchor_at(25.0, &[10, 12, 13], &[0.0, 20.0, 40.0], 0),
            Some(Anchor {
                seq: 12,
                offset_in_row: 5.0,
                dropped: 0,
                translation_y: 25.0,
            })
        );
        // 最初の行より上
        assert_eq!(
            anchor_at(-5.0, &[10, 12], &[0.0, 20.0], 0).map(|a| a.seq),
            Some(10)
        );
        // 空
        assert_eq!(anchor_at(0.0, &[], &[], 0), None);
    }
}
