//! Paints a drawing (src/drawing.rs) under the panes and in the Settings gallery. Lines, boxes and
//! circles are quads the graphics card draws by itself: no texture, and nothing kept. Curves are cut
//! into triangles once per doubling of the zoom, always at least as fine as the screen, so they stay
//! smooth at every step. A picture is scaled to the screen when it loads and lives on the card only.
use super::*;
use crate::drawing::{Align, Drawing, Fit, Kind, Mark, Outline, Segment, View};
use gpui::{Path, PathBuilder, RenderImage};

/// The finest a curve is ever cut: 200% zoom on a 3x screen.
const FINEST: f32 = 8.;
/// The smallest side of a repeated picture, so a zoomed out canvas is not thousands of them.
const LEAST_TILE: u32 = 64;

/// A drawing being shown, with what painting it needs. Freed with the last view of it.
pub(in crate::window) struct Art {
    drawing: Drawing,
    /// Every path layer's fill and stroke, cut for this many px per canvas px.
    cut: (f32, HashMap<usize, [Option<Path<Pixels>>; 2]>),
    pictures: HashMap<usize, Picture>,
    /// The view each space was first seen in, which a scene or picture that moves covers.
    first: HashMap<String, (canophy::Camera, [f32; 2])>,
    _loads: Vec<Task<()>>,
}

struct Picture { image: Arc<RenderImage>, /** The file's own size. */ size: [f32; 2] }

impl Art {
    /// `pixels`: the most a picture needs to have, those of the screen or of a tile in the gallery.
    pub(in crate::window) fn new(drawing: Drawing, pixels: f32, cx: &mut Context<Self>) -> Self {
        cx.on_release(|art, cx| for picture in art.pictures.values() { cx.drop_image(picture.image.clone(), None); }).detach();
        let loads = drawing.layers.iter().enumerate().filter_map(|(index, layer)| {
            let Kind::Image { file, .. } = &layer.kind else { return None };
            let path = crate::drawing::dir().join(file);
            Some(cx.spawn(async move |art, cx| {
                let shown = path.clone();
                let loaded = cx.background_executor().spawn(async move { decode(&path, pixels) }).await;
                art.update(cx, |art, cx| match loaded {
                    Ok(picture) => { art.pictures.insert(index, picture); cx.notify(); }
                    Err(e) => tracing::warn!("{}: {e}", shown.display()),
                }).ok();
            }))
        }).collect();
        Self { drawing, cut: (0., HashMap::new()), pictures: HashMap::new(), first: HashMap::new(), _loads: loads }
    }

    pub(in crate::window) fn drawing(&self) -> &Drawing { &self.drawing }

    /// Where a scene or a picture goes, `[x, y, w, h]` in screen px: the canvas as it is, or as it
    /// was first seen in space `moves`, wherever that part of it is now.
    fn area(&mut self, camera: canophy::Camera, size: [f32; 2], moves: Option<String>) -> [f32; 4] {
        // Still for now: moving again starts from the view it has then.
        let Some(space) = moves else { self.first.clear(); return [0., 0., size[0], size[1]] };
        moved(self.first.entry(space).or_insert((camera, size)), camera, size)
    }

    fn paint(&mut self, bounds: Bounds<Pixels>, camera: canophy::Camera, moves: Option<String>, opacity: f32, window: &mut Window, cx: &mut App) {
        let area = self.area(camera, [f32::from(bounds.size.width), f32::from(bounds.size.height)], moves);
        let camera = self.drawing.camera(camera, area);
        let (scale, zoom) = (window.scale_factor(), camera.zoom());
        // Cut for the next power of two over the px a canvas px has, then shown smaller.
        let fine = 2f32.powf((zoom * scale).log2().ceil());
        if self.cut.0 != fine { self.cut = (fine, HashMap::new()); }
        let Self { drawing, cut: (_, cut), pictures, .. } = self;
        let (origin, size) = (bounds.origin, [f32::from(bounds.size.width), f32::from(bounds.size.height)]);
        let ink = |color: &crate::drawing::Color, alpha: f32| c(color.as_str()).opacity(alpha * opacity);
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| drawing.frame(View { camera, size, scale }, |mark, alpha| match mark {
            Mark::Box { rect: [x, y, w, h], radius, fill, stroke } => {
                let place = Bounds::new(origin + point(px(x), px(y)), gpui::size(px(w), px(h)));
                let (line, width) = stroke.map_or((gpui::transparent_black(), 0.), |(color, width)| (ink(color, alpha), width));
                let radius = radius.min(w / 2.).min(h / 2.);
                window.paint_quad(gpui::quad(place, px(radius), fill.map_or(gpui::transparent_black(), |f| ink(f, alpha)), px(width), line, gpui::BorderStyle::Solid));
            }
            Mark::Path { layer, at } => {
                let Kind::Path(outline) = &drawing.layers[layer].kind else { return };
                let [fill, stroke] = cut.entry(layer).or_insert_with(|| cut_outline(outline, fine).unwrap_or_else(|e| { tracing::warn!("canvas drawing, layers[{layer}]: {e}"); [None, None] }));
                let shift = origin + point(px(at[0]), px(at[1]));
                window.with_picture(point(px(0.), px(0.)), zoom / fine, shift, |window| {
                    if let (Some(path), Some(color)) = (fill, &outline.fill) { window.paint_path(path.clone(), ink(color, alpha)); }
                    if let (Some(path), Some((color, _))) = (stroke, &outline.stroke) { window.paint_path(path.clone(), ink(color, alpha)); }
                });
            }
            Mark::Text { at, text, color, size, align, bold } => {
                // Smaller, it is a smudge.
                if size < 3. { return; }
                let mut font = window.text_style().font();
                if bold { font.weight = gpui::FontWeight::SEMIBOLD; }
                let run = gpui::TextRun { len: text.len(), font, color: ink(color, alpha), background_color: None, underline: None, strikethrough: None };
                let line = window.text_system().shape_line(text.to_owned().into(), px(size), &[run], None);
                let left = match align { Align::Start => px(0.), Align::Center => line.width() / 2., Align::End => line.width() };
                if let Err(e) = line.paint(origin + point(px(at[0]) - left, px(at[1])), px(size * 1.25), gpui::TextAlign::Left, None, window, cx) { tracing::warn!("canvas drawing: {e}"); }
            }
            Mark::Image { layer, fit } => {
                let Some(picture) = pictures.get(&layer) else { return };
                window.with_element_opacity(Some(alpha * opacity), |window| {
                    for [x, y, w, h] in places(fit, picture.size, camera, area, size) {
                        let place = Bounds::new(origin + point(px(x), px(y)), gpui::size(px(w), px(h)));
                        if let Err(e) = window.paint_image(place, place, gpui::Corners::default(), picture.image.clone(), 0, false) { tracing::warn!("canvas drawing: {e}"); break; }
                    }
                });
            }
        }));
    }
}

/// Where the part of the canvas first seen is now, `[x, y, w, h]` in screen px.
fn moved((from, seen): &mut (canophy::Camera, [f32; 2]), camera: canophy::Camera, size: [f32; 2]) -> [f32; 4] {
    // A window that grew is covered too.
    *seen = [seen[0].max(size[0]), seen[1].max(size[1])];
    let ([x, y], [w, h]) = (camera.to_screen(from.origin()), from.size_to_world(*seen));
    [x, y, w * camera.zoom(), h * camera.zoom()]
}

/// Where a picture goes in screen px: in `area`, or repeated over a canvas `size` big.
fn places(fit: Fit, [w, h]: [f32; 2], camera: canophy::Camera, [x, y, width, height]: [f32; 4], size: [f32; 2]) -> Vec<[f32; 4]> {
    let ratio = [width / w, height / h];
    let once = |by: f32| vec![[x + (width - w * by) / 2., y + (height - h * by) / 2., w * by, h * by]];
    match fit {
        Fit::Fill => once(ratio[0].max(ratio[1])),
        Fit::Contain => once(ratio[0].min(ratio[1])),
        Fit::Tile => {
            let (at, step) = (camera.to_screen([0., 0.]), [w * camera.zoom(), h * camera.zoom()]);
            let steps = |axis: usize| {
                let first = at[axis].rem_euclid(step[axis]) - step[axis];
                (0..((size[axis] - first) / step[axis]).ceil().max(0.) as usize).map(move |i| first + i as f32 * step[axis])
            };
            steps(1).flat_map(|y| steps(0).map(move |x| [x, y, step[0], step[1]])).collect()
        }
    }
}

/// An outline's triangles, `fine` px to a canvas px.
fn cut_outline(outline: &Outline, fine: f32) -> Result<[Option<Path<Pixels>>; 2], String> {
    let p = |[x, y]: [f32; 2]| point(px(x * fine), px(y * fine));
    let build = |mut path: PathBuilder| {
        for segment in &outline.segments {
            match *segment {
                Segment::Move(a) => path.move_to(p(a)),
                Segment::Line(a) => path.line_to(p(a)),
                Segment::Quad(c, a) => path.curve_to(p(a), p(c)),
                Segment::Cubic(a, b, c) => path.cubic_bezier_to(p(c), p(a), p(b)),
                Segment::Close => path.close(),
            }
        }
        path.build().map_err(|e| format!("too detailed to draw ({e}): split it into several paths"))
    };
    let stroke = outline.stroke.as_ref().map(|(_, width)| {
        let path = PathBuilder::stroke(px((width * fine).max(1.)));
        let dash: Vec<Pixels> = outline.dash.iter().map(|d| px(d * fine)).collect();
        build(if dash.is_empty() { path } else { path.dash_array(&dash) })
    }).transpose()?;
    Ok([outline.fill.is_some().then(|| build(PathBuilder::fill())).transpose()?, stroke])
}

fn dimensions(path: &std::path::Path) -> Result<(u32, u32), String> {
    let reader = image::ImageReader::open(path).map_err(|e| e.to_string())?.with_guessed_format().map_err(|e| e.to_string())?;
    reader.into_dimensions().map_err(|e| format!("not a picture Canopy can read: {e}"))
}

/// Reads a picture upright and no larger than `pixels` needs, as the card takes it.
fn decode(path: &std::path::Path, pixels: f32) -> Result<Picture, String> {
    use image::ImageDecoder as _;
    fn frame(path: &std::path::Path, pixels: f32) -> Result<(image::RgbaImage, [f32; 2]), String> {
        let reader = image::ImageReader::open(path).map_err(|e| e.to_string())?.with_guessed_format().map_err(|e| e.to_string())?;
        let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
        let turned = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
        let mut picture = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
        picture.apply_orientation(turned);
        let own = [picture.width() as f32, picture.height() as f32];
        let by = (pixels / (own[0] * own[1])).sqrt();
        if by < 1. { picture = picture.resize(((own[0] * by) as u32).max(1), ((own[1] * by) as u32).max(1), image::imageops::FilterType::CatmullRom); }
        let mut rgba = picture.into_rgba8();
        for p in rgba.pixels_mut() { p.0.swap(0, 2); }
        Ok((rgba, own))
    }
    let (rgba, own) = frame(path, pixels)?;
    let size = gpui::size(gpui::DevicePixels(rgba.width() as i32), gpui::DevicePixels(rgba.height() as i32));
    let again = path.to_owned();
    let image = RenderImage::new_released(size, Arc::new(rgba.into_raw()), Box::new(move || frame(&again, pixels).ok().map(|(rgba, _)| rgba.into_raw())));
    Ok(Picture { image: Arc::new(image), size: own })
}

/// The extension for a picture file, by what it holds.
pub(super) fn picture_kind(path: &std::path::Path) -> Result<&'static str, String> {
    let format = image::ImageReader::open(path).and_then(|r| r.with_guessed_format()).map_err(|e| format!("{}: {e}", path.display()))?.format();
    dimensions(path).map_err(|e| format!("{}: {e}", path.display()))?;
    format.and_then(|f| f.extensions_str().first().copied()).ok_or_else(|| format!("{} is not a picture", path.display()))
}

/// What only drawing it would show to be wrong: a path with too many triangles, a missing picture.
pub(in crate::window) fn check(drawing: &Drawing) -> Result<(), String> {
    for (i, layer) in drawing.layers.iter().enumerate() {
        let wrong = |e: String| format!("layers[{i}]: {e}");
        match &layer.kind {
            Kind::Path(outline) => { cut_outline(outline, FINEST).map_err(wrong)?; }
            Kind::Image { file, fit } => {
                let (w, h) = dimensions(&crate::drawing::dir().join(file)).map_err(|e| wrong(format!("{file}: {e}")))?;
                if *fit == Fit::Tile && w.min(h) < LEAST_TILE { return Err(wrong(format!("{file}: a repeated picture is at least {LEAST_TILE} px a side"))); }
            }
            Kind::Grid { .. } | Kind::Bar { .. } | Kind::Rect { .. } | Kind::Circle { .. } | Kind::Text { .. } => {}
        }
    }
    Ok(())
}

/// The layer under the panes, or a small picture of one in the gallery. `moves`: the space whose
/// panes a scene or a picture moves with; without one it stays still.
pub(in crate::window) fn layer(art: Entity<Art>, camera: canophy::Camera, moves: Option<String>, opacity: f32) -> impl IntoElement {
    let paint = gpui::canvas(|_, _, _| {}, move |bounds, _, window, cx| art.update(cx, |art, cx| art.paint(bounds, camera, moves, opacity, window, cx))).size_full();
    div().debug_selector(|| "canvas-drawing".into()).absolute().top_0().left_0().size_full().child(paint)
}

/// A drawing as the gallery shows it: a corner of the canvas at half size, by the same painter.
/// It is read again when its file changes, and freed when the gallery closes.
pub(crate) fn tile(id: SharedString, name: &str, window: &mut Window, cx: &mut App) -> Div {
    let tile = div().relative().overflow_hidden();
    let Ok(name) = crate::drawing::Name::try_from(name.to_owned()) else { return tile.bg(c("canvas")) };
    let saved = std::fs::metadata(name.path()).and_then(|m| m.modified()).ok();
    // The pixels of a tile twice this size on a 2x screen.
    let art = window.use_keyed_state(SharedString::from(format!("{id} {name} {saved:?}")), cx, |_, cx| crate::drawing::read(&name).ok().map(|d| cx.new(|cx| Art::new(d, 640. * 400., cx)))).read(cx).clone();
    let Some(art) = art else { return tile.bg(c("canvas")) };
    let color = art.read(cx).drawing().color.as_ref().map_or_else(|| c("canvas"), |color| c(color.as_str()));
    tile.bg(color).child(layer(art, canophy::Camera::new(-40., -40., 0.5), None, 1.))
}

#[cfg(test)]
mod tests {
    use super::{Drawing, Fit, Kind, canophy, check, cut_outline, json, moved, places};

    fn outline(d: &str) -> Drawing { crate::drawing::from_value(json!({"layers": [{"kind": "path", "d": d, "stroke": "foreground", "fill": "foreground", "dash": [4]}]})).unwrap() }

    #[test]
    fn a_curve_is_cut_finer_the_closer_it_is() {
        let drawing = outline("M0 0 C0 200 300 200 300 0");
        assert!(check(&drawing).is_ok());
        let Kind::Path(outline) = &drawing.layers[0].kind else { panic!() };
        let corners = |fine: f32| cut_outline(outline, fine).unwrap()[0].as_ref().unwrap().vertices.len();
        assert!(corners(8.) > corners(1.));
    }

    #[test]
    fn a_picture_fills_fits_or_repeats() {
        let camera = canophy::Camera::new(50., 0., 0.5);
        assert_eq!(places(Fit::Fill, [100., 100.], camera, [0., 0., 400., 200.], [400., 200.]), [[0., -100., 400., 400.]]);
        assert_eq!(places(Fit::Contain, [100., 100.], camera, [0., 0., 400., 200.], [400., 200.]), [[100., 0., 200., 200.]]);
        let tiles = places(Fit::Tile, [100., 100.], camera, [0., 0., 400., 200.], [400., 200.]);
        assert!(tiles.contains(&[-25., 0., 50., 50.]) && tiles.contains(&[375., 150., 50., 50.]), "{tiles:?}");
    }

    #[test]
    fn what_moves_fills_the_view_it_was_first_seen_in_and_then_follows_the_canvas() {
        let first = canophy::Camera::new(100., 50., 0.5);
        let mut seen = (first, [800., 600.]);
        assert_eq!(moved(&mut seen, first, [800., 600.]), [0., 0., 800., 600.]);
        assert_eq!(moved(&mut seen, canophy::Camera::new(200., 50., 0.25), [800., 600.]), [-25., 0., 400., 300.]);
        assert_eq!(moved(&mut seen, first, [1000., 600.]), [0., 0., 1000., 600.], "a wider window");
    }
}
