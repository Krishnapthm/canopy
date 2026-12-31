//! Browser and simulator annotations retain their still, marks and pinned comments when closed.
use super::*;

type Pos = [f32; 2];
type Rect = [f32; 4];
type Color = [u8; 4];
use crate::comments::{CommentId, Within};
const COLORS: [(&str, Color); 5] = [
    ("Red", [239, 68, 68, 255]),
    ("Orange", [249, 115, 22, 255]),
    ("Yellow", [234, 179, 8, 255]),
    ("Green", [34, 197, 94, 255]),
    ("Blue", [59, 130, 246, 255]),
];
const PIN: Color = [37, 99, 235, 255];
const STYLES: [&str; 11] = ["display", "position", "width", "height", "margin", "padding", "font-size", "font-weight", "text-align", "color", "background-color"];
/// The stroke widths the bar offers for the pen and box tools, as (label, width).
const STROKES: [(&str, f32); 3] = [("Thin", 2.), ("Medium", 4.), ("Thick", 8.)];

pub(super) enum Host {
    Browser { url: String },
    Sim,
}

impl Host {
    /// A page takes comments on its elements; a simulator annotation is marks only (pen, box,
    /// text), with no Select tool, so its screen is never covered by pins and cards.
    fn takes_comments(&self) -> bool {
        match self {
            Self::Browser { .. } => true,
            Self::Sim => false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tool { Select, Pen, Box, Text }

#[derive(Clone)]
pub(super) enum Mark {
    Pen { points: Vec<Pos>, color: Color, width: f32 },
    Box { rect: Rect, color: Color, width: f32 },
    Text { at: Pos, text: String, color: Color },
}

impl Mark {
    /// The same mark `[x, y]` px further.
    fn moved(&self, [x, y]: Pos) -> Self {
        let mut mark = self.clone();
        match &mut mark {
            Self::Pen { points, .. } => for point in points { *point = [point[0] + x, point[1] + y]; },
            Self::Box { rect, .. } => { rect[0] += x; rect[1] += y; }
            Self::Text { at, .. } => *at = [at[0] + x, at[1] + y],
        }
        mark
    }
}

#[derive(Clone)]
pub(super) enum Anchor {
    Element(Value),
    Area(Rect, Option<Within>),
    Text { rects: Vec<Rect>, within: Option<Within> },
}

#[derive(Clone)]
pub(super) struct Comment {
    pub anchor: Anchor,
    pub text: String,
}

pub(super) enum Action {
    Mark(Mark),
    Comment(Comment),
    Edit { original: usize, comment: Option<Comment> },
}

enum Mode { Annotating, Kept }

enum Phase {
    /// The page itself shows: Space is held, or the wheel scrolls it.
    Live,
    /// The next still is on its way, with the page still in sight.
    Capturing,
    /// The page was asked about the still that shows.
    Refreshing,
    Still,
    Composing(Draft),
}

#[derive(Debug, PartialEq, Eq)]
enum SendState { Hidden, Disabled(&'static str), Ready(String) }

/// How long the line under the annotation tools shows.
#[cfg(target_os = "macos")]
const HINT_TIME: std::time::Duration = std::time::Duration::from_secs(5);

pub(super) struct Annotate {
    pub host: Host,
    pub still: image::RgbaImage,
    pub image: Arc<RenderImage>,
    pub page_size: Pos,
    /// How far the page was scrolled when the still was taken. Marks and comments count from the
    /// document's top left, so they move with the page.
    scroll: Pos,
    /// Where the page last said each comment is in the still; None while its element is hidden.
    places: HashMap<CommentId, Option<Rect>>,
    pub done: Vec<Action>,
    pub undone: Vec<Action>,
    pub tool: Tool,
    pub color: Color,
    pub width: f32,
    mode: Mode,
    phase: Phase,
    drag: Option<Gesture>,
    focus: FocusHandle,
    session: Rc<()>,
    was_live: bool,
    /// The element under the pointer while Select is active: its page box and short name.
    hover: Option<(Rect, String)>,
    probe: Probe,
    /// The line under the tools shows: only at first.
    hint: bool,
    #[cfg(target_os = "macos")]
    held: Option<Held>,
}

/// The hover query to the page: at most one in flight, and the latest point waits behind it.
enum Probe {
    Idle,
    Asking,
    Queued(Pos),
    /// The pointer left while a query was in flight. Its response is stale.
    Away,
}

#[cfg(any(target_os = "macos", test))]
impl Probe {
    /// Requests a hover query, or queues the point behind the in-flight query.
    fn request(&mut self, point: Pos) -> bool {
        if matches!(self, Self::Idle) {
            *self = Self::Asking;
            true
        } else {
            *self = Self::Queued(point);
            false
        }
    }

    fn leave(&mut self) {
        if !matches!(self, Self::Idle) { *self = Self::Away; }
    }
}

struct Gesture {
    start: Pos,
    points: Vec<Pos>,
}

enum DraftKind {
    Comment { anchor: Anchor },
    Label { color: Color },
}

/// The open composer holds the draft text and the anchor for its inline actions.
struct Draft {
    at: Pos,
    editing: Option<usize>,
    kind: DraftKind,
    input: Entity<gpui_base::input::TextareaState>,
    _enter: Subscription,
}

enum Item<'a> {
    Mark(&'a Mark),
    Comment(usize, &'a Comment),
}

impl Annotate {
    pub(super) fn annotating(&self) -> bool { matches!(self.mode, Mode::Annotating) }

    pub(super) fn shows_still(&self) -> bool {
        self.annotating() && !self.shows_page()
    }

    /// The page itself is in sight.
    fn shows_page(&self) -> bool { matches!(self.phase, Phase::Live | Phase::Capturing) }

    /// The wheel over it scrolls the page, not the canvas.
    pub(super) fn takes_wheel(&self) -> bool { self.annotating() && matches!(self.host, Host::Browser { .. }) }

    /// Where a comment is in the still: None while the still does not show it.
    fn place(&self, comment: &crate::comments::Comment) -> Option<Rect> {
        let [x, y, w, h] = match self.places.get(&comment.id) {
            Some(place) => (*place)?,
            None => comment.anchor.clone().moved(self.scroll.map(|n| -n)).rect()?,
        };
        let [width, height] = self.page_size;
        (x <= width && y <= height && x + w >= 0. && y + h >= 0.).then_some([x, y, w, h])
    }

    fn items(&self) -> Vec<Item<'_>> {
        let mut items = Vec::new();
        for (id, action) in self.done.iter().enumerate() {
            match action {
                Action::Mark(mark) => items.push(Item::Mark(mark)),
                Action::Comment(comment) => items.push(Item::Comment(id, comment)),
                Action::Edit { original, comment } => {
                    if let Some(index) = items.iter().position(|item| matches!(item, Item::Comment(id, _) if id == original)) {
                        if let Some(comment) = comment { items[index] = Item::Comment(*original, comment); }
                        else { items.remove(index); }
                    }
                }
            }
        }
        items
    }

    fn push(&mut self, action: Action) {
        self.undone.clear();
        self.done.push(action);
    }

    fn undo(&mut self) {
        if let Some(action) = self.done.pop() {
            self.undone.push(action);
        }
    }

    fn redo(&mut self) {
        if let Some(action) = self.undone.pop() {
            self.done.push(action);
        }
    }

    fn send_state(&self, recipient: impl FnOnce() -> Option<String>) -> SendState {
        if self.items().is_empty() { return SendState::Hidden; }
        match &self.phase {
            Phase::Live | Phase::Capturing | Phase::Refreshing => SendState::Disabled("Waiting for the page"),
            Phase::Composing(_) => SendState::Disabled("Finish the comment"),
            Phase::Still => match recipient() {
                Some(addr) => SendState::Ready(addr),
                None => SendState::Disabled("Wire or pick an agent"),
            },
        }
    }

    fn pin_position(&self, [x, y, ..]: Rect) -> Pos {
        [x.clamp(0., self.page_size[0]), y.clamp(0., self.page_size[1])]
    }

    fn anchor_rects(&self, anchor: &Anchor) -> Vec<Rect> {
        match anchor {
            Anchor::Element(el) => numbers(&el["rect"]).into_iter().collect(),
            Anchor::Area(rect, _) => vec![*rect],
            Anchor::Text { rects, .. } => rects.clone(),
        }
    }
}

fn numbers<const N: usize>(value: &Value) -> Option<[f32; N]> {
    let array = value.as_array()?;
    if array.len() != N { return None; }
    let mut out = [0.; N];
    for (out, value) in out.iter_mut().zip(array) {
        *out = value.as_f64()? as f32;
        if !out.is_finite() || out.abs() > 1_000_000. { return None; }
    }
    Some(out)
}

fn page_string(v: &Value, limit: usize) -> String {
    v.as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(limit).collect()
}

fn tidy_element(value: &Value) -> Option<Anchor> {
    let selector = page_string(&value["selector"], 1024);
    let rect: Rect = numbers(&value["rect"])?;
    if selector.is_empty() { return None; }
    let styles: serde_json::Map<_, _> = STYLES.into_iter().filter_map(|key| {
        let style = page_string(&value["styles"][key], 100);
        (!style.is_empty()).then(|| (key.to_owned(), json!(style)))
    }).collect();
    Some(Anchor::Element(json!({
        "url": page_string(&value["url"], 4096), "selector": selector, "rect": rect,
        "tag": page_string(&value["tag"], 80), "text": page_string(&value["text"], 120),
        "html": page_string(&value["html"], 300), "styles": styles,
        "component": page_string(&value["component"], 200), "file": page_string(&value["file"], 500),
        "line": value["line"].as_u64(), "column": value["column"].as_u64(),
    })))
}

/// A clipboard pointer identifies the source page even if the pane has since navigated.
#[cfg(any(target_os = "macos", test))]
fn element_reference(el: &Value, page: &str) -> String {
    let url = el["url"].as_str().filter(|url| !url.is_empty()).unwrap_or(page);
    if let Some(file) = el["file"].as_str().filter(|file| !file.is_empty()) {
        if let Some(line) = el["line"].as_u64().filter(|line| *line > 0) {
            return format!("@{url} {file}:{line}");
        }
        return format!("@{url} {file}");
    }
    format!("@{url} {}", el["selector"].as_str().unwrap_or_default())
}

fn tidy_text(value: &Value) -> Option<Anchor> {
    let text = page_string(&value["text"], 300);
    let selector = page_string(&value["selector"], 1024);
    let rects: Vec<Rect> = value["rects"].as_array()?.iter().take(512).filter_map(numbers).collect();
    (!text.is_empty() && !selector.is_empty() && !rects.is_empty()).then_some(Anchor::Text { rects, within: tidy_within(value) })
}

fn tidy_within(value: &Value) -> Option<Within> {
    let selector = page_string(&value["within"]["selector"], 1024);
    let offset = numbers(&value["within"]["offset"])?;
    (!selector.is_empty()).then_some(Within { selector, offset })
}

/// Contain the page in the body, returning its screen scale and top-left point.
fn fit([x, y, w, h]: Rect, [pw, ph]: Pos) -> (f32, Pos) {
    let scale = (w / pw).min(h / ph);
    (scale, [x + (w - pw * scale) / 2., y + (h - ph * scale) / 2.])
}

fn rectangle(a: Pos, b: Pos) -> Rect {
    [a[0].min(b[0]), a[1].min(b[1]), (a[0] - b[0]).abs(), (a[1] - b[1]).abs()]
}

fn outline([x, y, w, h]: Rect) -> [Pos; 4] {
    [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

/// Label size in page px: what the on-screen label is drawn at.
const LABEL_SIZE: f32 = 14.;

/// Maps a glyph's font units into page px, flipping y, as it feeds a tiny-skia path.
struct GlyphPath { path: tiny_skia::PathBuilder, x: f32, baseline: f32, k: f32 }

impl GlyphPath {
    fn at(&self, px: f32, py: f32) -> (f32, f32) { (self.x + px * self.k, self.baseline - py * self.k) }
}

impl ttf_parser::OutlineBuilder for GlyphPath {
    fn move_to(&mut self, x: f32, y: f32) { let (x, y) = self.at(x, y); self.path.move_to(x, y); }
    fn line_to(&mut self, x: f32, y: f32) { let (x, y) = self.at(x, y); self.path.line_to(x, y); }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let ((x1, y1), (x, y)) = (self.at(x1, y1), self.at(x, y));
        self.path.quad_to(x1, y1, x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let ((x1, y1), (x2, y2), (x, y)) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.path.cubic_to(x1, y1, x2, y2, x, y);
    }
    fn close(&mut self) { self.path.close(); }
}

/// Fills a label's glyph outlines (Geist, the on-screen UI font) with `at` as the top-left of
/// its line box. tiny-skia has no text, so the outlines come from ttf-parser; no shaping, so
/// kerning and ligatures are skipped, which a short note does not need.
fn burn_label(pix: &mut tiny_skia::PixmapMut<'_>, transform: tiny_skia::Transform, at: Pos, text: &str, color: Color) {
    use std::sync::OnceLock;
    static FACE: OnceLock<Option<ttf_parser::Face<'static>>> = OnceLock::new();
    let Some(face) = FACE.get_or_init(|| ttf_parser::Face::parse(crate::settings::GEIST_FONT, 0).ok()).as_ref() else { return };
    let k = LABEL_SIZE / f32::from(face.units_per_em());
    let (ascent, descent) = (f32::from(face.ascender()) * k, f32::from(face.descender()) * k);
    // The label's box is 1.618 lines tall (GPUI's default) with its text centered in it.
    let line = LABEL_SIZE * 1.618;
    let mut glyphs = GlyphPath { path: tiny_skia::PathBuilder::new(), x: 0., baseline: 0., k };
    for (row, text) in text.lines().enumerate() {
        glyphs.x = at[0];
        glyphs.baseline = at[1] + row as f32 * line + (line - (ascent - descent)) / 2. + ascent;
        for ch in text.chars() {
            let Some(glyph) = face.glyph_index(ch) else { continue };
            face.outline_glyph(glyph, &mut glyphs);
            glyphs.x += face.glyph_hor_advance(glyph).map_or(LABEL_SIZE / 2., |advance| f32::from(advance) * k);
        }
    }
    let [r, g, b, a] = color;
    let mut paint = tiny_skia::Paint { anti_alias: true, ..tiny_skia::Paint::default() };
    paint.set_color_rgba8(r, g, b, a);
    if let Some(path) = glyphs.path.finish() { pix.fill_path(&path, &paint, tiny_skia::FillRule::Winding, transform, None); }
}

fn burn(mut image: image::RgbaImage, page_size: Pos, marks: &[Mark], pins: &[Pos]) -> anyhow::Result<image::RgbaImage> {
    use tiny_skia::{Paint, PathBuilder, PixmapMut, Stroke, Transform};
    let (w, h) = image.dimensions();
    let scale = w as f32 / page_size[0];
    let transform = Transform::from_scale(scale, scale);
    // tiny-skia needs premultiplied RGBA, including on pages with a transparent background.
    for image::Rgba([r, g, b, alpha]) in image.pixels_mut() {
        for c in [r, g, b] { *c = ((u16::from(*c) * u16::from(*alpha) + 127) / 255) as u8; }
    }
    let mut pix = PixmapMut::from_bytes(image.as_mut(), w, h).ok_or_else(|| anyhow::anyhow!("The screenshot has no pixels"))?;
    let paint = |[r, g, b, a]: Color| {
        let mut p = Paint { anti_alias: true, ..Paint::default() };
        p.set_color_rgba8(r, g, b, a);
        p
    };
    let path = |points: &[Pos], closed: bool| {
        let mut path = PathBuilder::new();
        let (&[x, y], rest) = points.split_first()?;
        path.move_to(x, y);
        for &[x, y] in rest { path.line_to(x, y); }
        if closed { path.close(); }
        path.finish()
    };
    let dot = |pix: &mut PixmapMut<'_>, [x, y]: Pos, radius, color| {
        if let Some(path) = PathBuilder::from_circle(x, y, radius) {
            pix.fill_path(&path, &paint(color), tiny_skia::FillRule::Winding, transform, None);
        }
    };
    for mark in marks {
        let (outline, width, color) = match mark {
            Mark::Pen { points, width, color } if points.len() == 1 => {
                dot(&mut pix, points[0], width / 2., *color);
                continue;
            }
            Mark::Pen { points, width, color } => (path(points, false), width, color),
            Mark::Box { rect, width, color } => (path(&outline(*rect), true), width, color),
            Mark::Text { at, text, color } => {
                burn_label(&mut pix, transform, *at, text, *color);
                continue;
            }
        };
        if let Some(outline) = outline {
            let stroke = Stroke { width: *width, line_cap: tiny_skia::LineCap::Round, line_join: tiny_skia::LineJoin::Round, ..Stroke::default() };
            pix.stroke_path(&outline, &paint(*color), &stroke, transform, None);
        }
    }
    for &at in pins { dot(&mut pix, at, 10., PIN); }
    for image::Rgba([r, g, b, alpha]) in image.pixels_mut() {
        if *alpha == 0 || *alpha == 255 { continue; }
        for c in [r, g, b] {
            let a = u16::from(*alpha);
            *c = ((u16::from(*c) * 255 + a / 2) / a).min(255) as u8;
        }
    }
    Ok(image)
}

#[cfg(target_os = "macos")]
struct Held {
    monitor: Option<objc2::rc::Retained<objc2::runtime::AnyObject>>,
    release: async_channel::Sender<()>,
    _activation: Subscription,
}

#[cfg(target_os = "macos")]
impl Held {
    fn release(&mut self) {
        if let Some(monitor) = self.monitor.take() {
            // This token came from AppKit's local monitor API on the window thread.
            unsafe { objc2_app_kit::NSEvent::removeMonitor(&monitor) };
        }
        let _ = self.release.try_send(());
    }
}

#[cfg(target_os = "macos")]
impl Drop for Held {
    fn drop(&mut self) { self.release(); }
}

impl AppWindow {
    fn save_annotation_stills(&self, target: &crate::comments::Target, set: &crate::comments::CommentSet) -> Result<(), String> {
        if !matches!(target, crate::comments::Target::Browser(_) | crate::comments::Target::Sim(_)) { return Ok(()) }
        let pane = self.comment_context(target).0.ok_or("The annotated pane is closed")?;
        let Some(annotation) = self.canvas_state.annotations.get(&pane) else { return Ok(()) };
        let marks: Vec<_> = annotation.items().into_iter().filter_map(|item| match item {
            Item::Mark(mark) => Some(mark.moved(annotation.scroll.map(|n| -n))),
            Item::Comment(..) => None,
        }).collect();
        // A comment the page has scrolled away from keeps the picture it was made on.
        let shown: Vec<_> = set.comments.iter().filter_map(|comment| Some((comment, annotation.place(comment)?))).collect();
        let pins: Vec<_> = shown.iter().map(|(_, rect)| annotation.pin_position(*rect)).collect();
        let still = burn(annotation.still.clone(), annotation.page_size, &marks, &pins)
            .map_err(|error| format!("Cannot prepare annotated screenshot: {error:#}"))?;
        let store = crate::comments::Store::app_home();
        for (comment, _) in shown {
            let path = store.still_path(&comment.id);
            std::fs::create_dir_all(path.parent().unwrap()).map_err(|error| format!("Cannot save annotated screenshot: {error}"))?;
            crate::control::save_png(&still, &path).map_err(|error| format!("Cannot save annotated screenshot: {error}"))?;
        }
        Ok(())
    }

    pub(super) fn annotation_comment_target(&self, id: &str) -> Option<crate::comments::Target> {
        let pane = self.canvas_state.doc.panes.iter().find(|pane| pane.id == id)?;
        match &pane.kind {
            canvas::Kind::Browser { .. } => pane.url().map(|url| crate::comments::Target::Browser(url.to_owned())),
            canvas::Kind::Sim { .. } => pane.sim().map(|device| crate::comments::Target::Sim(device.to_owned())),
            canvas::Kind::Visual { path, .. } => visual_pane::target(path),
            _ => None,
        }
    }

    /// The comment target whose cards draw over pane `id`: none on a simulator, whose
    /// annotations are marks only.
    #[cfg(target_os = "macos")]
    fn annotation_card_target(&self, id: &str) -> Option<crate::comments::Target> {
        self.annotation_comment_target(id).filter(|target| !matches!(target, crate::comments::Target::Sim(_)))
    }

    fn typed_annotation_anchor(anchor: Anchor) -> crate::comments::Anchor {
        match anchor {
            Anchor::Element(value) => crate::comments::Anchor::Element {
                selector: value["selector"].as_str().unwrap_or_default().to_owned(),
                rect: numbers(&value["rect"]).unwrap_or([0.; 4]),
            },
            Anchor::Area(rect, within) => crate::comments::Anchor::Region { rect, within },
            Anchor::Text { rects, within } => {
                let mut union = [0.; 4];
                if let Some(first) = rects.first() {
                    union = *first;
                    for [x, y, w, h] in rects.iter().skip(1) {
                        let right = (union[0] + union[2]).max(x + w);
                        let bottom = (union[1] + union[3]).max(y + h);
                        union[0] = union[0].min(*x);
                        union[1] = union[1].min(*y);
                        union[2] = right - union[0];
                        union[3] = bottom - union[1];
                    }
                }
                crate::comments::Anchor::Region { rect: union, within }
            }
        }
    }

    pub(super) fn publish_comment_sets(&mut self, cx: &mut Context<Self>) {
        let pdf_targets: Vec<_> = self.canvas_state.comment_sets.keys().filter(|target| {
            matches!(target, crate::comments::Target::Pdf(_))
        }).cloned().collect();
        for target in pdf_targets {
            self.refresh_pdf_comment_highlights(&target, cx);
        }
        self.refresh_preview_comment_highlights(cx);
        let sets: Vec<_> = self.canvas_state.comment_sets.values().cloned().collect();
        if mods::publish_pane_comments(&sets) {
            self.refresh_snapshot_mods(cx);
        }
    }

    /// Repaints open previews when comment ranges or theme colors change.
    pub(in crate::window) fn refresh_preview_comment_highlights(&mut self, cx: &mut Context<Self>) {
        let paths: Vec<_> = self.canvas_state.previews.keys().cloned().collect();
        for path in paths {
            self.repaint_previews(&path, cx);
        }
    }

    /// Stored comments' source ranges as highlights of a parsed preview, none for a plan
    /// whose text has moved on.
    pub(super) fn comment_highlights(
        &self,
        target: &crate::comments::Target,
        view: &Entity<gpui_base::TextViewState>,
        cx: &mut Context<Self>,
    ) -> Vec<gpui_base::RangeHighlight> {
        let Some(set) = self.canvas_state.comment_sets.get(target) else { return Vec::new() };
        let app = cx.weak_entity();
        let rendered = view.read(cx).rendered_text();
        let plan = matches!(target, crate::comments::Target::Plan(_));
        if plan && set.revision != crate::comments::Revision::from_bytes(rendered.source().as_bytes()) {
            return Vec::new();
        }
        let (fill, line) = if plan {
            (c("plan-comment"), c("plan-underline"))
        } else {
            (c("accent").opacity(0.18), c("accent"))
        };
        set.comments.iter().filter_map(|comment| {
            let crate::comments::Anchor::Text { start, end, .. } = &comment.anchor else { return None };
            if start == end { return None; }
            let range = rendered.range_for_source(*start..*end)?;
            let (app, target, id) = (app.clone(), target.clone(), comment.id.clone());
            Some(gpui_base::RangeHighlight::new(range, fill).with_underline(line)
                .on_click(move |at, window, cx| {
                    let _ = app.update(cx, |this, cx| this.open_text_comment(&target, &id, at, window, cx));
                }))
        }).collect()
    }

    pub(super) fn ensure_comment_input(
        &mut self,
        target: crate::comments::Target,
        id: crate::comments::CommentId,
        initial: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<gpui_base::input::TextareaState> {
        if let Some(input) = self.canvas_state.comment_inputs.get(&id) {
            return input.clone();
        }
        // So the card's microphone shows whether voice is set up.
        if cx.try_global::<super::dictate::VoiceReady>().is_none() { self.voice_refresh(cx); }
        let input = comments_ui::input(window, cx);
        input.update(cx, |state, cx| state.set_value(initial, window, cx));
        let comment_id = id.clone();
        let comment_target = target.clone();
        let enter = comments_ui::on_enter(&input, window, cx, move |this, window, cx| {
            this.voice_end_comment(&comment_id, cx);
            if this.canvas_state.text_comment_editor.as_ref().is_some_and(|(target, id)| target == &comment_target && id == &comment_id) {
                this.finish_text_comment(&comment_target, &comment_id, window, cx);
            } else if let Err(error) = this.commit_comment(&comment_target, &comment_id, window, cx) {
                this.command_error("Save comment", &error, window, cx);
            }
        });
        self.canvas_state.comment_inputs.insert(id.clone(), input.clone());
        self.canvas_state.comment_enters.insert(id, enter);
        input
    }

    pub(super) fn load_comment_set(
        &mut self,
        target: crate::comments::Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.canvas_state.comment_sets.contains_key(&target) {
            return Ok(());
        }
        let loaded = crate::comments::Store::app_home()
            .load(target.clone(), None)
            .map_err(|error| format!("Cannot load comments: {error}"))?;
        let comments = loaded.set.comments.clone();
        if let Some(shelved) = &mut self.canvas_state.comment_shelved { shelved.remove(&target); }
        self.index_comment_lines(&loaded.set);
        self.canvas_state.comment_sets.insert(target.clone(), loaded.set);
        let (_, _, origin) = self.comment_context(&target);
        self.canvas_state.comment_ui.entry(target.clone()).or_insert_with(|| {
            comments_ui::State::for_origin(origin)
        });
        for comment in comments {
            self.ensure_comment_input(
                target.clone(),
                comment.id,
                &comment.text,
                window,
                cx,
            );
        }
        self.publish_comment_sets(cx);
        Ok(())
    }

    pub(super) fn comment_targets_for_panes(&self, ids: &[String]) -> Vec<crate::comments::Target> {
        self.canvas_state.doc.panes.iter().filter(|pane| ids.contains(&pane.id)).filter_map(|pane| match &pane.kind {
            canvas::Kind::File { path, role: canvas::FileRole::Plan } => Some(crate::comments::Target::Plan(Path::new(path).to_owned())),
            canvas::Kind::File { path, role: canvas::FileRole::Doc } => Some(crate::comments::Target::File(Path::new(path).to_owned())),
            canvas::Kind::Browser { .. } => pane.url().map(|url| crate::comments::Target::Browser(url.to_owned())),
            canvas::Kind::Pdf { path, .. } => Some(crate::comments::Target::Pdf(Path::new(path).to_owned())),
            canvas::Kind::Image { path } => Some(crate::comments::Target::Image(Path::new(path).to_owned())),
            canvas::Kind::Sim { .. } => pane.sim().map(|device| crate::comments::Target::Sim(device.to_owned())),
            canvas::Kind::Visual { path, .. } => visual_pane::target(path),
            canvas::Kind::Terminal { .. } | canvas::Kind::Mod { .. } => None,
        }).collect()
    }

    pub(super) fn unload_comment_targets(&mut self, targets: Vec<crate::comments::Target>, cx: &mut Context<Self>) {
        use crate::comments::Target;
        let is_open = |target: &Target, this: &Self| this.canvas_state.doc.panes.iter().any(|pane| match target {
            Target::File(path) | Target::Plan(path) | Target::Pdf(path) | Target::Image(path) => pane.path().is_some_and(|open| Path::new(open) == path),
            Target::Browser(url) => pane.url() == Some(url.as_str()),
            Target::Sim(device) => pane.sim() == Some(device.as_str()),
            Target::Visual(dir) => visual_pane::shows(pane, dir),
        }) || this.canvas_state.doc.panel.tabs.iter().any(|tab| match (target, tab) {
            (Target::File(path), canvas::PanelTab::File { path: open, role: canvas::FileRole::Doc, .. }) => Path::new(open) == path,
            (Target::Plan(path), canvas::PanelTab::File { path: open, role: canvas::FileRole::Plan, .. }) => Path::new(open) == path,
            _ => false,
        });
        let mut removed = false;
        for target in targets {
            if is_open(&target, self) { continue; }
            self.keep_comment_draft(&target, cx);
            // Closed is not sent: what is stored stays in the list.
            let stored = self.canvas_state.comment_sets.get(&target).filter(|set| !set.comments.is_empty()).cloned();
            removed |= self.forget_comment_set(&target, cx);
            if let (Some(set), Some(shelved)) = (stored, &mut self.canvas_state.comment_shelved) { shelved.insert(target.clone(), set); }
            self.canvas_state.comment_ui.remove(&target);
            self.canvas_state.comment_sending.remove(&target);
        }
        if removed { self.publish_comment_sets(cx); }
    }

    /// Stores a half written comment before its file closes, so closing never loses words.
    fn keep_comment_draft(&mut self, target: &crate::comments::Target, cx: &mut Context<Self>) {
        let Some((id, _)) = self.canvas_state.comment_drafts.get(target).cloned() else { return };
        if self.canvas_state.comment_inputs.get(&id).is_none_or(|input| input.read(cx).value().trim().is_empty()) { return; }
        if let Err(error) = self.commit_comment_quietly(target, &id, cx) { self.fail(format!("Cannot save comment: {error}")); }
    }

    /// Persists a legacy highlight before its old mark is removed. Exact anchor
    /// equality makes a retry safe if shutdown interrupts the migration.
    pub(super) fn persist_pdf_highlight(
        &mut self,
        target: crate::comments::Target,
        anchor: crate::comments::Anchor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.load_comment_set(target.clone(), window, cx)?;
        let Some(mut set) = self.canvas_state.comment_sets.get(&target).cloned() else {
            return Err("Cannot load comments for the highlighted passage".into());
        };
        if set.comments.iter().any(|comment| comment.anchor == anchor) {
            return Ok(());
        }
        let comment = crate::comments::Comment::new(anchor, String::new());
        let id = comment.id.clone();
        set.comments.push(comment);
        crate::comments::Store::app_home()
            .save(&set)
            .map_err(|error| format!("Cannot save highlight: {error}"))?;
        self.canvas_state.comment_sets.insert(target.clone(), set);
        self.ensure_comment_input(target, id, "", window, cx);
        self.publish_comment_sets(cx);
        cx.notify();
        Ok(())
    }

    pub(super) fn clear_comment_set(
        &mut self,
        target: &crate::comments::Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.load_comment_set(target.clone(), window, cx)?;
        let Some(mut set) = self.canvas_state.comment_sets.get(target).cloned() else { return Ok(()) };
        let mut ids: Vec<_> = set.comments.iter().map(|comment| comment.id.clone()).collect();
        if let Some((draft_id, _)) = self.canvas_state.comment_drafts.get(target)
            && !ids.contains(draft_id)
        {
            ids.push(draft_id.clone());
        }
        set.comments.clear();
        crate::comments::Store::app_home().save(&set).map_err(|error| format!("Cannot clear comments: {error}"))?;
        self.canvas_state.comment_sets.insert(target.clone(), set);
        self.canvas_state.comment_drafts.remove(target);
        self.canvas_state.comment_sending.remove(target);
        let mut removal_error = None;
        for id in ids {
            self.canvas_state.comment_inputs.remove(&id);
            self.canvas_state.comment_enters.remove(&id);
            if let Err(error) = crate::comments::Store::app_home().remove_still(&id) {
                removal_error.get_or_insert_with(|| format!("Cannot remove comment image: {error}"));
            }
        }
        self.publish_comment_sets(cx);
        cx.notify();
        let _ = window;
        removal_error.map_or(Ok(()), Err)
    }

    /// Drops cached comments and input state when their target closes or the plan changes.
    pub(super) fn forget_comment_set(&mut self, target: &crate::comments::Target, cx: &mut Context<Self>) -> bool {
        let removed_draft = self.cancel_comment_draft(target, cx);
        if self.canvas_state.text_comment_editor.as_ref().is_some_and(|(open, _)| open == target) {
            self.canvas_state.text_comment_editor = None;
        }
        self.canvas_state.comment_points.remove(target);
        let Some(set) = self.canvas_state.comment_sets.remove(target) else { return removed_draft };
        for comment in &set.comments {
            self.canvas_state.comment_inputs.remove(&comment.id);
            self.canvas_state.comment_enters.remove(&comment.id);
        }
        true
    }

    /// Confirms comment offsets are still for the current plan on disk.
    fn current_comment_plan(&self, target: &crate::comments::Target, path: &Path) -> Result<String, String> {
        let source = canvas::read_preview(path).map_err(|error| format!("Cannot read plan: {error}"))?;
        let revision = crate::comments::Revision::from_bytes(source.as_bytes());
        if self.canvas_state.comment_sets.get(target).is_some_and(|set| set.revision != revision) {
            return Err("The plan changed. Select text in the updated plan.".into());
        }
        Ok(source)
    }

    pub(super) fn open_text_comment(&mut self, target: &crate::comments::Target, id: &crate::comments::CommentId,
        at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        use gpui_base::input::RopeExt;
        if !self.finish_open_text_comment(window, cx) { return; }
        let Some(text) = self.canvas_state.comment_sets.get(target)
            .and_then(|set| set.comments.iter().find(|comment| &comment.id == id))
            .map(|comment| comment.text.clone()) else { return };
        let input = self.ensure_comment_input(target.clone(), id.clone(), &text, window, cx);
        self.canvas_state.text_comment_editor = Some((target.clone(), id.clone()));
        self.canvas_state.comment_points.insert(target.clone(), [f32::from(at.x), f32::from(at.y)]);
        input.update(cx, |state, cx| {
            let end = state.text().offset_to_position(state.text().len());
            state.set_cursor_position(end, window, cx);
        });
        cx.notify();
    }

    pub(super) fn finish_open_text_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((target, id)) = self.canvas_state.text_comment_editor.clone() else { return true };
        self.finish_text_comment(&target, &id, window, cx)
    }

    pub(super) fn finish_text_comment_for(&mut self, target: &crate::comments::Target, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some((open, id)) = self.canvas_state.text_comment_editor.clone()
            && &open == target
        {
            return self.finish_text_comment(target, &id, window, cx);
        }
        true
    }

    /// Saves on dismissal. An empty draft is discarded and deletion has its own action.
    pub(super) fn finish_text_comment(&mut self, target: &crate::comments::Target, id: &crate::comments::CommentId,
        window: &mut Window, cx: &mut Context<Self>,
    ) -> bool {
        if self.canvas_state.text_comment_editor.as_ref().is_none_or(|(open, active)| open != target || active != id) {
            return true;
        }
        if let Some(input) = self.canvas_state.comment_inputs.get(id).cloned() {
            if input.read(cx).value().trim().is_empty() {
                if !self.cancel_comment_draft(target, cx)
                    && let Some(comment) = self.canvas_state.comment_sets.get(target)
                        .and_then(|set| set.comments.iter().find(|comment| &comment.id == id))
                {
                    input.update(cx, |state, cx| state.set_value(comment.text.as_str(), window, cx));
                }
            } else if let Err(error) = self.commit_comment(target, id, window, cx) {
                self.command_error("Save comment", &error, window, cx);
                return false;
            }
        }
        self.canvas_state.text_comment_editor = None;
        cx.notify();
        true
    }

    /// Opens the shared inline editor for a new anchor, or stores a nonempty mod comment.
    pub(super) fn add_comment_draft(
        &mut self,
        target: crate::comments::Target,
        anchor: crate::comments::Anchor,
        text: String,
        point: [f32; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.load_comment_set(target.clone(), window, cx)?;
        let text = text.trim().to_owned();
        let text_target = matches!(target, crate::comments::Target::Plan(_) | crate::comments::Target::File(_));
        if text_target && (text.is_empty() || matches!(target, crate::comments::Target::Plan(_)))
            && !self.finish_open_text_comment(window, cx)
        {
            return Ok(());
        }
        if let crate::comments::Target::Plan(path) = &target {
            let crate::comments::Anchor::Text { start, end, quote } = &anchor else {
                return Err("Plan comments need a text selection".into());
            };
            let source = self.current_comment_plan(&target, path)?;
            if source.get(*start..*end) != Some(quote.as_str()) || quote.trim().is_empty() {
                return Err("Select text in the current plan".into());
            }
            if self.canvas_state.comment_sets[&target].comments.iter().any(|comment| {
                matches!(&comment.anchor, crate::comments::Anchor::Text { start: old_start, end: old_end, .. }
                    if start < old_end && old_start < end)
            }) {
                return Ok(());
            }
        }
        self.canvas_state.comment_points.insert(target.clone(), point);
        if text.is_empty() {
            let comment = crate::comments::Comment::new(anchor.clone(), String::new());
            let id = comment.id;
            // A draft names its lines before it is stored.
            if let crate::comments::Target::File(path) | crate::comments::Target::Plan(path) = &target
                && let Some(lines) = std::fs::read_to_string(path).ok().and_then(|source| super::file_comments::anchor_lines(&anchor, &source))
            {
                self.canvas_state.comment_lines.insert(id.clone(), lines);
            }
            self.canvas_state.comment_drafts.insert(target.clone(), (id.clone(), anchor));
            if text_target {
                self.canvas_state.text_comment_editor = Some((target.clone(), id.clone()));
            }
            let input = self.ensure_comment_input(target, id, "", window, cx);
            input.update(cx, |state, cx| state.focus(window, cx));
        } else {
            let mut comment = crate::comments::Comment::new(anchor, text.clone());
            comment.on = self.shown_visual_version(&target);
            let id = comment.id.clone();
            let mut set = self.canvas_state.comment_sets.get(&target).unwrap().clone();
            set.comments.push(comment);
            crate::comments::Store::app_home()
                .save(&set)
                .map_err(|error| format!("Cannot save comment: {error}"))?;
            self.save_annotation_stills(&target, &set)?;
            self.index_comment_lines(&set);
            self.canvas_state.comment_sets.insert(target.clone(), set);
            self.ensure_comment_input(target.clone(), id, &text, window, cx);
            self.publish_comment_sets(cx);
        }
        cx.notify();
        Ok(())
    }

    pub(super) fn commit_comment(
        &mut self,
        target: &crate::comments::Target,
        id: &crate::comments::CommentId,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.commit_comment_quietly(target, id, cx)
    }

    fn commit_comment_quietly(
        &mut self,
        target: &crate::comments::Target,
        id: &crate::comments::CommentId,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(input) = self.canvas_state.comment_inputs.get(id) else { return Ok(()) };
        let text = input.read(cx).value().to_string().trim().to_owned();
        if text.is_empty() {
            return Err("Enter some text first".into());
        }
        let Some(mut set) = self.canvas_state.comment_sets.get(target).cloned() else { return Ok(()) };
        if let crate::comments::Target::Plan(path) = target {
            self.current_comment_plan(target, path)?;
        }
        let draft = if let Some((draft_id, anchor)) = self.canvas_state.comment_drafts.get(target)
            && draft_id == id
        {
            let mut comment = crate::comments::Comment::new(anchor.clone(), text);
            comment.id = id.clone();
            comment.on = self.shown_visual_version(target);
            set.comments.push(comment);
            true
        } else if let Some(comment) = set.comments.iter_mut().find(|comment| &comment.id == id) {
            comment.text = text;
            false
        } else {
            return Ok(());
        };
        crate::comments::Store::app_home().save(&set).map_err(|error| format!("Cannot save comment: {error}"))?;
        self.save_annotation_stills(target, &set)?;
        self.index_comment_lines(&set);
        self.canvas_state.comment_sets.insert(target.clone(), set);
        if draft { self.canvas_state.comment_drafts.remove(target); }
        self.publish_comment_sets(cx);
        cx.notify();
        Ok(())
    }

    pub(super) fn delete_comment(
        &mut self,
        target: &crate::comments::Target,
        id: &crate::comments::CommentId,
        cx: &mut Context<Self>,
    ) {
        if self.canvas_state.comment_drafts.get(target).is_some_and(|(draft, _)| draft == id) {
            self.cancel_comment_draft(target, cx);
            return;
        }
        let Some(mut set) = self.canvas_state.comment_sets.get(target).cloned() else { return };
        set.comments.retain(|comment| &comment.id != id);
        if let Err(error) = crate::comments::Store::app_home().save(&set) {
            return self.fail(format!("Cannot save comments: {error}"));
        }
        self.canvas_state.comment_sets.insert(target.clone(), set);
        if self.canvas_state.text_comment_editor.as_ref().is_some_and(|(open, active)| open == target && active == id) {
            self.canvas_state.text_comment_editor = None;
        }
        self.canvas_state.comment_inputs.remove(id);
        self.canvas_state.comment_enters.remove(id);
        if let Err(error) = crate::comments::Store::app_home().remove_still(id) {
            self.fail(format!("Cannot remove comment image: {error}"));
        }
        self.publish_comment_sets(cx);
        cx.notify();
    }

    pub(super) fn cancel_comment_draft(
        &mut self,
        target: &crate::comments::Target,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((id, _)) = self.canvas_state.comment_drafts.remove(target) else { return false };
        self.canvas_state.comment_inputs.remove(&id);
        self.canvas_state.comment_enters.remove(&id);
        self.canvas_state.comment_points.remove(target);
        if self.canvas_state.text_comment_editor.as_ref().is_some_and(|(open, _)| open == target) {
            self.canvas_state.text_comment_editor = None;
        }
        cx.notify();
        true
    }

    pub(super) fn comment_context(
        &self,
        target: &crate::comments::Target,
    ) -> (Option<String>, Option<String>, Option<String>) {
        use crate::comments::Target;
        let plan = match target {
            Target::Plan(path) => self.canvas_state.doc.panel.tabs.iter().find_map(|tab| match tab {
                canvas::PanelTab::File {
                    path: open,
                    role: canvas::FileRole::Plan,
                    opener,
                    pane_id,
                } if std::path::Path::new(open) == path => {
                    Some((pane_id.clone(), opener.as_ref().map(|a| a.0.clone())))
                }
                _ => None,
            }),
            _ => None,
        };
        let pane = plan.as_ref().and_then(|(pane, _)| pane.clone()).or_else(|| {
            self.canvas_state.doc.panes.iter().find(|pane| match target {
                Target::File(path) | Target::Plan(path) | Target::Pdf(path) | Target::Image(path) => {
                    pane.path().is_some_and(|open| std::path::Path::new(open) == path)
                }
                Target::Browser(url) => pane.url() == Some(url.as_str()),
                Target::Sim(device) => pane.sim() == Some(device.as_str()),
                Target::Visual(dir) => visual_pane::shows(pane, dir),
            }).map(|pane| pane.id.clone())
        });
        let home = pane.as_deref().and_then(|id| {
            self.canvas_state.doc.panes.iter().find(|pane| pane.id == id).and_then(|pane| pane.space.clone())
        }).or_else(|| match target {
            Target::File(path) | Target::Plan(path) | Target::Pdf(path) | Target::Image(path) | Target::Visual(path) => self.model.spaces
                .iter()
                .filter(|space| path.starts_with(&space.folder))
                .max_by_key(|space| space.folder.len())
                .map(|space| space.id.clone()),
            Target::Browser(_) | Target::Sim(_) => None,
        });
        let origin = plan.and_then(|(_, opener)| opener).or_else(|| {
            let agent = self.ranked_agents(pane.as_deref(), home.as_deref()).into_iter()
                .find(|(_, wired, _)| *wired).map(|(address, _, _)| address);
            agent
        });
        (pane, home, origin)
    }

    fn set_comment_target(
        &mut self,
        target: &crate::comments::Target,
        address: String,
        cx: &mut Context<Self>,
    ) {
        self.canvas_state.comment_ui.entry(target.clone()).or_default().target = Some(address);
        cx.notify();
    }

    /// The Choose agent menu: the shared list menu of ranked agents, the current choice checked.
    pub(super) fn open_comment_target_menu(&mut self, target: &crate::comments::Target, window: &mut Window, cx: &mut Context<Self>) {
        let (pane, home, _) = self.comment_context(target);
        let chosen = self.canvas_state.comment_ui.get(target).and_then(|state| state.target.clone());
        let agents = self.ranked_agents(pane.as_deref(), home.as_deref());
        // Wired agents rank first; a heading names each group only when both are there.
        let split = agents.iter().position(|(_, wired, _)| !wired).filter(|&at| at > 0);
        let mut items = Vec::new();
        for (i, (address, _, row)) in agents.into_iter().enumerate() {
            if split.is_some() && i == 0 { items.push(crate::menu::Item::heading("Wired")); }
            if split == Some(i) { items.push(crate::menu::Item::heading("Other agents")); }
            let checked = chosen.as_deref() == Some(address.as_str());
            let name = row["name"].as_str().unwrap_or_default();
            let label = self.pane_number(&address).map_or_else(|| name.to_owned(), |number| format!("{number}  {name}"));
            items.push(crate::menu::Item::new(label, "canvas.pane_comment_target", json!({"target": target, "to": address}))
                .icon(row["icon"].as_str().unwrap_or("icons/agent.svg"), row["tint"].as_bool().unwrap_or(true))
                .checked(checked));
        }
        // A popped-out pane draws the menu in its own window.
        #[cfg(target_os = "macos")]
        if let Some(pane) = &pane {
            let host = self.browser_menu_host(pane, window);
            return self.show_browser_menu(pane, host, items, window, cx);
        }
        self.open_list_menu(items, None, window, cx);
    }

    fn comment_jump_action(&self, target: &crate::comments::Target) -> Option<(String, Value)> {
        let (pane, _, _) = self.comment_context(target);
        if let Some(pane) = pane {
            return Some(("pane.focus".into(), json!({"pane": pane})));
        }
        match target {
            crate::comments::Target::File(path) | crate::comments::Target::Plan(path) => {
                Some(("preview.open".into(), json!({"path": path})))
            }
            crate::comments::Target::Pdf(path) | crate::comments::Target::Image(path) => {
                Some(("preview.open".into(), json!({"path": path})))
            }
            crate::comments::Target::Visual(dir) => crate::visual::working(dir)
                .map(|path| ("preview.open".into(), json!({"path": path}))),
            crate::comments::Target::Browser(_) | crate::comments::Target::Sim(_) => None,
        }
    }

    pub(super) fn comment_header(
        &self,
        target: &crate::comments::Target,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if matches!(target, crate::comments::Target::Plan(path)
            if path.to_str().is_some_and(|path| self.plan_reviews.contains_key(path)))
        {
            return None;
        }
        let (pane, home, _) = self.comment_context(target);
        let mut ui = self.canvas_state.comment_ui.get(target)?.clone();
        let agents = self.ranked_agents(pane.as_deref(), home.as_deref()).into_iter().map(|(address, _, row)| {
            comments_ui::Agent { number: self.pane_number(&address), address, name: row["name"].as_str().unwrap_or_default().to_owned(),
                icon: row["icon"].as_str().unwrap_or("icons/agent.svg").to_owned(), tint: row["tint"].as_bool().unwrap_or(true) }
        }).collect::<Vec<_>>();
        if ui.target.as_ref().is_none_or(|address| !agents.iter().any(|agent| &agent.address == address))
            && agents.len() == 1
        {
            ui.target = Some(agents[0].address.clone());
        }
        // A simulator annotation is marks only: Send pastes the marked screenshot.
        let (send_label, count) = match target {
            crate::comments::Target::Sim(_) => ("Send", None),
            _ => ("Send all", Some(self.canvas_state.comment_sets.get(target).map_or(0, |set| set.comments.len()))),
        };
        let key = serde_json::to_string(target).unwrap_or_default();
        let (choose_target, send_target) = (target.clone(), target.clone());
        Some(comments_ui::header(
            &key,
            &ui,
            &agents,
            send_label,
            count,
            move |this, window, cx| this.open_comment_target_menu(&choose_target, window, cx),
            move |this, window, cx| {
                if let Err(error) = this.send_comments(&send_target, None, None, window, cx) {
                    this.fail(error);
                }
            },
            cx,
        ).into_any_element())
    }

    pub(super) fn comment_cards(
        &self,
        target: &crate::comments::Target,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(set) = self.canvas_state.comment_sets.get(target) else { return Vec::new() };
        let mut cards = Vec::new();
        let mut comments = set.comments.clone();
        if let Some((id, anchor)) = self.canvas_state.comment_drafts.get(target) {
            comments.push(crate::comments::Comment {
                id: id.clone(),
                anchor: anchor.clone(),
                text: String::new(),
                created: 0,
                on: None,
            });
        }
        for comment in comments {
            if matches!(target, crate::comments::Target::Plan(_) | crate::comments::Target::File(_))
                && self.canvas_state.text_comment_editor.as_ref().is_none_or(|(open, id)| open != target || id != &comment.id)
            {
                continue;
            }
            cards.extend(self.comment_card(target, &comment, cx));
        }
        cards
    }

    /// The comments on diff lines, saved and being written: where each sits.
    pub(in crate::window) fn diff_comments(&self) -> Vec<(std::path::PathBuf, crate::comments::LineSide, u32, crate::comments::CommentId)> {
        use crate::comments::{Anchor, Target};
        let saved = self.canvas_state.comment_sets.iter().flat_map(|(target, set)| set.comments.iter().map(move |c| (target, &c.anchor, &c.id)));
        let drafts = self.canvas_state.comment_drafts.iter().map(|(target, (id, anchor))| (target, anchor, id));
        saved.chain(drafts).filter_map(|(target, anchor, id)| match (target, anchor) {
            (Target::File(path), Anchor::Line { side, line, .. }) => Some((path.clone(), *side, *line, id.clone())),
            _ => None,
        }).collect()
    }

    /// The `+` beside a diff line: its comment, or a new one.
    pub(in crate::window) fn comment_on_line(&mut self, path: std::path::PathBuf, side: crate::comments::LineSide, line: u32, quote: String,
        at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let target = crate::comments::Target::File(path.clone());
        if let Err(error) = self.load_comment_set(target.clone(), window, cx) { return self.command_error("Comment", &error, window, cx); }
        if let Some((.., id)) = self.diff_comments().into_iter().find(|c| c.0 == path && c.1 == side && c.2 == line) {
            return self.open_text_comment(&target, &id, at, window, cx);
        }
        let anchor = crate::comments::Anchor::Line { side, line, quote };
        if let Err(error) = self.add_comment_draft(target, anchor, String::new(), [f32::from(at.x), f32::from(at.y)], window, cx) {
            self.command_error("Comment", &error, window, cx);
        }
    }

    pub(super) fn send_comments(
        &mut self,
        target: &crate::comments::Target,
        recipient: Option<String>,
        only: Option<crate::comments::CommentId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if let crate::comments::Target::Plan(path) = target
            && let Some(path) = path.to_str()
            && let Some(review) = self.plan_reviews.get(path)
        {
            if recipient.as_ref().is_some_and(|address| review.request.terminal.as_ref().is_none_or(|terminal| address != &terminal.0)) {
                return Err("Send review comments to the originating terminal".into());
            }
            self.decide_plan_review(path, review.id, PlanReviewAction::RequestChanges(only), window, cx);
            return Ok(());
        }
        #[cfg(target_os = "macos")]
        if let crate::comments::Target::Sim(_) = target {
            // Simulators, and the annotation that marks them, exist only on macOS.
            #[cfg(target_os = "macos")]
            return self.send_sim_marks(target, recipient, window, cx);
            #[cfg(not(target_os = "macos"))]
            return Err("Simulators run only on macOS".into());
        }
        self.load_comment_set(target.clone(), window, cx)?;
        if !self.finish_text_comment_for(target, window, cx) {
            return Ok(());
        }
        if let crate::comments::Target::Plan(path) = target {
            self.current_comment_plan(target, path)?;
        }
        if let Some(id) = &only
            && self.canvas_state.comment_drafts.get(target).is_some_and(|(draft, _)| draft == id)
        {
            self.commit_comment(target, id, window, cx)?;
        }
        let pane = self.comment_context(target).0;
        // A visual whose agent is gone: resume the session that drew it, comments as its first
        // prompt. With running agents but none wired, or no session recorded, the person picks.
        if let crate::comments::Target::Visual(dir) = target && recipient.is_none()
            && let Some(agent) = crate::visual::drawn_by(dir)
            && !self.ranked_agents(pane.as_deref(), self.comment_context(target).1.as_deref()).iter().any(|(_, wired, _)| *wired)
            && self.comment_recipient(target, None).is_err()
        {
            let mut selected = self.canvas_state.comment_sets.get(target).ok_or("No comments to send")?.clone();
            if let Some(id) = &only { selected.comments.retain(|comment| &comment.id == id); }
            if selected.comments.is_empty() { return Err("Add a comment before sending".into()); }
            if self.canvas_state.comment_sending.contains_key(target) {
                return Err("These comments are already being sent".into());
            }
            let ids: Vec<_> = selected.comments.iter().map(|c| c.id.clone()).collect();
            let session = Rc::new(());
            let (sent, mine) = (target.clone(), session.clone());
            // The comments stay until the agent has restarted with them: a failed resume loses nothing.
            self.resume_visual_agent(dir, &agent, crate::comments::format(&selected), pane.as_deref(), move |this, resumed, window, cx| {
                if this.canvas_state.comment_sending.get(&sent).is_some_and(|now| Rc::ptr_eq(now, &mine)) {
                    this.canvas_state.comment_sending.remove(&sent);
                }
                if !resumed { return; }
                // The visual may have been closed meanwhile, which unloads its comments.
                if let Err(error) = this.load_comment_set(sent.clone(), window, cx) { this.fail(error); }
                this.remove_sent_comments(&sent, &ids, window, cx);
            }, window, cx)?;
            self.canvas_state.comment_sending.insert(target.clone(), session);
            return Ok(());
        }
        let to = self.comment_recipient(target, recipient)?;
        self.deliver_comments(vec![target.clone()], only, to, window, cx)
    }

    /// Sends the comments of many targets to one agent as one message. A plan under review is
    /// answered through its review instead.
    pub(super) fn send_all_comments(&mut self, targets: Vec<crate::comments::Target>, to: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let mut batch = Vec::new();
        for target in targets {
            let reviewed = matches!(&target, crate::comments::Target::Plan(path) if path.to_str().is_some_and(|p| self.plan_reviews.contains_key(p)));
            // With one target, or no agent, the single send keeps its own ways (a visual resumes its agent).
            if reviewed || to.is_none() {
                if let Err(error) = self.send_comments(&target, None, None, window, cx) { self.command_error("Send comments", &error, window, cx); }
                continue;
            }
            if !self.canvas_state.comment_sets.contains_key(&target) {
                // Taken as stored: reading the file again could drop a comment before it was sent.
                match self.canvas_state.comment_shelved.as_mut().and_then(|shelved| shelved.remove(&target)) {
                    Some(set) => { self.canvas_state.comment_sets.insert(target.clone(), set); }
                    None => continue,
                }
            }
            if self.finish_text_comment_for(&target, window, cx) { batch.push(target); }
        }
        let Some(to) = to.filter(|_| !batch.is_empty()) else { return };
        if let Err(error) = self.deliver_comments(batch, None, crate::comments::AgentAddr(to), window, cx) {
            self.command_error("Send comments", &error, window, cx);
        }
    }

    /// Pastes the comments of `targets` (or the one in `only`) into `to`, and removes each only
    /// once it was delivered.
    fn deliver_comments(&mut self, targets: Vec<crate::comments::Target>, only: Option<crate::comments::CommentId>,
        to: crate::comments::AgentAddr, window: &mut Window, cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let store = crate::comments::Store::app_home();
        let mut sent: Vec<(crate::comments::Target, Vec<crate::comments::CommentId>)> = Vec::new();
        let mut delivery: Option<crate::comments::Delivery> = None;
        for target in targets {
            let mut selected = self.canvas_state.comment_sets.get(&target).ok_or("No comments to send")?.clone();
            if let Some(id) = &only {
                selected.comments.retain(|comment| &comment.id == id);
            }
            if selected.comments.is_empty() { continue; }
            if self.canvas_state.comment_sending.contains_key(&target) {
                return Err("These comments are already being sent".into());
            }
            let next = store.send(&selected, to.clone());
            sent.push((target, next.comment_ids.clone()));
            delivery = Some(match delivery { None => next, Some(all) => all.and(next) });
        }
        let delivery = delivery.ok_or("Add a comment before sending")?;
        let session = Rc::new(());
        for (target, _) in &sent { self.canvas_state.comment_sending.insert(target.clone(), session.clone()); }
        let first = sent[0].0.clone();
        let pane_key = self.comment_context(&first).0.unwrap_or_else(|| format!("comment:{first:?}"));
        let current = sent.clone();
        self.paste_comment_message(
            delivery,
            pane_key,
            session,
            move |this, _, session| current.iter().all(|(target, ids)| {
                this.canvas_state.comment_sending.get(target).is_some_and(|now| Rc::ptr_eq(now, session))
                    && this.canvas_state.comment_sets.get(target)
                        .is_some_and(|set| ids.iter().all(|id| set.comments.iter().any(|comment| &comment.id == id)))
            }),
            move |this, _, _, session, _, result, window, cx| {
                for (target, _) in &sent {
                    if this.canvas_state.comment_sending.get(target).is_some_and(|now| Rc::ptr_eq(now, session)) {
                        this.canvas_state.comment_sending.remove(target);
                    }
                }
                let landed = match result {
                    Ok(()) => true,
                    Err(error) => {
                        let landed = error.contains("not submitted");
                        this.toast(Toast {
                            title: if landed { "Comment is in the prompt, not submitted" } else { "Comment was not sent" }.into(),
                            body: Some(error),
                            level: Level::Error,
                            action: this.comment_jump_action(&first),
                        }, window, cx);
                        landed
                    }
                };
                if landed {
                    for (target, ids) in &sent { this.remove_sent_comments(target, ids, window, cx); }
                }
            },
            window,
            cx,
        );
        Ok(())
    }

    /// The agent a send for `target` goes to: the one asked for, else the menu's choice, the sole
    /// running agent, or the sole wired one.
    pub(super) fn comment_recipient(&self, target: &crate::comments::Target, recipient: Option<String>) -> Result<crate::comments::AgentAddr, String> {
        let (pane, home, _) = self.comment_context(target);
        let agents = self.ranked_agents(pane.as_deref(), home.as_deref());
        let explicit = self.canvas_state.comment_ui.get(target).and_then(|state| state.target.as_deref())
            .filter(|address| agents.iter().any(|agent| &agent.0 == address));
        let sole_agent = (agents.len() == 1).then(|| agents[0].0.as_str());
        let chosen = recipient.as_deref().or(explicit).or(sole_agent);
        crate::comments::recipient(&agents, chosen).map_err(str::to_owned)
    }

    /// A simulator annotation's Send: the screenshot with its marks burned in, pasted into the
    /// agent's prompt and submitted. The annotation closes once it lands.
    #[cfg(target_os = "macos")]
    fn send_sim_marks(&mut self, target: &crate::comments::Target, recipient: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let pane = self.comment_context(target).0.ok_or("The simulator pane is closed")?;
        let a = self.canvas_state.annotations.get(&pane).filter(|a| a.annotating()).ok_or("Annotate the simulator first")?;
        if !matches!(a.phase, Phase::Still) { return Err("Finish the label first".into()); }
        let marks: Vec<_> = a.items().into_iter().filter_map(|item| match item {
            Item::Mark(mark) => Some(mark.clone()),
            Item::Comment(..) => None,
        }).collect();
        if marks.is_empty() { return Err("Draw on the screen before sending".into()); }
        if self.canvas_state.comment_sending.contains_key(target) { return Err("This annotation is already being sent".into()); }
        let to = self.comment_recipient(target, recipient)?;
        let still = burn(a.still.clone(), a.page_size, &marks, &[]).map_err(|error| format!("Cannot prepare annotated screenshot: {error:#}"))?;
        let path = crate::comments::Store::app_home().still_path(&crate::comments::CommentId::new());
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|error| format!("Cannot save annotated screenshot: {error}"))?;
        crate::control::save_png(&still, &path).map_err(|error| format!("Cannot save annotated screenshot: {error}"))?;
        let device = match target { crate::comments::Target::Sim(device) => device.as_str(), _ => "" };
        let labels: Vec<_> = marks.iter().filter_map(|mark| match mark {
            Mark::Text { text, .. } => Some(text.replace('\n', " ")),
            Mark::Pen { .. } | Mark::Box { .. } => None,
        }).collect();
        let what = if self.is_phone(&pane) { "phone" } else { "simulator" };
        let mut text = format!("I marked up this screenshot of the {device} {what}.");
        if !labels.is_empty() { text += &format!(" My labels: {}.", labels.join("; ")); }
        let delivery = crate::comments::Delivery {
            to, text, images: vec![path.to_string_lossy().into_owned()], comment_ids: vec![], subject: "annotation", submit: true,
        };
        let session = Rc::new(());
        self.canvas_state.comment_sending.insert(target.clone(), session.clone());
        let (current, sent) = (target.clone(), target.clone());
        self.paste_comment_message(
            delivery,
            pane,
            session,
            move |this, _, session| this.canvas_state.comment_sending.get(&current).is_some_and(|now| Rc::ptr_eq(now, session)),
            move |this, _, pane, session, _, result, window, cx| {
                if this.canvas_state.comment_sending.get(&sent).is_some_and(|now| Rc::ptr_eq(now, session)) {
                    this.canvas_state.comment_sending.remove(&sent);
                }
                let _ = std::fs::remove_file(&path);
                match result {
                    Ok(()) => if let Err(error) = this.end_annotation(pane, true, window, cx) { this.annotation_error(error, window, cx) },
                    Err(error) => this.toast(Toast {
                        title: if error.contains("not submitted") { "Annotation is in the prompt, not submitted" } else { "Annotation was not sent" }.into(),
                        body: Some(error),
                        level: Level::Error,
                        action: Some(("pane.focus".into(), json!({"pane": pane}))),
                    }, window, cx),
                }
            },
            window,
            cx,
        );
        Ok(())
    }

    fn remove_sent_comments(
        &mut self,
        target: &crate::comments::Target,
        ids: &[crate::comments::CommentId],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut set) = self.canvas_state.comment_sets.get(target).cloned() else { return };
        set.comments.retain(|comment| !ids.contains(&comment.id));
        if let Err(error) = crate::comments::Store::app_home().save(&set) {
            self.toast(Toast {
                title: "Sent comment could not be removed from storage".into(),
                body: Some(error.to_string()),
                level: Level::Error,
                action: self.comment_jump_action(target),
            }, window, cx);
        }
        self.canvas_state.comment_sets.insert(target.clone(), set);
        for id in ids {
            self.canvas_state.comment_inputs.remove(id);
            self.canvas_state.comment_enters.remove(id);
            if let Err(error) = crate::comments::Store::app_home().remove_still(id) {
                self.toast(Toast {
                    title: "Comment image could not be removed".into(),
                    body: Some(error.to_string()),
                    level: Level::Error,
                    action: self.comment_jump_action(target),
                }, window, cx);
            }
        }
        self.publish_comment_sets(cx);
        cx.notify();
    }

    /// Parses the mods API payload once at the command boundary.
    pub(in crate::window) fn pane_comment_command(
        &mut self,
        name: &str,
        args: &Value,
        person: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if name == "canvas.comments_target" {
            self.canvas_state.comment_list_agent = Some(args["to"].as_str().ok_or("Comment recipient must be a terminal address")?.to_owned());
            cx.notify();
            return Ok(());
        }
        let target = serde_json::from_value::<crate::comments::Target>(args["target"].clone())
            .map_err(|error| format!("invalid comment target: {error}"))?;
        let target = match target {
            crate::comments::Target::Plan(path) => crate::comments::Target::Plan(path.canonicalize().unwrap_or(path)),
            target => target,
        };
        match name {
            "canvas.pane_comment_add" => {
                let anchor = serde_json::from_value::<crate::comments::Anchor>(args["anchor"].clone())
                    .map_err(|error| format!("invalid comment anchor: {error}"))?;
                let text = args["text"].as_str().ok_or("comment text must be a string")?.to_owned();
                let point = if let Some(point) = args.get("point").filter(|point| !point.is_null()) {
                    let coordinate = |key: &str| point[key].as_f64().map(|value| value as f32)
                        .filter(|value| value.is_finite()).ok_or("Comment point needs finite x and y coordinates");
                    [coordinate("x")?, coordinate("y")?]
                } else {
                    let at = window.mouse_position();
                    [f32::from(at.x), f32::from(at.y)]
                };
                self.add_comment_draft(target, anchor, text, point, window, cx)
            }
            "canvas.pane_comment_send" => {
                if !person && matches!(&target, crate::comments::Target::Plan(path)
                    if path.to_str().is_some_and(|path| self.plan_reviews.contains_key(path)))
                {
                    return Err("Only the person can send feedback for a pending plan review".into());
                }
                let recipient = match &args["to"] {
                    Value::Null => None,
                    Value::String(recipient) => Some(recipient.clone()),
                    _ => return Err("Comment recipient must be a terminal address".into()),
                };
                let only = args.get("id").filter(|id| !id.is_null()).map(|id| {
                    serde_json::from_value::<crate::comments::CommentId>(id.clone())
                        .map_err(|error| format!("invalid comment id: {error}"))
                }).transpose()?;
                self.send_comments(&target, recipient, only, window, cx)
            }
            "canvas.pane_comment_target" => {
                let to = args["to"].as_str().ok_or("Comment recipient must be a terminal address")?;
                let (pane, home, _) = self.comment_context(&target);
                if !self.ranked_agents(pane.as_deref(), home.as_deref()).iter().any(|agent| agent.0 == to) {
                    return Err(format!("{to} is not a running agent this pane can send to"));
                }
                self.set_comment_target(&target, to.to_owned(), cx);
                Ok(())
            }
            _ => Err("unknown pane comment action".into()),
        }
    }

    pub(in crate::window) fn annotation_command(&mut self, name: &str, args: &Value, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (name, args, window, cx);
            self.fail("Browser and simulator annotations need macOS");
        }
        #[cfg(target_os = "macos")]
        {
            let matches = |pane: &canvas::Pane| match name {
                "canvas.browser_annotate" => pane.url().is_some(),
                "canvas.sim_annotate" => pane.sim().is_some(),
                _ => self.canvas_state.annotations.contains_key(&pane.id),
            };
            let id = if let Some(id) = args["pane"].as_str() {
                self.canvas_state.doc.panes.iter().find(|p| p.id == id && matches(p)).map(|p| p.id.clone())
            } else {
                self.canvas_state.selected.iter().rev().find(|id| self.canvas_state.doc.panes.iter().any(|p| p.id == **id && matches(p))).cloned()
            };
            let Some(id) = id else { return self.fail("Select a browser or simulator pane, or name one with pane") };
            let result = match name {
                "canvas.annotate_send" => self.send_pane_comments(&id, window, cx),
                "canvas.annotate_action" => self.annotation_action(&id, args["action"].as_str().unwrap_or_default(), window, cx),
                _ => self.annotate_toggle(&id, window, cx),
            };
            self.answer(result.map(|()| json!({})));
        }
    }

    pub(super) fn forget_annotations(&mut self, ids: &[String], cx: &mut Context<Self>) {
        for id in ids {
            self.canvas_state.annotation_starts.remove(id);
            self.clear_annotation_bounds(id);
            if let Some(a) = self.canvas_state.annotations.remove(id) {
                cx.defer(move |cx| cx.drop_image(a.image, None));
            }
        }
    }

    fn clear_annotation_bounds(&self, id: &str) {
        let mut bounds = self.bounds.borrow_mut();
        for prefix in ["annotate-body:", "cover:annotate:"] {
            bounds.remove(&format!("{prefix}{id}"));
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) fn annotate_body(&self, _: &canvas::Pane, body: AnyElement, _: Pos, _: &mut Context<Self>) -> AnyElement { body }
}

#[cfg(target_os = "macos")]
fn render_image(mut still: image::RgbaImage) -> Arc<RenderImage> {
    for pixel in still.pixels_mut() { pixel.0.swap(0, 2); }
    Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(still)]))
}

#[cfg(target_os = "macos")]
type Capture = (image::RgbaImage, Pos);

#[cfg(target_os = "macos")]
impl AppWindow {
    fn annotate_toggle(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        if let Some(a) = self.canvas_state.annotations.get(id) {
            if a.annotating() { return self.annotation_close(id, window, cx); }
            let popped = self.browser_popped(id);
            if !popped && !self.annotation_pane_visible(id) { return Err("Bring the pane into view to annotate it".into()); }
            let was_live = match a.host {
                Host::Browser { .. } => {
                    let was_live = self.browser_live(id);
                    if self.raw_browser(id).is_none() {
                        if popped { self.ensure_view(id, window, cx)?; } else { self.wake_for_annotation(id, window, cx)?; }
                    }
                    was_live
                }
                Host::Sim => {
                    if self.canvas_state.sims.get(id).is_some_and(|view| view.popped.is_some()) {
                        return Err("Bring the simulator back to annotate it".into());
                    }
                    false
                }
            };
            let a = self.canvas_state.annotations.get_mut(id).unwrap();
            a.mode = Mode::Annotating;
            a.was_live = was_live;
            a.focus.focus(window, cx);
            // The page has moved on since the kept still.
            let refreeze = matches!(a.host, Host::Browser { .. });
            self.canvas_state.selected = vec![id.to_owned()];
            self.canvas_state.space_down = false;
            if refreeze { self.annotation_refreeze(id, window, cx); }
            cx.notify();
            return Ok(());
        }
        if self.canvas_state.annotation_starts.contains_key(id) { return Ok(()); }
        let pane = self.canvas_state.doc.panes.iter().find(|p| p.id == id).cloned().ok_or("The pane closed")?;
        // A popped-out page is annotated in its own window, whatever space the canvas shows.
        let popped = self.browser_popped(id);
        if !popped && !self.canvas_state.shows_pane(&pane) { return Err("Bring the pane into view to annotate it".into()); }
        let layout = canophy::layout(self.canvas_state.doc.camera, &pane);
        let (zoom, width) = (layout.scale, layout.body[2]);
        let docked = self.canvas_state.doc.docked(id);
        let needs_room = !docked && (width < 520. || zoom < 0.75);
        let url = pane.url().unwrap_or_default().to_owned();
        if let Some(target) = self.annotation_comment_target(id) {
            self.load_comment_set(target, window, cx)?;
        }
        match pane.kind {
            // An HTML visual's live page annotates like a browser's.
            canvas::Kind::Browser { .. } | canvas::Kind::Visual { page: Some(_), .. } => {
                use wry::WebViewExtMacOS as _;
                let was_live = self.raw_browser(id).is_some_and(|raw| !raw.raw().webview().isHidden());
                let opened = self.raw_browser(id).is_none();
                if popped {
                    // The window shows the page at full size: nothing on the canvas to wake or snap.
                    if opened { self.ensure_view(id, window, cx)?; }
                } else {
                    if opened { self.wake_for_annotation(id, window, cx)?; }
                    if !docked {
                        let expanded = self.canvas_state.browser_tab.clone();
                        if let Some(expanded) = &expanded {
                            self.run_key("canvas.browser_expand", json!({"pane": expanded}), window, cx);
                        }
                        if needs_room { self.snap_usable(id, cx); }
                        if needs_room || expanded.as_deref() == Some(id) { self.wake_for_annotation(id, window, cx)?; }
                    }
                }
                let session = Rc::new(());
                self.canvas_state.annotation_starts.insert(id.to_owned(), session.clone());
                let id = id.to_owned();
                self.capture_browser(&id.clone(), session.clone(), window, cx, move |this, capture, window, cx| {
                    if !this.canvas_state.annotation_starts.get(&id).is_some_and(|s| Rc::ptr_eq(s, &session)) { return; }
                    this.canvas_state.annotation_starts.remove(&id);
                    match capture {
                        Ok(capture) => {
                            let current = this.canvas_state.doc.panes.iter().find(|p| p.id == id).and_then(canvas::Pane::url);
                            let host = Host::Browser { url: current.unwrap_or(&url).to_owned() };
                            this.begin_annotation(id, host, capture, was_live, window, cx);
                        }
                        Err(error) => {
                            if was_live { let _ = this.wake_for_annotation(&id, window, cx); }
                            this.annotation_error(error, window, cx);
                        }
                    }
                });
            }
            canvas::Kind::Sim { .. } => {
                let view = self.canvas_state.sims.get(id).ok_or("The simulator is not booted")?;
                if view.popped.is_some() { return Err("Bring the simulator back to annotate it".into()); }
                let (host, capture) = self.capture_sim(id, cx)?;
                self.begin_annotation(id.to_owned(), host, capture, true, window, cx);
            }
            _ => return Err("Select a browser or simulator pane to annotate".into()),
        }
        Ok(())
    }

    fn capture_sim(&self, id: &str, cx: &App) -> Result<(Host, Capture), String> {
        let screen = self.canvas_state.sims.get(id).and_then(|s| s.live.as_ref()).ok_or("The simulator is not booted")?.read(cx);
        let page = screen.points().ok_or("The simulator size is not known yet")?;
        let still = screen.annotation_still().ok_or("The simulator is not live: nothing to annotate")?;
        let host = Host::Sim;
        Ok((host, (still, page)))
    }

    fn wake_for_annotation(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        self.wake_browser_result(id, window, cx).map_err(|error| {
            if error.contains("popped out") { "Bring the page back to annotate it".into() } else { error }
        })
    }

    fn capture_browser(&mut self, id: &str, session: Rc<()>, window: &mut Window, cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Result<Capture, String>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let id = id.to_owned();
        cx.spawn_in(window, async move |this, cx| {
            let deadline = Instant::now() + Duration::from_secs(2);
            let size = loop {
                let (tx, rx) = async_channel::bounded(1);
                let pending = this.update_in(cx, |this, _, _| {
                    let active = this.annotation_capture_pending(&id, &session);
                    if active {
                        this.eval_browser_json(&id,
                            "return window.__canopy && document.readyState !== 'loading' ? window.__canopy.size() : null",
                            move |value| { let _ = tx.try_send(value); });
                    }
                    active
                });
                if !matches!(pending, Ok(true)) { return; }
                let remaining = deadline.saturating_duration_since(Instant::now());
                let reply = rx.recv().with_timeout(remaining, cx.background_executor()).await.ok().and_then(Result::ok).flatten();
                if let Some(size) = reply.as_ref().and_then(numbers::<2>).filter(|p| p[0] > 0. && p[1] > 0.) {
                    break Some(size);
                }
                if Instant::now() >= deadline { break None; }
                cx.background_executor().timer(Duration::from_millis(50)).await;
            };
            let (tx, rx) = async_channel::bounded(1);
            if this.update_in(cx, |this, _, cx| {
                if this.annotation_capture_pending(&id, &session) {
                    // The still has Canopy's own cards over it.
                    this.send_page_pins(&id, vec![]);
                    this.freeze_browser(&id, move |_, still, _| { let _ = tx.try_send(still); }, cx);
                }
            }).is_err() { return; }
            let result = if let Some(size) = size {
                rx.recv().await.ok().flatten().map(|still| (still, size))
                    .ok_or_else(|| "WebKit could not take the annotation screenshot".into())
            } else {
                Err("The page did not answer".into())
            };
            let _ = this.update_in(cx, |this, window, cx| done(this, result, window, cx));
        }).detach();
    }

    fn begin_annotation(&mut self, pane: String, host: Host, (still, page_size): Capture, was_live: bool, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        if self.browser_popped(&pane) || self.annotation_pane_visible(&pane) {
            focus.focus(window, cx);
            self.canvas_state.selected = vec![pane.clone()];
            self.canvas_state.space_down = false;
        }
        let page = host.takes_comments();
        let tool = if page { Tool::Select } else { Tool::Pen };
        let a = Annotate {
            host, image: render_image(still.clone()), still, page_size, scroll: [0.; 2], places: HashMap::new(),
            done: vec![], undone: vec![], tool, color: COLORS[0].1, width: STROKES[1].1,
            mode: Mode::Annotating, phase: Phase::Still, drag: None,
            focus, session: Rc::new(()), was_live, hover: None, probe: Probe::Idle, hint: true, held: None,
        };
        let session = a.session.clone();
        self.canvas_state.annotations.insert(pane.clone(), a);
        let hinted = pane.clone();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HINT_TIME).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(a) = this.canvas_state.annotations.get_mut(&hinted).filter(|a| Rc::ptr_eq(&a.session, &session)) {
                    a.hint = false;
                    cx.notify();
                }
            });
        }).detach();
        if page { self.annotation_measure(&pane, window, cx); }
        cx.notify();
    }

    fn annotation_error(&mut self, title: impl Into<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.toast(Toast { title: title.into(), body: None, level: Level::Error, action: None }, window, cx);
    }

    /// Leaves the marks and their history available when the pane returns to normal use. The
    /// comments go on in the page (`sync_page_pins`).
    fn annotation_close(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        if !self.canvas_state.annotations.get(id).is_some_and(|a| a.annotating()) { return Ok(()) }
        // A half written comment is kept, an empty one goes.
        if let Some(target) = self.annotation_card_target(id) {
            self.keep_comment_draft(&target, cx);
            self.cancel_comment_draft(&target, cx);
        }
        self.end_annotation(id, false, window, cx)
    }

    fn end_annotation(&mut self, id: &str, sent: bool, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let has_comments = self.annotation_comment_target(id).and_then(|target| self.canvas_state.comment_sets.get(&target))
            .is_some_and(|set| !set.comments.is_empty());
        let Some(a) = self.canvas_state.annotations.get_mut(id) else { return Ok(()) };
        let annotating = a.annotating();
        let browser = matches!(a.host, Host::Browser { .. });
        let wake = sent || a.was_live;
        let live = a.shows_page();
        if sent || (a.items().is_empty() && !has_comments) {
            let a = self.canvas_state.annotations.remove(id).unwrap();
            cx.defer(move |cx| cx.drop_image(a.image, None));
        } else {
            a.mode = Mode::Kept;
            a.phase = Phase::Still;
            a.held.take();
            a.drag = None;
            a.hover = None;
            a.probe = Probe::Idle;
            // A selection or refresh started before close cannot change the kept still.
            a.session = Rc::new(());
        }
        self.clear_annotation_bounds(id);
        cx.notify();
        if !annotating { return Ok(()); }
        self.focus.focus(window, cx);
        // A popped page shows again when its window redraws.
        if browser && !self.browser_popped(id) {
            if wake && self.annotation_pane_visible(id) { self.wake_for_annotation(id, window, cx)?; }
            else if live { self.rest_browser(id, cx); }
        } else if !browser && live
            && let Some(screen) = self.canvas_state.sims.get(id).and_then(|view| view.live.as_ref())
        {
            screen.update(cx, |screen, _| screen.touch_up(window.mouse_position()));
        }
        Ok(())
    }

    /// A normal browser rest also ends the native Space hold.
    pub(super) fn annotation_host_rested(&mut self, id: &str) {
        if let Some(held) = self.canvas_state.annotations.get_mut(id).and_then(|a| a.held.as_mut()) { held.release(); }
    }

    fn annotation_hold(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        use objc2_app_kit::{NSEvent, NSEventMask};
        let Some(a) = self.canvas_state.annotations.get(id) else { return Ok(()) };
        if !a.annotating() || !matches!(a.phase, Phase::Still) { return Ok(()); }
        let browser = matches!(a.host, Host::Browser { .. });
        let session = a.session.clone();
        let (release, pressed) = async_channel::bounded(1);
        let tx = release.clone();
        let handler = block2::RcBlock::new(move |event: std::ptr::NonNull<NSEvent>| {
            // 49 is the macOS hardware virtual key for Space.
            if unsafe { event.as_ref() }.keyCode() == 49 { let _ = tx.try_send(()); }
            event.as_ptr()
        });
        // A local monitor observes only this application's events and returns them unchanged.
        let monitor = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyUp, &handler) }
            .ok_or("Cannot watch for Space release")?;
        let tx = release.clone();
        let activation = cx.observe_window_activation(window, move |_, window, _| {
            if !window.is_window_active() { let _ = tx.try_send(()); }
        });
        let held = Held { monitor: Some(monitor), release, _activation: activation };
        if browser {
            // shortcut: in the pop-out the live page covers the bar while Space is held (no mask there), mask it if that bothers.
            if !self.browser_popped(id) { self.wake_for_annotation(id, window, cx)?; }
            if let Some(raw) = self.raw_browser(id) { let _ = raw.raw().focus_parent(); }
        }
        let Some(a) = self.canvas_state.annotations.get_mut(id) else { return Ok(()) };
        a.drag = None;
        a.probe.leave();
        a.hover = None;
        a.phase = Phase::Live;
        a.held = Some(held);
        let id = id.to_owned();
        cx.spawn_in(window, async move |this, cx| {
            if pressed.recv().await.is_ok() {
                let _ = this.update_in(cx, |this, window, cx| {
                    if this.annotation_is(&id, &session) { this.annotation_release(&id, window, cx); }
                });
            }
        }).detach();
        cx.notify();
        Ok(())
    }

    fn annotation_release(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(a) = self.canvas_state.annotations.get_mut(id).filter(|a| a.held.is_some()) else { return };
        a.held.take();
        a.focus.focus(window, cx);
        let sim = matches!(a.host, Host::Sim);
        cx.notify();
        if sim {
            a.phase = Phase::Refreshing;
            if let Some(screen) = self.canvas_state.sims.get(id).and_then(|v| v.live.as_ref()) {
                screen.update(cx, |s, _| s.touch_up(window.mouse_position()));
            }
            let result = self.capture_sim(id, cx).map(|(_, capture)| capture);
            self.replace_annotation_still(id, result, window, cx);
            return;
        }
        self.annotation_refreeze(id, window, cx);
    }

    /// Once the page stops scrolling, takes a fresh still of it and asks where its comments are now.
    fn annotation_refreeze(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(a) = self.canvas_state.annotations.get_mut(id) else { return };
        a.phase = Phase::Live;
        let (id, session) = (id.to_owned(), a.session.clone());
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let (tx, rx) = async_channel::bounded(1);
                let asked = this.update_in(cx, |this, _, _| {
                    // Space pressed during the scroll: its release comes back here.
                    let waits = this.annotation_is(&id, &session)
                        && this.canvas_state.annotations.get(&id).is_some_and(|a| matches!(a.phase, Phase::Live) && a.held.is_none());
                    if waits { this.eval_browser_json(&id, "return await window.__canopy.settled()", move |value| { let _ = tx.try_send(value); }); }
                    waits
                });
                if !matches!(asked, Ok(true)) { return; }
                let reply = rx.recv().with_timeout(Duration::from_secs(2), cx.background_executor()).await.ok().and_then(Result::ok).flatten();
                if reply != Some(Value::Bool(false)) { break; }
            }
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(a) = this.canvas_state.annotations.get_mut(&id).filter(|a| Rc::ptr_eq(&a.session, &session) && a.held.is_none()) else { return };
                a.phase = Phase::Capturing;
                cx.notify();
                this.capture_browser(&id.clone(), session.clone(), window, cx, move |this, result, window, cx| {
                    if !this.annotation_is(&id, &session) { return; }
                    let success = result.is_ok();
                    this.replace_annotation_still(&id, result, window, cx);
                    if success { this.annotation_measure(&id, window, cx); }
                });
            });
        }).detach();
        cx.notify();
    }

    /// Asks the page how far it is scrolled and where each comment is, for the still just taken.
    fn annotation_measure(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (ids, pins): (Vec<_>, Vec<_>) = self.page_comments(id).into_iter().unzip();
        let Some(a) = self.canvas_state.annotations.get_mut(id) else { return };
        a.phase = Phase::Refreshing;
        let id = id.to_owned();
        self.annotation_query(&id.clone(), format!("return window.__canopy.places({})", json!(pins)), window, cx, move |this, value, window, cx| {
            let a = this.canvas_state.annotations.get_mut(&id).unwrap();
            a.phase = Phase::Still;
            cx.notify();
            let Some(value) = value else { return };
            // It scrolled on while the still was taken: they do not match.
            if value["still"] == false { return this.annotation_refreeze(&id, window, cx); }
            a.scroll = numbers(&value["scroll"]).unwrap_or_default();
            let places = value["places"].as_array().map_or(&[][..], Vec::as_slice);
            a.places = ids.into_iter().zip(places).map(|(id, place)| (id, numbers(place))).collect();
        });
    }

    /// The wheel over the still shows the page and scrolls it. The next still comes when it stops.
    fn annotation_wheel(&mut self, id: &str, e: &gpui::ScrollWheelEvent, window: &mut Window, cx: &mut Context<Self>) {
        let body = self.bounds.borrow().get(&format!("annotate-body:{id}")).copied();
        let Some(a) = self.canvas_state.annotations.get(id).filter(|a| a.takes_wheel()) else { return };
        cx.stop_propagation();
        let delta = e.delta.pixel_delta(px(16.));
        let Some(([x, y], scale)) = annotation_point(body, a.page_size, e.position, false) else { return };
        if delta == Point::default() || a.drag.is_some() { return; }
        match a.phase {
            Phase::Live => {}
            Phase::Still => {
                if !self.browser_popped(id) && let Err(error) = self.wake_for_annotation(id, window, cx) {
                    return self.annotation_error(error, window, cx);
                }
                if let Some(raw) = self.raw_browser(id) { let _ = raw.raw().focus_parent(); }
                let a = self.canvas_state.annotations.get_mut(id).unwrap();
                a.probe.leave();
                a.hover = None;
                a.focus.focus(window, cx);
                self.annotation_refreeze(id, window, cx);
            }
            Phase::Capturing | Phase::Refreshing | Phase::Composing(_) => return,
        }
        let [dx, dy] = [delta.x, delta.y].map(|n| -f32::from(n) / scale);
        self.eval_browser_json(id, &format!("window.__canopy.wheel({dx},{dy},{x},{y})"), |_| {});
    }

    /// The comments of the page in pane `id`, as browser.js takes them; the one being written last.
    fn page_comments(&self, id: &str) -> Vec<(CommentId, Value)> {
        use crate::comments::Anchor;
        let Some(target) = self.annotation_card_target(id) else { return vec![] };
        let set = self.canvas_state.comment_sets.get(&target);
        let draft = self.canvas_state.comment_drafts.get(&target).map(|(id, anchor)| (id, anchor, ""));
        set.into_iter().flat_map(|set| &set.comments).map(|c| (&c.id, &c.anchor, c.text.as_str())).chain(draft).enumerate()
            .filter_map(|(index, (id, anchor, text))| {
                let (rect, selector, offset, area) = match anchor {
                    Anchor::Region { rect, within } => (rect, within.as_ref().map(|w| &w.selector), within.as_ref().map(|w| w.offset), true),
                    Anchor::Element { selector, rect } => (rect, Some(selector), None, false),
                    Anchor::Text { .. } | Anchor::Page { .. } | Anchor::PageQuote { .. } | Anchor::Line { .. } => return None,
                };
                Some((id.clone(), json!({"number": index + 1, "text": text, "rect": rect, "selector": selector, "offset": offset, "area": area})))
            }).collect()
    }

    /// Keeps the comments drawn in the page as they are saved here. Called as the page is drawn, it
    /// sends only what changed; a page at rest then takes a new still.
    pub(super) fn sync_page_pins(&self, id: &str, cx: &mut Context<Self>) {
        let annotation = self.canvas_state.annotations.get(id).filter(|a| a.annotating());
        let shows = !self.canvas_state.annotation_starts.contains_key(id)
            && annotation.map_or(self.person.browser_show_comments, |a| matches!(a.phase, Phase::Live));
        let pins = if shows { self.page_comments(id).into_iter().map(|(_, pin)| pin).collect() } else { vec![] };
        if self.send_page_pins(id, pins) && annotation.is_none() {
            let (this, id) = (cx.entity(), id.to_owned());
            cx.defer(move |cx| this.update(cx, |this, cx| this.refresh_browser_still(&id, cx)));
        }
    }

    /// Whether these pins are news to the page.
    fn send_page_pins(&self, id: &str, pins: Vec<Value>) -> bool {
        let Some(key) = self.page_key(id).filter(|_| self.raw_browser(id).is_some()) else { return false };
        let pins = json!(pins).to_string();
        let mut sent = self.canvas_state.browsers.pins.borrow_mut();
        // A page that was never sent any has none.
        if sent.get(&key).map_or("[]", String::as_str) == pins { return false; }
        self.eval_browser_json(id, &format!("window.__canopy?.pins({pins})"), |_| {});
        sent.insert(key, pins);
        true
    }

    /// The button that shows or hides the comments on a page, while it has any.
    pub(super) fn page_comments_button(&self, id: &str, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        if self.canvas_state.annotations.get(id).is_some_and(|a| a.annotating()) || self.page_comments(id).is_empty() { return None; }
        let on = self.person.browser_show_comments;
        let label = if on { "Hide comments" } else { "Show comments" };
        Some(panel_button("browser-comments", "icons/message-square.svg", c(if on { "foreground" } else { "muted-foreground" }), c("hover"))
            .when(on, |d| d.bg(c("hover"))).aria_label(label).tooltip(strip_tooltip(label.into(), None))
            .on_click(cx.listener(move |this, _, window, cx| {
                match settings::set_setting("browser.show_comments", &json!(!on)) {
                    Ok(()) => this.person.browser_show_comments = !on,
                    Err(error) => this.toast(Toast { title: "The choice was not saved".into(), body: Some(error), level: Level::Error, action: None }, window, cx),
                }
                window.refresh();
                cx.notify();
            })))
    }

    fn annotation_capture_pending(&self, id: &str, session: &Rc<()>) -> bool {
        self.annotation_is(id, session)
            || self.canvas_state.annotation_starts.get(id).is_some_and(|s| Rc::ptr_eq(s, session))
    }

    fn annotation_is(&self, id: &str, session: &Rc<()>) -> bool {
        self.canvas_state.annotations.get(id).is_some_and(|a| Rc::ptr_eq(&a.session, session))
    }

    fn replace_annotation_still(&mut self, id: &str, result: Result<Capture, String>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(a) = self.canvas_state.annotations.get_mut(id) else { return };
        a.phase = Phase::Still;
        match result {
            Ok((still, size)) => {
                let old = std::mem::replace(&mut a.image, render_image(still.clone()));
                cx.defer(move |cx| cx.drop_image(old, None));
                (a.still, a.page_size) = (still, size);
                let mut moved = false;
                if let Some(pane) = self.canvas_state.doc.panes.iter().find(|p| p.id == id)
                    && let canvas::Kind::Browser { .. } = &pane.kind
                {
                    let url = pane.url().unwrap_or_default().to_owned();
                    moved = matches!(&a.host, Host::Browser { url: old, .. } if *old != url);
                    a.host = Host::Browser { url };
                }
                if moved {
                    self.annotation_error("The page changed while it was live: comments keep their places on the old page", window, cx);
                }
            }
            Err(error) => self.annotation_error(error, window, cx),
        }
        cx.notify();
    }

    fn annotation_query(&self, id: &str, script: String, window: &mut Window, cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Option<Value>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some(a) = self.canvas_state.annotations.get(id) else { return };
        let (id, session) = (id.to_owned(), a.session.clone());
        let (tx, rx) = async_channel::bounded(1);
        self.eval_browser_json(&id, &script, move |value| { let _ = tx.try_send(value); });
        cx.spawn_in(window, async move |this, cx| {
            let value = rx.recv().with_timeout(Duration::from_secs(2), cx.background_executor()).await.ok().and_then(Result::ok).flatten();
            let _ = this.update_in(cx, |this, window, cx| {
                if !this.annotation_is(&id, &session) { return; }
                if value.is_none() { this.annotation_error("The page did not answer", window, cx); }
                done(this, value, window, cx);
            });
        }).detach();
    }
}

#[cfg(target_os = "macos")]
const TOOLS: [(Tool, &str, &str, &str); 4] = [
    (Tool::Select, "select", "Comment on an element, or drag over an area", "icons/mouse-pointer-2.svg"),
    (Tool::Pen, "pen", "Draw", "icons/pencil.svg"),
    (Tool::Box, "box", "Draw a box", "icons/square.svg"),
    (Tool::Text, "text", "Add a label", "icons/type.svg"),
];

/// The selected tool supplies graphic choices only for properties it uses.
#[cfg(any(target_os = "macos", test))]
fn annotation_options(id: &str, tool: Tool, color: Color, width: f32) -> Vec<crate::menu::Item> {
    use crate::menu::{ChoicePreview, Item};

    let row = |label: &str, preview, checked| Item::new(label, "canvas.annotate_action", json!({"pane":id, "action":label}))
        .preview(preview).checked(checked);
    let mut rows = match tool {
        Tool::Select => return vec![],
        Tool::Pen | Tool::Box | Tool::Text => COLORS.iter()
            .map(|&(label, swatch)| row(label, ChoicePreview::Swatch(swatch), color == swatch))
            .collect::<Vec<_>>(),
    };
    if matches!(tool, Tool::Pen | Tool::Box) {
        rows.extend(STROKES.iter().map(|&(label, stroke)| row(label, ChoicePreview::Stroke(stroke), width == stroke)));
    }
    rows
}

#[cfg(target_os = "macos")]
impl Gesture {
    fn end(&self) -> Pos { *self.points.last().unwrap_or(&self.start) }

    fn mark(&self, tool: Tool, color: Color, width: f32) -> Option<Mark> {
        match tool {
            Tool::Pen => Some(Mark::Pen { points: self.points.clone(), color, width }),
            Tool::Box => {
                let rect = rectangle(self.start, self.end());
                (rect[2] > 0. && rect[3] > 0.).then_some(Mark::Box { rect, color, width })
            }
            Tool::Select | Tool::Text => None,
        }
    }
}

#[cfg(target_os = "macos")]
fn swatch([r, g, b, a]: Color) -> gpui::Rgba {
    gpui::Rgba { r: r as f32 / 255., g: g as f32 / 255., b: b as f32 / 255., a: a as f32 / 255. }
}

/// An icon-only bar button.
#[cfg(target_os = "macos")]
fn annotation_button(id: impl Into<ElementId>, icon: &'static str, label: &str, active: bool) -> Stateful<Div> {
    div().id(id).role(gpui::Role::Button).aria_label(label.to_owned()).size(px(24.)).flex_none()
        .flex().items_center().justify_center().rounded(px(ui::RADIUS_SM)).cursor_pointer()
        .hover(|d| d.bg(c("hover"))).when(active, |d| d.bg(c("hover")))
        .child(svg().path(icon).size(px(14.)).text_color(c("foreground")))
        .tooltip(strip_tooltip(label.to_owned(), None))
}

#[cfg(target_os = "macos")]
fn annotation_rect([x, y, w, h]: Rect) -> Div {
    div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h))
}

/// A numbered blue pin centred on (x, y) in body pixels.
#[cfg(target_os = "macos")]
fn pin(x: f32, y: f32, size: f32, number: usize) -> Div {
    annotation_rect([x - size / 2., y - size / 2., size, size]).flex().items_center().justify_center().rounded_full()
        .bg(swatch(PIN)).text_color(gpui::white()).text_size(px(11.)).child(number.to_string())
}

#[cfg(target_os = "macos")]
fn paint_mark(mark: &Mark, origin: Point<Pixels>, scale: f32, window: &mut Window) {
    let path = |points: &[Pos], mut path: gpui::PathBuilder, closed| {
        let mut points = points.iter().map(|&[x, y]| origin + point(px(x * scale), px(y * scale)));
        path.move_to(points.next()?);
        for p in points { path.line_to(p); }
        if closed { path.close(); }
        path.build().ok()
    };
    let stroke = |width| gpui::PathBuilder::stroke(px(width * scale));
    let (path, color) = match mark {
        Mark::Pen { points, color, width } if points.len() == 1 => {
            let [x, y] = points[0];
            let size = px(width * scale);
            let bounds = Bounds::new(origin + point(px(x * scale) - size / 2., px(y * scale) - size / 2.), gpui::size(size, size));
            window.paint_quad(gpui::quad(bounds, size / 2., swatch(*color), px(0.), gpui::transparent_black(), Default::default()));
            return;
        }
        Mark::Pen { points, color, width } => (path(points, stroke(*width), false), color),
        Mark::Box { rect, color, width } => (path(&outline(*rect), stroke(*width), true), color),
        Mark::Text { .. } => return,
    };
    if let Some(path) = path { window.paint_path(path, swatch(*color)); }
}

#[cfg(target_os = "macos")]
impl AppWindow {
    /// Draws the still over the host body, or the native content while Space is held.
    /// `[w, h]` is the body's screen size: a card's (`canophy::Layout::body`) or the pop-out window's.
    pub(super) fn annotate_body(&self, pane: &canvas::Pane, native: AnyElement, [w, h]: Pos, cx: &mut Context<Self>) -> AnyElement {
        let id = &pane.id;
        self.sync_page_pins(id, cx);
        let Some(a) = self.canvas_state.annotations.get(id).filter(|a| a.annotating()) else { return native };
        // The simulator still uses the same screen rectangle and bezel as the live phone.
        let sim = if matches!(a.host, Host::Sim) {
            self.canvas_state.sims.get(id).and_then(|view| view.live.clone()).and_then(|screen| {
                let fit = screen.read(cx).fit(super::sim::device_room([w, h], screen.read(cx).zoom()))?;
                Some((fit, screen))
            })
        } else {
            None
        };
        let sim_screen = sim.as_ref().map(|(fit, _)| fit.screen);
        let mark_key = format!("annotate-body:{id}");
        let bounds = self.bounds.clone();
        let target = id.clone();
        let mut root = div().id(SharedString::from(format!("annotate-{id}"))).relative().size_full()
            .track_focus(&a.focus)
            .child(canvas(move |b, window, _| {
                let b = if let Some([x, y, w, h]) = sim_screen {
                    Bounds::new(b.origin + point(px(x), px(y)), size(px(w), px(h)))
                } else {
                    b
                };
                bounds.borrow_mut().insert(mark_key, window.drawn_bounds(b));
            }, |_, _, _, _| {}).absolute().top_0().left_0().size_full())
            .on_scroll_wheel(cx.listener({
                let id = id.clone();
                move |this, e: &gpui::ScrollWheelEvent, window, cx| this.annotation_wheel(&id, e, window, cx)
            }))
            .capture_key_down(cx.listener(move |this, e: &KeyDownEvent, window, cx| {
                let mods = e.keystroke.modifiers;
                let comment_target = this.annotation_comment_target(&target);
                let drafting = this.canvas_state.annotations.get(&target).is_some_and(|a| matches!(a.phase, Phase::Composing(_)))
                    || comment_target.as_ref().is_some_and(|target| this.canvas_state.comment_drafts.contains_key(target));
                // The composer's own input handles undo, Cmd+Enter and Space while it is open.
                let result = if mods.platform && !mods.alt && !mods.control {
                    match e.keystroke.key.as_str() {
                        "z" if !drafting => this.annotation_action(&target, if mods.shift { "redo" } else { "undo" }, window, cx),
                        "enter" if !drafting => this.send_pane_comments(&target, window, cx),
                        _ => return,
                    }
                } else if mods.modified() {
                    return;
                } else {
                    match e.keystroke.key.as_str() {
                        "space" if !drafting => if e.is_held { Ok(()) } else { this.annotation_hold(&target, window, cx) },
                        // The main window catches Esc first (`annotation_escape`); this serves the pop-out.
                        "escape" => if comment_target.as_ref().is_some_and(|target| this.cancel_comment_draft(target, cx))
                            || this.annotation_cancel_draft(&target, window, cx) { Ok(()) } else { this.annotation_close(&target, window, cx) },
                        _ => return,
                    }
                };
                if let Err(error) = result { this.annotation_error(error, window, cx); }
                cx.stop_propagation();
            }));
        {
            let (move_id, up_id) = (id.clone(), id.clone());
            let this = cx.weak_entity();
            root = root.child(canvas(|_, _, _| {}, move |_, _, window, _| {
                let moving = this.clone();
                let move_id = move_id.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase != gpui::DispatchPhase::Capture || e.pressed_button != Some(MouseButton::Left) { return; }
                    let _ = moving.update(cx, |this, cx| this.annotation_gesture_move(&move_id, e.position, cx));
                });
                let up_id = up_id.clone();
                let releasing = this.clone();
                window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                    if phase != gpui::DispatchPhase::Capture || e.button != MouseButton::Left { return; }
                    let _ = releasing.update(cx, |this, cx| this.annotation_gesture_end(&up_id, e.position, window, cx));
                });
            }).absolute().top_0().left_0().size_full());
        }
        if a.shows_page() {
            root = root.child(native);
        } else {
            let (target, hovering, leaving) = (id.clone(), id.clone(), id.clone());
            let (still, scale, [ox, oy]) = if let Some((fit, _)) = &sim {
                let [x, y, w, h] = fit.screen;
                (annotation_rect([x, y, w, h]), fit.scale, [x, y])
            } else {
                let (scale, offset) = fit([0., 0., w, h], a.page_size);
                (div().absolute().top_0().left_0().size_full().bg(c("canvas"))
                    .child(img(a.image.clone()).size_full().object_fit(gpui::ObjectFit::Contain)), scale, offset)
            };
            root = root.child(still.id("annotation-still")
                .cursor(if a.tool == Tool::Select { CursorStyle::PointingHand } else { CursorStyle::Crosshair })
                .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, window, cx| this.annotation_hover(&hovering, e.position, window, cx)))
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    if *over { return; }
                    if let Some(a) = this.canvas_state.annotations.get_mut(&leaving) {
                        a.probe.leave();
                        if a.hover.take().is_some() { cx.notify(); }
                    }
                }))
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    let body = this.bounds.borrow().get(&format!("annotate-body:{target}")).copied();
                    if let Some(a) = this.canvas_state.annotations.get_mut(&target)
                        && a.annotating() && matches!(a.phase, Phase::Still)
                        && let Some((start, _)) = annotation_point(body, a.page_size, e.position, false)
                    {
                        a.focus.focus(window, cx);
                        a.drag = Some(Gesture { start, points: vec![start] });
                        cx.notify();
                    }
                    cx.stop_propagation();
                })));
            let screen = |[x, y]: Pos| [ox + x * scale, oy + y * scale];
            let box_at = |[x, y, w, h]: Rect| {
                let [x, y] = screen([x, y]);
                annotation_rect([x, y, w * scale, h * scale])
            };
            let mut marks = Vec::new();
            let mut labels = Vec::new();
            let mut pins = 0;
            let mut cards = Vec::new();
            for item in a.items() {
                match item {
                    // In page pixels: the marks layer starts at the page's (or the device screen's) corner.
                    Item::Mark(Mark::Text { at, text, color }) => labels.push(div().absolute().left(px((at[0] - a.scroll[0]) * scale)).top(px((at[1] - a.scroll[1]) * scale))
                        .text_size(px((14. * scale).max(9.))).text_color(swatch(*color)).child(text.clone())),
                    Item::Mark(mark) => marks.push(mark.moved(a.scroll.map(|n| -n))),
                    Item::Comment(index, comment) => {
                        pins += 1;
                        let rects = a.anchor_rects(&comment.anchor);
                        if matches!(comment.anchor, Anchor::Text { .. } | Anchor::Area(..)) {
                            for &r in &rects { root = root.child(box_at(r).bg(gpui::rgba(0x2563eb38))); }
                        }
                        let Some(&rect) = rects.first() else { continue };
                        let [x, y] = screen(a.pin_position(rect));
                        let size = (20. * scale).max(16.);
                        let edit = id.clone();
                        let delete = id.clone();
                        let on_left = x > w / 2.;
                        let edge_to_pin = if on_left { w - x } else { x };
                        let inset = edge_to_pin + size / 2. + 4.;
                        let card = div().id(("annotation-card", index)).flex().items_center().min_w_0().max_w(wpx(240.))
                            .pl(wpx(6.)).gap(wpx(2.)).rounded(wpx(ui::RADIUS_SM)).bg(c("popover"))
                            .border_1().border_color(c("border")).text_size(wpx(12.)).text_color(c("foreground"))
                            .occlude().cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener({
                                let edit = edit.clone();
                                move |this, _, window, cx| this.annotation_edit(&edit, index, window, cx)
                            }))
                            .child(div().min_w_0().truncate().child(comment.text.replace('\n', " ")))
                            .child(annotation_button("delete", "icons/x.svg", "Delete comment", false)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.run("canvas.annotate_delete", json!({"pane": delete, "index": index}), window, cx);
                                })));
                        cards.push(pin(x, y, size, pins)
                            .id(("annotation-pin", index)).role(gpui::Role::Button).aria_label(format!("Comment {pins}")).cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, window, cx| this.annotation_edit(&edit, index, window, cx)))
                            .into_any_element());
                        cards.push(div().absolute().top(px((y - 12.).clamp(0., (h - 26.).max(0.))))
                            .w(px((w - inset).max(0.))).flex()
                            .when(on_left, |d| d.right(px(inset)).justify_end())
                            .when(!on_left, |d| d.left(px(inset)))
                            .child(card).into_any_element());
                    }
                }
            }
            if let Some(mark) = a.drag.as_ref().and_then(|drag| drag.mark(a.tool, a.color, a.width)) { marks.push(mark); }
            // Marks stay on the surface: clipped to the page, and on a simulator drawn inside the
            // device's screen under its bezel, whose own mask rounds them to the display.
            let layer = div().absolute().top_0().left_0().size_full().overflow_hidden()
                .child(canvas(|_, _, _| {}, move |b, _, window, _| {
                    for mark in &marks { paint_mark(mark, b.origin, scale, window); }
                }).absolute().top_0().left_0().size_full())
                .children(labels);
            root = match &sim {
                Some((fit, screen)) => root.child(screen.read(cx).frozen_frame(*fit, a.image.clone(), layer.into_any_element())),
                None => root.child(div().absolute().left(px(ox)).top(px(oy)).w(px(a.page_size[0] * scale)).h(px(a.page_size[1] * scale))
                    .child(layer)),
            };
            if a.tool == Tool::Select {
                if let Some(drag) = &a.drag {
                    let area = rectangle(drag.start, drag.end());
                    if area[2] > 0. && area[3] > 0. {
                        root = root.child(box_at(area).border_1().border_color(swatch(PIN)).bg(gpui::rgba(0x2563eb26)));
                    }
                } else if matches!(a.phase, Phase::Still) && let Some((rect, label)) = &a.hover {
                    // The element the next click picks, with its short name above the box.
                    let [x, y] = screen([rect[0], rect[1]]);
                    root = root.child(box_at(*rect).border_1().border_color(swatch(PIN)).bg(gpui::rgba(0x2563eb1f)))
                        .child(div().absolute().left(px(x)).top(px(if y >= 18. { y - 18. } else { y + 2. })).h(px(16.)).px(px(5.))
                            .flex().items_center().rounded(px(ui::RADIUS_SM)).bg(swatch(PIN)).text_color(gpui::white())
                            .text_size(px(10.)).child(label.clone()));
                }
            }
            root = root.children(cards);
            if let Some(target) = self.annotation_card_target(id) {
                let mut comments = self.canvas_state.comment_sets.get(&target).map(|set| set.comments.clone()).unwrap_or_default();
                if let Some((draft_id, anchor)) = self.canvas_state.comment_drafts.get(&target) {
                    comments.push(crate::comments::Comment { id: draft_id.clone(), anchor: anchor.clone(), text: String::new(), created: 0, on: None });
                }
                let cards = self.comment_cards(&target, cx);
                let writing = self.canvas_state.comment_drafts.get(&target).map(|(id, _)| id);
                for (index, (comment, card)) in comments.iter().zip(cards).enumerate() {
                    let Some(rect) = a.place(comment) else {
                        // Never lose sight of a comment being written.
                        if writing == Some(&comment.id) { root = root.child(div().absolute().left(px(8.)).top(px(8.)).max_w(px(248.)).child(card)); }
                        continue;
                    };
                    let [x, y] = screen(a.pin_position(rect));
                    if matches!(comment.anchor, crate::comments::Anchor::Region { .. }) {
                        root = root.child(box_at(rect).border_1().border_color(swatch(PIN)).bg(gpui::rgba(0x2563eb1f)));
                    }
                    // In the lower half a card stands on its pin, so it grows into the pane.
                    let below = y < h / 2.;
                    root = root.child(pin(x, y, (20. * scale).max(16.), index + 1))
                        .child(div().absolute().left(px((x + 12.).clamp(0., (w - 260.).max(0.)))).max_w(px(248.))
                            .map(|d| if below { d.top(px((y + 12.).max(0.))) } else { d.bottom(px((h - y + 12.).max(0.))) }).child(card));
                }
            }
            if let Phase::Composing(draft) = &a.phase {
                let mut at = screen(draft.at);
                if let DraftKind::Comment { anchor } = &draft.kind {
                    let rects = a.anchor_rects(anchor);
                    for rect in rects.iter().copied().filter(|r| r[2] > 0. && r[3] > 0.) {
                        root = root.child(box_at(rect).border_1().border_color(swatch(PIN)).bg(gpui::rgba(0x2563eb38)));
                    }
                    // A new comment drops its numbered pin as soon as the element is picked.
                    if draft.editing.is_none() && let Some(&rect) = rects.first() {
                        at = screen(a.pin_position(rect));
                        root = root.child(pin(at[0], at[1], (20. * scale).max(16.), pins + 1));
                    }
                }
                let reference = match (&a.host, &draft.kind) {
                    (Host::Browser { url, .. }, DraftKind::Comment { anchor: Anchor::Element(el) }) => Some(element_reference(el, url)),
                    (Host::Sim, DraftKind::Label { .. } | DraftKind::Comment { .. })
                    | (Host::Browser { .. }, DraftKind::Label { .. } | DraftKind::Comment {
                        anchor: Anchor::Area(..) | Anchor::Text { .. },
                    }) => None,
                };
                root = root.child(self.annotation_composer(id, draft, reference, at, [w, h], cx));
            }
        }
        // The bar stays inside the pane, over its bottom edge, wherever the pane is drawn.
        root = root.child(div().absolute().bottom(px(12.)).left_0().w_full().px(px(8.)).flex().justify_center()
            .child(self.annotation_controls(id, w, cx)));
        root.into_any_element()
    }

    fn annotation_controls(&self, id: &str, width: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let a = &self.canvas_state.annotations[id];
        div().id(SharedString::from(format!("annotation-controls-{id}")))
            .flex().flex_col().items_center().rounded(px(ui::RADIUS)).bg(c("popover")).occlude()
            .child(self.annotation_bar(id, a, cx))
            .when(a.hint, |d| d.child(Self::annotation_hint(a, width)))
            .when(a.shows_page() && matches!(a.host, Host::Browser { .. }), |d| {
                let (bounds, cover) = (self.bounds.clone(), format!("cover:annotate:{id}"));
                d.child(canvas(move |b, _, _| { bounds.borrow_mut().insert(cover, b); }, |_, _, _, _| {}).absolute().top_0().left_0().size_full())
            })
    }

    /// Swaps the component file the page reported (a dev-server URL or a bare name) for its path on
    /// disk when it can be found: under the folders of agents wired to the pane, the pane's space,
    /// then every space. Otherwise the page's own value stays.
    fn resolve_component_file(&self, id: &str, mut anchor: Anchor) -> Anchor {
        if let Anchor::Element(el) = &mut anchor && let Some(file) = el["file"].as_str().filter(|f| !f.is_empty()) {
            let wires = crate::wire::all(&self.canvas_state.doc, |k| self.live.get(k).and_then(|r| r["parent"].as_str()).map(str::to_owned));
            let mut roots: Vec<PathBuf> = crate::wire::neighbors(&wires, id).iter().filter_map(|t| self.cwds.get(t)).map(PathBuf::from).collect();
            let space = self.canvas_state.doc.panes.iter().find(|p| p.id == id).and_then(|p| p.space.as_deref()).and_then(|s| self.model.space(s));
            roots.extend(space.map(|s| PathBuf::from(&s.folder)));
            roots.extend(self.model.spaces.iter().map(|s| PathBuf::from(&s.folder)));
            if let Some(path) = super::browser::resolve_source(file, &roots) { el["file"] = json!(path); }
        }
        anchor
    }

    /// The pointer moved over the still with Select on: asks the page which element is there and
    /// shows its box. One query at a time; a move that arrives meanwhile waits behind it.
    fn annotation_hover(&mut self, id: &str, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let body = self.bounds.borrow().get(&format!("annotate-body:{id}")).copied();
        let Some(a) = self.canvas_state.annotations.get_mut(id) else { return };
        if !a.annotating() || !matches!(a.phase, Phase::Still) || !matches!(a.host, Host::Browser { .. })
            || a.tool != Tool::Select || a.drag.is_some() { return; }
        let Some((point, _)) = annotation_point(body, a.page_size, at, false) else {
            a.probe.leave();
            if a.hover.take().is_some() { cx.notify(); }
            return;
        };
        if a.probe.request(point) { self.annotation_probe(id, point, window, cx); }
    }

    fn annotation_probe(&mut self, id: &str, [x, y]: Pos, window: &mut Window, cx: &mut Context<Self>) {
        let Some(a) = self.canvas_state.annotations.get(id) else { return };
        let (id, session) = (id.to_owned(), a.session.clone());
        let (tx, rx) = async_channel::bounded(1);
        self.eval_browser_json(&id, &format!("return window.__canopy.hit({x},{y})"), move |value| { let _ = tx.try_send(value); });
        cx.spawn_in(window, async move |this, cx| {
            let value = rx.recv().with_timeout(Duration::from_secs(2), cx.background_executor()).await.ok().and_then(Result::ok).flatten();
            let _ = this.update_in(cx, |this, window, cx| {
                if !this.annotation_is(&id, &session) { return; }
                let a = this.canvas_state.annotations.get_mut(&id).unwrap();
                match std::mem::replace(&mut a.probe, Probe::Idle) {
                    Probe::Idle | Probe::Away => {}
                    Probe::Asking => {
                        a.hover = value.and_then(|v| Some((numbers::<4>(&v["rect"])?, page_string(&v["label"], 60))));
                        cx.notify();
                    }
                    Probe::Queued(point) => {
                        a.probe = Probe::Asking;
                        this.annotation_probe(&id, point, window, cx);
                    }
                }
            });
        }).detach();
    }

    fn annotation_gesture_move(&mut self, id: &str, at: Point<Pixels>, cx: &mut Context<Self>) {
        let body = self.bounds.borrow().get(&format!("annotate-body:{id}")).copied();
        let Some(a) = self.canvas_state.annotations.get_mut(id) else { return };
        if let Some(drag) = &mut a.drag
            && let Some((p, _)) = annotation_point(body, a.page_size, at, true)
            && drag.end() != p
        {
            if a.tool != Tool::Pen { drag.points.truncate(1); }
            drag.points.push(p);
        } else { return; }
        cx.stop_propagation();
        cx.notify();
    }

    fn annotation_gesture_end(&mut self, id: &str, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let body = self.bounds.borrow().get(&format!("annotate-body:{id}")).copied();
        let Some(a) = self.canvas_state.annotations.get_mut(id) else { return };
        let Some(mut drag) = a.drag.take() else { return };
        cx.stop_propagation();
        cx.notify();
        let Some((end, scale)) = annotation_point(body, a.page_size, at, true) else { return };
        if drag.end() != end { drag.points.push(end); }
        let dragged = (end[0] - drag.start[0]).hypot(end[1] - drag.start[1]) * scale > 4.;
        let browser = matches!(a.host, Host::Browser { .. });
        let area = rectangle(drag.start, end);
        match a.tool {
            Tool::Text => {
                let color = a.color;
                self.annotation_draft(id, drag.start, DraftKind::Label { color }, None, "", window, cx);
            }
            Tool::Pen | Tool::Box => {
                if let Some(mark) = drag.mark(a.tool, a.color, a.width) { a.push(Action::Mark(mark.moved(a.scroll))); }
            }
            Tool::Select if browser => {
                a.phase = Phase::Refreshing;
                a.probe.leave();
                a.hover = None;
                let [x, y] = drag.start;
                let [ex, ey] = end;
                let query = if dragged {
                    format!("return (window.__canopy.isText({x},{y}) ? window.__canopy.textAt({x},{y},{ex},{ey}) : null) ?? {{ within: window.__canopy.within({}) }}",
                        area.map(|n| n.to_string()).join(","))
                } else {
                    format!("return await window.__canopy.at({x},{y})")
                };
                let id = id.to_owned();
                self.annotation_query(&id.clone(), query, window, cx, move |this, value, window, cx| {
                    this.canvas_state.annotations.get_mut(&id).unwrap().phase = Phase::Still;
                    let Some(value) = value else { return cx.notify() };
                    let anchor = if dragged { Some(tidy_text(&value).unwrap_or_else(|| Anchor::Area(area, tidy_within(&value)))) } else { tidy_element(&value).map(|a| this.resolve_component_file(&id, a)) };
                    if let Some(anchor) = anchor {
                        this.annotation_draft(&id, end, DraftKind::Comment { anchor }, None, "", window, cx);
                    } else {
                        this.annotation_error("No page element at this point", window, cx);
                    }
                    cx.notify();
                });
            }
            // The simulator has no Select tool (`Host::takes_comments`).
            Tool::Select => {}
        }
    }

    /// Drops one typed comment of the annotation open on `id`; undo brings it back.
    pub(super) fn delete_annotation_comment(&mut self, id: &str, index: usize) -> Result<(), String> {
        let a = self.canvas_state.annotations.get_mut(id).ok_or_else(|| format!("pane {id} is not being annotated"))?;
        if !a.annotating() || !matches!(a.phase, Phase::Still) { return Err("the annotation is not on a still page".into()); }
        if !a.items().iter().any(|item| matches!(item, Item::Comment(i, _) if *i == index)) { return Err(format!("there is no comment {index}")); }
        a.push(Action::Edit { original: index, comment: None });
        Ok(())
    }

    fn annotation_edit(&mut self, id: &str, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(a) = self.canvas_state.annotations.get(id) else { return };
        if !a.annotating() || !matches!(a.phase, Phase::Still) { return; }
        let Some(comment) = a.items().into_iter().find_map(|item| match item {
            Item::Comment(i, comment) if i == index => Some(comment.clone()),
            Item::Comment(..) | Item::Mark(_) => None,
        }) else { return };
        let Some(&rect) = a.anchor_rects(&comment.anchor).first() else { return };
        let at = a.pin_position(rect);
        let Comment { anchor, text } = comment;
        self.annotation_draft(id, at, DraftKind::Comment { anchor }, Some(index), &text, window, cx);
    }

    fn annotation_draft(&mut self, id: &str, at: Pos, kind: DraftKind, editing: Option<usize>, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        let kind = match kind {
            DraftKind::Comment { anchor } => {
                if let Some(target) = self.annotation_comment_target(id) {
                    let anchor = Self::typed_annotation_anchor(anchor)
                        .moved(self.canvas_state.annotations.get(id).map_or([0.; 2], |a| a.scroll));
                let point = window.mouse_position();
                if let Err(error) = self.add_comment_draft(
                    target,
                    anchor,
                    value.to_owned(),
                    [f32::from(point.x), f32::from(point.y)],
                    window,
                    cx,
                ) {
                    self.annotation_error(error, window, cx);
                }
                }
                let _ = (at, editing);
                return;
            }
            kind @ DraftKind::Label { .. } => kind,
        };
        let DraftKind::Label { color } = kind else { unreachable!() };
        let Some(a) = self.canvas_state.annotations.get_mut(id) else { return };
        let placeholder = "Type a label";
        let input = cx.new(|cx| {
            // Enter submits; Shift+Enter adds a line, and the pill grows up to four.
            let mut input = gpui_base::input::TextareaState::new(window, cx).auto_grow(1, 4).submit_on_enter(true).placeholder(placeholder);
            input.set_value(value.to_owned(), window, cx);
            input.focus(window, cx);
            input
        });
        let target = id.to_owned();
        let enter = cx.subscribe_in(&input, window, move |this, _, event, window, cx| {
            if let gpui_base::input::InputEvent::PressEnter { secondary, shift: false } = event {
                this.annotation_commit(&target, *secondary, window, cx);
            }
        });
        a.hover = None;
        a.phase = Phase::Composing(Draft { at, editing, kind: DraftKind::Label { color }, input, _enter: enter });
        cx.notify();
    }

    /// Esc in the composer drops the draft and keeps the annotation. Returns whether there was one.
    fn annotation_cancel_draft(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(a) = self.canvas_state.annotations.get_mut(id) else { return false };
        if !matches!(a.phase, Phase::Composing(_)) { return false; }
        a.phase = Phase::Still;
        a.focus.focus(window, cx);
        cx.notify();
        true
    }

    /// Enter in the composer (Add) or Cmd+Enter (Send): saves the draft, then optionally sends the queue.
    /// Saving an existing comment with no text deletes it; Send with no text just sends what is queued.
    fn annotation_commit(&mut self, id: &str, send: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(a) = self.canvas_state.annotations.get_mut(id) else { return };
        let Phase::Composing(draft) = &a.phase else { return };
        let text: String = draft.input.read(cx).value().trim().chars().filter(|c| *c == '\n' || !c.is_control()).collect();
        if text.is_empty() && draft.editing.is_none() {
            if !(send && !a.items().is_empty()) {
                return self.annotation_error("Enter some text first", window, cx);
            }
            a.phase = Phase::Still;
        } else {
            let Phase::Composing(draft) = std::mem::replace(&mut a.phase, Phase::Still) else { unreachable!() };
            let action = match (draft.kind, draft.editing) {
                (DraftKind::Label { color }, None | Some(_)) => Action::Mark(Mark::Text { at: draft.at, text, color }.moved(a.scroll)),
                (DraftKind::Comment { anchor }, Some(original)) => Action::Edit { original, comment: (!text.is_empty()).then_some(Comment { anchor, text }) },
                (DraftKind::Comment { anchor }, None) => Action::Comment(Comment { anchor, text }),
            };
            a.push(action);
        }
        a.focus.focus(window, cx);
        cx.notify();
        if send && let Err(error) = self.send_pane_comments(id, window, cx) { self.annotation_error(error, window, cx); }
    }

    /// Inline actions add a draft to the undo history, send the batch, or copy its element reference.
    fn annotation_composer(&self, id: &str, draft: &Draft, reference: Option<String>, [x, y]: Pos, [w, h]: Pos, cx: &mut Context<Self>) -> Stateful<Div> {
        let width = w.min(274.);
        let top = (y + 14.).clamp(0., (h - 118.).max(0.));
        let (add, copy) = (id.to_owned(), id.to_owned());
        div().id("annotation-composer").absolute()
            .left(px((x + 12.).clamp(0., (w - width).max(0.)))).top(px(top)).w(px(width))
            .flex().flex_col().gap(px(4.)).p(px(4.)).occlude()
            .bg(c("popover")).border_1().border_color(c("ring")).rounded(px(ui::RADIUS)).shadow_md()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().px(px(6.)).py(px(2.)).text_size(px(13.)).text_color(c("foreground"))
                .child(gpui_base::Textarea::new(&draft.input)))
            .child(div().flex().flex_wrap().justify_end().gap(px(2.))
                .children(reference.map(|reference| annotation_text_button("Copy reference", None).cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(reference.clone()));
                        this.toast(Toast { title: "Element reference copied".into(), body: None, level: Level::Success,
                            action: Some(("pane.focus".into(), json!({"pane": copy}))) }, window, cx);
                    }))))
                .child(annotation_text_button("Add", None).cursor_pointer().tooltip(strip_tooltip("Add (Enter)".into(), None))
                    .on_click(cx.listener(move |this, _, window, cx| this.annotation_commit(&add, false, window, cx))))
                .children(self.annotation_send_button(id, "Send", cx)))
    }
}

/// `primary` is the (background, label) of a Send button; None draws a plain text button.
pub(super) fn annotation_text_button(label: impl Into<SharedString>, primary: Option<(Hsla, Hsla)>) -> Stateful<Div> {
    let label = label.into();
    div().id(label.clone()).role(gpui::Role::Button).aria_label(label.clone())
        .flex().items_center().flex_none().h(wpx(24.)).px(wpx(6.)).rounded(wpx(ui::RADIUS_SM))
        .text_size(wpx(12.)).child(label)
        .map(|button| match primary {
            Some((bg, text)) => button.bg(bg).text_color(text).hover(|d| d.opacity(0.85)),
            None => button.text_color(c("foreground")).hover(|d| d.bg(c("hover"))),
        })
}

#[cfg(target_os = "macos")]
fn annotation_point(body: Option<Bounds<Pixels>>, page: Pos, at: Point<Pixels>, clamp: bool) -> Option<(Pos, f32)> {
    let body = body?;
    let rect = [body.origin.x.into(), body.origin.y.into(), body.size.width.into(), body.size.height.into()];
    let (scale, [ox, oy]) = fit(rect, page);
    if scale <= 0. { return None; }
    let [x, y] = [(f32::from(at.x) - ox) / scale, (f32::from(at.y) - oy) / scale];
    if clamp { return Some(([x.clamp(0., page[0]), y.clamp(0., page[1])], scale)); }
    ((0. ..page[0]).contains(&x) && (0. ..page[1]).contains(&y)).then_some(([x, y], scale))
}

#[cfg(target_os = "macos")]
impl AppWindow {
    fn annotation_action(&mut self, id: &str, action: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let Some(a) = self.canvas_state.annotations.get_mut(id) else { return Ok(()) };
        match action {
            "close" => return self.annotation_close(id, window, cx),
            "send" => return self.send_pane_comments(id, window, cx),
            _ if !a.annotating() || !matches!(a.phase, Phase::Still) => return Ok(()),
            "undo" => a.undo(),
            "redo" => a.redo(),
            action => {
                if let Some((_, color)) = COLORS.iter().find(|(name, _)| name.eq_ignore_ascii_case(action)) {
                    a.color = *color;
                } else if let Some((_, width)) = STROKES.iter().find(|(name, _)| name.eq_ignore_ascii_case(action)) {
                    a.width = *width;
                } else if let Some((tool, ..)) = TOOLS.iter().find(|(_, token, _, _)| *token == action) {
                    if *tool == Tool::Select && !a.host.takes_comments() { return Err("Simulator annotations take marks only".into()); }
                    a.tool = *tool;
                    a.probe.leave();
                    a.hover = None;
                } else {
                    return Err("Unknown annotation action".into());
                }
            }
        }
        a.focus.focus(window, cx);
        cx.notify();
        Ok(())
    }

    /// `canvas.browser_pick`: start annotating, or switch the running annotation to Select.
    pub(super) fn annotation_pick(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        if let Some(a) = self.canvas_state.annotations.get_mut(id).filter(|a| a.annotating()) {
            a.tool = Tool::Select;
            cx.notify();
            Ok(())
        } else {
            self.annotate_toggle(id, window, cx)
        }
    }

    /// A click handler that runs a bar action in the annotation of `id`.
    fn annotation_click(&self, id: &str, action: impl Into<String>, cx: &mut Context<Self>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let (pane, action) = (id.to_owned(), action.into());
        cx.listener(move |this, _, window, cx| {
            if let Err(error) = this.annotation_action(&pane, &action, window, cx) { this.annotation_error(error, window, cx); }
        })
    }

    fn send_state(&self, id: &str, _cx: &App) -> SendState {
        let Some(a) = self.canvas_state.annotations.get(id) else { return SendState::Hidden };
        a.send_state(|| self.annotation_target(id).ok())
    }

    fn annotation_send_button(&self, id: &str, label: impl Into<SharedString>, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let button = match self.send_state(id, cx) {
            SendState::Hidden => return None,
            SendState::Disabled(reason) => annotation_text_button(label, None).opacity(0.45)
                .aria_description(reason).tooltip(strip_tooltip(reason.into(), None)),
            SendState::Ready(addr) => annotation_text_button(label, Some(self.annotation_send_colors(&addr))).cursor_pointer()
                .on_click(self.annotation_click(id, "send", cx)),
        };
        Some(button.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()))
    }

    /// Who gets the page's comments and Send all, while its comments show.
    pub(super) fn page_comments_send(&self, id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let target = self.annotation_comment_target(id)?;
        let any = self.canvas_state.comment_sets.get(&target).is_some_and(|set| !set.comments.is_empty());
        // Comments with no place on the page have no button that hides them.
        let shown = self.person.browser_show_comments || self.page_comments(id).is_empty();
        if any && shown { self.kept_annotation_send(id, cx) } else { None }
    }

    pub(super) fn kept_annotation_send(&self, id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.canvas_state.annotations.get(id).is_some_and(|a| a.annotating()) { return None; }
        let target = self.annotation_comment_target(id)?;
        self.comment_header(&target, cx)
    }

    fn annotation_bar(&self, id: &str, a: &Annotate, cx: &mut Context<Self>) -> Stateful<Div> {
        let gap = || div().w(px(1.)).h(px(16.)).flex_none().bg(c("border"));
        let mut bar = super::helper_bar::bar_shell(1.).id("annotation-bar").relative().items_center().flex_nowrap().occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        for (tool, action, label, icon) in TOOLS.into_iter().filter(|t| t.0 != Tool::Select || a.host.takes_comments()) {
            let active = a.tool == tool;
            let mut button = annotation_button(action, icon, label, active);
            if tool == Tool::Select {
                button = button.on_click(self.annotation_click(id, action, cx));
            } else {
                let pane = id.to_owned();
                button = button
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        if this.canvas_state.annotations.get(&pane).is_some_and(|a| a.tool == tool) {
                            this.open_annotation_options(&pane, tool, event.position(), window, cx);
                        } else if let Err(error) = this.annotation_action(&pane, action, window, cx) {
                            this.annotation_error(error, window, cx);
                        }
                    }));
                let pane = id.to_owned();
                button = button.on_aux_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    if let Err(error) = this.annotation_action(&pane, action, window, cx) {
                        this.annotation_error(error, window, cx);
                        return;
                    }
                    this.open_annotation_options(&pane, tool, event.position(), window, cx);
                    cx.stop_propagation();
                }));
            }
            bar = bar.child(button);
        }
        bar = bar.child(gap());
        if let Some(target) = self.annotation_comment_target(id)
            && let Some(header) = self.comment_header(&target, cx)
        {
            bar = bar.child(header);
        }
        bar = bar.child(annotation_button("close", "icons/x.svg", "Stop annotating (Esc). Comments stay on the page", false).on_click(self.annotation_click(id, "close", cx)));
        bar
    }

    fn open_annotation_options(&mut self, id: &str, tool: Tool, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(a) = self.canvas_state.annotations.get(id)
            .filter(|a| a.tool == tool && matches!(a.phase, Phase::Still)) else { return; };
        let rows = annotation_options(id, tool, a.color, a.width);
        if !rows.is_empty() {
            self.show_browser_menu_at(id, self.browser_menu_host(id, window), rows, at, window, cx);
        }
    }

    /// What the pointer, the wheel and Space do here, under the tools for `HINT_TIME`.
    fn annotation_hint(a: &Annotate, width: f32) -> Div {
        let text = if a.host.takes_comments() {
            "Click or drag to comment \u{b7} Scroll to move \u{b7} Hold Space to use the page"
        } else {
            "Draw or label, then Send \u{b7} Hold Space to use the simulator"
        };
        div().max_w(px((width - 16.).max(1.))).px(px(8.)).pb(px(3.)).text_size(px(10.)).line_height(px(13.)).text_color(c("muted-foreground")).truncate().child(text)
    }

    pub(in crate::window) fn annotation_escape(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if key.key != "escape" || key.modifiers.modified() || self.overlays.iter().any(|o| o.kind.modal_keys()) { return false; }
        let Some(id) = self.canvas_state.annotations.iter()
            .find(|(_, a)| a.annotating() && a.focus.contains_focused(window, cx)).map(|(id, _)| id.clone()) else { return false };
        if self.annotation_comment_target(&id).as_ref().is_some_and(|target| self.cancel_comment_draft(target, cx)) { return true; }
        if self.annotation_cancel_draft(&id, window, cx) { return true; }
        if let Err(error) = self.annotation_close(&id, window, cx) { self.annotation_error(error, window, cx); }
        true
    }

    pub(in crate::window) fn annotation_focus(&self, cx: &App) -> Option<FocusHandle> {
        let id = self.canvas_state.selected.last()?;
        let a = self.canvas_state.annotations.get(id)?;
        // A popped page's annotation takes the keyboard in its own window.
        if self.browser_popped(id) { return None; }
        if !a.annotating() || !self.annotation_pane_visible(id) { return None; }
        match &a.phase {
            Phase::Live | Phase::Capturing => None,
            Phase::Refreshing | Phase::Still => Some(a.focus.clone()),
            Phase::Composing(draft) => Some(draft.input.read(cx).focus_handle(cx)),
        }
    }

    /// Whether the main window can give the annotation focus or show its live page again.
    fn annotation_pane_visible(&self, id: &str) -> bool {
        self.canvas_state.doc.panes.iter().any(|p| p.id == id && self.canvas_state.shows_pane(p))
    }

    /// Running agents an annotation of pane `id` can go to: wired ones first, then the pane's space.
    fn annotation_agents(&self, id: &str) -> Vec<(String, bool, Value)> {
        let home = self.canvas_state.doc.panes.iter().find(|p| p.id == id).and_then(|p| p.space.as_deref());
        self.ranked_agents(Some(id), home)
    }

    /// Send uses the target agent's color when available.
    fn annotation_send_colors(&self, addr: &str) -> (Hsla, Hsla) {
        let hue = self.canvas_state.doc.effective_color(addr);
        let Some(hue) = hue else { return (c("foreground"), c("background")) };
        let bg = c(&hue.tint_token());
        let rgba: Rgba = bg.into();
        let to_u8 = |v: f32| (v * 255.).round() as u8;
        let ink = crate::vt::readable(crate::vt::Rgb(255, 255, 255), crate::vt::Rgb(to_u8(rgba.r), to_u8(rgba.g), to_u8(rgba.b)), 4.5);
        (bg, Rgba { r: f32::from(ink.0) / 255., g: f32::from(ink.1) / 255., b: f32::from(ink.2) / 255., a: 1. }.into())
    }

    /// Where Send goes: the sole wired agent, else the one picked in the bar's Choose agent menu.
    fn annotation_target(&self, id: &str) -> Result<String, String> {
        let agents = self.annotation_agents(id);
        let chosen = self.annotation_comment_target(id).and_then(|target| self.canvas_state.comment_ui.get(&target))
            .and_then(|state| state.target.as_deref());
        annotation_recipient(&agents, chosen).map(str::to_owned).map_err(str::to_owned)
    }

}

#[cfg(any(target_os = "macos", test))]
fn annotation_recipient<'a>(agents: &'a [(String, bool, Value)], chosen: Option<&str>) -> Result<&'a str, &'static str> {
    let mut wired = agents.iter().filter(|agent| agent.1);
    if let (Some((addr, ..)), None) = (wired.next(), wired.next()) { return Ok(addr); }
    agents.iter().find(|agent| chosen == Some(agent.0.as_str())).map(|agent| agent.0.as_str())
        .ok_or(if agents.is_empty() { "No agent is running to send this to" } else { "Choose an agent next to Annotate first" })
}

#[cfg(target_os = "macos")]
impl AppWindow {
    fn send_pane_comments(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let target = self.annotation_comment_target(id).ok_or("This pane has no comment target")?;
        self.send_comments(&target, None, None, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Anchor, Annotate, COLORS, Comment, Host, Item, Mark, Mode, Phase, Probe, SendState, STROKES, Tool, annotation_recipient, burn, fit};
    use gpui::{RenderImage, TestAppContext};
    use serde_json::json;

    #[test]
    fn each_annotation_tool_offers_only_its_visual_options() {
        use crate::menu::ChoicePreview;
        let rows = super::annotation_options("p3", Tool::Pen, COLORS[0].1, STROKES[2].1);
        assert_eq!(rows.len(), COLORS.len() + STROKES.len());
        assert_eq!(rows[0].preview, Some(ChoicePreview::Swatch(COLORS[0].1)));
        assert_eq!(rows.last().unwrap().preview, Some(ChoicePreview::Stroke(STROKES[2].1)));
        assert!(rows.last().unwrap().checked);
        assert_eq!(crate::menu::preview_width(&rows), Some(84.));
        let text = super::annotation_options("p3", Tool::Text, COLORS[0].1, STROKES[2].1);
        assert!(text.iter().all(|row| matches!(row.preview, Some(ChoicePreview::Swatch(_)))));
        assert!(super::annotation_options("p3", Tool::Select, COLORS[0].1, STROKES[2].1).is_empty());
    }

    #[test]
    fn copied_element_reference_names_original_page_and_source() {
        let el = json!({"url": "http://localhost:3000/old", "file": "/work/src/App.tsx", "line": 42});
        assert_eq!(super::element_reference(&el, "http://localhost:3000/new"), "@http://localhost:3000/old /work/src/App.tsx:42");
        let el = json!({"url": "", "file": "", "selector": "main > button"});
        assert_eq!(super::element_reference(&el, "https://example.com/"), "@https://example.com/ main > button");
    }

    use std::{collections::HashMap, rc::Rc, sync::Arc};

    fn example(host: Host, cx: &TestAppContext) -> Annotate {
        let still = image::RgbaImage::from_pixel(20, 20, image::Rgba([255; 4]));
        let image = Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(still.clone())]));
        Annotate {
            host, still, image, page_size: [1280., 800.], scroll: [0.; 2], places: HashMap::new(),
            done: vec![], undone: vec![], tool: Tool::Select, color: COLORS[0].1, width: STROKES[1].1,
            mode: Mode::Annotating, phase: Phase::Still, drag: None,
            focus: cx.update(|cx| cx.focus_handle()), session: Rc::new(()), was_live: false,
            hover: None, probe: Probe::Idle, hint: true,
            #[cfg(target_os = "macos")]
            held: None,
        }
    }

    #[gpui::test]
    fn a_comment_scrolls_with_its_page(cx: &mut TestAppContext) {
        use crate::comments::{Anchor, Comment};
        let mut a = example(Host::Browser { url: "http://localhost/".into() }, cx);
        a.scroll = [0., 300.];
        let made = |y: f32| Comment::new(Anchor::Region { rect: [10., y, 40., 20.], within: None }.moved(a.scroll), "here".into());
        let comment = made(50.);
        assert_eq!(comment.anchor.rect(), Some([10., 350., 40., 20.]), "it counts from the document's top");
        assert_eq!(a.place(&comment), Some([10., 50., 40., 20.]));
        a.scroll = [0., 340.];
        assert_eq!(a.place(&comment), Some([10., 10., 40., 20.]));
        a.scroll = [0., 900.];
        assert_eq!(a.place(&comment), None, "scrolled out of sight");
        // The page knows better: its element moved, or is hidden.
        a.places = HashMap::from([(comment.id.clone(), Some([5., 6., 40., 20.]))]);
        assert_eq!(a.place(&comment), Some([5., 6., 40., 20.]));
        a.places = HashMap::from([(comment.id.clone(), None)]);
        assert_eq!(a.place(&comment), None);
    }

    fn comment(text: &str, anchor: Anchor) -> Action {
        Action::Comment(Comment { anchor, text: text.into() })
    }

    #[gpui::test]
    fn send_state_follows_items_phase_and_recipient(cx: &mut TestAppContext) {
        let mut a = example(Host::Browser { url: "http://localhost/".into() }, cx);
        assert_eq!(a.send_state(|| panic!("no items")), SendState::Hidden);
        a.push(comment("Move this", Anchor::Area([-4., 900., 2., 2.], None)));
        assert_eq!(a.pin_position([-4., 900., 2., 2.]), [0., 800.]);
        assert_eq!(a.send_state(|| None), SendState::Disabled("Wire or pick an agent"));
        a.mode = Mode::Kept;
        assert_eq!(a.send_state(|| Some("t1".into())), SendState::Ready("t1".into()));
        a.mode = Mode::Annotating;
        a.phase = Phase::Refreshing;
        assert_eq!(a.send_state(|| panic!("refreshing")), SendState::Disabled("Waiting for the page"));
    }

    #[test]
    fn annotation_recipient_follows_the_current_wires_and_running_agents() {
        let mut agents = [("t1".into(), true, json!(null)), ("t2".into(), false, json!(null))];
        let sent_to = annotation_recipient(&agents, Some("t2")).unwrap().to_owned();
        assert_eq!(sent_to, "t1");
        agents[0].1 = false;
        agents[1].1 = true;
        assert_ne!(annotation_recipient(&agents, None), Ok(sent_to.as_str()));
        agents[0].1 = true;
        assert!(annotation_recipient(&agents, None).is_err());
        assert_eq!(annotation_recipient(&agents, Some("t2")), Ok("t2"));
        agents[1].1 = false;
        assert!(annotation_recipient(&agents[1..], Some("t1")).is_err());
        assert_eq!(annotation_recipient(&agents[1..], Some("t2")), Ok("t2"));
    }

    #[test]
    fn browser_hover_does_not_start_another_query_after_pointer_reentry() {
        let mut probe = Probe::Idle;
        assert!(probe.request([10., 20.]));
        probe.leave();
        assert!(!probe.request([30., 40.]));
        assert!(!probe.request([50., 60.]));
        assert!(matches!(probe, Probe::Queued([50., 60.])));
    }

    #[test]
    fn fit_centers_and_maps_page_units() {
        let (scale, origin) = fit([20., 10., 400., 250.], [100., 100.]);
        assert_eq!((scale, origin), (2.5, [95., 10.]));
        assert_eq!([(220. - origin[0]) / scale, (135. - origin[1]) / scale], [50., 50.]);
    }

    #[test]
    fn burn_strokes_box_without_filling_it() {
        let still = image::RgbaImage::from_pixel(20, 20, image::Rgba([255; 4]));
        let mark = Mark::Box { rect: [3., 3., 14., 14.], width: 2., color: COLORS[0].1 };
        let out = burn(still, [20., 20.], &[mark], &[]).unwrap();
        assert_eq!(out.get_pixel(3, 10).0, COLORS[0].1);
        assert_eq!(out.get_pixel(10, 10).0, [255; 4]);
    }

    #[test]
    fn burn_draws_a_label_in_its_color_near_its_anchor() {
        let still = image::RgbaImage::from_pixel(100, 40, image::Rgba([255; 4]));
        let mark = Mark::Text { at: [10., 5.], text: "Hi".into(), color: COLORS[0].1 };
        let out = burn(still, [100., 40.], &[mark], &[]).unwrap();
        let inked: Vec<_> = out.enumerate_pixels().filter(|(_, _, p)| p.0 != [255; 4]).collect();
        assert!(inked.len() > 20, "the label leaves ink");
        assert!(inked.iter().all(|(x, y, _)| (10..40).contains(x) && (5..30).contains(y)), "the ink stays in the label's box");
        assert!(inked.iter().any(|(_, _, p)| p.0 == COLORS[0].1), "the stroke core has the mark's color");
    }

    #[gpui::test]
    fn undo_redo_keeps_marks_and_comments_in_order(cx: &mut TestAppContext) {
        let mut a = example(Host::Browser { url: "http://localhost/".into() }, cx);
        a.push(Action::Mark(Mark::Pen { points: vec![[2., 2.]], width: 4., color: COLORS[0].1 }));
        a.push(comment("Here", Anchor::Area([4., 5., 1., 1.], None)));
        a.undo();
        assert!(matches!(a.items().as_slice(), [Item::Mark(_)]));
        a.undo();
        assert!(a.items().is_empty());
        a.redo();
        a.redo();
        assert!(matches!(a.items().as_slice(), [Item::Mark(_), Item::Comment(1, _)]));
        a.push(Action::Edit { original: 1, comment: None });
        assert!(matches!(a.items().as_slice(), [Item::Mark(_)]));
        assert!(a.undone.is_empty());
        a.undo();
        assert!(matches!(a.items().as_slice(), [Item::Mark(_), Item::Comment(1, _)]));
    }
}
