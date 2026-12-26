//! The parts a settings page is made of: list rows, choice cards, cards and field boxes.

use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, ElementId, IntoElement, RenderOnce, Role, SharedString, StyleRefinement, Window, div, prelude::*};

use crate::theme::{RADIUS_LG, RADIUS_MD};
use crate::{Icon, Tokens, ring, u};

type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A 30 px row of a list: an optional icon and a name. The selected one has the muted fill.
#[derive(IntoElement)]
pub struct ListRow { id: ElementId, label: SharedString, icon: Option<SharedString>, font: Option<SharedString>, selected: bool, on_click: Option<OnClick> }

impl ListRow {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self { id: id.into(), label: label.into(), icon: None, font: None, selected: false, on_click: None }
    }
    /// A name in `icons/` or a path.
    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self { self.icon = Some(icon.into()); self }
    /// Writes the name in a font of its own, for a list of fonts.
    pub fn font(mut self, family: impl Into<SharedString>) -> Self { self.font = Some(family.into()); self }
    pub fn selected(mut self, selected: bool) -> Self { self.selected = selected; self }
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self { self.on_click = Some(Rc::new(f)); self }
}

impl RenderOnce for ListRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let ring = vec![ring(t.ring.opacity(0.5), window.rem_size())];
        let on = self.selected;
        div().id(self.id).role(Role::ListBoxOption).aria_selected(on).aria_label(self.label.clone()).tab_index(0)
            .flex().flex_none().w_full().min_w_0().items_center().gap(u(7.)).h(u(30.)).px(u(8.)).rounded(u(RADIUS_MD))
            .text_size(u(13.)).line_height(u(18.)).cursor_pointer()
            .text_color(if on { t.foreground } else { t.muted_foreground })
            .map(|d| if on { d.bg(t.selected) } else { d.hover(|d| d.bg(t.selected.opacity(0.5))) })
            .focus_visible(move |d| d.shadow(ring))
            .children(self.icon.map(Icon::new))
            .child(div().flex_1().min_w_0().truncate().when_some(self.font, |d, f| d.font_family(f)).child(self.label))
            .when_some(self.on_click, |d, f| d.on_click(move |e, window, cx| f(e, window, cx)))
    }
}

/// One of a few choices shown as a card (a layout, a theme). The selected one has the muted fill.
#[derive(IntoElement)]
pub struct ChoiceCard { id: ElementId, label: SharedString, selected: bool, style: StyleRefinement, on_click: Option<OnClick>, children: Vec<AnyElement> }

impl ChoiceCard {
    /// `label` is its name for assistive tech; what it shows are its children.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self { id: id.into(), label: label.into(), selected: false, style: StyleRefinement::default(), on_click: None, children: vec![] }
    }
    pub fn selected(mut self, selected: bool) -> Self { self.selected = selected; self }
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self { self.on_click = Some(Rc::new(f)); self }
}

impl ParentElement for ChoiceCard {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) { self.children.extend(elements); }
}
impl Styled for ChoiceCard {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl RenderOnce for ChoiceCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let ring = vec![ring(t.ring.opacity(0.5), window.rem_size())];
        let on = self.selected;
        let mut root = div().flex().flex_col().gap(u(8.)).p(u(6.)).rounded(u(RADIUS_LG)).border_1().border_color(t.border).cursor_pointer();
        root.style().refine(&self.style);
        root.id(self.id).role(Role::ListBoxOption).aria_selected(on).aria_label(self.label).tab_index(0)
            .map(|d| if on { d.bg(t.selected) } else { d.hover(|d| d.bg(t.selected.opacity(0.5))) })
            .focus_visible(move |d| d.shadow(ring))
            .when_some(self.on_click, |d, f| d.on_click(move |e, window, cx| f(e, window, cx)))
            .children(self.children)
    }
}

/// A block of related rows: a line around it, 12 px corners.
#[derive(IntoElement)]
pub struct Card { style: StyleRefinement, children: Vec<AnyElement> }

impl Card {
    pub fn new() -> Self { Self { style: StyleRefinement::default(), children: vec![] } }
}
impl Default for Card {
    fn default() -> Self { Self::new() }
}
impl ParentElement for Card {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) { self.children.extend(elements); }
}
impl Styled for Card {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl RenderOnce for Card {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let mut root = div().flex().flex_col().rounded(u(RADIUS_LG)).border_1().border_color(t.border);
        root.style().refine(&self.style);
        root.children(self.children)
    }
}

/// The box a text input sits in: 30 px, filled, no line. The caret shows the focus.
#[derive(IntoElement)]
pub struct Field { style: StyleRefinement, children: Vec<AnyElement> }

impl Field {
    pub fn new() -> Self { Self { style: StyleRefinement::default(), children: vec![] } }
}
impl Default for Field {
    fn default() -> Self { Self::new() }
}
impl ParentElement for Field {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) { self.children.extend(elements); }
}
impl Styled for Field {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl RenderOnce for Field {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let mut root = div().flex().items_center().gap(u(7.)).h(u(30.)).px(u(8.)).rounded(u(RADIUS_MD))
            .bg(t.foreground.alpha(0.05)).text_size(u(13.)).line_height(u(18.)).text_color(t.foreground);
        root.style().refine(&self.style);
        root.children(self.children)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{open, press, tab};
    use gpui::TestAppContext;
    use std::cell::RefCell;

    #[gpui::test]
    fn tab_reaches_a_row_and_a_card_and_enter_picks_them(cx: &mut TestAppContext) {
        let picked = Rc::new(RefCell::new(vec![]));
        let seen = picked.clone();
        let cx = open(cx, move |_, _| {
            let (row, card) = (seen.clone(), seen.clone());
            div().flex().flex_col()
                .child(ListRow::new("row", "Look").on_click(move |_, _, _| row.borrow_mut().push("row")))
                .child(ChoiceCard::new("card", "Docked").on_click(move |_, _, _| card.borrow_mut().push("card")))
        });
        for _ in 0..2 {
            tab(cx);
            press(cx, "enter");
        }
        assert_eq!(*picked.borrow(), ["row", "card"]);
    }
}
