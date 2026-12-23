//! AI Elements' `Context`: how full the model's context is, with the token counts on hover.

use std::f32::consts::{FRAC_PI_2, TAU};

use gpui::{AnyElement, App, Bounds, ContentMask, Element, ElementId, FocusHandle, GlobalElementId, Hsla, InspectorElementId, IntoElement,
    LayoutId, FillOptions, FillRule, PathBuilder, PathStyle, Pixels, RenderOnce, Window, canvas, div, point, prelude::*, px, relative, size};
use gpui_base::transition;

use crate::collapsible::enter_exit;
use crate::theme::RADIUS_MD;
use crate::{Button, ButtonSize, Tokens, Variant, shadow_md, u};

/// What each kind of token cost, for the rows that know it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Costs { pub input: Option<f64>, pub output: Option<f64>, pub reasoning: Option<f64>, pub cached: Option<f64> }

/// A conversation's token use. Costs are US dollars, computed by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Usage {
    /// Tokens in the context now.
    pub used: u64,
    /// The model's window, when known.
    pub max: Option<u64>,
    pub input: u64,
    pub output: u64,
    pub reasoning: u64,
    pub cached: u64,
    /// The total; without it there is no cost footer.
    pub cost: Option<f64>,
    pub costs: Costs,
}

impl Usage {
    /// `used / max`, when the window is known.
    fn fraction(&self) -> Option<f32> { self.max.filter(|m| *m > 0).map(|m| (self.used as f64 / m as f64) as f32) }
}

/// `Intl.NumberFormat("en-US", {notation: "compact"})` for counts.
pub(crate) fn compact(n: u64) -> String {
    let units = ["", "K", "M", "B", "T"];
    let (mut value, mut unit) = (n as f64, 0);
    loop {
        // Two significant digits below 100, whole numbers above, as Intl rounds.
        let step = if unit > 0 && value < 10. { 10. } else { 1. };
        let rounded = if unit == 0 { value } else if (10. ..100.).contains(&value) { value.round() } else { (value * step).round() / step };
        if rounded < 1000. || unit == units.len() - 1 { return format!("{rounded}{}", units[unit]); }
        value = rounded / 1000.;
        unit += 1;
    }
}

/// `maximumFractionDigits: 1, style: "percent"`.
pub(crate) fn percent(fraction: f32) -> String { format!("{}%", (f64::from(fraction) * 1000.).round() / 10.) }

/// `style: "currency", currency: "USD"`.
pub(crate) fn dollars(value: f64) -> String {
    let cents = (value.abs() * 100.).round() as u64;
    let mut whole = (cents / 100).to_string();
    let mut at = whole.len();
    while at > 3 { at -= 3; whole.insert(at, ','); }
    format!("{}${whole}.{:02}", if value < 0. && cents > 0 { "-" } else { "" }, cents % 100)
}

/// The 20 px ring of `ContextIcon`: a faint circle and the used arc from the top.
fn ring_icon(fraction: f32, color: Hsla) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, _, window, _| {
        let unit = bounds.size.width / 24.;
        let center = bounds.center();
        // Radius 10, 2 wide, in the 24 box.
        let (outer, inner, half) = (unit * 11., unit * 9., unit);
        let at = |radius: Pixels, turn: f32| {
            let a = TAU * turn - FRAC_PI_2;
            point(center.x + radius * a.cos(), center.y + radius * a.sin())
        };
        // Quarter turns at most, so an arc's ends never coincide.
        let arc = |path: &mut PathBuilder, radius: Pixels, from: f32, to: f32| {
            let steps = ((to - from).abs() * 4.).ceil().max(1.) as usize;
            for i in 1..=steps {
                path.arc_to(point(radius, radius), px(0.), false, to > from, at(radius, from + (to - from) * i as f32 / steps as f32));
            }
        };
        let mut track = PathBuilder::stroke(unit * 2.);
        track.move_to(at(unit * 10., 0.));
        arc(&mut track, unit * 10., 0., 1.);
        if let Ok(track) = track.build() { window.paint_path(track, color.opacity(color.a * 0.25)); }
        if fraction <= 0. { return; }
        // One filled outline with round ends: GPUI names no line caps, and dots drawn over a
        // translucent stroke would show.
        let end = fraction.min(1.);
        let mut used = PathBuilder::fill().with_style(PathStyle::Fill(FillOptions::default().with_fill_rule(FillRule::NonZero)));
        used.move_to(at(outer, 0.));
        arc(&mut used, outer, 0., end);
        used.arc_to(point(half, half), px(0.), false, true, at(inner, end));
        arc(&mut used, inner, end, 0.);
        used.arc_to(point(half, half), px(0.), false, true, at(outer, 0.));
        used.close();
        if let Ok(used) = used.build() { window.paint_path(used, color.opacity(color.a * 0.7)); }
    }).size(u(16.)).flex_none()
}

#[derive(Default)]
struct Hover { trigger: bool, card: bool, dismissed: bool }

/// The trigger (percent and ring, or the token count when the window is unknown) and its hover
/// card. The card opens on hover or keyboard focus with no delay, inside the area that clips the
/// trigger (the pane), below it unless only above has room.
#[derive(IntoElement)]
pub struct ContextUsage { id: ElementId, usage: Usage, size: ButtonSize, open: Option<bool> }

impl ContextUsage {
    pub fn new(id: impl Into<ElementId>) -> Self { Self { id: id.into(), usage: Usage::default(), size: ButtonSize::Default, open: None } }
    pub fn usage(mut self, usage: Usage) -> Self { self.usage = usage; self }
    /// The trigger's size, for a row of smaller buttons.
    pub fn size(mut self, size: ButtonSize) -> Self { self.size = size; self }
    /// Controlled, as `HoverCard`'s `open`: hover and focus no longer decide.
    pub fn open(mut self, open: bool) -> Self { self.open = Some(open); self }
}

fn set_hover(state: &gpui::Entity<Hover>, on_card: bool, over: bool, cx: &mut App) {
    state.update(cx, |h, cx| {
        if on_card { h.card = over } else { h.trigger = over }
        if !h.card && !h.trigger { h.dismissed = false; }
        cx.notify();
    });
}

impl RenderOnce for ContextUsage {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let usage = self.usage;
        let state = window.use_keyed_state((self.id.clone(), "hover"), cx, |_, _| Hover::default());
        let focus: FocusHandle = window.use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| cx.focus_handle()).read(cx).clone();
        let focused = focus.contains_focused(window, cx) && window.last_input_was_keyboard();
        let hover = state.read(cx);
        let open = self.open.unwrap_or(!hover.dismissed && (hover.trigger || hover.card || focused));
        let p = transition((self.id.clone(), "card"), if open { 1f32 } else { 0. }, enter_exit(), window, cx);
        let (text, name) = match usage.fraction() {
            Some(f) => (percent(f), format!("Model context usage: {}", percent(f))),
            None => (compact(usage.used), format!("Model context usage: {} tokens", compact(usage.used))),
        };
        let (over, escape) = (state.clone(), state.clone());
        let trigger = div().id((self.id.clone(), "trigger")).track_focus(&focus).flex_none()
            .on_hover(move |is, _, cx| set_hover(&over, false, *is, cx))
            .on_key_down(move |event, _, cx| {
                if event.keystroke.key == "escape" { escape.update(cx, |h, cx| { h.dismissed = true; cx.notify(); }); }
            })
            .child(Button::new((self.id.clone(), "button")).variant(Variant::Ghost).size(self.size).has_icon().label(name)
                .child(div().text_color(t.muted_foreground).child(text))
                .when_some(usage.fraction(), |b, f| {
                    // `currentcolor`: the ghost button's own text color.
                    let color = if open { t.accent_foreground } else { t.foreground };
                    b.child(ring_icon(f, color))
                }));
        let card = (open || p > 0.).then(|| {
            let over = state.clone();
            div().id((self.id.clone(), "card")).debug_selector(|| "context-card".into()).w(u(256.)).max_w_full()
                .on_hover(move |is, _, cx| set_hover(&over, true, *is, cx))
                .opacity(p)
                .child(card_body(&usage, &t, window))
                .into_any_element()
        });
        Float { trigger: trigger.into_any_element(), card, gap: 4., slide: 8. * (1. - p) }
    }
}

fn card_body(usage: &Usage, t: &Tokens, window: &Window) -> impl IntoElement + use<> {
    let section = || div().flex().flex_col().w_full().p(u(12.));
    let line = || div().flex().items_center().justify_between().gap(u(12.));
    let fraction = usage.fraction();
    let header = section().gap(u(8.))
        .child(line()
            .children(fraction.map(|f| div().child(percent(f))))
            .child(div().font_family(t.font_mono.clone()).text_color(t.muted_foreground).child(match usage.max.filter(|_| fraction.is_some()) {
                Some(max) => format!("{} / {}", compact(usage.used), compact(max)),
                None => format!("{} tokens", compact(usage.used)),
            })))
        .children(fraction.map(|f| {
            // The original's indicator is cut by the rounded track: round on the left, square at the value.
            let f = f.clamp(0., 1.);
            gpui_base::Progress::new("progress").value(f * 100.).accessibility_label("Context used").w_full().h(u(8.)).rounded_full().bg(t.muted)
                .child(div().h_full().w(relative(f)).rounded_l(u(4.)).when(f >= 1., |d| d.rounded_r(u(4.))).bg(t.primary))
        }));
    let rows = [("Input", usage.input, usage.costs.input), ("Output", usage.output, usage.costs.output),
        ("Reasoning", usage.reasoning, usage.costs.reasoning), ("Cache", usage.cached, usage.costs.cached)];
    let rows: Vec<_> = rows.into_iter().filter(|(_, n, _)| *n > 0).map(|(name, n, cost)| {
        line().child(div().text_color(t.muted_foreground).child(name)).child(div().flex().child(compact(n))
            .children(cost.map(|c| div().ml(u(8.)).text_color(t.muted_foreground).child(format!("• {}", dollars(c))))))
    }).collect();
    let divided = |d: gpui::Div| d.border_t_1().border_color(t.border);
    div().w_full().flex().flex_col().overflow_hidden().rounded(u(RADIUS_MD)).border_1().border_color(t.border).bg(t.popover)
        .shadow(shadow_md(window.rem_size())).text_color(t.popover_foreground).font_family(t.font_sans.clone()).text_size(u(12.)).line_height(u(16.))
        .child(header)
        .when(!rows.is_empty(), |d| d.child(divided(section()).children(rows)))
        .children(usage.cost.map(|cost| {
            divided(line().w_full().p(u(12.))).bg(t.secondary).rounded_b(u(RADIUS_MD - 1.))
                .child(div().text_color(t.muted_foreground).child("Total cost")).child(div().child(dollars(cost)))
        }))
}

/// The trigger in the flow, and a card drawn over everything else but clipped by the same mask as
/// the trigger, so it stays in the pane and scales with it.
struct Float { trigger: AnyElement, card: Option<AnyElement>, gap: f32, slide: f32 }

impl IntoElement for Float {
    type Element = Self;
    fn into_element(self) -> Self { self }
}

impl Element for Float {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> { None }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> { None }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (self.trigger.request_layout(window, cx), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        self.trigger.prepaint(window, cx);
        let Some(mut card) = self.card.take() else { return };
        let mask: ContentMask<Pixels> = window.content_mask();
        let area = mask.bounds;
        let rem = window.rem_size() / 13.;
        let taken = card.layout_as_root(size(area.size.width.into(), gpui::AvailableSpace::MinContent), window, cx);
        let gap = rem * self.gap;
        let below = bounds.bottom() + gap;
        let above = bounds.top() - gap - taken.height;
        // Flip only when it does not fit below and does above.
        let up = below + taken.height > area.bottom() && above >= area.top();
        let x = (bounds.center().x - taken.width / 2.).min(area.right() - taken.width).max(area.left());
        // It comes in from 8 px toward the trigger's far side of the card.
        let y = if up { above + rem * self.slide } else { below - rem * self.slide };
        window.defer_draw(card, point(x, y), 1, Some(mask));
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        self.trigger.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext, VisualTestContext};

    use super::*;
    use crate::testing::{draw, open, press, tab};

    #[test]
    fn numbers_read_as_intl_writes_them() {
        let counts = [(0, "0"), (999, "999"), (1_000, "1K"), (1_500, "1.5K"), (62_000, "62K"), (123_456, "123K"), (999_600, "1M"), (1_234_567, "1.2M")];
        for (n, text) in counts { assert_eq!(compact(n), text); }
        assert_eq!(percent(0.31), "31%");
        assert_eq!(percent(0.1234), "12.3%");
        assert_eq!(dollars(0.156), "$0.16");
        assert_eq!(dollars(1234.5), "$1,234.50");
        assert_eq!(Usage { used: 1, max: Some(0), ..Default::default() }.fraction(), None);
    }

    fn harness(cx: &mut TestAppContext) -> &mut VisualTestContext {
        // Padded, so the pointer a test starts with at the origin is not on the trigger.
        open(cx, |_, _| div().size_full().flex().flex_col().items_start().p(px(40.))
            .child(ContextUsage::new("c").usage(Usage { used: 1, max: Some(2), input: 1, ..Default::default() })))
    }

    fn shown(cx: &mut VisualTestContext) -> bool { cx.debug_bounds("context-card").is_some() }

    #[gpui::test]
    fn hover_opens_at_once_and_leaving_closes(cx: &mut TestAppContext) {
        let cx = harness(cx);
        assert!(!shown(cx));
        cx.simulate_mouse_move(point(px(60.), px(58.)), None, Modifiers::default());
        draw(cx);
        assert!(shown(cx));
        cx.simulate_mouse_move(point(px(600.), px(400.)), None, Modifiers::default());
        draw(cx);
        draw(cx);
        assert!(!shown(cx));
    }

    #[gpui::test]
    fn keyboard_focus_opens_and_escape_closes(cx: &mut TestAppContext) {
        let cx = harness(cx);
        tab(cx);
        assert!(shown(cx));
        press(cx, "escape");
        draw(cx);
        assert!(!shown(cx));
    }

    #[gpui::test]
    fn the_card_stays_inside_the_window_and_flips_up(cx: &mut TestAppContext) {
        let cx = open(cx, |_, _| div().size_full().flex().flex_col().justify_end().items_end()
            .child(ContextUsage::new("c").usage(Usage { used: 1, input: 1, ..Default::default() }).open(true)));
        draw(cx);
        let card = cx.debug_bounds("context-card").expect("open");
        let area = cx.update(|window, _| window.viewport_size());
        assert!(card.left() >= px(0.) && card.right() <= area.width && card.top() >= px(0.));
        assert!(card.bottom() < area.height - px(20.), "above the trigger");
    }
}
