//! AI Elements' `Tool`: one tool call as a foldable card with its state, parameters and result.

use std::{rc::Rc, time::Duration};

use gpui::{Animation, AnimationExt as _, AnyElement, App, ElementId, FontWeight, Hsla, IntoElement, RenderOnce, Role, SharedString, TextRun, Window, container_query, div, prelude::*, rgb};
use gpui_base::Easing;

use crate::collapsible::{OnToggle, chevron, disclosure, reveal};
use crate::inline::tracked;
use crate::theme::{RADIUS_MD, RADIUS_SM};
use crate::{Badge, Icon, Tokens, Variant, Width, ring, u};

/// Where a tool call stands; the names and looks are the AI SDK's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolState {
    /// The call is still being written.
    #[default] InputStreaming,
    InputAvailable,
    ApprovalRequested,
    ApprovalResponded,
    OutputAvailable,
    OutputError,
    OutputDenied,
}

impl ToolState {
    /// The badge's text.
    pub fn label(self) -> &'static str {
        match self {
            Self::InputStreaming => "Pending",
            Self::InputAvailable => "Running",
            Self::ApprovalRequested => "Awaiting Approval",
            Self::ApprovalResponded => "Responded",
            Self::OutputAvailable => "Completed",
            Self::OutputError => "Error",
            Self::OutputDenied => "Denied",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::InputStreaming => "circle",
            Self::InputAvailable | Self::ApprovalRequested => "clock",
            Self::ApprovalResponded | Self::OutputAvailable => "circle-check-big",
            Self::OutputError | Self::OutputDenied => "circle-x",
        }
    }

    /// Tailwind's 600 shades; `None` is the badge's text color.
    pub(crate) fn color(self) -> Option<Hsla> {
        match self {
            Self::InputStreaming | Self::InputAvailable => None,
            Self::ApprovalRequested => Some(rgb(0xd08700).into()),
            Self::ApprovalResponded => Some(rgb(0x155dfc).into()),
            Self::OutputAvailable => Some(rgb(0x00a63e).into()),
            Self::OutputError => Some(rgb(0xe7000b).into()),
            Self::OutputDenied => Some(rgb(0xf54900).into()),
        }
    }
}

/// The status icon; only a running call's clock pulses (`animate-pulse`: 2 s, down to half).
fn status_icon(state: ToolState, cx: &App) -> AnyElement {
    let icon = Icon::new(state.icon()).size(12.);
    let icon = match state.color() { Some(color) => icon.color(color), None => icon };
    if state != ToolState::InputAvailable || cx.reduce_motion() { return icon.into_any_element(); }
    let ease = Easing::cubic_bezier(0.4, 0., 0.6, 1.).unwrap_or(Easing::Linear);
    div().flex().flex_none().child(icon).with_animation("pulse", Animation::new(Duration::from_secs(2)).repeat(), move |d, t| {
        let half = ease.sample((t * 2.).fract());
        d.opacity(if t < 0.5 { 1. - 0.5 * half } else { 0.5 + 0.5 * half })
    }).into_any_element()
}

/// The card. Its children ([`ToolSection`]s) are `ToolContent`; the header is built from
/// `title`, `summary` and `state`.
#[derive(IntoElement)]
pub struct Tool {
    id: ElementId,
    title: SharedString,
    summary: Option<SharedString>,
    state: ToolState,
    open: Option<bool>,
    default_open: bool,
    on_toggle: Option<OnToggle>,
    children: Vec<AnyElement>,
}

impl Tool {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), title: SharedString::default(), summary: None, state: ToolState::default(), open: None, default_open: false, on_toggle: None, children: vec![] }
    }
    /// The tool's name.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self { self.title = title.into(); self }
    /// What this call does, such as the command; truncates to the room left.
    pub fn summary(mut self, summary: impl Into<SharedString>) -> Self { self.summary = Some(summary.into()); self }
    pub fn state(mut self, state: ToolState) -> Self { self.state = state; self }
    /// Controlled: the owner holds the state and answers `on_toggle`.
    pub fn open(mut self, open: bool) -> Self { self.open = Some(open); self }
    /// Uncontrolled: how it starts.
    pub fn default_open(mut self, open: bool) -> Self { self.default_open = open; self }
    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self { self.on_toggle = Some(Rc::new(f)); self }
}

impl ParentElement for Tool {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) { self.children.extend(elements); }
}

/// The CSS px `text` takes on one line at `size` and `weight`.
fn text_width(text: &str, size: f32, weight: FontWeight, window: &mut Window, cx: &App) -> f32 {
    let mut font = gpui::font(Tokens::of(cx).font_sans);
    font.weight = weight;
    let run = TextRun { len: text.len(), font, color: Hsla::default(), background_color: None, underline: None, strikethrough: None };
    let line = window.text_system().shape_line(text.to_owned().into(), gpui::px(size), &[run], None);
    f32::from(line.width())
}

impl RenderOnce for Tool {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let (open, set) = disclosure(&self.id, self.open, self.default_open, self.on_toggle, window, cx);
        let focus = ring(t.ring.opacity(0.5), window.rem_size());
        let turn = chevron(&self.id, open, t.muted_foreground, window, cx).into_any_element();
        let (title, summary, state) = (self.title.clone().to_string().replace('\n', " "), self.summary, self.state);
        // One line high whatever is in it, so the header can lay itself out by its own width.
        let header = container_query(move |size, window, cx| {
            let rem = window.rem_size();
            // Header px left for the title once the fixed parts have theirs.
            let css = size.width / gpui::px(1.) * 13. / (rem / gpui::px(1.));
            let badge = 12. + 6. + 18. + text_width(state.label(), 12., FontWeight::MEDIUM, window, cx);
            let room = css - 16. - 8. - 8. - badge - 16. - 16.;
            let fold = Width::of(size.width, rem) == Width::Compact && room < text_width(&title, 14., FontWeight::MEDIUM, window, cx).min(48.);
            let t = Tokens::of(cx);
            div().size_full().flex().items_center().justify_between().gap(u(16.))
                .child(div().flex().flex_1().min_w_0().items_center().gap(u(8.))
                    .child(Icon::new("wrench").color(t.muted_foreground))
                    .child(div().min_w_0().truncate().text_size(u(14.)).line_height(u(20.)).font_weight(FontWeight::MEDIUM).child(title))
                    .child(Badge::new().variant(Variant::Secondary).gap(u(6.)).when(fold, |b| b.px(u(4.))).child(status_icon(state, cx)).when(!fold, |b| b.child(state.label())))
                    .when_some(summary, |d, summary| d.child(div().flex_1().min_w_0().truncate().text_size(u(12.)).line_height(u(16.))
                        .font_weight(FontWeight::NORMAL).text_color(t.muted_foreground).child(summary))))
                .child(turn)
        }).w_full().h(u(22.));
        let trigger = gpui_base::Button::new((self.id.clone(), "header"))
            .accessibility_label(format!("{}, {}", self.title, state.label())).aria_expanded(open)
            .w_full().p(u(12.)).rounded(u(RADIUS_MD - 1.)).cursor_pointer().line_height(u(20.))
            .focus_visible(move |s| s.shadow(vec![focus]).bg(t.background))
            .on_click(move |_, window, cx| set(!open, window, cx))
            .child(header);
        let content = div().flex().flex_col().gap(u(16.)).p(u(16.)).text_color(t.popover_foreground).children(self.children);
        div().id(self.id.clone()).w_full().min_w_0().mb(u(16.)).flex().flex_col().rounded(u(RADIUS_MD)).border_1().border_color(t.border)
            .child(trigger)
            .children(reveal(&self.id, open, content, window, cx))
    }
}

/// `ToolInput` and `ToolOutput`: an uppercase heading over the value. The value is the caller's
/// element (a code block); [`ToolSection::error`] draws the original's red panel.
#[derive(IntoElement)]
pub struct ToolSection {
    title: SharedString,
    error: Option<SharedString>,
    children: Vec<AnyElement>,
}

impl ToolSection {
    /// "Parameters", "Result" or "Error".
    pub fn new(title: impl Into<SharedString>) -> Self { Self { title: title.into(), error: None, children: vec![] } }
    /// The error text, which turns the panel red.
    pub fn error(mut self, text: impl Into<SharedString>) -> Self { self.error = Some(text.into()); self }
}

impl ParentElement for ToolSection {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) { self.children.extend(elements); }
}

impl RenderOnce for ToolSection {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        // `uppercase tracking-wide`.
        let heading = div().id("heading").role(Role::Heading).aria_label(self.title.clone())
            .line_height(u(16.)).font_weight(FontWeight::MEDIUM).text_color(t.muted_foreground)
            .child(tracked(self.title.to_uppercase(), 12., 0.025));
        let failed = self.error.is_some();
        let panel = div().id("panel").flex().flex_col().min_w_0().overflow_x_scroll().rounded(u(RADIUS_SM + 2.)).text_size(u(12.)).line_height(u(16.))
            .bg(if failed { t.destructive.opacity(0.1) } else { t.muted.opacity(0.5) })
            .text_color(if failed { t.destructive } else { t.foreground })
            .when_some(self.error, |d, text| d.child(div().child(text)))
            .children(self.children);
        div().id(ElementId::Name(self.title.clone())).flex().flex_col().gap(u(8.)).min_w_0().child(heading).child(panel)
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use gpui::{Modifiers, TestAppContext, point, px};

    use super::*;
    use crate::testing::{draw, open, press, tab};

    fn content() -> ToolSection { ToolSection::new("Result").child(div().debug_selector(|| "content".into()).h(px(10.))) }

    #[gpui::test]
    fn the_header_opens_and_closes_by_mouse_and_keys(cx: &mut TestAppContext) {
        let cx = open(cx, |_, _| Tool::new("t").title("bash").child(content()));
        assert!(cx.debug_bounds("content").is_none());
        cx.simulate_click(point(px(20.), px(20.)), Modifiers::default());
        draw(cx);
        assert!(cx.debug_bounds("content").is_some());
        for key in ["enter", "space"] {
            cx.update(|window, cx| window.blur(cx));
            tab(cx);
            let before = cx.debug_bounds("content").is_some();
            press(cx, key);
            assert_ne!(before, cx.debug_bounds("content").is_some(), "{key}");
        }
    }

    #[gpui::test]
    fn a_controlled_tool_only_asks(cx: &mut TestAppContext) {
        let asked = Rc::new(RefCell::new(vec![]));
        let log = asked.clone();
        let cx = open(cx, move |_, _| {
            let log = log.clone();
            Tool::new("t").title("bash").open(false).on_toggle(move |o, _, _| log.borrow_mut().push(o)).child(content())
        });
        cx.simulate_click(point(px(20.), px(20.)), Modifiers::default());
        draw(cx);
        assert_eq!(*asked.borrow(), [true]);
        assert!(cx.debug_bounds("content").is_none());
    }
}
