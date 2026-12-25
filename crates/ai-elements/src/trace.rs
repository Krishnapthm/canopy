//! What a turn did, kept quiet: `Trace` (AI Elements' `Reasoning` line over `Task`'s indented
//! steps, as one disclosure), `Activity` (one muted line for something that happened) and
//! `Questions` (the brain's choices, on the box of `Confirmation`). Every string is drawn as text.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, IntoElement, RenderOnce, Role, SharedString, Window, div, prelude::*};

use crate::collapsible::{OnToggle, disclosure, line_trigger, reveal};
use crate::theme::{RADIUS_LG, RADIUS_MD};
use crate::{Button, ButtonSize, Icon, Shimmer, Tokens, Variant, color_transition, ring, u};

/// Where one step of a turn stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState { Pending, Running, Done, Failed }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceStep { pub text: SharedString, pub state: StepState }

fn step_icon(state: StepState, t: &Tokens) -> Icon {
    let (name, color) = match state {
        StepState::Pending => ("circle", t.muted_foreground.opacity(0.5)),
        StepState::Running => ("circle", t.foreground),
        StepState::Done => ("check-lucide", t.muted_foreground),
        StepState::Failed => ("x", t.destructive),
    };
    Icon::new(name).size(14.).color(color)
}

fn step(s: &TraceStep, t: &Tokens) -> gpui::Div {
    div().flex().items_start().gap(u(8.)).min_w_0()
        .text_color(if s.state == StepState::Failed { t.destructive } else { t.muted_foreground })
        .child(div().flex_none().h(u(20.)).flex().items_center().child(step_icon(s.state, t)))
        .child(div().flex_1().min_w_0().child(s.text.clone()))
}

/// One turn's trace: a muted line that opens to the reasoning and the steps. Steps that failed
/// show under the line whether it is open or not.
#[derive(IntoElement)]
pub struct Trace {
    id: ElementId,
    label: SharedString,
    running: bool,
    open: bool,
    line: bool,
    steps: Vec<TraceStep>,
    reasoning: Vec<SharedString>,
    reasoning_always: bool,
    on_toggle: Option<OnToggle>,
}

impl Trace {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self { id: id.into(), label: label.into(), running: false, open: false, line: true, steps: vec![], reasoning: vec![], reasoning_always: false, on_toggle: None }
    }
    /// Shimmers the line.
    pub fn running(mut self, running: bool) -> Self { self.running = running; self }
    /// The owner holds the open state and hears `on_toggle`.
    pub fn open(mut self, open: bool) -> Self { self.open = open; self }
    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self { self.on_toggle = Some(Rc::new(f)); self }
    /// Without the line only what must show does: failures, and reasoning set to show.
    pub fn line(mut self, line: bool) -> Self { self.line = line; self }
    pub fn steps(mut self, steps: Vec<TraceStep>) -> Self { self.steps = steps; self }
    /// Paragraphs of thinking. `always` shows them while the line is closed too.
    pub fn reasoning(mut self, text: Vec<SharedString>, always: bool) -> Self { (self.reasoning, self.reasoning_always) = (text, always); self }
}

impl RenderOnce for Trace {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let small = |d: gpui::Div| d.w_full().min_w_0().flex().flex_col().text_size(u(13.)).line_height(u(19.));
        let open = self.line && self.open;
        let thought = (!self.reasoning.is_empty()).then(|| small(div()).gap(u(12.)).text_color(t.muted_foreground)
            .debug_selector(|| "trace-reasoning".into()).children(self.reasoning.into_iter().map(|p| div().child(p))));
        let always = self.reasoning_always;
        let listed = self.steps.iter().filter(|s| s.state != StepState::Failed);
        let steps = (listed.clone().count() > 0).then(|| small(div()).gap(u(8.)).border_l_2().border_color(t.muted).pl(u(16.))
            .debug_selector(|| "trace-steps".into()).children(listed.map(|s| step(s, &t))));
        let failed: Vec<_> = self.steps.iter().filter(|s| s.state == StepState::Failed).map(|s| step(s, &t)).collect();
        let has_more = thought.is_some() && !always || steps.is_some();
        let (inside, outside) = if always { (None, thought) } else { (thought, None) };
        let body = div().pt(u(8.)).flex().flex_col().gap(u(12.)).children(inside).children(steps);
        let line = self.line.then(|| {
            let label = if self.running {
                Shimmer::new(self.label.clone()).id((self.id.clone(), "shimmer")).duration(1.).into_any_element()
            } else {
                div().min_w_0().truncate().child(self.label.clone()).into_any_element()
            };
            let (on, set) = disclosure(&self.id, Some(open), false, self.on_toggle.clone(), window, cx);
            let label = div().min_w_0().flex_1().text_size(u(13.)).line_height(u(19.)).child(label).into_any_element();
            line_trigger(&self.id, "brain", label, self.label.clone(), on && has_more, set, window, cx).into_any_element()
        });
        let content = if self.line { reveal(&self.id, open && has_more, body, window, cx) } else { None };
        div().id(self.id.clone()).w_full().min_w_0().flex().flex_col()
            .children(line)
            .children(content)
            .children(outside.map(|d| d.pt(u(if self.line { 12. } else { 0. }))))
            .when(!failed.is_empty(), |d| d.child(small(div()).gap(u(4.)).pt(u(8.)).debug_selector(|| "trace-failed".into()).children(failed)))
    }
}

type OnAction = Rc<dyn Fn(&mut Window, &mut App)>;

/// One muted line: an icon, what happened on one line (in full on hover), and at most one action.
/// With a [`Activity::detail`], pressing the line opens it below.
#[derive(IntoElement)]
pub struct Activity { id: ElementId, icon: &'static str, text: SharedString, action: Option<(SharedString, OnAction)>, failed: bool, detail: SharedString }

impl Activity {
    pub fn new(id: impl Into<ElementId>, icon: &'static str, text: impl Into<SharedString>) -> Self {
        Self { id: id.into(), icon, text: text.into(), action: None, failed: false, detail: SharedString::default() }
    }
    /// Colors the icon like a failed tool call's.
    pub fn failed(mut self, failed: bool) -> Self { self.failed = failed; self }
    /// The whole text behind the line, one element per line of it. Empty: none.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self { self.detail = detail.into(); self }
    pub fn action(mut self, label: impl Into<SharedString>, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.action = Some((label.into(), Rc::new(f)));
        self
    }
}

impl RenderOnce for Activity {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let has_detail = !self.detail.is_empty();
        let open = window.use_keyed_state((self.id.clone(), "open"), cx, |_, _| false);
        let shown = has_detail && *open.read(cx);
        let t = Tokens::of(cx);
        let full = self.text.clone();
        let color = t.muted_foreground;
        let mark = self.failed.then(|| crate::tool::ToolState::OutputError.color()).flatten().unwrap_or(color);
        let text = div().id((self.id.clone(), "text")).min_w_0().truncate()
            .tooltip({ let full = full.clone(); move |_, cx| cx.new(|_| crate::tooltip::Tooltip(full.clone())).into() }).child(self.text);
        let text = if has_detail {
            gpui_base::Button::new((self.id.clone(), "toggle")).accessibility_label(SharedString::from(format!("{full}, {}", if shown { "hide the text" } else { "show the text" })))
                .flex_1().min_w_0().justify_start().cursor_pointer()
                .on_click(move |_, _, cx| open.update(cx, |open, cx| { *open = !*open; cx.notify(); }))
                .child(text).into_any_element()
        } else { text.flex_1().into_any_element() };
        let action = self.action.map(|(label, f)| Button::new((self.id.clone(), "action")).variant(Variant::Ghost).size(ButtonSize::Xs)
            .label(label.clone()).on_click(move |_, window, cx| f(window, cx)).child(label));
        let line = div().id(self.id.clone()).role(Role::Status).aria_label(full).w_full().min_w_0().h(u(24.)).flex().items_center().gap(u(8.))
            .text_size(u(13.)).line_height(u(19.)).text_color(color)
            .child(div().flex_none().child(Icon::new(self.icon).color(mark)))
            .child(text)
            .children(action);
        div().w_full().min_w_0().flex().flex_col().child(line)
            .when(shown, |d| d.child(div().id((self.id, "detail")).min_w_0().pl(u(24.)).pt(u(4.)).max_h(u(200.)).overflow_y_scroll()
                .text_size(u(13.)).line_height(u(20.)).text_color(t.foreground)
                .children(self.detail.lines().map(|line| div().child(line.to_owned())).collect::<Vec<_>>())))
    }
}

/// One question and its choices; `picked` marks the chosen ones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question { pub text: SharedString, pub multi: bool, pub options: Vec<(SharedString, SharedString)>, pub picked: Vec<SharedString> }

type OnPick = Rc<dyn Fn(usize, &SharedString, &mut Window, &mut App)>;

/// The brain's questions with a button per choice. Once `done` it says what was answered.
#[derive(IntoElement)]
pub struct Questions { id: ElementId, questions: Vec<Question>, done: Option<Vec<SharedString>>, on_pick: Option<OnPick>, on_send: Option<OnAction> }

impl Questions {
    pub fn new(id: impl Into<ElementId>, questions: Vec<Question>) -> Self { Self { id: id.into(), questions, done: None, on_pick: None, on_send: None } }
    /// The answers given, one per question; empty when none was.
    pub fn done(mut self, answers: Vec<SharedString>) -> Self { self.done = Some(answers); self }
    /// A choice was pressed: the question's index and the choice.
    pub fn on_pick(mut self, f: impl Fn(usize, &SharedString, &mut Window, &mut App) + 'static) -> Self { self.on_pick = Some(Rc::new(f)); self }
    /// Given when picking is not sending: the button under the questions.
    pub fn on_send(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self { self.on_send = Some(Rc::new(f)); self }
}

impl RenderOnce for Questions {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let focus = ring(t.ring.opacity(0.5), window.rem_size());
        let ready = self.questions.iter().all(|q| !q.picked.is_empty());
        let done = self.done;
        let questions = self.questions.into_iter().enumerate().map(|(at, q)| {
            let title = div().min_w_0().text_color(if done.is_some() { t.muted_foreground } else { t.foreground }).child(q.text.clone());
            let block = div().flex().flex_col().gap(u(8.)).min_w_0().child(title);
            if let Some(answers) = &done {
                let said = answers.get(at).cloned().unwrap_or_else(|| "Not answered".into());
                return block.child(div().min_w_0().text_color(t.foreground).child(said));
            }
            let options = q.options.into_iter().enumerate().map(|(n, (label, description))| {
                let on = q.picked.contains(&label);
                let (pick, value, ring) = (self.on_pick.clone(), label.clone(), focus.clone());
                let hovered = window.use_keyed_state((self.id.clone(), format!("hover-{at}-{n}")), cx, |_, _| false);
                let fill = if on || *hovered.read(cx) { t.accent } else { t.accent.opacity(0.) };
                let fill = gpui_base::transition((self.id.clone(), format!("fill-{at}-{n}")), fill, color_transition(), window, cx);
                gpui_base::Button::new((self.id.clone(), format!("option-{at}-{n}")))
                    .accessibility_label(if on { format!("{label}, chosen").into() } else { label.clone() })
                    .w_full().min_w_0().justify_start().items_start().gap(u(8.)).px(u(12.)).py(u(6.))
                    .rounded(u(RADIUS_MD)).border_1().border_color(if on { t.ring } else { t.border }).bg(fill).cursor_pointer()
                    .focus_visible(move |s| s.shadow(vec![ring]).border_color(t.ring))
                    .on_hover(move |over, _, cx| hovered.update(cx, |h, cx| if *h != *over { *h = *over; cx.notify(); }))
                    .on_click(move |_, window, cx| if let Some(f) = &pick { f(at, &value, window, cx) })
                    .child(div().flex_1().min_w_0().flex().flex_col().items_start().whitespace_normal()
                        // The button's own line height is 1.
                        .line_height(u(19.))
                        .child(div().max_w_full().text_color(t.foreground).child(label.clone()))
                        .when(!description.is_empty(), |d| d.child(div().max_w_full().text_size(u(12.)).line_height(u(16.))
                            .text_color(t.muted_foreground).child(description.clone()))))
                    .when(on, |b| b.child(div().flex_none().h(u(20.)).flex().items_center().child(Icon::new("check-lucide").color(t.foreground))))
                    .into_any_element()
            }).collect::<Vec<AnyElement>>();
            block.child(div().flex().flex_col().gap(u(6.)).children(options))
        }).collect::<Vec<_>>();
        let send = self.on_send.filter(|_| done.is_none()).map(|f| div().flex().justify_end().child(
            Button::new((self.id.clone(), "send")).size(ButtonSize::Sm).disabled(!ready).label("Send answer")
                .on_click(move |_, window, cx| f(window, cx)).child("Send answer")));
        div().id(self.id.clone()).role(Role::Group).aria_label("Question").w_full().min_w_0().flex().flex_col().gap(u(12.)).p(u(12.))
            .rounded(u(RADIUS_LG)).border_1().border_color(t.border).bg(t.surfaces.raised.background).text_size(u(13.)).line_height(u(19.))
            .children(questions)
            .children(send)
    }
}
