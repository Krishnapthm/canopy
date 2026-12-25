//! The panes of a place, by number: a row of chips that names them (in a bar) or only counts them
//! (in a small island over the canvas).

use std::rc::Rc;

use gpui::{App, IntoElement, RenderOnce, SharedString, Window, div, prelude::*, svg};

use crate::status::{ARC, RING};
use crate::{Status, Tokens, Tooltip, u};

/// One pane in the list. `current` is the one on screen or selected.
#[derive(Clone, Debug)]
pub struct PaneChip { pub number: usize, pub name: SharedString, pub status: Status, pub current: bool }

type OnPick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Which chips show their name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipNames { All, Current, None }

/// The list. Nothing in it moves: a working pane's ring is drawn still, so an idle window stays idle.
#[derive(IntoElement)]
pub struct PaneList { chips: Vec<PaneChip>, compact: bool, names: ChipNames, on_pick: Option<OnPick> }

impl PaneList {
    pub fn new(chips: Vec<PaneChip>) -> Self { Self { chips, compact: false, names: ChipNames::All, on_pick: None } }
    /// Numbers only, with the state as a mark on the chip: the island form.
    pub fn compact(mut self, compact: bool) -> Self { self.compact = compact; self }
    pub fn names(mut self, names: ChipNames) -> Self { self.names = names; self }
    /// Called with the pressed chip's index.
    pub fn on_pick(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self { self.on_pick = Some(Rc::new(f)); self }
}

impl RenderOnce for PaneList {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let (compact, names, on_pick) = (self.compact, self.names, self.on_pick);
        div().id("pane-list").flex().items_center().min_w_0().overflow_x_scroll().when(!compact, |d| d.gap(u(2.)))
            .text_size(u(13.)).line_height(u(18.)).whitespace_nowrap()
            .children(self.chips.into_iter().enumerate().map(|(i, chip)| {
                let named = match names { ChipNames::All => true, ChipNames::Current => chip.current, ChipNames::None => false };
                let (hover, on) = (t.accent, chip.current);
                let spoken: SharedString = format!("Pane {}, {}", chip.number, chip.name).into();
                let number = div().flex_none().when(!compact, |d| d.text_color(t.faint)).child(chip.number.to_string());
                let dot = |size: f32| div().flex_none().size(u(size)).rounded_full();
                let ring = |size: f32| div().relative().flex_none().size(u(size))
                    .child(svg().data(RING).absolute().size(u(size)).text_color(t.foreground.alpha(0.25)))
                    .child(svg().data(ARC).absolute().size(u(size)).text_color(t.foreground));
                let mark = match (compact, chip.status) {
                    (false, Status::Idle) => Some(dot(6.).bg(t.foreground.alpha(0.25)).into_any_element()),
                    (false, Status::Working) => Some(ring(10.).into_any_element()),
                    (false, Status::NeedsUser) => Some(dot(6.).bg(t.warning).into_any_element()),
                    (true, Status::Idle) => None,
                    // A bar under the number, and a dot at the top corner.
                    (true, Status::Working) => Some(div().absolute().bottom(u(2.)).left_0().right_0().flex().justify_center()
                        .child(div().w(u(10.)).h(u(2.)).rounded_full().bg(t.foreground)).into_any_element()),
                    (true, Status::NeedsUser) => Some(dot(6.).bg(t.warning).absolute().top(u(2.)).right(u(1.)).into_any_element()),
                };
                div().id(("pane-chip", i)).role(gpui::Role::Button).aria_label(spoken.clone())
                    .relative().flex().flex_none().items_center().cursor_pointer()
                    .map(|d| if compact {
                        d.h(u(28.)).justify_center().rounded(u(9.)).gap(u(6.))
                            .map(|d| if names == ChipNames::None { d.min_w(u(22.)).px(u(3.)) } else if named { d.min_w(u(28.)).px(u(10.)) } else { d.min_w(u(28.)).px(u(3.)) })
                    } else {
                        d.h(u(24.)).px(u(8.)).gap(u(6.)).rounded(u(7.))
                    })
                    .text_color(if on { t.foreground } else { t.muted_foreground })
                    .when(on, |d| d.bg(t.selected)).when(!on, |d| d.hover(|d| d.bg(hover)))
                    // A chip that hides its name says it under the pointer.
                    .when(!named, |d| d.tooltip(move |_, cx| cx.new(|_| Tooltip(spoken.clone())).into()))
                    .child(number)
                    .children(mark)
                    .when(named, |d| d.child(chip.name))
                    .when_some(on_pick.clone(), |d, f| d.on_click(move |_, window, cx| f(i, window, cx)))
            }))
    }
}
