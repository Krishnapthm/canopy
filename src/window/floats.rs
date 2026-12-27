// Modified for Canopy.
//! Floating blocks: mods (or terminals) over a node, snapped to one of its
//! edges and a third along it. Drag one anywhere; let go and it springs to
//! the nearest edge. Left and right make it vertical, top and bottom
//! horizontal; its mod reads that with `placement()`.
//!
//! A block with `peek` on a side edge is a drawer: the mod draws one full
//! layout, Canopy shows only the `peek` px next to the edge and slides the rest
//! out on hover. Nothing inside moves; only the cut does.

use super::*;
use crate::layout::{Align, Edge, Float, snap};
use ai_elements::OnSurface as _;

/// Space between a floating block and its node's edge, in px at zoom 1.
const MARGIN: f32 = 12.0;
/// How far the pointer moves before a press becomes a drag.
const DRAG_START: f32 = 4.0;
const SNAP_MS: f32 = 360.0;

/// Inset between a floating frame's border and its content, on every side.
const FRAME_PAD: f32 = 6.0;
/// How long a drawer takes to slide open or shut.
const REVEAL_MS: f32 = 220.0;
/// How long the pointer may be away before a floating block counts as not hovered.
const LEAVE_MS: u64 = 280;

pub fn slot(id: &str) -> String {
    format!("float:{id}")
}

fn content_slot(id: &str) -> String {
    format!("float:{id}#content")
}

/// How open a drawer is (0 shut, 1 open), easing toward where hover wants it.
pub struct Reveal {
    from: f32,
    to: f32,
    start: Instant,
}

impl Reveal {
    fn now(&self) -> f32 {
        let t = (self.start.elapsed().as_secs_f32() * 1000.0 / REVEAL_MS).clamp(0.0, 1.0);
        let e = 1.0 - (1.0 - t).powi(3);
        self.from + (self.to - self.from) * e
    }

    fn running(&self) -> bool {
        (self.now() - self.to).abs() > 1e-3
    }
}

pub struct FloatDrag {
    id: String,
    owner: String,
    down: Point<Pixels>,
    pointer: Point<Pixels>,
    /// Where the pointer holds the block, as shares of its size.
    grab: (f32, f32),
    moving: bool,
    /// Where it lands if dropped now (it already takes that shape).
    target: (Edge, Align),
}

pub struct FloatAnim {
    /// Offset from its place when the spring started; it eases to zero.
    from: Point<Pixels>,
    start: Instant,
}

/// Ease out with a small overshoot, so the snap feels like a spring.
fn spring(t: f32) -> f32 {
    let (c1, t) = (1.25, t.clamp(0.0, 1.0) - 1.0);
    1.0 + (c1 + 1.0) * t * t * t + c1 * t * t
}

/// Where a block of `size` sits in `owner` at a placement (top-left corner).
fn home(owner: Bounds<Pixels>, m: Pixels, size: Size<Pixels>, (edge, align): (Edge, Align)) -> Point<Pixels> {
    let along = |start: Pixels, room: Pixels, len: Pixels| match align {
        Align::Start => start + m,
        Align::Center => start + (room - len) / 2.0,
        Align::End => start + room - m - len,
    };
    let x = match edge {
        Edge::Left => owner.origin.x + m,
        Edge::Right => owner.right() - m - size.width,
        Edge::Top | Edge::Bottom => along(owner.origin.x, owner.size.width, size.width),
    };
    let y = match edge {
        Edge::Top => owner.origin.y + m,
        Edge::Bottom => owner.bottom() - m - size.height,
        Edge::Left | Edge::Right => along(owner.origin.y, owner.size.height, size.height),
    };
    point(x, y)
}

impl AppWindow {
    /// How far a floating block stays from each side of its owner (left, top, right, bottom): on the
    /// canvas, clear of the panels over it and of a layout's status bar.
    fn float_clear(&self, owner_bounds: &str) -> [Pixels; 4] {
        if owner_bounds != "canopy-canvas" { return [px(0.); 4]; }
        let [left, top, right, bottom] = self.shell.free.map(px);
        [left, top, right, bottom + super::bottom_overlay(&self.chrome)]
    }

    /// Its margin inside that part.
    fn float_margin(&self, owner_bounds: &str) -> Pixels {
        if owner_bounds == "canopy-canvas" { px(settings::get().shell.raised.gap * canvas_view::scale()) } else { settings::z(MARGIN) }
    }

    /// The part of an owner a floating block can sit in; rendering and dropping both use it.
    fn float_area(&self, owner_bounds: &str, owner: Bounds<Pixels>) -> Bounds<Pixels> {
        let [left, top, right, bottom] = self.float_clear(owner_bounds);
        Bounds::new(owner.origin + point(left, top), size((owner.size.width - left - right).max(px(0.)), (owner.size.height - top - bottom).max(px(0.))))
    }

    /// What `placement()` tells each floating mod (a dragged one: where it would land).
    pub(super) fn float_placements(&self) -> Value {
        let mut out = serde_json::Map::new();
        for n in self.chrome.walk() {
            for f in &n.floating {
                let drag = self.float_drag.as_ref().filter(|d| d.id == f.id && d.moving);
                let (edge, align) = drag.map_or((f.edge, f.align), |d| d.target);
                let hovered = drag.is_some() || self.float_hover.contains(&f.id);
                out.insert(f.id.clone(), json!({ "edge": edge, "align": align, "vertical": edge.vertical(), "dragging": drag.is_some(), "hovered": hovered }));
            }
        }
        Value::Object(out)
    }

    /// Placements plus where each sits in the window (px), for `canopy status`.
    pub(super) fn float_status(&self) -> Value {
        let mut v = self.float_placements();
        let bounds = self.bounds.borrow();
        if let Some(map) = v.as_object_mut() {
            for (id, info) in map.iter_mut() {
                if let Some(b) = bounds.get(&slot(id)) {
                    info["bounds"] = json!([f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height)]);
                }
            }
        }
        v
    }

    pub(super) fn render_floats(&self, n: &Node, cx: &mut Context<Self>) -> Vec<AnyElement> {
        n.floating.iter().filter(|f| !f.hidden)
            .map(|f| self.render_float(n, f, cx)).collect()
    }

    fn render_float(&self, owner: &Node, f: &Float, cx: &mut Context<Self>) -> AnyElement {
        let slot = slot(&f.id);
        // The canvas's toolbar holds other things than tools at times, between two arrows.
        let toolbar = f.id == "toolbar" && matches!(owner.kind, Kind::Canvas);
        let situation = toolbar.then(|| self.toolbar_content(f.edge.vertical(), cx)).flatten();
        let content = match (&f.content, self.copies.get(&slot), self.terms.get(&slot)) {
            (Content::Terminal { .. }, _, Some(t)) => {
                div().w(settings::z(560.0)).h(settings::z(320.0)).rounded(settings::z(ui::RADIUS_LG)).overflow_hidden().child(super::shown_terminal(&t.view, cx)).into_any_element()
            }
            (_, Some(Copy { root: Some(root), inst, .. }), _) => {
                div().key_context(format!("Mod mod = {}", inst.name).as_str()).child(root.clone()).into_any_element()
            }
            (_, Some(Copy { error: Some(e), inst, .. }), _) => div()
                .max_w(settings::z(360.0))
                .p_2()
                .rounded(settings::z(ui::RADIUS))
                .bg(c("popover"))
                .text_xs()
                .text_color(c("blocked"))
                .child(format!("{} did not load: {e}", inst.name))
                .into_any_element(),
            _ => div().into_any_element(),
        };
        let content = situation.unwrap_or(content);
        let measure = |key: String| {
            let bounds_map = self.bounds.clone();
            canvas(move |b, _, _| { bounds_map.borrow_mut().insert(key, b); }, |_, _, _, _| {}).absolute().top_0().left_0().size_full()
        };
        let drag = self.float_drag.as_ref().filter(|d| d.id == f.id && d.moving);
        let (edge, _) = drag.map_or((f.edge, f.align), |d| d.target);

        // A drawer: the content keeps its full size; the box shows `peek` px of
        // it next to the edge, more as it opens.
        let natural = self.bounds.borrow().get(&content_slot(&f.id)).map(|b| b.size);
        let peek = f.peek.filter(|_| edge.vertical()).map(|p| settings::z(p));
        let open = self.float_reveal.get(&f.id).map_or(0.0, Reveal::now);
        let cut = match (peek, natural) {
            (Some(p), Some(n)) if p < n.width => Some(size(p + (n.width - p) * open, n.height)),
            _ => None,
        };
        // Content size is only known after layout: when it changes, draw again
        // at once so the cut follows (else it waits for some other redraw).
        let content_measure = {
            let (bounds_map, key) = (self.bounds.clone(), content_slot(&f.id));
            canvas(
                move |b, window, _| {
                    if natural.is_none_or(|n| (n.width - b.size.width).abs() > px(0.5) || (n.height - b.size.height).abs() > px(0.5)) {
                        window.request_animation_frame();
                    }
                    bounds_map.borrow_mut().insert(key, b);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full()
        };
        // Canopy draws the frame (like a dialog's), so a closed drawer is a whole
        // slim panel; the mod draws only what's inside, edge to edge.
        let pad = settings::z(FRAME_PAD);
        let border = px(1.0);
        let raised = ai_elements::Tokens::of(cx).surfaces.raised;
        let empty = natural.is_some_and(|n| n.width < px(1.0) || n.height < px(1.0));
        let mut inner = div().child(content_measure).child(content);
        if let (Some(c), Some(n)) = (cut, natural) {
            // Held to the edge: the side away from it is what the cut hides.
            let x = if edge == Edge::Right { c.width - n.width } else { px(0.0) };
            inner = inner.absolute().left(x + pad).top(pad);
        }
        let owner_bounds = if matches!(owner.kind, Kind::Canvas) { "canopy-canvas" }
            else { &owner.id };
        let (id, owner_id, hover_id) = (f.id.clone(), owner_bounds.to_owned(), f.id.clone());
        let mut body = div()
            .id(SharedString::from(slot.clone()))
            .relative()
            .when(!empty, |b| {
                b.p(pad)
                    .surface(&raised, px(settings::ui_font_size()))
                    .when(drag.is_some(), |b| b.border_color(c("accent")))
            })
            .when_some(cut.zip(natural), |b, (c, n)| {
                b.w(c.width + border * 2.0).h(n.height + pad * 2.0 + border * 2.0).overflow_hidden()
            })
            .occlude()
            .on_hover(cx.listener(move |this, hovered: &bool, window, cx| this.float_hovered(&hover_id, *hovered, window, cx)))
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, ev: &MouseDownEvent, _, _| this.float_press(&id, &owner_id, ev.position)))
            .child(inner);
        if let Some(a) = self.float_anims.get(&f.id) {
            let left = 1.0 - spring(a.start.elapsed().as_secs_f32() * 1000.0 / SNAP_MS);
            body = body.left(a.from.x * left).top(a.from.y * left);
        }
        // The outer box is what's measured and placed: the spring offset doesn't move it.
        if !empty && natural.is_some() && matches!(owner.kind, Kind::Canvas) {
            let bounds = self.bounds.clone();
            let key = format!("cover:canvas-float:{}", f.id);
            body = body.child(canvas(move |b, window, _| {
                let visible = b.intersect(&window.content_mask().bounds);
                if visible.size.width > px(0.) && visible.size.height > px(0.) {
                    bounds.borrow_mut().insert(key, visible);
                }
            // Pinned to the corner: after the content, an absolute box without insets sits below it.
            }, |_, _, _, _| {}).absolute().top_0().left_0().size_full());
        }
        let mut outer = div().relative().flex_none().child(measure(slot.clone())).child(body);
        if natural.is_none() {
            // Measured once before it shows, so it never flashes open.
            outer = outer.opacity(0.0);
        }
        if toolbar && natural.is_some() && !empty {
            outer = div().relative().flex_none().child(self.with_arrows(outer.into_any_element(), f.edge.vertical(), cx));
        }
        // Tile view tucks the toolbar under the sheet; the keyboard in it brings it up.
        let outer = if toolbar {
            let height = self.bounds.borrow().get(&slot).map_or(0., |b| f32::from(b.size.height));
            let down = self.tucked_by(f32::from(self.float_margin("canopy-canvas") + self.float_clear("canopy-canvas")[3]), height);
            let outer = outer.track_focus(&self.tools_focus[0]);
            div().flex_none().child(crate::window::canvas_view::Tuck { id: "toolbar", down,
                place: Box::new(move |y| outer.top(px(y)).into_any_element()) })
        } else { outer };

        let bounds = self.bounds.borrow();
        if let (Some(d), Some(ob)) = (drag, bounds.get(owner_bounds)) {
            let size = bounds.get(&slot).map(|b| b.size).unwrap_or_default();
            let x = d.pointer.x - ob.origin.x - size.width * d.grab.0;
            let y = d.pointer.y - ob.origin.y - size.height * d.grab.1;
            return div().absolute().inset_0().child(outer.absolute().left(x).top(y).opacity(0.92)).into_any_element();
        }
        let margin = self.float_margin(owner_bounds);
        let [left, top, right, bottom] = self.float_clear(owner_bounds);
        let mut layer = div().absolute().left(left).top(top).right(right).bottom(bottom).p(margin).flex();
        layer = if f.edge.vertical() { layer.flex_row() } else { layer.flex_col() };
        // Longer than its owner along its edge: it scrolls in a lane across the owner instead
        // of clipping its ends. The lane's padding keeps the frame's shadow.
        let frame = (pad + border) * 2.0;
        let overflow = natural.zip(bounds.get(owner_bounds)).map(|(n, ob)| (n, self.float_area(owner_bounds, *ob))).is_some_and(|(n, area)| if f.edge.vertical() {
            n.height + frame > area.size.height - margin * 2.0
        } else {
            n.width + frame > area.size.width - margin * 2.0
        });
        let outer = if overflow {
            let lane = div().id(SharedString::from(format!("float-lane:{}", f.id))).flex().p(margin);
            let lane = if f.edge.vertical() { lane.h_full().flex_col().overflow_y_scroll() } else { lane.w_full().overflow_x_scroll() };
            layer = layer.p(px(0.0));
            lane.child(outer).into_any_element()
        } else { outer.into_any_element() };
        layer = match f.edge {
            Edge::Left | Edge::Top => layer.justify_start(),
            Edge::Right | Edge::Bottom => layer.justify_end(),
        };
        layer = match f.align {
            Align::Start => layer.items_start(),
            Align::Center => layer.items_center(),
            Align::End => layer.items_end(),
        };
        layer.child(outer).into_any_element()
    }

    fn float_press(&mut self, id: &str, owner: &str, at: Point<Pixels>) {
        let b = self.bounds.borrow().get(&slot(id)).copied();
        let share = |v: Pixels, start: Pixels, len: Pixels| if len > px(0.0) { f32::from(v - start) / f32::from(len) } else { 0.5 };
        let grab = b.map_or((0.5, 0.5), |b| (share(at.x, b.origin.x, b.size.width), share(at.y, b.origin.y, b.size.height)));
        let target = self.chrome.walk().iter().flat_map(|n| &n.floating).find(|f| f.id == id).map(|f| (f.edge, f.align)).unwrap_or_default();
        self.float_drag = Some(FloatDrag { id: id.to_owned(), owner: owner.to_owned(), down: at, pointer: at, grab, moving: false, target });
    }

    fn float_move(&mut self, at: Point<Pixels>, pressed: bool, cx: &mut Context<Self>) {
        let Some(d) = &mut self.float_drag else { return };
        if !pressed {
            self.float_drag = None;
            cx.notify();
            return;
        }
        d.pointer = at;
        let dist = f32::from((at.x - d.down.x).abs()).max(f32::from((at.y - d.down.y).abs()));
        if !d.moving && dist < DRAG_START {
            return;
        }
        d.moving = true;
        let d = self.float_drag.as_ref().unwrap();
        let bounds = self.bounds.borrow();
        let target = bounds.get(&d.owner).zip(bounds.get(&slot(&d.id))).map(|(ob, b)| {
            let area = self.float_area(&d.owner, *ob);
            let cx_ = at.x - b.size.width * d.grab.0 + b.size.width / 2.0 - area.origin.x;
            let cy_ = at.y - b.size.height * d.grab.1 + b.size.height / 2.0 - area.origin.y;
            snap(f32::from(cx_), f32::from(cy_), f32::from(area.size.width), f32::from(area.size.height))
        });
        drop(bounds);
        if let (Some(target), Some(d)) = (target, &mut self.float_drag) { d.target = target; }
        if mods::publish_floats(self.float_placements()) {
            self.refresh_mods(cx);
        }
        cx.notify();
    }

    /// Ends a press. A drag drops and springs into place (returns true so the
    /// release doesn't also click what's under it); a plain press was a click.
    fn float_release(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(d) = self.float_drag.take() else { return false };
        cx.defer_in(window, |this, window, cx| this.refocus(window, cx));
        if !d.moving {
            return false;
        }
        let bounds = self.bounds.borrow();
        let anim = match (bounds.get(&d.owner), bounds.get(&slot(&d.id))) {
            (Some(ob), Some(b)) => {
                let from = point(at.x - b.size.width * d.grab.0, at.y - b.size.height * d.grab.1);
                let to = home(self.float_area(&d.owner, *ob), self.float_margin(&d.owner), b.size, d.target);
                Some(FloatAnim { from: point(from.x - to.x, from.y - to.y), start: Instant::now() })
            }
            _ => None,
        };
        drop(bounds);
        if let Some(f) = self.chrome.find_float_mut(&d.id) {
            (f.edge, f.align) = d.target;
        }
        if let Some(a) = anim {
            self.float_anims.insert(d.id, a);
        }
        self.save();
        if mods::publish_floats(self.float_placements()) {
            self.refresh_mods(cx);
        }
        cx.notify();
        true
    }

    /// Gives the keyboard back to what the layout shows (a press on a mod takes it).
    pub(super) fn refocus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlays.iter().any(|o| o.kind.modal_keys()) {
            return;
        }
        let focus = match self.agent_block() {
            Some(block) => self.shown_agent().and_then(|a| self.agent_view(&block, &a)).map(|t| t.focus.clone()),
            // The entered cell, or the canvas itself.
            None if self.has_canvas() => return self.restore_focus(window, cx),
            None => self.focused_pane.as_ref().and_then(|p| self.terms.get(p)).map(|t| t.focus.clone()),
        };
        if let Some(f) = focus {
            f.focus(window, cx);
        }
    }

    /// Starts easing any floating block whose content changed size, drops
    /// finished springs, and asks for frames while anything moves.
    pub(super) fn tick_floats(&mut self, window: &mut Window) {
        let ids: Vec<String> = self.chrome.walk().iter().flat_map(|n| &n.floating).map(|f| f.id.clone()).collect();
        self.float_reveal.retain(|id, _| ids.contains(id));
        for id in ids {
            // Open while hovered or carried.
            let dragged = self.float_drag.as_ref().is_some_and(|d| d.id == id && d.moving);
            let want = if dragged || self.float_hover.contains(&id) { 1.0 } else { 0.0 };
            let now = self.float_reveal.get(&id).map_or(0.0, Reveal::now);
            if self.float_reveal.get(&id).is_none_or(|r| r.to != want) {
                self.float_reveal.insert(id, Reveal { from: now, to: want, start: Instant::now() });
            }
        }
        self.float_anims.retain(|_, a| a.start.elapsed().as_secs_f32() * 1000.0 < SNAP_MS);
        if !self.float_anims.is_empty() || self.float_reveal.values().any(Reveal::running) {
            window.request_animation_frame();
        }
    }

    /// Hover tells the mod (`placement().hovered`) at once; leaving waits a
    /// moment, so crossing a gap or the edge doesn't make it flicker.
    fn float_hovered(&mut self, id: &str, hovered: bool, window: &mut Window, cx: &mut Context<Self>) {
        let seq = self.float_leave.entry(id.to_owned()).or_default();
        *seq += 1;
        if hovered {
            if self.float_hover.insert(id.to_owned()) && mods::publish_floats(self.float_placements()) {
                self.refresh_mods(cx);
            }
            cx.notify();
            return;
        }
        let (id, mine) = (id.to_owned(), *seq);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(LEAVE_MS)).await;
            let _ = this.update(cx, |this, cx| {
                if this.float_leave.get(&id) == Some(&mine) && this.float_hover.remove(&id) {
                    if mods::publish_floats(this.float_placements()) {
                        this.refresh_mods(cx);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// While a floating block is pressed, follows the pointer anywhere in the window.
    pub(super) fn float_tracker(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.float_drag.as_ref()?;
        let this = cx.entity().downgrade();
        Some(
            canvas(
                |_, _, _| {},
                move |_, _, window, _| {
                    let t = this.clone();
                    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            let _ = t.update(cx, |this, cx| this.float_move(ev.position, ev.pressed_button == Some(MouseButton::Left), cx));
                        }
                    });
                    let t = this.clone();
                    window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                        if phase == DispatchPhase::Capture && ev.button == MouseButton::Left {
                            let dropped = t.update(cx, |this, cx| this.float_release(ev.position, window, cx)).unwrap_or(false);
                            if dropped {
                                cx.stop_propagation();
                            }
                        }
                    });
                },
            )
            .absolute()
            .size_full()
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Align, Edge, MARGIN, home, spring};
    use gpui::{Bounds, point, px, size};

    #[test]
    fn the_spring_overshoots_then_settles() {
        assert_eq!(spring(0.0), 0.0);
        assert!((spring(1.0) - 1.0).abs() < 1e-6);
        assert!((1..100).map(|i| spring(i as f32 / 100.0)).any(|v| v > 1.0));
    }

    #[test]
    fn home_respects_edges_and_thirds() {
        let owner = Bounds::new(point(px(0.0), px(0.0)), size(px(1000.0), px(600.0)));
        let s = size(px(40.0), px(200.0));
        assert_eq!(home(owner, px(MARGIN), s, (Edge::Left, Align::Center)), point(px(12.0), px(200.0)));
        assert_eq!(home(owner, px(MARGIN), s, (Edge::Right, Align::End)), point(px(948.0), px(388.0)));
        assert_eq!(home(owner, px(MARGIN), s, (Edge::Top, Align::Start)), point(px(12.0), px(12.0)));
    }
}
