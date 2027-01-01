//! Canvas drawings: artwork under the panes, as data. A drawing is `drawings/<name>.json` in the app
//! home (or one Canopy ships): a color and a list of layers in canvas px. This file reads and checks
//! one, and turns it into the marks one frame needs; src/window/canvas_view/art.rs paints them. Only
//! what is in view becomes a mark, so an endless grid costs its visible lines and nothing at rest.

use crate::canophy::Camera;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::PathBuf;

/// The most a drawing's file may hold.
pub const MAX_BYTES: u64 = 256 * 1024;
const MAX_LAYERS: usize = 200;
/// Points of all paths together, each curve counting its control points.
const MAX_POINTS: usize = 20_000;
/// How far from the origin a layer may reach, in canvas px.
const FAR: f32 = 1e6;
/// What one layer may cost a frame, a plain shape being 1. A denser repeat doubles its spacing.
const BUDGET: f64 = 8000.;
/// Copies closer than this many screen px are gone, and full strength from [`CLEAR`] on.
const GONE: f32 = 6.;
const CLEAR: f32 = 12.;

/// The drawings Canopy ships, in the gallery's order.
pub const SHIPPED: &[(&str, &str)] = &[
    ("crosses", include_str!("../defaults/drawings/crosses.json")),
    ("graph", include_str!("../defaults/drawings/graph.json")),
    ("charcoal-mat", include_str!("../defaults/drawings/charcoal-mat.json")),
    ("cutting-mat", include_str!("../defaults/drawings/cutting-mat.json")),
    ("blueprint", include_str!("../defaults/drawings/blueprint.json")),
    ("drafting-paper", include_str!("../defaults/drawings/drafting-paper.json")),
];

// ---- names ------------------------------------------------------------------------------------

/// A drawing's name, which is also its file's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Name(String);

impl TryFrom<String> for Name {
    type Error = String;
    fn try_from(name: String) -> Result<Self, String> {
        if matches!(name.as_str(), "none" | "default") { return Err(format!("a drawing cannot be called {name:?}")); }
        if !crate::mods::valid_name(&name) || name.len() > 64 { return Err(format!("{name:?} is not a drawing's name: use up to 64 letters, digits, - or _")); }
        Ok(Self(name))
    }
}
impl From<Name> for String {
    fn from(name: Name) -> Self { name.0 }
}
impl std::fmt::Display for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str(&self.0) }
}

impl Name {
    pub fn as_str(&self) -> &str { &self.0 }
    /// Canopy's own, in any casing (macOS folders).
    pub fn shipped(&self) -> bool { SHIPPED.iter().any(|(n, _)| n.eq_ignore_ascii_case(&self.0)) }
    pub fn path(&self) -> PathBuf { dir().join(format!("{}.json", self.0)) }

    /// A free name for a new drawing, like `quiet-harbor`.
    pub fn fresh(taken: impl Fn(&str) -> bool) -> Self {
        use std::hash::{BuildHasher, Hasher};
        // The standard library's only source of randomness; a name needs no better one.
        let seed = std::collections::hash_map::RandomState::new().build_hasher().finish() as usize;
        Self::from_seed(seed, taken)
    }

    fn from_seed(seed: usize, taken: impl Fn(&str) -> bool) -> Self {
        let pairs = FIRST.len() * SECOND.len();
        let pair = |i: usize| format!("{}-{}", FIRST[i % FIRST.len()], SECOND[i / FIRST.len() % SECOND.len()]);
        let start = seed % pairs;
        let found = (0..pairs).map(|i| pair((start + i) % pairs)).find(|n| !taken(n));
        Self(found.unwrap_or_else(|| (2..).map(|n| format!("{}-{n}", pair(start))).find(|n| !taken(n)).unwrap_or_default()))
    }
}

const FIRST: [&str; 32] = [
    "amber", "ashen", "bold", "brisk", "calm", "clear", "copper", "crisp", "distant", "early", "even", "faint", "fine", "gentle", "golden", "hazel",
    "idle", "inky", "ivory", "late", "light", "linen", "lucid", "mellow", "misty", "pale", "plain", "quiet", "silver", "slow", "soft", "still",
];
const SECOND: [&str; 32] = [
    "arbor", "atlas", "bay", "birch", "brook", "canvas", "cedar", "cove", "delta", "dune", "ember", "fern", "field", "fjord", "grove", "harbor",
    "island", "lagoon", "ledger", "marsh", "meadow", "mesa", "orchard", "paper", "pine", "prairie", "quarry", "ridge", "river", "shore", "slate", "willow",
];

/// What a space shows. A space without one shows `canvas.drawing`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    /// The plain canvas, whatever the others show.
    Plain,
    Named(Name),
}

/// What showing a drawing changed, to take it back.
#[derive(Clone, Debug, PartialEq)]
pub struct Undo {
    /// Where it was shown; `None` is everywhere.
    pub space: Option<String>,
    /// What was chosen there.
    pub before: Option<Choice>,
    /// The name now chosen, or none or default.
    pub shows: String,
    /// The file it wrote: its name, the text before (none: it is new) and the text now.
    pub file: Option<(Name, Option<String>, String)>,
}

/// Where the user's drawings and their pictures are.
pub fn dir() -> PathBuf { crate::mods::app_dir().join("drawings") }

/// The user's own drawings, by name.
pub fn own() -> Vec<Name> {
    let mut names: Vec<Name> = std::fs::read_dir(dir()).into_iter().flatten().flatten()
        .filter_map(|e| Name::try_from(e.file_name().to_str()?.strip_suffix(".json")?.to_owned()).ok())
        .filter(|n| !n.shipped()).collect();
    names.sort_by(|a, b| a.0.cmp(&b.0));
    names
}

/// Whether there is a drawing of this name to show.
pub fn exists(name: &Name) -> bool { name.shipped() || name.path().is_file() }

pub fn read(name: &Name) -> Result<Drawing, String> {
    let checked = |text: &str| parse(text).map_err(|problems| format!("drawings/{name}.json: {}", problems.join("; ")));
    if let Some((_, text)) = SHIPPED.iter().find(|(n, _)| n.eq_ignore_ascii_case(&name.0)) { return checked(text); }
    let path = name.path();
    let size = std::fs::metadata(&path).map_err(|_| format!("there is no drawing called {name}"))?.len();
    if size > MAX_BYTES { return Err(format!("drawings/{name}.json: {size} bytes is over the {MAX_BYTES} a drawing may have")); }
    checked(&std::fs::read_to_string(&path).map_err(|e| format!("drawings/{name}.json: {e}"))?)
}

// ---- the format -------------------------------------------------------------------------------

/// A theme color's name, which follows light and dark, or `#rrggbb[aa]`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(try_from = "String")]
pub struct Color(String);

impl TryFrom<String> for Color {
    type Error = String;
    fn try_from(color: String) -> Result<Self, String> {
        if crate::settings::is_color(&color) { Ok(Self(color)) } else { Err(format!("{color:?} is not #rrggbb, #rrggbbaa or a theme color such as foreground")) }
    }
}
impl Color {
    pub fn as_str(&self) -> &str { &self.0 }
}

type P = [f32; 2];

/// One layer as it is written, beside its `every` and `opacity`. Lengths are canvas px.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Shape {
    /// Lines across the whole canvas, `every` px apart.
    Grid { color: Color, #[serde(default = "one")] width: f32 },
    /// A dot at each step of `every`.
    Dots { color: Color, #[serde(default = "one")] radius: f32 },
    Line { from: P, to: P, color: Color, #[serde(default = "one")] width: f32, #[serde(default)] dash: Vec<f32> },
    Rect { at: P, size: P, #[serde(default)] radius: f32, fill: Option<Color>, stroke: Option<Color>, #[serde(default = "one")] width: f32 },
    /// `at` is its center; `radius` one number, or `[across, down]`.
    Ellipse { at: P, radius: Pair, fill: Option<Color>, stroke: Option<Color>, #[serde(default = "one")] width: f32 },
    /// SVG path data, drawn from `at`.
    Path { d: String, #[serde(default)] at: P, #[serde(default = "one")] scale: f32, fill: Option<Color>, stroke: Option<Color>, #[serde(default = "one")] width: f32, #[serde(default)] dash: Vec<f32> },
    /// One line of text. `at` is where its top starts, or its middle or end with `align`.
    Text { at: P, text: String, color: Color, #[serde(default = "text_size")] size: f32, #[serde(default)] align: Align, #[serde(default)] bold: bool },
    /// A picture beside the drawing's file.
    Image { file: String, #[serde(default)] fit: Fit },
}

fn one() -> f32 { 1. }
fn text_size() -> f32 { 14. }

#[derive(Clone, Copy, Deserialize)]
#[serde(untagged)]
enum Pair { Same(f32), Two(P) }
impl Pair {
    fn both(self) -> P { match self { Self::Same(v) => [v, v], Self::Two(p) => p } }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align { #[default] Start, Center, End }

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// Covers the canvas.
    #[default]
    Fill,
    /// All of it, centered.
    Contain,
    /// Repeated at its own size, moving with the canvas.
    Tile,
}

/// A drawing, checked and ready to draw.
#[derive(Debug)]
pub struct Drawing {
    pub title: Option<String>,
    /// The canvas behind it; none keeps the canvas color.
    pub color: Option<Color>,
    /// Wires without a color of their own, where the theme's would not show.
    pub wires: Option<Color>,
    /// A scene's sheet, from 0, 0: it is scaled to cover the canvas. Without one the layers are
    /// in canvas px.
    pub size: Option<P>,
    pub layers: Vec<Layer>,
}

#[derive(Debug)]
pub struct Layer {
    every: Option<P>,
    opacity: f32,
    /// What it covers before repeating, `[left, top, right, bottom]`.
    extent: [f32; 4],
    cost: f64,
    pub kind: Kind,
}

#[derive(Debug)]
pub enum Kind {
    Grid { color: Color, width: f32 },
    /// A straight line along an axis: drawn on whole pixels.
    Bar { from: P, to: P, color: Color, width: f32 },
    Rect { radius: f32, fill: Option<Color>, stroke: Option<(Color, f32)> },
    Circle { fill: Option<Color>, stroke: Option<(Color, f32)> },
    Path(Outline),
    Text { text: String, color: Color, size: f32, align: Align, bold: bool },
    Image { file: String, fit: Fit },
}

/// Any other shape, as segments in canvas px.
#[derive(Debug)]
pub struct Outline {
    pub segments: Vec<Segment>,
    pub fill: Option<Color>,
    pub stroke: Option<(Color, f32)>,
    pub dash: Vec<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment { Move(P), Line(P), Quad(P, P), Cubic(P, P, P), Close }

/// Reads and checks a drawing, or lists everything wrong with it.
pub fn parse(text: &str) -> Result<Drawing, Vec<String>> {
    if text.len() as u64 > MAX_BYTES { return Err(vec![format!("a drawing holds at most {MAX_BYTES} bytes")]); }
    from_value(serde_json::from_str(text).map_err(|e| vec![e.to_string()])?)
}

pub fn from_value(value: Value) -> Result<Drawing, Vec<String>> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct File { title: Option<String>, color: Option<Color>, wires: Option<Color>, size: Option<P>, #[serde(default)] layers: Vec<Value> }
    let file: File = serde_json::from_value(value).map_err(|e| vec![e.to_string()])?;
    if file.layers.len() > MAX_LAYERS { return Err(vec![format!("{} layers: a drawing has at most {MAX_LAYERS}", file.layers.len())]); }
    if file.size.is_some_and(|s| s.iter().any(|v| !(500. ..=20_000.).contains(v))) { return Err(vec!["size is [width, height], each in 500..20000".into()]); }
    let (mut layers, mut problems, mut points) = (vec![], vec![], 0);
    for (i, value) in file.layers.into_iter().enumerate() {
        match layer(value) {
            Ok(layer) => {
                if let Kind::Path(outline) = &layer.kind { points += outline.points(); }
                layers.push(layer);
            }
            Err(e) => problems.push(format!("layers[{i}]: {e}")),
        }
    }
    if points > MAX_POINTS { problems.push(format!("{points} path points: a drawing has at most {MAX_POINTS}")); }
    if problems.is_empty() { Ok(Drawing { title: file.title, color: file.color, wires: file.wires, size: file.size, layers }) } else { Err(problems) }
}

fn layer(value: Value) -> Result<Layer, String> {
    let Value::Object(mut map) = value else { return Err("a layer is an object with a kind".into()) };
    let take = |map: &mut Map<String, Value>, key: &str| map.remove(key).filter(|v| !v.is_null());
    let every = take(&mut map, "every").map(|v| serde_json::from_value::<Pair>(v).map(Pair::both).map_err(|_| "every is a number, or [across, down]")).transpose()?;
    if every.is_some_and(|e| e.iter().any(|v| !(1. ..=FAR).contains(v))) { return Err(format!("every must be in 1..{FAR}")); }
    let opacity = take(&mut map, "opacity").map_or(Some(1.), |v| v.as_f64()).filter(|o| (0. ..=1.).contains(o)).ok_or("opacity must be in 0..1")? as f32;
    let shape: Shape = serde_json::from_value(map.into()).map_err(|e| e.to_string())?;
    if matches!(shape, Shape::Grid { .. } | Shape::Dots { .. }) && every.is_none() { return Err("it needs every, the px between its copies".into()); }
    let (kind, extent) = compile(shape)?;
    if matches!(kind, Kind::Image { .. }) && every.is_some() { return Err("a picture repeats with fit: tile, not every".into()); }
    let reach = match &kind { Kind::Path(o) => o.stroke.as_ref().map_or(0., |s| s.1), Kind::Bar { width, .. } => *width,
        Kind::Grid { .. } | Kind::Rect { .. } | Kind::Circle { .. } | Kind::Text { .. } | Kind::Image { .. } => 0. };
    let extent = [extent[0] - reach, extent[1] - reach, extent[2] + reach, extent[3] + reach];
    // A path's points become triangles, which cost more than a shape the graphics card draws itself.
    let cost = match &kind { Kind::Path(o) => 4. + o.points() as f64 * 4., Kind::Text { text, .. } => 1. + text.chars().count() as f64,
        Kind::Grid { .. } | Kind::Bar { .. } | Kind::Rect { .. } | Kind::Circle { .. } | Kind::Image { .. } => 1. };
    Ok(Layer { every, opacity, extent, cost, kind })
}

/// Checks a written shape and turns it into what is drawn, with the box it covers.
fn compile(shape: Shape) -> Result<(Kind, [f32; 4]), String> {
    let near = |name: &str, p: P| if p.iter().all(|v| v.abs() <= FAR) { Ok(p) } else { Err(format!("{name} is more than {FAR} px away")) };
    let length = |name: &str, v: f32, max: f32| if v > 0. && v <= max { Ok(v) } else { Err(format!("{name} must be over 0 and at most {max}")) };
    let pen = |stroke: Option<Color>, width: f32| stroke.map(|c| length("width", width, 1000.).map(|w| (c, w))).transpose();
    let shown = |fill: &Option<Color>, stroke: &Option<(Color, f32)>| if fill.is_some() || stroke.is_some() { Ok(()) } else { Err("it needs a fill or a stroke".to_owned()) };
    let dashes = |dash: Vec<f32>| if dash.len() <= 16 && dash.iter().all(|d| (0.5..=FAR).contains(d)) { Ok(dash) } else { Err("dash is up to 16 lengths of at least 0.5".to_owned()) };
    Ok(match shape {
        Shape::Grid { color, width } => (Kind::Grid { color, width: length("width", width, 1000.)? }, [0.; 4]),
        Shape::Dots { color, radius } => {
            let r = length("radius", radius, 1000.)?;
            (Kind::Circle { fill: Some(color), stroke: None }, [-r, -r, r, r])
        }
        Shape::Line { from, to, color, width, dash } => {
            let (from, to, width) = (near("from", from)?, near("to", to)?, length("width", width, 1000.)?);
            let extent = [from[0].min(to[0]), from[1].min(to[1]), from[0].max(to[0]), from[1].max(to[1])];
            let dash = dashes(dash)?;
            if dash.is_empty() && (from[0] == to[0] || from[1] == to[1]) { return Ok((Kind::Bar { from, to, color, width }, extent)); }
            (Kind::Path(Outline { segments: vec![Segment::Move(from), Segment::Line(to)], fill: None, stroke: Some((color, width)), dash }), extent)
        }
        Shape::Rect { at, size, radius, fill, stroke, width } => {
            let (at, w, h, stroke) = (near("at", at)?, length("size", size[0], 2. * FAR)?, length("size", size[1], 2. * FAR)?, pen(stroke, width)?);
            if !(0. ..=FAR).contains(&radius) { return Err("radius must not be negative".into()); }
            shown(&fill, &stroke)?;
            (Kind::Rect { radius, fill, stroke }, [at[0], at[1], at[0] + w, at[1] + h])
        }
        Shape::Ellipse { at, radius, fill, stroke, width } => {
            let ([x, y], [rx, ry], stroke) = (near("at", at)?, radius.both(), pen(stroke, width)?);
            let (rx, ry) = (length("radius", rx, FAR)?, length("radius", ry, FAR)?);
            shown(&fill, &stroke)?;
            let extent = [x - rx, y - ry, x + rx, y + ry];
            if rx == ry { return Ok((Kind::Circle { fill, stroke }, extent)); }
            // Four cubics, the usual circle constant.
            let (kx, ky) = (rx * 0.552_284_8, ry * 0.552_284_8);
            let segments = vec![Segment::Move([x + rx, y]),
                Segment::Cubic([x + rx, y + ky], [x + kx, y + ry], [x, y + ry]), Segment::Cubic([x - kx, y + ry], [x - rx, y + ky], [x - rx, y]),
                Segment::Cubic([x - rx, y - ky], [x - kx, y - ry], [x, y - ry]), Segment::Cubic([x + kx, y - ry], [x + rx, y - ky], [x + rx, y]), Segment::Close];
            (Kind::Path(Outline { segments, fill, stroke, dash: vec![] }), extent)
        }
        Shape::Path { d, at, scale, fill, stroke, width, dash } => {
            let (at, scale, stroke, dash) = (near("at", at)?, length("scale", scale, 1000.)?, pen(stroke, width)?, dashes(dash)?);
            shown(&fill, &stroke)?;
            let place = |[x, y]: P| [x * scale + at[0], y * scale + at[1]];
            let segments: Vec<Segment> = path_data(&d)?.into_iter().map(|s| s.map(place)).collect();
            let mut extent = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for p in segments.iter().flat_map(|s| s.points()) {
                near("d", p)?;
                extent = [extent[0].min(p[0]), extent[1].min(p[1]), extent[2].max(p[0]), extent[3].max(p[1])];
            }
            (Kind::Path(Outline { segments, fill, stroke, dash }), extent)
        }
        Shape::Text { at, text, color, size, align, bold } => {
            let ([x, y], size) = (near("at", at)?, length("size", size, 400.)?);
            if text.is_empty() || text.chars().count() > 200 || text.chars().any(char::is_control) { return Err("text is one line of 1 to 200 characters".into()); }
            // Wider than any font draws it: this only decides whether it is in view.
            let wide = size * 1.2 * text.chars().count() as f32;
            let left = match align { Align::Start => x, Align::Center => x - wide / 2., Align::End => x - wide };
            (Kind::Text { text, color, size, align, bold }, [left, y, left + wide, y + size * 1.5])
        }
        Shape::Image { file, fit } => {
            let plain = !file.starts_with('.') && file.len() <= 100 && file.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
            if !plain || file.is_empty() { return Err(format!("{file:?} is not the name of a file in drawings/")); }
            (Kind::Image { file, fit }, [0.; 4])
        }
    })
}

/// SVG path data as segments, arcs included.
fn path_data(d: &str) -> Result<Vec<Segment>, String> {
    use usvg::tiny_skia_path::PathSegment;
    if d.is_empty() || !d.bytes().all(|c| c.is_ascii_whitespace() || c.is_ascii_digit() || b"MmLlHhVvCcSsQqTtAaZz+-.,eE".contains(&c)) {
        return Err("d is not SVG path data".into());
    }
    // The SVG reader keeps what comes before a mistake and says nothing. The last piece of its answer
    // is one added here, so a path it gave up on lacks it.
    let end = 7_654_321.;
    let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"><path d="{d} M{end} {end}l1 1"/></svg>"#);
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).map_err(|e| format!("d: {e}"))?;
    fn first(group: &usvg::Group) -> Option<&usvg::Path> {
        group.children().iter().find_map(|n| match n { usvg::Node::Path(p) => Some(&**p), usvg::Node::Group(g) => first(g), _ => None })
    }
    let mut segments: Vec<Segment> = first(tree.root()).ok_or("d draws nothing")?.data().segments().map(|s| match s {
        PathSegment::MoveTo(p) => Segment::Move([p.x, p.y]),
        PathSegment::LineTo(p) => Segment::Line([p.x, p.y]),
        PathSegment::QuadTo(c, p) => Segment::Quad([c.x, c.y], [p.x, p.y]),
        PathSegment::CubicTo(a, b, p) => Segment::Cubic([a.x, a.y], [b.x, b.y], [p.x, p.y]),
        PathSegment::Close => Segment::Close,
    }).collect();
    let marked = matches!(segments.as_slice(), [.., Segment::Move(p), Segment::Line(_)] if p[0] == end);
    if !marked { return Err("d is not valid SVG path data".into()); }
    segments.truncate(segments.len() - 2);
    if segments.len() < 2 { return Err("d draws nothing".into()); }
    Ok(segments)
}

impl Segment {
    fn map(self, f: impl Fn(P) -> P) -> Self {
        match self {
            Self::Move(p) => Self::Move(f(p)), Self::Line(p) => Self::Line(f(p)), Self::Quad(c, p) => Self::Quad(f(c), f(p)),
            Self::Cubic(a, b, p) => Self::Cubic(f(a), f(b), f(p)), Self::Close => Self::Close,
        }
    }
    fn points(&self) -> impl Iterator<Item = P> {
        let (all, n) = match *self {
            Self::Move(p) | Self::Line(p) => ([p; 3], 1), Self::Quad(c, p) => ([c, p, p], 2), Self::Cubic(a, b, p) => ([a, b, p], 3), Self::Close => ([[0.; 2]; 3], 0),
        };
        all.into_iter().take(n)
    }
}

impl Outline {
    fn points(&self) -> usize { self.segments.iter().map(|s| s.points().count()).sum() }
}

// ---- one frame --------------------------------------------------------------------------------

/// What is looked at: the canvas's size in screen px, and device px per screen px.
#[derive(Clone, Copy)]
pub struct View { pub camera: Camera, pub size: P, pub scale: f32 }

/// One thing to paint, in screen px from the canvas's corner. `alpha` is the layer's strength.
#[derive(Debug, PartialEq)]
pub enum Mark<'a> {
    /// `[x, y, w, h]`, with its corner radius and an inner border.
    Box { rect: [f32; 4], radius: f32, fill: Option<&'a Color>, stroke: Option<(&'a Color, f32)> },
    /// The outline of a layer, its canvas origin at `at`.
    Path { layer: usize, at: P },
    Text { at: P, text: &'a str, color: &'a Color, size: f32, align: Align, bold: bool },
    Image { layer: usize, fit: Fit },
}

/// The copies in view along one axis: from the `first` step, `count` of them, `stride` steps apart.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Steps { first: f64, count: f64, stride: f64, every: f64 }

impl Steps {
    /// Those of a shape covering `from..to` that touch `low..high`.
    fn seen([from, to]: [f32; 2], every: Option<f32>, [low, high]: [f32; 2]) -> Self {
        let [from, to, low, high] = [from, to, low, high].map(f64::from);
        let Some(every) = every.map(f64::from) else { return Self { first: 0., count: if to >= low && from <= high { 1. } else { 0. }, stride: 1., every: 0. } };
        let (first, last) = (((low - to) / every).ceil(), ((high - from) / every).floor());
        Self { first, count: (last - first + 1.).max(0.), stride: 1., every }
    }
    /// Every other copy, always the same ones, so panning never makes them jump.
    fn halved(self) -> Self {
        if self.count <= 1. { return self; }
        let stride = self.stride * 2.;
        let last = self.first + (self.count - 1.) * self.stride;
        let first = (self.first / stride).ceil() * stride;
        Self { first, count: ((last - first) / stride).floor().max(-1.) + 1., stride, ..self }
    }
    fn offsets(self) -> impl Iterator<Item = f32> + Clone {
        (0..self.count as u32).map(move |i| ((self.first + f64::from(i) * self.stride) * self.every) as f32)
    }
}

impl Drawing {
    /// The picture files it shows.
    pub fn pictures(&self) -> Vec<String> {
        self.layers.iter().filter_map(|l| if let Kind::Image { file, .. } = &l.kind { Some(file.clone()) } else { None }).collect()
    }

    /// The camera it is drawn by: a scene's covers `area`, `[x, y, w, h]` in screen px, with its sheet.
    pub fn camera(&self, canvas: Camera, [x, y, width, height]: [f32; 4]) -> Camera {
        let Some([w, h]) = self.size else { return canvas };
        let zoom = (width / w).max(height / h).max(0.01);
        Camera::new((w - width / zoom) / 2. - x / zoom, (h - height / zoom) / 2. - y / zoom, zoom)
    }

    /// Calls `paint` with each mark `view` shows, back to front, and its strength.
    pub fn frame<'a>(&'a self, view: View, mut paint: impl FnMut(Mark<'a>, f32)) {
        for (index, layer) in self.layers.iter().enumerate() { layer.marks(index, view, &mut paint); }
    }
}

impl Layer {
    fn marks<'a>(&'a self, index: usize, view: View, paint: &mut impl FnMut(Mark<'a>, f32)) {
        let View { camera, size, scale } = view;
        let zoom = camera.zoom();
        let alpha = self.opacity * self.every.map_or(1., |e| ((e[0].min(e[1]) * zoom - GONE) / (CLEAR - GONE)).clamp(0., 1.));
        if alpha <= 0. { return; }
        let [left, top] = camera.origin();
        let [right, bottom] = camera.to_world(size);
        // Lines and edges sit on whole device px, and a line is never thinner than one.
        let snap = |v: f32| (v * scale).round() / scale;
        let thick = |width: f32| (width * zoom * scale).round().max(1.) / scale;
        let across = |at: f32, width: f32| { let t = thick(width); (snap(at - t / 2.), t) };
        if let Kind::Image { fit, .. } = &self.kind { return paint(Mark::Image { layer: index, fit: *fit }, alpha); }
        if let (Kind::Grid { color, width }, Some(every)) = (&self.kind, self.every) {
            let reach = width / 2.;
            for x in Steps::seen([-reach, reach], Some(every[0]), [left, right]).offsets() {
                let (x, t) = across(camera.to_screen([x, 0.])[0], *width);
                paint(Mark::Box { rect: [x, 0., t, size[1]], radius: 0., fill: Some(color), stroke: None }, alpha);
            }
            for y in Steps::seen([-reach, reach], Some(every[1]), [top, bottom]).offsets() {
                let (y, t) = across(camera.to_screen([0., y])[1], *width);
                paint(Mark::Box { rect: [0., y, size[0], t], radius: 0., fill: Some(color), stroke: None }, alpha);
            }
            return;
        }
        let e = self.extent;
        let mut columns = Steps::seen([e[0], e[2]], self.every.map(|v| v[0]), [left, right]);
        let mut rows = Steps::seen([e[1], e[3]], self.every.map(|v| v[1]), [top, bottom]);
        while columns.count * rows.count > 1. && columns.count * rows.count * self.cost > BUDGET { (columns, rows) = (columns.halved(), rows.halved()); }
        for dy in rows.offsets() {
            for dx in columns.offsets() {
                let [x, y, w, h] = camera.rect_to_screen([e[0] + dx, e[1] + dy, e[2] - e[0], e[3] - e[1]]);
                paint(match &self.kind {
                    Kind::Bar { from, to, color, width } => {
                        let ([x0, y0], [x1, y1]) = (camera.to_screen([from[0] + dx, from[1] + dy]), camera.to_screen([to[0] + dx, to[1] + dy]));
                        let rect = if y0 == y1 {
                            let ((y, t), a, b) = (across(y0, *width), snap(x0.min(x1)), snap(x0.max(x1)));
                            [a, y, b - a, t]
                        } else {
                            let ((x, t), a, b) = (across(x0, *width), snap(y0.min(y1)), snap(y0.max(y1)));
                            [x, a, t, b - a]
                        };
                        Mark::Box { rect, radius: 0., fill: Some(color), stroke: None }
                    }
                    Kind::Rect { radius, fill, stroke } => {
                        let (a, b) = ([snap(x), snap(y)], [snap(x + w), snap(y + h)]);
                        Mark::Box { rect: [a[0], a[1], b[0] - a[0], b[1] - a[1]], radius: radius * zoom, fill: fill.as_ref(), stroke: stroke.as_ref().map(|(c, w)| (c, thick(*w))) }
                    }
                    Kind::Circle { fill, stroke } => Mark::Box { rect: [x, y, w, h], radius: w / 2., fill: fill.as_ref(), stroke: stroke.as_ref().map(|(c, w)| (c, thick(*w))) },
                    Kind::Path(_) => Mark::Path { layer: index, at: camera.to_screen([dx, dy]) },
                    Kind::Text { text, color, size, align, bold } => {
                        let x = match align { Align::Start => x, Align::Center => x + w / 2., Align::End => x + w };
                        Mark::Text { at: [x, y], text, color, size: size * zoom, align: *align, bold: *bold }
                    }
                    Kind::Grid { .. } | Kind::Image { .. } => return,
                }, alpha);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn drawing(layers: Value) -> Drawing { from_value(json!({ "layers": layers })).unwrap() }
    fn boxes(d: &Drawing, camera: Camera, size: P, scale: f32) -> Vec<([f32; 4], f32)> {
        let mut out = vec![];
        d.frame(View { camera, size, scale }, |mark, alpha| if let Mark::Box { rect, .. } = mark { out.push((rect, alpha)) });
        out
    }
    fn count(d: &Drawing, camera: Camera, size: P) -> usize {
        let mut n = 0;
        d.frame(View { camera, size, scale: 2. }, |_, _| n += 1);
        n
    }

    #[test]
    fn the_shipped_drawings_are_valid_and_need_no_texture() {
        let mut files: Vec<String> = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/defaults/drawings")).unwrap()
            .map(|e| e.unwrap().path().file_stem().unwrap().to_str().unwrap().to_owned()).collect();
        files.sort();
        let mut names: Vec<&str> = SHIPPED.iter().map(|(n, _)| *n).collect();
        names.sort();
        assert_eq!(files, names);
        for (name, text) in SHIPPED {
            let d = parse(text).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            assert!(d.title.is_some(), "{name}");
            // Paths and pictures are what costs a texture (docs/site/content/canvas.md says these do not).
            assert!(d.layers.iter().all(|l| !matches!(l.kind, Kind::Path(_) | Kind::Image { .. })), "{name}");
        }
    }

    #[test]
    fn every_mistake_is_named_at_once() {
        let problems = from_value(json!({ "layers": [
            { "kind": "grid", "color": "foreground" },
            { "kind": "blob" },
            { "kind": "rect", "at": [0, 0], "size": [10, 10] },
            { "kind": "line", "from": [0, 0], "to": [1, 1], "color": "#12" },
            { "kind": "path", "d": "M0 0 L10 10 L oops", "stroke": "foreground" },
            { "kind": "path", "d": "M0 0 L10 10 L 5", "stroke": "foreground" },
            { "kind": "path", "d": "\"/><image href='x'", "stroke": "foreground" },
            { "kind": "image", "file": "../secret.png" },
            { "kind": "dots", "color": "foreground", "every": 0 },
            { "kind": "dots", "color": "foreground", "radius": 1e40, "every": 9 },
            { "kind": "text", "at": [0, 0], "text": "a", "color": "foreground", "colour": 1 },
            { "kind": "ellipse", "at": [0, 0], "radius": 4, "fill": "foreground" },
        ] })).unwrap_err();
        let at: Vec<_> = problems.iter().map(|p| p.split(':').next().unwrap()).collect();
        assert_eq!(at, (0..11).map(|i| format!("layers[{i}]")).collect::<Vec<_>>(), "{problems:#?}");
        assert!(parse("{\"layres\": []}").is_err());
    }

    #[test]
    fn a_grid_draws_only_the_lines_in_view_on_whole_pixels() {
        let d = drawing(json!([{ "kind": "grid", "every": 40, "color": "foreground", "width": 1.3 }]));
        for camera in [Camera::new(0., 0., 1.), Camera::new(-1e5 + 0.3, 7.7, 1.1), Camera::new(13.37, -900., 2.)] {
            let lines = boxes(&d, camera, [1440., 900.], 2.);
            let most = (1440. / (40. * camera.zoom())) as usize + (900. / (40. * camera.zoom())) as usize + 4;
            assert!(lines.len() <= most && lines.len() + 5 >= most, "{} of {most}", lines.len());
            for (rect, _) in lines { assert!(rect.iter().all(|v| (v * 2. - (v * 2.).round()).abs() < 0.01), "{rect:?}"); }
        }
    }

    #[test]
    fn a_repeat_fades_out_before_it_gets_dense() {
        let alpha = |every: f32, zoom: f32| boxes(&drawing(json!([{ "kind": "grid", "every": every, "color": "foreground", "opacity": 0.5 }])), Camera::new(0., 0., zoom), [500., 500.], 1.).first().map(|b| b.1);
        assert_eq!(alpha(40., 1.), Some(0.5));
        assert_eq!(alpha(36., 0.25), Some(0.25));
        assert_eq!(alpha(20., 0.25), None);
    }

    #[test]
    fn a_frame_stays_in_its_budget_and_panning_keeps_the_same_copies() {
        let d = drawing(json!([{ "kind": "dots", "every": 12, "color": "foreground" }]));
        let size = [3000., 2000.];
        assert!(count(&d, Camera::new(0., 0., 1.), size) as f64 <= BUDGET);
        let at = |x: f32| boxes(&d, Camera::new(x, 0., 1.), size, 1.).into_iter().map(|(r, _)| (r[0] + x).round() as i64).collect::<std::collections::BTreeSet<_>>();
        let (a, b) = (at(0.), at(500.));
        assert!(a.iter().filter(|x| (510..2990).contains(*x)).eq(b.iter().filter(|x| (510..2990).contains(*x))));
        // A heavy path repeated is thinned out by what it costs, one alone is always drawn.
        let d_of = |n: usize| (0..n).fold("M0 0".to_owned(), |d, i| format!("{d} L{} {}", i % 50, i % 37));
        let heavy = drawing(json!([{ "kind": "path", "every": 60, "d": d_of(4000), "stroke": "foreground" }]));
        assert!((1..=4).contains(&count(&heavy, Camera::new(0., 0., 1.), size)));
        // Shapes far larger than their spacing.
        let wide = drawing(json!([{ "kind": "rect", "every": 1000, "at": [-9e5, -9e5], "size": [1.8e6, 1.8e6], "fill": "foreground" }]));
        assert!(count(&wide, Camera::new(0., 0., 1.), size) as f64 <= BUDGET);
    }

    #[test]
    fn what_is_out_of_view_is_not_drawn() {
        let d = drawing(json!([
            { "kind": "rect", "at": [5000, 0], "size": [10, 10], "fill": "foreground" },
            { "kind": "line", "from": [0, 50], "to": [100, 50], "color": "foreground", "width": 2 },
            { "kind": "path", "d": "M-90 -90 A20 20 0 0 1 -50 -50", "stroke": "foreground" },
        ]));
        assert_eq!(boxes(&d, Camera::new(0., 0., 1.), [800., 600.], 1.), [([0., 49., 100., 2.], 1.)]);
        assert_eq!(count(&d, Camera::new(-100., -100., 1.), [800., 600.]), 2);
    }

    #[test]
    fn a_new_name_is_free_and_valid() {
        let a = Name::from_seed(7, |_| false);
        let b = Name::from_seed(7, |n| n == a.as_str());
        assert!(a != b && Name::try_from(String::from(a.clone())).is_ok());
        // Every pair taken: a number is added.
        let c = Name::from_seed(7, |n| n.split('-').count() == 2);
        assert_eq!(c.as_str(), format!("{a}-2"));
        for bad in ["none", "default", "", "a b", "../x", "a.json"] { assert!(Name::try_from(bad.to_owned()).is_err(), "{bad}"); }
    }

    #[test]
    fn a_scene_covers_the_canvas_wherever_it_is() {
        let scene = from_value(serde_json::json!({"size": [1600, 1000], "layers": [{"kind": "rect", "at": [0, 0], "size": [1600, 1000], "fill": "#000000"}]})).unwrap();
        for size in [[900., 900.], [2560., 700.], [400., 1600.]] {
            let camera = scene.camera(Camera::new(5000., -300., 0.3), [0., 0., size[0], size[1]]);
            let mut covers = false;
            scene.frame(View { camera, size, scale: 2. }, |mark, _| if let Mark::Box { rect: [x, y, w, h], .. } = mark { covers = x <= 0. && y <= 0. && x + w >= size[0] && y + h >= size[1]; });
            assert!(covers, "{size:?}");
        }
        assert!(from_value(serde_json::json!({"size": [10, 10]})).is_err());
    }
}
