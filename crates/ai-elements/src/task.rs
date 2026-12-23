//! AI Elements' `Task`: a foldable list of the steps an agent took, open unless told otherwise.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, IntoElement, RenderOnce, SharedString, Window, div, prelude::*};

use crate::collapsible::{OnToggle, disclosure, line_trigger, reveal};
use crate::theme::RADIUS_MD;
use crate::{Icon, Tokens, u};

/// The trigger (search icon, title, chevron) and, indented behind a rule, its items.
#[derive(IntoElement)]
pub struct Task { id: ElementId, title: SharedString, open: Option<bool>, default_open: bool, on_toggle: Option<OnToggle>, children: Vec<AnyElement> }

impl Task {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), title: SharedString::default(), open: None, default_open: true, on_toggle: None, children: vec![] }
    }
    pub fn title(mut self, title: impl Into<SharedString>) -> Self { self.title = title.into(); self }
    /// Controlled: the owner holds the state and answers `on_toggle`.
    pub fn open(mut self, open: bool) -> Self { self.open = Some(open); self }
    /// Uncontrolled: how it starts.
    pub fn default_open(mut self, open: bool) -> Self { self.default_open = open; self }
    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self { self.on_toggle = Some(Rc::new(f)); self }
}

impl ParentElement for Task {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) { self.children.extend(elements); }
}

impl RenderOnce for Task {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let (open, set) = disclosure(&self.id, self.open, self.default_open, self.on_toggle, window, cx);
        let label = div().child(self.title.clone()).into_any_element();
        let trigger = line_trigger(&self.id, "search", label, self.title, open, set, window, cx);
        // The margin belongs to the content, so it leaves with it.
        let content = div().pt(u(16.)).child(div().flex().flex_col().gap(u(8.)).border_l_2().border_color(t.muted).pl(u(16.))
            .text_color(t.popover_foreground).children(self.children));
        div().id(self.id.clone()).w_full().min_w_0().flex().flex_col().child(trigger).children(reveal(&self.id, open, content, window, cx))
    }
}

/// One step: muted text, with any [`TaskItemFile`] chips in line.
#[derive(Default, IntoElement)]
pub struct TaskItem(Vec<AnyElement>);

impl TaskItem {
    pub fn new() -> Self { Self::default() }
}

impl ParentElement for TaskItem {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) { self.0.extend(elements); }
}

impl RenderOnce for TaskItem {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div().flex().flex_wrap().items_center().gap(u(4.)).min_w_0().text_size(u(14.)).line_height(u(20.))
            .text_color(Tokens::of(cx).muted_foreground).children(self.0)
    }
}

/// The chip for a file a step touched; a long name truncates.
#[derive(IntoElement)]
pub struct TaskItemFile { name: SharedString, icon: Option<SharedString> }

impl TaskItemFile {
    pub fn new(name: impl Into<SharedString>) -> Self { Self { name: name.into(), icon: None } }
    /// A lucide icon name before the file name.
    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self { self.icon = Some(icon.into()); self }
}

impl RenderOnce for TaskItemFile {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        div().flex().min_w_0().max_w_full().items_center().gap(u(4.)).rounded(u(RADIUS_MD)).border_1().border_color(t.border).bg(t.secondary)
            .px(u(6.)).py(u(2.)).text_size(u(12.)).line_height(u(16.)).text_color(t.foreground)
            .children(self.icon.map(Icon::new))
            .child(div().min_w_0().truncate().child(self.name))
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext, point, px};

    use super::*;
    use crate::testing::{draw, open};

    #[gpui::test]
    fn starts_open_and_folds(cx: &mut TestAppContext) {
        let cx = open(cx, |_, _| Task::new("t").title("Found").child(div().debug_selector(|| "content".into()).h(px(10.))));
        assert!(cx.debug_bounds("content").is_some());
        cx.simulate_click(point(px(20.), px(8.)), Modifiers::default());
        draw(cx);
        assert!(cx.debug_bounds("content").is_none());
    }
}
