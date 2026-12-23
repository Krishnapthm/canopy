//! shadcn's `Command` (cmdk) inside its `Dialog`: a searchable, keyboard-first list over the pane.
//!
//! The dialog is an absolute child that fills its positioned parent (the pane root) and draws
//! nothing while closed. Filtering, ordering, first-item selection and the keys are cmdk's.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, Element, ElementId, Entity, EventEmitter, FocusHandle, Focusable as _, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    MouseButton, Pixels, Point, Render, Role, ScrollHandle, SharedString, Size, Subscription, WeakEntity, Window, container_query, div, point, prelude::*, px,
};
use gpui_base::input::{Enter, Escape, IndentInline, InputEditorStyle, InputEvent, InputState, MoveDown, MoveEnd, MoveHome, MoveToEnd, MoveToStart, MoveUp, OutdentInline};
use gpui_base::{Easing, FocusTrapElement as _, Presence, Transition};

use crate::theme::{RADIUS_LG, RADIUS_MD, RADIUS_SM};
use crate::{Icon, Tokens, shadow_lg, u};

/// cmdk's `command-score`: how well `search` matches `value` plus its `keywords`, 0 for no match.
/// Consecutive letters score 1, word starts 0.9, after punctuation 0.8, anywhere else 0.17.
pub fn command_score(value: &str, search: &str, keywords: &[SharedString]) -> f64 {
    let mut text = value.to_owned();
    for keyword in keywords {
        text.push(' ');
        text.push_str(keyword);
    }
    // One lowercase char per char, so indices in both spellings stay aligned.
    let lower = |c: char| if c.is_whitespace() || c == '-' { ' ' } else { c.to_lowercase().next().unwrap_or(c) };
    let (text, search): (Vec<char>, Vec<char>) = (text.chars().collect(), search.chars().collect());
    let scorer = Scorer { lower_text: text.iter().map(|&c| lower(c)).collect(), lower_search: search.iter().map(|&c| lower(c)).collect(), text, search };
    scorer.score(0, 0, &mut HashMap::new())
}

struct Scorer { text: Vec<char>, search: Vec<char>, lower_text: Vec<char>, lower_search: Vec<char> }

impl Scorer {
    fn score(&self, from: usize, at: usize, memo: &mut HashMap<(usize, usize), f64>) -> f64 {
        if at >= self.search.len() {
            return if from == self.text.len() { 1. } else { 0.99 };
        }
        if let Some(&known) = memo.get(&(from, at)) { return known; }
        let gap = |c: char| "\\/_+.#\"@[({&".contains(c);
        let space = |c: char| c.is_whitespace() || c == '-';
        let wanted = self.lower_search[at];
        let mut high = 0.;
        for index in (from..self.lower_text.len()).filter(|&i| self.lower_text[i] == wanted) {
            let mut score = self.score(index + 1, at + 1, memo);
            if score > high {
                if index != from {
                    let before = self.text[index - 1];
                    let skipped = &self.text[from..(index - 1).max(from)];
                    if gap(before) {
                        score *= 0.8;
                        if from > 0 { score *= 0.999f64.powi(skipped.iter().filter(|&&c| gap(c)).count() as i32); }
                    } else if space(before) {
                        score *= 0.9;
                        if from > 0 { score *= 0.999f64.powi(skipped.iter().filter(|&&c| space(c)).count() as i32); }
                    } else {
                        score *= 0.17;
                        if from > 0 { score *= 0.999f64.powi((index - from) as i32); }
                    }
                }
                if self.text[index] != self.search[at] { score *= 0.9999; }
            }
            // Two letters typed the wrong way round, or a doubled letter typed once.
            let previous = index.checked_sub(1).map(|i| self.lower_text[i]);
            let next = self.lower_search.get(at + 1).copied();
            if at + 1 < self.search.len() && ((score < 0.1 && previous == next) || (next == Some(wanted) && previous != Some(wanted))) {
                let swapped = self.score(index + 1, at + 2, memo);
                if swapped * 0.1 > score { score = swapped * 0.1; }
            }
            if score > high { high = score; }
        }
        memo.insert((from, at), high);
        high
    }
}

/// Draws one row's contents; the list draws the row itself (size, highlight, click).
pub type RowContent = Rc<dyn Fn(&Tokens) -> Vec<AnyElement>>;

/// `CommandItem`: one row.
pub struct CommandItem {
    /// Unique within its group.
    pub id: SharedString,
    /// What the search matches, with `keywords`.
    pub value: SharedString,
    pub keywords: Vec<SharedString>,
    /// Shown but skipped by the keys and the pointer.
    pub disabled: bool,
    /// The row's children, laid out in a row with an 8 px gap.
    pub content: RowContent,
}

/// `CommandGroup`: a heading over its rows. A group with no matching row is not shown.
pub struct CommandGroup {
    pub id: SharedString,
    pub heading: SharedString,
    pub items: Vec<CommandItem>,
}

/// What the person did with a [`Command`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandEvent {
    /// A row was chosen. The dialog closes right after.
    Select { group: SharedString, item: SharedString },
    /// The dialog closed, however it closed.
    Closed,
}

/// A row's identity: group id, item id.
type Key = (SharedString, SharedString);

/// Heights and paddings of the list in CSS px, shared by drawing and scroll-into-view.
const HEADING: f32 = 28.;
const ROW: f32 = 32.;
const PAD: f32 = 4.;
const LIST_MAX: f32 = 300.;
const INPUT: f32 = 49.;

/// The dialog with its search field and list. Own one per pane and add it as a child of the
/// pane's `relative()` root.
pub struct Command {
    title: SharedString,
    empty: SharedString,
    groups: Vec<CommandGroup>,
    /// The matching rows as (group, items), in cmdk's order.
    shown: Vec<(usize, Vec<usize>)>,
    active: Option<Key>,
    open: bool,
    input: Entity<InputState>,
    trap: FocusHandle,
    close: FocusHandle,
    /// What had focus when the dialog opened.
    restore: Option<FocusHandle>,
    scroll: ScrollHandle,
    /// The pane's size at the last draw, in CSS px.
    pane: Size<f32>,
    /// Where the pointer last moved over a row, so only real movement selects.
    pointer: Point<Pixels>,
    _input: Subscription,
}

impl EventEmitter<CommandEvent> for Command {}

impl Command {
    /// `title` names the dialog for assistive tech, `empty` is shown when nothing matches.
    pub fn new(title: impl Into<SharedString>, placeholder: impl Into<SharedString>, empty: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = placeholder.into();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let _input = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) { this.search_changed(cx); }
        });
        Self { title: title.into(), empty: empty.into(), groups: vec![], shown: vec![], active: None, open: false, input,
            trap: cx.focus_handle(), close: cx.focus_handle().tab_stop(true), restore: None, scroll: ScrollHandle::new(),
            pane: Size { width: 640., height: 480. }, pointer: Point::default(), _input }
    }

    /// Replaces the rows. The highlighted row stays if it is still there.
    pub fn set_groups(&mut self, groups: Vec<CommandGroup>, cx: &mut Context<Self>) {
        self.groups = groups;
        self.filter(cx);
        let kept = self.active.as_ref().is_some_and(|key| self.selectable().any(|(k, ..)| k == *key));
        if !kept { self.select_first(); }
        cx.notify();
    }

    pub fn is_open(&self) -> bool { self.open }

    /// What is typed in the search field.
    pub fn search(&self, cx: &App) -> SharedString { self.input.read(cx).value() }

    /// The highlighted row as (group id, item id).
    pub fn highlighted(&self) -> Option<(&SharedString, &SharedString)> { self.active.as_ref().map(|(g, i)| (g, i)) }

    /// Opens with an empty search, the first row highlighted and the search field focused.
    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open { return; }
        self.open = true;
        self.restore = window.focused(cx);
        self.input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        self.filter(cx);
        self.select_first();
        self.scroll.set_offset(Point::default());
        self.pointer = window.mouse_position();
        cx.notify();
    }

    /// Closes and gives focus back to what had it.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open { return; }
        self.open = false;
        let ours = [&self.trap, &self.close, &self.input.read(cx).focus_handle(cx)].into_iter().any(|h| h.is_focused(window));
        let restore = self.restore.take();
        if ours {
            match restore {
                Some(handle) => handle.focus(window, cx),
                None => window.blur(cx),
            }
        }
        cx.emit(CommandEvent::Closed);
        cx.notify();
    }

    fn search_changed(&mut self, cx: &mut Context<Self>) {
        self.filter(cx);
        self.select_first();
        self.scroll.set_offset(Point::default());
        cx.notify();
    }

    fn filter(&mut self, cx: &App) {
        let search = self.search(cx);
        let mut ranked: Vec<(f64, usize, Vec<usize>)> = self.groups.iter().enumerate().filter_map(|(g, group)| {
            let mut items: Vec<(f64, usize)> = group.items.iter().enumerate()
                .map(|(i, item)| (if search.is_empty() { 1. } else { command_score(item.value.trim(), &search, &item.keywords) }, i))
                .filter(|(score, _)| *score > 0.)
                .collect();
            // Stable, so equal scores keep the order given.
            items.sort_by(|a, b| b.0.total_cmp(&a.0));
            let best = items.first()?.0;
            Some((best, g, items.into_iter().map(|(_, i)| i).collect()))
        }).collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        self.shown = ranked.into_iter().map(|(_, g, items)| (g, items)).collect();
    }

    /// The rows the keys can reach, in shown order: key, group position, position in the group.
    fn selectable(&self) -> impl Iterator<Item = (Key, usize, usize)> + '_ {
        self.shown.iter().enumerate().flat_map(move |(position, (g, items))| {
            let group = &self.groups[*g];
            items.iter().enumerate().filter(move |(_, i)| !group.items[**i].disabled)
                .map(move |(at, i)| ((group.id.clone(), group.items[*i].id.clone()), position, at))
        })
    }

    fn select_first(&mut self) {
        let first = self.selectable().next().map(|(key, ..)| key);
        self.active = first;
    }

    /// Highlights a row the keys moved to and scrolls it into view.
    fn highlight(&mut self, key: Key, cx: &mut Context<Self>) {
        self.active = Some(key);
        self.reveal();
        cx.notify();
    }

    /// `scrollIntoView({block: "nearest"})` with `scroll-py-1`, the group's heading first for
    /// its first row. Computed from the fixed row heights, so it needs no extra frame.
    fn reveal(&mut self) {
        let Some(key) = self.active.clone() else { return };
        let (mut y, mut heading, mut row) = (0., None, None);
        for (g, items) in &self.shown {
            let group = &self.groups[*g];
            let top = y + PAD;
            for (at, i) in items.iter().enumerate() {
                if group.id == key.0 && group.items[*i].id == key.1 {
                    row = Some(top + HEADING + at as f32 * ROW);
                    heading = (at == 0).then_some(top);
                }
            }
            y = top + HEADING + items.len() as f32 * ROW + PAD;
        }
        let Some(row) = row else { return };
        let view = y.min(self.list_max());
        // The offset is in px and negative downwards; CSS px come from the list's own width.
        let scale = self.scale();
        let mut top = -f32::from(self.scroll.offset().y) / scale;
        for (start, height) in heading.map(|h| (h, HEADING)).into_iter().chain([(row, ROW)]) {
            if start - PAD < top { top = start - PAD; } else if start + height + PAD > top + view { top = start + height + PAD - view; }
        }
        top = top.clamp(0., (y - view).max(0.));
        self.scroll.set_offset(point(px(0.), px(-top * scale)));
    }

    fn list_max(&self) -> f32 { (self.pane.height - 32. - INPUT - 2.).clamp(ROW, LIST_MAX) }

    /// Screen px per CSS px at the last draw.
    fn scale(&self) -> f32 {
        let bounds = self.scroll.bounds().size.width;
        if bounds > px(0.) { f32::from(bounds) / self.dialog_width() } else { 1. }
    }

    /// `w-full max-w-[calc(100%-2rem)] sm:max-w-lg`, the pane standing in for the viewport.
    fn dialog_width(&self) -> f32 {
        if self.pane.width >= 640. { 512. } else { (self.pane.width - 32.).max(0.) }
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let rows: Vec<Key> = self.selectable().map(|(key, ..)| key).collect();
        let at = rows.iter().position(|k| Some(k) == self.active.as_ref());
        // No wrapping: cmdk's `loop` is off.
        let next = at.map_or(0, |at| at.saturating_add_signed(by).min(rows.len().saturating_sub(1)));
        if let Some(key) = rows.get(next) { self.highlight(key.clone(), cx); }
    }

    /// To the first row of the next or previous group, else one row.
    fn step_group(&mut self, by: isize, cx: &mut Context<Self>) {
        let current = self.selectable().find(|(k, ..)| Some(k) == self.active.as_ref()).map(|(_, group, _)| group);
        let target = current.and_then(|current| {
            let mut firsts = self.selectable().filter(|(_, group, _)| if by > 0 { *group > current } else { *group < current });
            if by > 0 { return firsts.next().map(|(key, ..)| key); }
            let previous = firsts.last().map(|(_, group, _)| group)?;
            self.selectable().find(|(_, group, _)| *group == previous).map(|(key, ..)| key)
        });
        match target {
            Some(key) => self.highlight(key, cx),
            None => self.step(by, cx),
        }
    }

    fn edge(&mut self, last: bool, cx: &mut Context<Self>) {
        let key = {
            let mut rows = self.selectable().map(|(key, ..)| key);
            if last { rows.last() } else { rows.next() }
        };
        if let Some(key) = key { self.highlight(key, cx); }
    }

    fn choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((group, item)) = self.active.clone() {
            cx.emit(CommandEvent::Select { group, item });
            self.close(window, cx);
        }
    }

    /// An IME composition owns the keys until it ends.
    fn composing(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.input.update(cx, |input, cx| gpui::EntityInputHandler::marked_text_range(input, window, cx).is_some())
    }

    /// The keys the search field does not bind: cmdk's vim keys and modified arrows.
    fn key_down(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let (ctrl, alt, meta) = (key.modifiers.control, key.modifiers.alt, key.modifiers.platform);
        if self.composing(window, cx) { return; }
        match key.key.as_str() {
            "escape" => self.close(window, cx),
            "tab" => self.tab(window, cx),
            // The close button is outside the list, so only the search field moves it.
            _ if !self.input.read(cx).focus_handle(cx).is_focused(window) => return,
            "n" | "j" if ctrl => self.step(1, cx),
            "p" | "k" if ctrl => self.step(-1, cx),
            "down" if meta => self.edge(true, cx),
            "up" if meta => self.edge(false, cx),
            "down" if alt => self.step_group(1, cx),
            "up" if alt => self.step_group(-1, cx),
            "down" => self.step(1, cx),
            "up" => self.step(-1, cx),
            "home" => self.edge(false, cx),
            "end" => self.edge(true, cx),
            "enter" => self.choose(window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// The focus trap: the search field and the close button are all there is.
    fn tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.input.read(cx).focus_handle(cx);
        if input.is_focused(window) { self.close.focus(window, cx); } else { input.focus(window, cx); }
        cx.notify();
    }

    fn dialog(&mut self, pane: Size<Pixels>, fade: (f32, f32), window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = Tokens::of(cx);
        let rem = window.rem_size();
        self.pane = Size { width: pane.width / rem * 13., height: pane.height / rem * 13. };
        let (overlay, content) = fade;
        self.input.update(cx, |input, _| input.set_editor_style(InputEditorStyle {
            foreground: t.popover_foreground, muted_foreground: t.muted_foreground, background: t.popover,
            border: t.border, selection: t.selection, caret: t.popover_foreground, ..InputEditorStyle::default()
        }));
        let width = self.dialog_width();
        let close_focused = self.close.is_focused(window);
        let ring_width = |n: f32, color| gpui::BoxShadow { color, offset: point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: rem * (n / 13.), inset: false };

        let search = div().flex().items_center().gap(u(8.)).h(u(INPUT)).pl(u(12.))
            // Room for the close button, so typed text never runs under it.
            .pr(u(40.)).border_b_1().border_color(t.border)
            .child(Icon::new("search").color(t.popover_foreground.opacity(0.5)))
            .child(div().flex_1().min_w_0().h(u(20.)).text_size(u(14.)).line_height(u(20.)).child(gpui_base::Input::new(&self.input)));

        let mut groups = Vec::with_capacity(self.shown.len());
        for (g, items) in &self.shown {
            let group = &self.groups[*g];
            let rows: Vec<AnyElement> = items.iter().map(|i| self.row(&group.id, &group.items[*i], &t, cx)).collect();
            groups.push(div().flex().flex_col().flex_none().p(u(PAD))
                .child(div().px(u(8.)).py(u(6.)).text_size(u(12.)).line_height(u(16.)).font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(t.muted_foreground).truncate().child(group.heading.clone()))
                .children(rows));
        }
        let list = div().id("command-list").role(Role::ListBox).aria_label("Suggestions").flex().flex_col()
            .max_h(u(self.list_max())).overflow_y_scroll().track_scroll(&self.scroll)
            .when(groups.is_empty(), |list| {
                list.child(div().flex_none().py(u(24.)).text_center().text_size(u(14.)).line_height(u(20.)).child(self.empty.clone()))
            })
            .children(groups);

        let close = gpui_base::Button::new("command-close")
            .track_focus(&self.close)
            .accessibility_label("Close")
            .absolute().top(u(16.)).right(u(16.)).size(u(16.)).rounded(u(2.))
            .text_color(t.foreground).opacity(0.7).hover(|s| s.opacity(1.))
            // Ring 2, offset 2: the offset paints over the ring's inner half.
            .when(close_focused, |b| b.shadow(vec![ring_width(4., t.ring), ring_width(2., t.background)]))
            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .child(Icon::new("x"));

        macro_rules! on {
            ($element:expr, $action:ty, |$this:ident, $window:ident, $cx:ident| $body:expr) => {
                $element.capture_action(cx.listener(|$this: &mut Self, _: &$action, $window, $cx| {
                    if $this.composing($window, $cx) { return; }
                    $body;
                    $cx.stop_propagation();
                }))
            };
        }
        let content_box = div().flex().flex_col().w_full().bg(t.background).rounded(u(RADIUS_LG)).shadow(shadow_lg(rem))
            .focus_trap("command-trap", &self.trap)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(Self::key_down))
            .child(div().flex().flex_col().w_full().overflow_hidden().rounded(u(RADIUS_MD)).bg(t.popover).text_color(t.popover_foreground)
                .child(search).child(list))
            .child(close);
        let content_box = on!(content_box, MoveUp, |this, window, cx| this.step(-1, cx));
        let content_box = on!(content_box, MoveDown, |this, window, cx| this.step(1, cx));
        let content_box = on!(content_box, MoveHome, |this, window, cx| this.edge(false, cx));
        let content_box = on!(content_box, MoveEnd, |this, window, cx| this.edge(true, cx));
        let content_box = on!(content_box, MoveToStart, |this, window, cx| this.edge(false, cx));
        let content_box = on!(content_box, MoveToEnd, |this, window, cx| this.edge(true, cx));
        let content_box = on!(content_box, Enter, |this, window, cx| this.choose(window, cx));
        let content_box = on!(content_box, Escape, |this, window, cx| this.close(window, cx));
        let content_box = on!(content_box, IndentInline, |this, window, cx| this.tab(window, cx));
        let content_box = on!(content_box, OutdentInline, |this, window, cx| this.tab(window, cx));

        // `outline`: 1 px outside the box.
        let framed = div().id("command-dialog").role(Role::Dialog).aria_label(self.title.clone())
            .debug_selector(|| "command-dialog".into())
            .flex_none().w(u(width + 2.)).border_1().border_color(t.border).rounded(u(RADIUS_LG + 1.)).opacity(content)
            .occlude().child(content_box);

        let open = self.open;
        div().id("command-layer").size_full().relative().font_family(t.font_sans.clone())
            // Nothing below the dialog gets the pointer or the wheel.
            .when(open, |layer| layer.occlude().on_scroll_wheel(|_, _, cx| cx.stop_propagation()))
            .child(div().id("command-overlay").debug_selector(|| "command-overlay".into()).absolute().inset_0()
                .bg(gpui::black().opacity(0.5)).opacity(overlay)
                .on_any_mouse_down(cx.listener(|this, _, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.close(window, cx);
                })))
            .child(div().absolute().inset_0().flex().items_center().justify_center()
                // zoom-95: the same tree at a smaller rem.
                .child(Zoom { scale: 0.95 + 0.05 * content, child: framed.into_any_element() }))
            .into_any_element()
    }

    fn row(&self, group: &SharedString, item: &CommandItem, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let key: Key = (group.clone(), item.id.clone());
        let active = self.active.as_ref() == Some(&key);
        let (hovered, chosen) = (key.clone(), key.clone());
        let selector = format!("command-item-{}-{}", key.0, key.1);
        div().id(ElementId::Name(format!("{}\u{1f}{}", key.0, key.1).into())).role(Role::ListBoxOption).aria_selected(active)
            .debug_selector(move || selector)
            .flex().flex_none().items_center().gap(u(8.)).h(u(ROW)).px(u(8.)).rounded(u(RADIUS_SM))
            .text_size(u(14.)).line_height(u(20.)).cursor_default()
            .when(active, |row| row.bg(t.accent).text_color(t.accent_foreground))
            .when(!item.disabled, |row| {
                row.on_mouse_move(cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                    if this.pointer == event.position { return; }
                    this.pointer = event.position;
                    if this.open && this.active.as_ref() != Some(&hovered) {
                        this.active = Some(hovered.clone());
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if !this.open { return; }
                    this.active = Some(chosen.clone());
                    this.choose(window, cx);
                }))
            })
            .children((item.content)(t))
            .into_any_element()
    }
}

impl Render for Command {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // CSS `ease`; the overlay runs for tw-animate's default 150 ms, the content for 200.
        let ease = Easing::cubic_bezier(0.25, 0.1, 0.25, 1.).unwrap_or(Easing::Linear);
        let id = cx.entity_id();
        // Sampled every frame, shown or not, so closing has something to animate from.
        let mut sample = |name: &str, ms| {
            let transition = Transition::new(std::time::Duration::from_millis(ms)).easing(ease.clone());
            Presence::new(ElementId::Name(format!("command-{name}-{id}").into()), self.open).transition(transition).sample(window, cx)
        };
        let (overlay, content) = (sample("overlay", 150), sample("content", 200));
        if !overlay.should_render() && !content.should_render() { return gpui::Empty.into_any_element(); }
        let this: WeakEntity<Self> = cx.weak_entity();
        let fade = (overlay.progress, content.progress);
        div().absolute().inset_0()
            .child(container_query(move |size, window, cx| {
                this.update(cx, |this, cx| this.dialog(size, fade, window, cx)).unwrap_or_else(|_| gpui::Empty.into_any_element())
            }))
            .into_any_element()
    }
}

/// Lays its child out at `scale` times the rem, which scales every `u()` length in it.
struct Zoom { scale: f32, child: AnyElement }

impl IntoElement for Zoom {
    type Element = Self;
    fn into_element(self) -> Self { self }
}

impl Element for Zoom {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> { None }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> { None }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let rem = window.rem_size() * self.scale;
        (window.with_rem_size(Some(rem), |window| self.child.request_layout(window, cx)), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        let rem = window.rem_size() * self.scale;
        window.with_rem_size(Some(rem), |window| { self.child.prepaint(window, cx); });
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        let rem = window.rem_size() * self.scale;
        window.with_rem_size(Some(rem), |window| self.child.paint(window, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Values printed by cmdk 1.1.1's own scorer.
    #[test]
    fn scores_match_cmdk() {
        let cases: &[(&str, &str, &[&str], f64)] = &[
            ("Sonnet", "son", &[], 0.989901),
            ("Opus", "son", &[], 0.),
            ("Fable", "fab", &[], 0.989901),
            ("GPT-5.5", "gpt", &[], 0.98970302969901),
            ("GPT-5.5 Mini", "mini", &[], 0.89991),
            ("gpt-5.5", "codex", &["GPT-5.5", "Codex"], 0.89991),
            ("claude-opus-4", "cop", &[], 0.891),
            ("claude-opus-4", "ocl", &[], 0.),
            ("Fable", "fbale", &[], 0.09999000000000001),
            ("gpt-4o", "4o", &["GPT 4o", "OpenAI"], 0.891),
            ("Sonnet", "sonnet", &[], 0.9999),
            ("Sonnet", "SON", &[], 0.9898020099),
            ("a_b/c", "abc", &[], 0.6400000000000001),
            ("html", "tl", &[], 0.028871100000000004),
            ("opus", "oups", &[], 0.1),
            ("abcabc", "cc", &[], 0.1),
            ("Claude Code", "cc", &[], 0.8908218089100001),
            ("claude", "clauda", &[], 0.),
        ];
        for (value, search, keywords, want) in cases {
            let keywords: Vec<SharedString> = keywords.iter().map(|k| SharedString::from(*k)).collect();
            let got = command_score(value, search, &keywords);
            assert!((got - want).abs() < 1e-12, "{value} / {search}: {got} != {want}");
        }
    }
}
