//! The panes of a place, by number: a row of chips that names them (in a bar) or only counts them
//! (in a small island over the canvas).

use std::rc::Rc;

use gpui::{AnyView, App, IntoElement, RenderOnce, SharedString, Window, div, prelude::*, svg};

use crate::status::{ARC, RING};
use crate::surface::OnSurface as _;
use crate::{Logo, NumberBadge, Status, Tokens, Tooltip, u};

/// One pane in the list. `current` is the one on screen or selected.
#[derive(Clone, Debug)]
pub struct PaneChip { pub number: usize, pub name: SharedString, pub status: Status, pub current: bool }

type OnPick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Which chips show their name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipNames { All, Current, None }

/// The list. Nothing in it moves by itself: a working pane's mark is drawn still, so an idle window
/// stays idle. A compact list takes a view that draws the mark instead, to make it pulse.
#[derive(IntoElement)]
pub struct PaneList { chips: Vec<PaneChip>, compact: bool, names: ChipNames, on_pick: Option<OnPick>, working: Option<AnyView> }

impl PaneList {
    pub fn new(chips: Vec<PaneChip>) -> Self { Self { chips, compact: false, names: ChipNames::All, on_pick: None, working: None } }
    /// Numbers only, with the state as a mark on the chip: the island form.
    pub fn compact(mut self, compact: bool) -> Self { self.compact = compact; self }
    pub fn names(mut self, names: ChipNames) -> Self { self.names = names; self }
    /// Drawn under a working pane's number in a compact list, in place of the still line.
    pub fn working(mut self, mark: impl Into<AnyView>) -> Self { self.working = Some(mark.into()); self }
    /// Called with the pressed chip's index.
    pub fn on_pick(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self { self.on_pick = Some(Rc::new(f)); self }
}

impl RenderOnce for PaneList {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let (compact, names, on_pick, working) = (self.compact, self.names, self.on_pick, self.working);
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
                        .map(|d| match &working {
                            Some(mark) => d.child(mark.clone()),
                            None => d.child(div().w(u(10.)).h(u(2.)).rounded_full().bg(t.foreground)),
                        }).into_any_element()),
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

/// One card of the switcher.
#[derive(Clone, Debug)]
pub struct PaneCard { pub number: usize, pub name: SharedString, pub icon: Logo, pub current: bool }

/// The panes as cards in a box over the work, for switching by keyboard. The caller places it and
/// moves `current`; a press picks. Cards give up width together when the room is narrow.
#[derive(IntoElement)]
pub struct PaneSwitcher { cards: Vec<PaneCard>, radius: f32, on_pick: Option<OnPick> }

impl PaneSwitcher {
    pub fn new(cards: Vec<PaneCard>) -> Self { Self { cards, radius: 18., on_pick: None } }
    pub fn radius(mut self, radius: f32) -> Self { self.radius = radius; self }
    /// Called with the pressed card's index.
    pub fn on_pick(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self { self.on_pick = Some(Rc::new(f)); self }
}

impl RenderOnce for PaneSwitcher {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let rem = window.rem_size();
        let on_pick = self.on_pick;
        div().id("pane-switcher").flex().max_w_full().gap(u(6.)).p(u(10.)).overflow_hidden().occlude()
            .surface(&t.surfaces.raised, rem).border_1().border_color(t.border).rounded(u(self.radius))
            .text_size(u(13.)).line_height(u(18.)).whitespace_nowrap()
            .children(self.cards.into_iter().enumerate().map(|(i, card)| {
                let spoken: SharedString = format!("Pane {}, {}", card.number, card.name).into();
                div().id(("pane-card", i)).role(gpui::Role::Button).aria_label(spoken)
                    .relative().flex().flex_col().items_center().justify_center().gap(u(10.))
                    .w(u(118.)).min_w_0().h(u(98.)).px(u(8.)).rounded(u(12.)).cursor_pointer()
                    .text_color(if card.current { t.foreground } else { t.muted_foreground })
                    .when(card.current, |d| d.bg(t.selected)).when(!card.current, |d| d.hover(|d| d.bg(t.accent)))
                    .child(div().absolute().left(u(8.)).top(u(8.)).child(NumberBadge::new(card.number).selected(card.current)))
                    .child(card.icon.size(24.))
                    .child(div().max_w_full().truncate().child(card.name))
                    .when_some(on_pick.clone(), |d, f| d.on_click(move |_, window, cx| f(i, window, cx)))
            }))
    }
}
