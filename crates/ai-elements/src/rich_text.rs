//! One run of styled, selectable text: what `TextView`'s own inline element cannot draw the way
//! streamdown does (inline code chips, list bullets, 600 bold, links).

use std::{cell::RefCell, ops::Range, rc::Rc};

use gpui::{
    App, AppContext as _, Bounds, CursorStyle, DispatchPhase, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId,
    IntoElement, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString, StyledText,
    TextLayout, TextRun, Window, fill, outline, point, px, size,
};
use gpui_base::{TextSelection, TextSelectionHandle, TextSelectionRegistration, TextSelectionRun};

use crate::{Tokens, theme::RADIUS_SM};

/// The invisible padding of an inline code chip: two no-break spaces a side, dropped on copy.
pub(crate) const PAD: &str = "\u{a0}\u{a0}";
/// A zero-width break after a hyphen, where CSS wraps and GPUI would not; dropped on copy.
pub(crate) const BREAK: &str = "\u{200b}";
/// The room a list bullet or task box is painted in, `list-inside`'s marker.
pub(crate) const MARKER: &str = "\u{2003}\u{a0}\u{2009}";

/// What is painted over the leading [`MARKER`].
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Marker {
    Bullet,
    Task(bool),
}

/// Calls the host with a link's URL.
pub(crate) type OnLink = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// What to say on hover over a link, when there is something.
pub(crate) type Tip = Rc<dyn Fn(&str) -> Option<SharedString>>;

pub(crate) struct RichText {
    id: ElementId,
    text: SharedString,
    styled: StyledText,
    chips: Vec<Range<usize>>,
    /// Rounded fills behind ranges of the text, such as the changed part of a diff line.
    tints: Vec<(Range<usize>, Hsla)>,
    links: Vec<(Range<usize>, SharedString)>,
    on_link: Option<OnLink>,
    tip: Option<Tip>,
    marker: Option<Marker>,
}

impl RichText {
    /// `runs` must cover `text` exactly.
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>, runs: Vec<TextRun>) -> Self {
        let text = text.into();
        Self { id: id.into(), styled: StyledText::new(text.clone()).with_runs(runs), text, chips: vec![], tints: vec![], links: vec![], on_link: None, tip: None, marker: None }
    }
    pub fn tints(mut self, tints: Vec<(Range<usize>, Hsla)>) -> Self { self.tints = tints; self }
    pub fn chips(mut self, chips: Vec<Range<usize>>) -> Self { self.chips = chips; self }
    pub fn links(mut self, links: Vec<(Range<usize>, SharedString)>, on_link: Option<OnLink>) -> Self {
        self.links = links;
        self.on_link = on_link;
        self
    }
    pub fn tip(mut self, tip: Option<Tip>) -> Self { self.tip = tip; self }
    pub fn marker(mut self, marker: Option<Marker>) -> Self { self.marker = marker; self }
}

/// Selected text without the padding this element added.
fn clean(text: &str) -> String { text.replace(MARKER, "").replace(PAD, "").replace(BREAK, "") }

fn link_at(layout: &TextLayout, links: &[(Range<usize>, SharedString)], position: Point<Pixels>) -> Option<usize> {
    let ix = layout.index_for_position(position).ok()?;
    links.iter().position(|(range, _)| range.contains(&ix))
}

/// The boxes `range` covers, one per visual line.
fn boxes(layout: &TextLayout, text: &str, range: Range<usize>) -> Vec<Bounds<Pixels>> {
    let line = layout.line_height();
    let mut out: Vec<Bounds<Pixels>> = vec![];
    let mut ix = range.start;
    for c in text[range].chars() {
        let next = ix + c.len_utf8();
        if let (Some(a), Some(b)) = (layout.position_for_index(ix), layout.position_for_index(next)) {
            // A wrapped character reports its start at the end of the line above.
            let (x0, y) = if a.y == b.y { (a.x, a.y) } else { (layout.bounds().left(), b.y) };
            match out.last_mut() {
                Some(last) if last.origin.y == y => last.size.width = b.x - last.origin.x,
                _ => out.push(Bounds::new(point(x0, y), size(b.x - x0, line))),
            }
        }
        ix = next;
    }
    out
}

/// The retained selection participant and the text it last had selected.
#[derive(Clone)]
pub(crate) struct Retained {
    handle: TextSelectionHandle,
    selected: Rc<RefCell<String>>,
    down: Rc<RefCell<Option<(usize, Point<Pixels>)>>>,
    hovered: Rc<RefCell<bool>>,
}

impl IntoElement for RichText {
    type Element = Self;
    fn into_element(self) -> Self { self }
}

impl Element for RichText {
    type RequestLayoutState = Retained;
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> { Some(self.id.clone()) }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> { None }

    fn request_layout(&mut self, global_id: Option<&GlobalElementId>, inspector_id: Option<&InspectorElementId>,
        window: &mut Window, cx: &mut App) -> (LayoutId, Retained) {
        let text = self.text.clone();
        let retained = window.with_element_state(global_id.expect("RichText has an id"), |retained: Option<Retained>, _| {
            let retained = retained.unwrap_or_else(|| {
                let handle = TextSelectionHandle::new(clean(&text), cx);
                let selected: Rc<RefCell<String>> = Rc::default();
                let copy = selected.clone();
                handle.copy_with(move |_| clean(&copy.borrow()), cx);
                Retained { handle, selected, down: Rc::default(), hovered: Rc::default() }
            });
            (retained.clone(), retained)
        });
        let (layout_id, ()) = self.styled.request_layout(None, inspector_id, window, cx);
        (layout_id, retained)
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, inspector_id: Option<&InspectorElementId>, bounds: Bounds<Pixels>,
        retained: &mut Retained, window: &mut Window, cx: &mut App) -> Hitbox {
        self.styled.prepaint(None, inspector_id, bounds, &mut (), window, cx);
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let registration = TextSelectionRegistration::new(hitbox.clone(), bounds)
            .with_text_bounds(vec![bounds])
            .with_rendered_element(&retained.handle, window, cx);
        retained.handle.register(registration, window, cx);
        if hitbox.is_hovered(window)
            && let Some(tip) = self.tip.as_ref()
            && let Some(ix) = link_at(self.styled.layout(), &self.links, window.mouse_position())
            && let Some(text) = tip(&self.links[ix].1)
        {
            window.set_tooltip(gpui::AnyTooltip {
                view: cx.new(|_| crate::tooltip::Tooltip(text)).into(), mouse_position: window.mouse_position(), anchor: None,
                check_visible_and_update: Rc::new(move |_, window, _| bounds.contains(&window.mouse_position())),
            });
        }
        hitbox
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, inspector_id: Option<&InspectorElementId>, bounds: Bounds<Pixels>,
        retained: &mut Retained, hitbox: &mut Hitbox, window: &mut Window, cx: &mut App) {
        let t = Tokens::of(cx);
        let layout = self.styled.layout().clone();
        let z = window.rem_size() / 13.;
        for chip in &self.chips {
            for b in boxes(&layout, &self.text, chip.clone()) {
                // `px-1.5` around the text, and no taller than the line.
                let chip = Bounds::new(point(b.left() + z, b.top() + z), size((b.size.width - z * 2.).max(px(0.)), b.size.height - z * 2.));
                window.paint_quad(fill(chip, t.muted.opacity(0.7)).corner_radii(z * (RADIUS_SM - 2.)));
            }
        }
        for (range, color) in &self.tints {
            if !self.text.is_char_boundary(range.start) || !self.text.is_char_boundary(range.end) || range.end > self.text.len() { continue; }
            for b in boxes(&layout, &self.text, range.clone()) {
                let fill_at = Bounds::new(point(b.left(), b.top() + z), size(b.size.width, b.size.height - z * 2.));
                window.paint_quad(fill(fill_at, *color).corner_radii(z * 4.));
            }
        }
        if let Some(marker) = self.marker
            && let Some(start) = layout.position_for_index(0)
        {
            let mid = start.y + layout.line_height() / 2.;
            match marker {
                Marker::Bullet => {
                    let dot = Bounds::new(point(start.x + z, mid - z * 2.5), size(z * 5., z * 5.));
                    window.paint_quad(fill(dot, window.text_style().color).corner_radii(z * 2.5));
                }
                Marker::Task(done) => {
                    let square = Bounds::new(point(start.x, mid - z * 6.5), size(z * 13., z * 13.));
                    let color = t.muted_foreground;
                    window.paint_quad(outline(square, color, Default::default()).corner_radii(z * 2.5));
                    if done { window.paint_quad(fill(square.inset(z * 3.), color).corner_radii(z)); }
                }
            }
        }

        let before = TextSelection::selected_text(window, cx);
        let projection = retained.handle.update_runs(&[TextSelectionRun::new(self.text.clone(), layout.clone(), bounds)], cx);
        *retained.selected.borrow_mut() = projection.ranges().iter().flatten().map(|r| &self.text[r.clone()]).collect();
        if before != TextSelection::selected_text(window, cx) { window.refresh(); }
        for range in projection.ranges().iter().flatten() {
            for b in boxes(&layout, &self.text, range.clone()) { window.paint_quad(fill(b, t.selection)); }
        }
        self.styled.paint(None, inspector_id, bounds, &mut (), &mut (), window, cx);

        let over = hitbox.is_hovered(window) && link_at(&layout, &self.links, window.mouse_position()).is_some();
        *retained.hovered.borrow_mut() = over;
        window.set_cursor_style(if over { CursorStyle::PointingHand } else { CursorStyle::IBeam }, hitbox);
        if self.links.is_empty() { return; }
        let (links, move_layout, hovered, move_box) = (self.links.clone(), layout.clone(), retained.hovered.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, _| {
            if phase != DispatchPhase::Bubble { return; }
            let over = move_box.is_hovered(window) && link_at(&move_layout, &links, event.position).is_some();
            if *hovered.borrow() != over { window.refresh(); }
        });
        let (links, down_layout, down, down_box) = (self.links.clone(), layout.clone(), retained.down.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, _| {
            if phase == DispatchPhase::Bubble && event.button == MouseButton::Left && down_box.is_hovered(window) {
                *down.borrow_mut() = link_at(&down_layout, &links, event.position).map(|ix| (ix, event.position));
            }
        });
        let (links, down, up_box, on_link) = (self.links.clone(), retained.down.clone(), hitbox.clone(), self.on_link.clone());
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || event.button != MouseButton::Left { return; }
            let Some((ix, at)) = down.borrow_mut().take() else { return };
            // A drag is a selection, not a click.
            let still = (event.position.x - at.x).abs() < px(3.) && (event.position.y - at.y).abs() < px(3.);
            if still && up_box.is_hovered(window) && link_at(&layout, &links, event.position) == Some(ix)
                && let Some(open) = &on_link
            {
                open(&links[ix].1, window, cx);
            }
        });
    }
}
