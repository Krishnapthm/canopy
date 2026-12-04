//! A compact outline of a document's headings for a reading gutter: one short
//! bar per heading, the section in view accented, and a hover list of every
//! title to jump to.

use std::rc::Rc;

use gpui::{
    Anchor, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};
use instant::Duration;

use crate::{HoverCard, h_flex, theme::ActiveTheme as _, v_flex};

/// One heading of a [`HeadingOutline`]. `anchor` is the caller's own position
/// for it (a source offset, a row), handed back when the heading is picked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineHeading {
    /// 1 for a top-level heading. Levels 1 and 2 are sections; 3 and deeper
    /// are subheadings, drawn shorter and indented.
    pub level: u8,
    pub title: SharedString,
    pub anchor: usize,
}

type SelectHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// A vertical stack of short bars, one per heading. The active heading's bar
/// is accent colored and longer. Hovering the stack lists every heading as
/// `- title`; clicking a bar or a title calls [`Self::on_select`] with its
/// anchor. Draws nothing for an empty list.
#[derive(IntoElement)]
pub struct HeadingOutline {
    id: ElementId,
    headings: Rc<[OutlineHeading]>,
    active: Option<usize>,
    on_select: Option<SelectHandler>,
}

impl HeadingOutline {
    pub fn new(id: impl Into<ElementId>, headings: impl Into<Rc<[OutlineHeading]>>) -> Self {
        Self {
            id: id.into(),
            headings: headings.into(),
            active: None,
            on_select: None,
        }
    }

    /// The index into the headings of the one in view.
    pub fn active(mut self, active: Option<usize>) -> Self {
        self.active = active;
        self
    }

    /// Called with the picked heading's anchor.
    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

fn is_subheading(level: u8) -> bool {
    level > 2
}

impl RenderOnce for HeadingOutline {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let colors = theme.tokens.colors;
        let radius = theme.tokens.radius.md;
        let (headings, active, on_select) = (self.headings, self.active, self.on_select);
        if headings.is_empty() {
            return div().into_any_element();
        }
        let pick = move |anchor: usize| {
            let on_select = on_select.clone();
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                if let Some(on_select) = &on_select {
                    on_select(anchor, window, cx);
                }
            }
        };
        let bars = v_flex()
            .id("bars")
            .py(px(4.))
            .pr(px(6.))
            .children(headings.iter().enumerate().map(|(ix, heading)| {
                let on = active == Some(ix);
                let sub = is_subheading(heading.level);
                let length = if sub { 8. } else { 12. } + if on { 6. } else { 0. };
                // The row is the click target: a 2px bar alone is too thin to hit.
                div()
                    .id(ix)
                    .h(px(8.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .on_click(pick(heading.anchor))
                    .child(
                        div()
                            .ml(px(if sub { 4. } else { 0. }))
                            .w(px(length))
                            .h(px(2.))
                            .rounded_full()
                            .bg(if on {
                                colors.primary
                            } else {
                                colors.muted_foreground.opacity(0.45)
                            }),
                    )
            }));
        let list = headings.clone();
        HoverCard::new(self.id)
            .anchor(Anchor::LeftCenter)
            .open_delay(Duration::from_millis(150))
            .trigger(bars)
            .content(move |_, _, _| {
                v_flex()
                    .id("headings")
                    .w(px(260.))
                    .max_h(px(360.))
                    .overflow_y_scroll()
                    .p(px(4.))
                    .rounded(radius)
                    .border_1()
                    .border_color(colors.border)
                    .bg(colors.secondary)
                    .text_size(px(12.))
                    .children(list.iter().enumerate().map(|(ix, heading)| {
                        let on = active == Some(ix);
                        let indent = 12. * f32::from(heading.level.saturating_sub(2).min(3));
                        h_flex()
                            .id(ix)
                            .gap(px(6.))
                            .pl(px(8. + indent))
                            .pr(px(8.))
                            .py(px(4.))
                            .rounded(radius)
                            .cursor_pointer()
                            .text_color(if on { colors.primary } else { colors.secondary_foreground })
                            .hover(|row| row.bg(colors.accent))
                            .on_click(pick(heading.anchor))
                            .child(div().flex_none().text_color(colors.muted_foreground).child("-"))
                            .child(div().min_w_0().flex_1().truncate().child(heading.title.clone()))
                            .when(on, |row| row.bg(colors.accent))
                    }))
            })
            .into_any_element()
    }
}
