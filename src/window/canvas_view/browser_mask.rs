//! Clips live browser views to the canvas and routes clicks through covered areas to GPUI.
//! The container filters hit tests so WebKit keeps its original class and AppKit state.
#[cfg(target_os = "macos")]
use super::*;

#[cfg(target_os = "macos")]
type LocalMask = Option<([f32; 2], Vec<R>, Vec<R>)>;

#[cfg(target_os = "macos")]
pub(super) type MaskCache = Rc<RefCell<HashMap<String, LocalMask>>>;

/// A screen-space rectangle in logical pixels: x, y, width, height.
#[cfg(any(target_os = "macos", test))]
pub(super) type R = [f32; 4];

#[cfg(any(target_os = "macos", test))]
fn intersection([x, y, w, h]: R, [a, b, aw, bh]: R) -> Option<R> {
    let (left, top) = (x.max(a), y.max(b));
    let (right, bottom) = ((x + w).min(a + aw), (y + h).min(b + bh));
    (left < right && top < bottom).then_some([left, top, right - left, bottom - top])
}

#[cfg(any(target_os = "macos", test))]
fn subtract(rect: R, hole: R) -> impl Iterator<Item = R> {
    let [x, y, w, h] = rect;
    match intersection(rect, hole) {
        Some([a, b, aw, bh]) => [
            [x, y, w, b - y],
            [x, b + bh, w, y + h - (b + bh)],
            [x, b, a - x, bh],
            [a + aw, b, x + w - (a + aw), bh],
        ],
        None => [rect, [0.; 4], [0.; 4], [0.; 4]],
    }
    .into_iter()
    .filter(|r| r[2] > 0. && r[3] > 0.)
}

/// A box with rounded corners as rectangles, a row per px of each corner.
#[cfg(any(target_os = "macos", test))]
fn rounded([x, y, w, h]: R, radius: f32) -> Vec<R> {
    let radius = radius.min(w / 2.).min(h / 2.).max(0.).floor();
    let mut rows = vec![[x, y + radius, w, h - 2. * radius]];
    for row in 0..radius as usize {
        let up = radius - row as f32 - 0.5;
        let inset = radius - (radius * radius - up * up).sqrt();
        rows.push([x + inset, y + row as f32, w - 2. * inset, 1.]);
        rows.push([x + inset, y + h - row as f32 - 1., w - 2. * inset, 1.]);
    }
    rows
}

/// Foreground rectangles and the parts of the page outside the canvas, clipped to the page.
#[cfg(any(target_os = "macos", test))]
pub(super) fn covers(page: R, canvas: R, above: &[R]) -> Vec<R> {
    above
        .iter()
        .filter_map(|&r| intersection(page, r))
        .chain(subtract(page, canvas))
        .collect()
}

/// The disjoint parts of the page outside the union of the holes.
#[cfg(any(target_os = "macos", test))]
pub(super) fn visible(page: R, holes: &[R]) -> Vec<R> {
    let mut pieces: Vec<_> = [page]
        .into_iter()
        .filter(|r| r[2] >= 0.5 && r[3] >= 0.5)
        .collect();
    for &hole in holes {
        pieces = pieces
            .into_iter()
            .flat_map(|rect| subtract(rect, hole))
            .filter(|r| r[2] >= 0.5 && r[3] >= 0.5)
            .collect();
    }
    pieces
}

/// A native page without a current host has no pixels or hit targets in this window.
#[cfg(any(target_os = "macos", test))]
fn visible_in_host(frame: R, clip: Option<R>, above: &[R]) -> Vec<R> {
    clip.map_or_else(Vec::new, |clip| visible(frame, &covers(frame, clip, above)))
}

#[cfg(target_os = "macos")]
pub(super) fn rect(bounds: Bounds<Pixels>) -> R {
    [
        bounds.origin.x.into(),
        bounds.origin.y.into(),
        bounds.size.width.into(),
        bounds.size.height.into(),
    ]
}

/// What a tooltip hides of the page under it.
#[cfg(target_os = "macos")]
pub(super) fn rounded_rect(bounds: Bounds<Pixels>, radius: Pixels) -> Vec<R> { rounded(rect(bounds), radius.into()) }

#[cfg(target_os = "macos")]
impl AppWindow {
    /// Rectangles over a page relative to the canvas origin, which prepaint measures: foreground
    /// panes (hidden and click-through), then the pane's resize grips (click-through only).
    fn page_covers(&self, id: &str) -> (Vec<R>, Vec<R>) {
        let state = &self.canvas_state;
        let doc = state.shown.as_ref().unwrap_or(&state.doc);
        let Some(page) = doc.panes.iter().find(|p| p.id == id) else {
            return (vec![], vec![]);
        };
        let camera = state.doc.camera;

        // shortcut: rectangular holes leave square corners, use pane-shaped paths if the corners matter.
        let [x, y, w, h] = canophy::layout(camera, page).screen;
        // WebKit's native hit test also needs to leave the GPUI resize grips exposed.
        let border = canophy::layout::BORDER;
        let grips: Vec<R> = if state.locked() || doc.grid_of(&page.id).is_some() { vec![] } else {
            grip_rects([w - 2. * border, h - 2. * border]).into_iter()
                .map(|(_, [gx, gy, gw, gh])| [x + border + gx, y + border + gy, gw, gh]).collect()
        };
        let panes = doc.panes.iter()
            .filter(|p| doc.shown(p) && canvas_paint_order(state, p) > canvas_paint_order(state, page))
            .filter_map(|p| self.pane_screen_bounds(p).map(rect))
            // A tiled page's ring stands over its edges.
            .chain(self.tile_ring_width(id).into_iter().flat_map(|ring| {
                [[x, y, w, ring], [x, y + h - ring, w, ring], [x, y, ring, h], [x + w - ring, y, ring, h]]
            }))
            .collect();
        (panes, grips)
    }

    /// Masks the pages as it paints: by then the canvas, the controls, the native content slots and
    /// the tooltip, which is laid out last, have measured this frame.
    pub(in crate::window) fn browser_masks(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = &self.canvas_state;
        self.bounds.borrow_mut().retain(|key, _| key != "browser-canvas"
            && !key.starts_with("web-frame:") && !key.starts_with("web-body:")
            && !key.starts_with("cover:annotate"));
        let mut live = self.live_browser_views().peekable();
        live.peek()?;
        let pages: Vec<_> = live.filter_map(|(key, view)| {
            let (id, _) = key.split_once('/')?;
            let expanded = state.browser_tab.as_deref() == Some(id);
            let docked = self.has_canvas() && state.active_panel_pane() == Some(id);
            let (above, grips) = if expanded || docked { (vec![], vec![]) } else { self.page_covers(id) };
            // The canvas owns a press and the wheel over a pane nobody is in, also over a page an
            // agent woke (canophy laws 10 and 11): it shows, and clicks go past it. A tiled or
            // annotated page takes its input as it is.
            let yields = !expanded && !docked && !state.locked() && state.entered() != Some(id) && !state.annotations.contains_key(id);
            Some((key.to_owned(), id.to_owned(), view, expanded, docked, above, grips, yields))
        }).collect();
        let bounds = self.bounds.clone();
        // A menu's frame is wider than its painted boxes (room for a submenu). The page shows
        // through the empty part, but clicks there still reach the menu, which closes on them.
        let menu_frames: Vec<String> = self.overlays.iter()
            .filter(|o| self.copies.get(&o.slot).is_some_and(|copy| copy.inst.name == "menu"))
            .map(|o| format!("cover:overlay:{}", o.id)).collect();
        // An open popup takes every click from the page, so the click reaches its backdrop and closes it.
        let popup_open = self.overlays.iter().any(|o| o.kind == crate::window::OverlayKind::Popup);
        // Pages on the canvas are out of sight behind an open tab.
        let behind = self.canvas_behind();
        let controls = state.chrome.clone();
        let last = state.browsers.last_masks.clone();
        let this = cx.entity().downgrade();
        Some(
            canvas(
                // Forgets a tooltip of an earlier frame or another window.
                |_, _, _| { gpui_base::take_tooltip_cover(); },
                move |_, _, window, cx| {
                    let bounds = bounds.borrow();
                    let canvas = bounds.get("browser-canvas").copied();
                    let mut overlays: Vec<_> = bounds.iter().filter(|(k, _)| k.starts_with("cover:")).collect();
                    overlays.sort_unstable_by(|(a, _), (b, _)| a.cmp(b));
                    let (frames, overlays): (Vec<_>, Vec<_>) = overlays.into_iter().partition(|(k, _)| menu_frames.contains(k));
                    let mut overlays: Vec<_> = overlays.into_iter().map(|(_, bounds)| rect(*bounds)).collect();
                    // A menu scrolls inside its frame: only what the frame shows is painted, so only that hides the page.
                    let frames: Vec<_> = frames.into_iter().map(|(_, bounds)| *bounds).collect();
                    overlays.extend(gpui_shell::menu_covers().into_iter()
                        .map(|c| rect(frames.iter().find(|f| f.intersects(&c)).map_or(c, |f| f.intersect(&c)))));
                    if let Some((tip, radius)) = gpui_base::take_tooltip_cover() {
                        overlays.extend(rounded_rect(tip, radius));
                    }
                    let frames: Vec<_> = frames.into_iter().map(rect).collect();
                    let controls = controls.borrow();
                    for (key, id, view, expanded, docked, above, grips, yields) in pages {
                        let host = if docked && !expanded {
                            bounds.get(&format!("panel-body:{id}")).copied()
                        } else {
                            canvas.filter(|_| expanded || !behind)
                        };
                        let clip = host.map(|host| {
                            bounds.get(&format!("web-body:{id}")).map_or(host, |body| host.intersect(body))
                        });
                        let frame = bounds.get(&format!("web-frame:{key}")).copied().map(rect);
                        let frame = frame.unwrap_or([0.; 4]);
                        let to_window = |rects: Vec<R>| -> Vec<R> { rects.into_iter().filter_map(|[x, y, w, h]| {
                            let canvas = canvas?;
                            Some([x + f32::from(canvas.origin.x), y + f32::from(canvas.origin.y), w, h])
                        }).collect() };
                        let mut above = to_window(above);
                        above.extend_from_slice(&overlays);
                        above.extend(controls.iter().map(|control| rect(control.bounds)));
                        let pieces = visible_in_host(frame, clip.map(rect), &above);
                        // Grips and menu frames take clicks from the page but never hide it.
                        let grips = to_window(grips);
                        above.extend_from_slice(&frames);
                        above.extend_from_slice(&grips);
                        if popup_open {
                            above.push([0., 0., f32::MAX / 4., f32::MAX / 4.]);
                        }
                        let hits = if yields { vec![] } else if frames.is_empty() && grips.is_empty() && !popup_open { pieces.clone() } else { visible_in_host(frame, clip.map(rect), &above) };
                        // Translation alone can reuse the mask. Resizing also changes its layer frame.
                        let local = (pieces != [frame] || hits != [frame])
                            .then(|| ([frame[2], frame[3]], local_rects(frame, &pieces), local_rects(frame, &hits)));
                        if last.borrow().get(&key) == Some(&local) {
                            continue;
                        }
                        if set_mask(view.raw(), frame, &pieces, &hits) {
                            last.borrow_mut().insert(key, local);
                        } else {
                            let this = this.clone();
                            window.defer(cx, move |window, cx| {
                                let _ = this.update(cx, |this, cx| {
                                    if this.page_key(&id).as_deref() != Some(key.as_str()) { return; }
                                    if expanded
                                        && this.canvas_state.browser_tab.as_deref()
                                            == Some(id.as_str())
                                    {
                                        this.collapse_browser(window, cx);
                                    } else {
                                        this.rest_browser(&id, cx);
                                    }
                                });
                            });
                        }
                    }
                },
            )
            .absolute()
            .w(px(0.))
            .h(px(0.))
            .into_any_element(),
        )
    }
}

#[cfg(not(target_os = "macos"))]
impl super::AppWindow {
    pub(in crate::window) fn browser_masks(
        &self,
        _: &mut gpui::Context<Self>,
    ) -> Option<gpui::AnyElement> {
        None
    }
}

#[cfg(target_os = "macos")]
pub(super) use native::{clear_mask, place, set_mask, wrap};
#[cfg(target_os = "macos")]
use native::local_rects;

#[cfg(target_os = "macos")]
mod native {
    use super::R;
    use objc2::rc::Retained;
    use objc2::{DefinedClass, MainThreadMarker, define_class, msg_send};
    use objc2_app_kit::{NSAutoresizingMaskOptions, NSView};
    use objc2_core_graphics::CGMutablePath;
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use objc2_quartz_core::CAShapeLayer;
    use std::cell::RefCell;
    use wry::WebViewExtMacOS;

    define_class!(
        /// Hosts a live WKWebView and passes clicks through its covered regions.
        /// Keeping the web view's class intact preserves AppKit's property bookkeeping.
        #[unsafe(super = NSView)]
        #[thread_kind = objc2::MainThreadOnly]
        #[ivars = RefCell<Option<Vec<R>>>]
        struct CanopyBrowserClip;

        impl CanopyBrowserClip {
            #[unsafe(method(isFlipped))]
            fn is_flipped(&self) -> bool {
                true
            }

            #[unsafe(method(hitTest:))]
            fn hit_test(&self, point: NSPoint) -> *mut NSView {
                if let Some(rects) = self.ivars().borrow().as_ref() {
                    let Some(webview) = self.subviews().firstObject() else {
                        return std::ptr::null_mut();
                    };
                    // SAFETY: AppKit calls hitTest on the main thread with a live view.
                    let parent = unsafe { self.superview() };
                    let point = webview.convertPoint_fromView(point, parent.as_deref());
                    if !rects.iter().any(|&[x, y, w, h]| {
                        let (x, y, w, h) = (f64::from(x), f64::from(y), f64::from(w), f64::from(h));
                        point.x >= x && point.x < x + w && point.y >= y && point.y < y + h
                    }) {
                        return std::ptr::null_mut();
                    }
                }
                // SAFETY: NSView implements hitTest: with an unretained NSView return.
                let hit: *mut NSView = unsafe { msg_send![super(self), hitTest: point] };
                if std::ptr::eq(hit, &**self) {
                    return std::ptr::null_mut();
                }
                hit
            }
        }
    );

    pub(in crate::window::canvas_view) fn wrap(
        view: &wry::WebView,
    ) -> Result<Retained<NSView>, String> {
        let mtm = MainThreadMarker::new().expect("web views are built on the main thread");
        let webview = view.webview();
        // SAFETY: wry attached the web view on the main thread.
        let parent = unsafe { webview.superview() }.ok_or("web view has no parent")?;
        let clip = mtm.alloc::<CanopyBrowserClip>().set_ivars(RefCell::new(None));
        // SAFETY: initialize the NSView superclass with the parent's bounds.
        let clip: Retained<CanopyBrowserClip> =
            unsafe { msg_send![super(clip), initWithFrame: parent.bounds()] };
        clip.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        clip.setWantsLayer(true);
        // wry retains the original parent for returning focus to GPUI.
        parent.addSubview(&clip);
        clip.addSubview(&webview);
        webview.setAutoresizingMask(NSAutoresizingMaskOptions::empty());
        Ok(Retained::into_super(clip))
    }

    fn container(webview: &NSView) -> Option<Retained<CanopyBrowserClip>> {
        // SAFETY: only called on the main thread with a live web view.
        unsafe { webview.superview() }?.downcast().ok()
    }

    /// AppKit scales the parent coordinate system. WebKit's viewport stays at the child's size.
    pub(in crate::window::canvas_view) fn place(view: &wry::WebView, [x, y, w, h]: R, [width, height]: [f32; 2]) {
        if w <= 0. || h <= 0. || width <= 0. || height <= 0. { return; }
        let webview = view.webview();
        let Some(clip) = container(&webview) else { return };
        // SAFETY: this runs on the main thread with an attached view.
        let Some(parent) = (unsafe { clip.superview() }) else { return };
        let y = if parent.isFlipped() { f64::from(y) } else { parent.bounds().size.height - f64::from(y + h) };
        let frame = NSRect::new(NSPoint::new(x.into(), y), NSSize::new(w.into(), h.into()));
        let viewport = NSSize::new(width.into(), height.into());
        if clip.frame() != frame { clip.setFrame(frame); }
        if clip.bounds().size != viewport { clip.setBoundsSize(viewport); }
        let child = NSRect::new(NSPoint::new(0., 0.), viewport);
        if webview.frame() != child { webview.setFrame(child); }
    }

    pub(super) fn local_rects([frame_x, frame_y, _, _]: R, visible: &[R]) -> Vec<R> {
        // WKWebView is flipped, so top-left window coordinates only need the view origin subtracted.
        visible
            .iter()
            .map(|&[x, y, w, h]| [x - frame_x, y - frame_y, w, h])
            .collect()
    }

    pub(in crate::window::canvas_view) fn clear_mask(view: &wry::WebView) {
        let webview = view.webview();
        if let Some(clip) = container(&webview)
            && clip.ivars().borrow_mut().take().is_some()
            && let Some(layer) = webview.layer()
        {
            // SAFETY: this is the view's layer on the main thread.
            unsafe {
                layer.setMask(None);
            }
        }
    }

    /// Paints the page only in `visible` and lets it take clicks only in `hits` (a subset).
    pub(in crate::window::canvas_view) fn set_mask(view: &wry::WebView, frame: R, visible: &[R], hits: &[R]) -> bool {
        let webview = view.webview();
        let Some(clip) = container(&webview) else {
            return false;
        };
        if visible == [frame] && hits == [frame] {
            clear_mask(view);
            return true;
        }
        let native: &NSView = &webview;
        native.setWantsLayer(true);
        let Some(layer) = native.layer() else {
            return false;
        };

        let size = native.bounds().size;
        let local = |rects: &[R]| {
            let sx = size.width as f32 / frame[2].max(1.);
            let sy = size.height as f32 / frame[3].max(1.);
            local_rects(frame, rects).into_iter().map(|[x, y, w, h]| [x * sx, y * sy, w * sx, h * sy]).collect::<Vec<_>>()
        };
        let rects = local(visible);
        let path = CGMutablePath::new();
        for &[x, y, w, h] in &rects {
            let rect = NSRect::new(
                NSPoint::new(x.into(), y.into()),
                NSSize::new(w.into(), h.into()),
            );
            // SAFETY: a null transform leaves the rectangle in view coordinates.
            unsafe {
                CGMutablePath::add_rect(Some(&path), std::ptr::null(), rect);
            }
        }
        let shape = CAShapeLayer::layer();
        shape.setFrame(native.bounds());
        shape.setPath(Some(&path));
        // SAFETY: the new mask layer belongs to this main-thread view and has no parent.
        unsafe {
            layer.setMask(Some(&shape));
        }
        *clip.ivars().borrow_mut() = Some(local(hits));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{R, covers, intersection, rounded, visible, visible_in_host};

    const PAGE: R = [0., 0., 100., 100.];

    fn assert_area(parts: &[R], expected: f32) {
        for (i, &a) in parts.iter().enumerate() {
            assert!(parts[i + 1..].iter().all(|&b| intersection(a, b).is_none()));
        }
        assert_eq!(parts.iter().map(|r| r[2] * r[3]).sum::<f32>(), expected);
    }

    #[test]
    fn unobstructed_page() {
        let holes = covers(PAGE, PAGE, &[]);
        assert!(holes.is_empty());
        assert_eq!(visible(PAGE, &holes), [PAGE]);
    }

    #[test]
    fn foreground_pane_covers_a_quarter() {
        let quarter = [0., 0., 50., 50.];
        let holes = covers(PAGE, PAGE, &[[-10., -10., 60., 60.], [100., 0., 10., 10.]]);
        assert_eq!(holes, [quarter]);
        let parts = visible(PAGE, &holes);
        assert!(parts.iter().all(|&r| intersection(r, quarter).is_none()));
        assert_area(&parts, 7_500.);
    }

    #[test]
    fn a_rounded_hole_leaves_the_page_in_its_corners() {
        let holes = rounded([20., 20., 40., 24.], 6.);
        let parts = visible(PAGE, &holes);
        let shows = |x: f32, y: f32| parts.iter().any(|&[a, b, w, h]| x >= a && x < a + w && y >= b && y < b + h);
        assert!(shows(20.5, 20.5) && shows(59.5, 43.5), "outside the curve");
        assert!(!shows(40., 20.5) && !shows(20.5, 32.) && !shows(59.5, 32.) && !shows(40., 43.5), "inside it");
        assert_eq!(rounded([0., 0., 10., 10.], 0.), [[0., 0., 10., 10.]]);
    }

    #[test]
    fn overlapping_holes_are_subtracted_once() {
        let holes = [[0., 0., 50., 50.], [25., 25., 50., 50.]];
        let parts = visible(PAGE, &holes);
        assert!(
            parts
                .iter()
                .all(|&r| holes.iter().all(|&h| intersection(r, h).is_none()))
        );
        assert_area(&parts, 5_625.);
    }

    #[test]
    fn native_page_uses_the_current_dock_clip_for_both_paint_and_input() {
        let live_frame = [690., 62., 600., 420.];
        let dock_before = [700., 80., 500., 360.];
        let dock_after_resize = [820., 80., 380., 360.];
        let popup = [880., 120., 130., 160.];
        for dock in [dock_before, dock_after_resize] {
            let parts = visible_in_host(live_frame, Some(dock), &[popup]);
            assert!(parts.iter().all(|&part| intersection(part, dock) == Some(part)
                && intersection(part, popup).is_none()));
            assert_area(&parts, dock[2] * dock[3] - popup[2] * popup[3]);
        }
        assert!(visible_in_host(live_frame, None, &[popup]).is_empty());
    }

    #[test]
    fn canvas_edge_covers_offscreen_half() {
        let holes = covers(PAGE, [50., 0., 100., 100.], &[]);
        assert_eq!(holes, [[0., 0., 50., 100.]]);
        assert_eq!(visible(PAGE, &holes), [[50., 0., 50., 100.]]);
    }
}
