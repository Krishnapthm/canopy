//! Image pane rendering and region comments. See docs/site/content/images-and-pdfs.md.
use super::*;
use gpui::{ObjectFit, StyledImage, img};
use std::path::Path;

fn image_rect(
    body: Bounds<Pixels>,
    (iw, ih): (u32, u32),
    pane_scale: f32,
    a: Point<Pixels>,
    b: Point<Pixels>,
) -> Option<[u32; 4]> {
    let (bw, bh) = (f32::from(body.size.width), f32::from(body.size.height));
    let scale = (bw / iw as f32).min(bh / ih as f32).min(pane_scale);
    if !scale.is_finite() || scale <= 0. || iw == 0 || ih == 0 {
        return None;
    }
    let axis = |a: Pixels, b: Pixels, origin: Pixels, displayed: f32, pixels: u32| {
        let start = f32::from(origin) + (displayed - pixels as f32 * scale) / 2.;
        let at = |p: Pixels| ((f32::from(p) - start) / scale).clamp(0., pixels as f32);
        let (lo, hi) = (at(a.min(b)), at(a.max(b)));
        (
            (lo.round() as u32).min(pixels),
            (hi - lo).round() as u32,
            hi - lo >= 4.,
        )
    };
    let (x, w, wide) = axis(a.x, b.x, body.origin.x, bw, iw);
    let (y, h, tall) = axis(a.y, b.y, body.origin.y, bh, ih);
    (wide && tall).then_some([x, y, w.min(iw - x), h.min(ih - y)])
}

/// An image's pixel size, read from its bytes (the extension may lie); an SVG's drawn size.
fn image_size(path: &Path) -> Result<(u32, u32), String> {
    if crate::visual::Format::of(path) == Some(crate::visual::Format::Svg) {
        return crate::visual::svg_size(&std::fs::read(path).map_err(|e| e.to_string())?);
    }
    image::ImageReader::open(path).map_err(|e| e.to_string())?.with_guessed_format().map_err(|e| e.to_string())?
        .into_dimensions().map_err(|e| e.to_string())
}

/// The image a pane draws through the image body: an image pane's, or a visual's without a
/// page of its own (SVG, image, or the still of an HTML one).
fn drawn_image(pane: &canvas::Pane) -> Option<&str> {
    match &pane.kind {
        canvas::Kind::Image { path } => Some(path),
        canvas::Kind::Visual { path, page: None } => Some(path),
        _ => None,
    }
}

/// Decodes a replacement before the live surface gives up its last good frame.
pub(super) fn decode_preview(path: &Path, kind: FileKind, svg: gpui::SvgRenderer) -> anyhow::Result<Arc<gpui::RenderImage>> {
    let bytes = std::fs::read(path)?;
    let format = if kind == FileKind::Svg {
        gpui::ImageFormat::Svg
    } else {
        match image::guess_format(&bytes)? {
            image::ImageFormat::Png => gpui::ImageFormat::Png,
            image::ImageFormat::Jpeg => gpui::ImageFormat::Jpeg,
            image::ImageFormat::Gif => gpui::ImageFormat::Gif,
            image::ImageFormat::WebP => gpui::ImageFormat::Webp,
            image::ImageFormat::Bmp => gpui::ImageFormat::Bmp,
            image::ImageFormat::Tiff => gpui::ImageFormat::Tiff,
            _ => anyhow::bail!("Unsupported image encoding"),
        }
    };
    gpui::Image::from_bytes(format, bytes).to_image_data(svg)
}

/// Where a comment on a region of a drawn image goes, and what it points at: an image's own
/// region, or a visual's, naming the SVG elements marked so the agent needs no screenshot.
fn region_comment(pane: &canvas::Pane, path: &str, rect: [f32; 4]) -> (crate::comments::Target, crate::comments::Anchor) {
    let Some(target) = matches!(pane.kind, canvas::Kind::Visual { .. }).then(|| visual_pane::target(path)).flatten() else {
        return (crate::comments::Target::Image(path.into()), crate::comments::Anchor::Region { rect });
    };
    // shortcut: the SVG is parsed again per comment (milliseconds for hand-sized drawings); cache the tree if huge ones appear.
    let ids = (crate::visual::Format::of(Path::new(path)) == Some(crate::visual::Format::Svg))
        .then(|| std::fs::read(path).ok().and_then(|bytes| crate::visual::svg_tree(&bytes).ok()))
        .flatten().map(|tree| crate::visual::svg_ids_in(&tree, rect, 3)).unwrap_or_default();
    let anchor = if ids.is_empty() { crate::comments::Anchor::Region { rect } }
        else { crate::comments::Anchor::Element { selector: ids.iter().map(|id| format!("#{id}")).collect::<Vec<_>>().join(", "), rect } };
    (target, anchor)
}

fn bounds_key(id: &str) -> String {
    format!("pane-image-{id}")
}

impl AppWindow {
    /// Caches and returns the source dimensions in pixels.
    pub(super) fn open_image(
        &mut self,
        path: &Path,
        canonical: &str,
    ) -> Result<(u32, u32), String> {
        if let Some(&size) = self.canvas_state.image_sizes.get(canonical) {
            return Ok(size);
        }
        let size = image_size(path)?;
        self.canvas_state.image_sizes.insert(canonical.into(), size);
        self.canvas_state.image_errors.remove(canonical);
        Ok(size)
    }

    /// Keeps image dimensions and body bounds only while their panes are open.
    pub(super) fn prune_images(&mut self, ids: &[String]) {
        let state = &mut self.canvas_state;
        let open =
            |path: &String| {
                state.doc.panes.iter().any(|p| drawn_image(p) == Some(path.as_str()))
            };
        state.image_sizes.retain(|path, _| open(path));
        state.image_errors.retain(open);
        if let Some((id, _, _)) = &state.region
            && ids.contains(id)
        {
            state.region = None;
        }
        let mut bounds = self.bounds.borrow_mut();
        for id in ids {
            bounds.remove(&bounds_key(id));
        }
    }

    /// Measures restored images once and reports unavailable sources.
    pub(super) fn sync_image_sizes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let targets: Vec<_> = self.canvas_state.doc.panes.iter().filter_map(|pane| match &pane.kind {
            canvas::Kind::Image { path } => Some(crate::comments::Target::Image(Path::new(path).to_owned())),
            canvas::Kind::Visual { path, .. } => visual_pane::target(path),
            _ => None,
        }).filter(|target| !self.canvas_state.comment_sets.contains_key(target)).collect();
        for target in targets {
            if let Err(error) = self.load_comment_set(target, window, cx) { self.fail(error); }
        }
        let state = &mut self.canvas_state;
        let mut errors = Vec::new();
        for pane in &state.doc.panes {
            let Some(path) = drawn_image(pane) else {
                continue;
            };
            let path = &path.to_owned();
            // An HTML visual's size is its still's (`still_landed`).
            if state.image_sizes.contains_key(path) || state.image_errors.contains(path)
                || crate::visual::Format::of(Path::new(path)) == Some(crate::visual::Format::Html) {
                continue;
            }
            match image_size(Path::new(path)) {
                Ok(size) => {
                    state.image_sizes.insert(path.clone(), size);
                }
                Err(_) => {
                    state.image_errors.insert(path.clone());
                    let name = Path::new(path)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy();
                    errors.push(format!("Can't open {name}: not a readable image"));
                }
            }
        }
        for title in errors {
            self.open_overlay(
                mods::new_overlay_id(),
                json!({"kind":"toast","notification":{"title":title,"level":"error"}}),
                window,
                cx,
            );
        }
    }

    /// Draws an image in its saved pane frame and measures the region-drag surface.
    pub(super) fn image_card(
        &self,
        card: &canvas::Pane,
        path: &str,
        camera: canophy::Camera,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let source = Path::new(path);
        let title = source.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let detail = source.parent().unwrap_or(source).to_string_lossy().into_owned();
        let target = crate::comments::Target::Image(source.to_owned());
        self.pane_card(card, "icons/image.svg".into(), title, detail, None, self.image_body(card, path, target, cx), camera, cx)
    }

    /// An image drawn whole, with region drags and the comments of `target` over it (an image's
    /// own, or its visual's).
    pub(super) fn image_body(&self, card: &canvas::Pane, path: &str, target: crate::comments::Target, cx: &mut Context<Self>) -> AnyElement {
        let dimensions = self.canvas_state.image_sizes.get(path).copied();
        let image = self.file_image(path);
        let id = card.id.clone();
        let key = bounds_key(&id);
        let maps = self.bounds.clone();
        let marker_maps = maps.clone();
        let scale = if self.canvas_state.doc.docked(&id) || card.pinned.is_some() {
            1.
        } else {
            self.canvas_state.doc.camera.zoom()
        };
        // Children are clipped to a square, so on the canvas the image rounds its own corners like the frame.
        let corner = wpx(if self.canvas_state.doc.docked(&id) { 0. } else { (self.canvas_corner_radius(cx) - canophy::layout::BORDER).max(0.) });
        let selection = self
            .canvas_state
            .region
            .as_ref()
            .filter(|(pane, _, _)| pane == &id)
            .zip(maps.borrow().get(&key).copied())
            .map(|((_, a, b), body)| {
                let bounds = Bounds::from_corners(
                    point(a.x.min(b.x), a.y.min(b.y)),
                    point(a.x.max(b.x), a.y.max(b.y)),
                )
                .intersect(&body);
                div()
                    .absolute()
                    .left((bounds.origin.x - body.origin.x) / scale)
                    .top((bounds.origin.y - body.origin.y) / scale)
                    .w(bounds.size.width / scale)
                    .h(bounds.size.height / scale)
                    .border_1()
                    .border_color(c("foreground"))
                    .bg(c("hover"))
            });
        let body = div()
            .size_full()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .bg(c("surface"))
            .rounded_b(corner)
            .when_some(dimensions, |body, (w, h)| {
                body.child(
                    img(image)
                        .rounded_b(corner)
                        .size_full()
                        .max_w(wpx(w as f32))
                        .max_h(wpx(h as f32))
                        .object_fit(ObjectFit::Contain)
                        .with_fallback(|| {
                            div()
                                .p_3()
                                .child("Can't display this image")
                                .into_any_element()
                        }),
                )
            })
            .when(dimensions.is_none(), |body| {
                body.child(div().p_3().child("Image unavailable"))
            })
            .child(
                canvas(
                    move |b, window, _| {
                        marker_maps.borrow_mut().insert(key, window.drawn_bounds(b));
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .children(selection)
            .when(self.canvas_state.comment_sets.get(&target).is_some_and(|set| !set.comments.is_empty())
                || self.canvas_state.comment_drafts.contains_key(&target), |body| {
                let bounds = maps.borrow().get(&bounds_key(&id)).copied();
                let point = self.canvas_state.comment_points.get(&target).copied();
                let origin = bounds.map(|b| [f32::from(b.origin.x), f32::from(b.origin.y)]).unwrap_or([0., 0.]);
                let at = point.map(|p| [(p[0] - origin[0]) / scale, (p[1] - origin[1]) / scale]).unwrap_or([12., 40.]);
                let cards = self.comment_cards(&target, cx);
                body.when_some(self.comment_header(&target, cx), |body, header| {
                    body.child(div().absolute().top(px(4.)).right(px(4.)).child(header))
                }).children(cards.into_iter().enumerate().map(|(index, card)| {
                    div().absolute().left(px(at[0].clamp(8., 600.))).top(px((at[1] + index as f32 * 54.).clamp(8., 1200.)))
                        .max_w(px(300.)).child(card)
                }))
            })
            .when(dimensions.is_some(), |body| {
                body.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        this.focus.focus(window, cx);
                        this.canvas_state.selected = vec![id.clone()];
                        this.canvas_state.region =
                            Some((id.clone(), event.position, event.position));
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
            });
        body.into_any_element()
    }

    /// Tracks region drags through mouse-up, even when the pointer leaves the pane.
    pub(in crate::window) fn image_region_tracker(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if self.canvas_state.image_sizes.is_empty() || !self.has_canvas() {
            return None;
        }
        let weak = cx.weak_entity();
        Some(
            canvas(
                |_, _, _| {},
                move |_, _, window, _| {
                    let view = weak.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase != DispatchPhase::Capture
                            || !view
                                .upgrade()
                                .is_some_and(|view| view.read(cx).canvas_state.region.is_some())
                        {
                            return;
                        }
                        let _ = view.update(cx, |this, cx| {
                            let Some((_, _, current)) = this.canvas_state.region.as_mut() else {
                                return;
                            };
                            if event.pressed_button == Some(MouseButton::Left) {
                                *current = event.position;
                            } else {
                                this.canvas_state.region = None;
                            }
                            cx.notify();
                        });
                    });
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                        if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                            let _ = weak.update(cx, |this, cx| {
                                this.finish_image_region(event.position, window, cx)
                            });
                        }
                    });
                },
            )
            .absolute()
            .size_full()
            .into_any_element(),
        )
    }

    fn finish_image_region(
        &mut self,
        end: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((id, start, _)) = self.canvas_state.region.take() else {
            return;
        };
        cx.notify();
        let doc = &self.canvas_state.doc;
        let Some(pane) = doc.panes.iter().find(|p| p.id == id) else {
            return;
        };
        let Some(path) = pane.path() else {
            return;
        };
        let Some(bounds) = self.bounds.borrow().get(&bounds_key(&id)).copied() else {
            return;
        };
        let Some(&dimensions) = self.canvas_state.image_sizes.get(path) else {
            return;
        };
        let scale = canophy::layout(doc.camera, pane).scale;
        let Some(region) = image_rect(bounds, dimensions, scale, start, end) else {
            return;
        };
        let [x, y, w, h] = region;
        let (target, anchor) = region_comment(pane, path, [x as f32, y as f32, w as f32, h as f32]);
        if let Err(error) = self.add_comment_draft(
            target,
            anchor,
            String::new(),
            [f32::from(end.x), f32::from(end.y)],
            window,
            cx,
        ) {
            self.fail(error);
        }
    }

    /// Opens the shared comment editor for the last selected image pane.
    pub(in crate::window) fn quote_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(card) = self
            .canvas_state
            .selected
            .last()
            .and_then(|id| self.canvas_state.doc.panes.iter().find(|p| p.id == *id))
        else {
            return self.fail("Select an image pane first");
        };
        let Some(path) = drawn_image(card) else {
            return self.fail("Select an image pane first");
        };
        let at = window.mouse_position();
        let Some((width, height)) = self.canvas_state.image_sizes.get(path).copied() else {
            return self.fail("The image size is not available");
        };
        let (target, anchor) = region_comment(card, path, [0., 0., width as f32, height as f32]);
        let result = self.add_comment_draft(
            target,
            anchor,
            String::new(),
            [f32::from(at.x), f32::from(at.y)],
            window,
            cx,
        );
        if let Err(error) = result { self.fail(error); }
    }
}

#[cfg(test)]
mod tests {
    use super::{Bounds, image_rect, point, px, size};

    #[test]
    fn image_rect_clamps_contained_images() {
        let pt = |x, y| point(px(x), px(y));
        let bounds = Bounds::new(pt(10., 20.), size(px(100.), px(100.)));
        assert_eq!(
            image_rect(bounds, (100, 50), 1., pt(0., 38.), pt(60., 70.)),
            Some([0, 0, 50, 25])
        );
        assert_eq!(
            image_rect(bounds, (50, 100), 1., pt(80., 80.), pt(40., 30.)),
            Some([5, 10, 40, 50])
        );
        assert_eq!(
            image_rect(bounds, (50, 100), 1., pt(40., 30.), pt(43., 50.)),
            None
        );
        assert_eq!(
            image_rect(bounds, (20, 20), 1., pt(50., 60.), pt(60., 70.)),
            Some([0, 0, 10, 10])
        );
    }

}
