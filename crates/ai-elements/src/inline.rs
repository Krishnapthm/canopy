//! The two bits of CSS inline layout GPUI lacks: a chip in the middle of a wrapping sentence and
//! letter spacing. Words are shaped one by one and placed at fractional positions, so a line
//! breaks where the browser breaks it.

use gpui::{App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Role, ShapedLine,
    SharedString, Style, TextAlign, TextRun, TextStyle, Window, fill, point, prelude::*, px, size};

use crate::{Tokens, u};

/// A sentence with inline code, for a confirmation's title: it wraps as a paragraph, and code
/// keeps the original's muted chip. The strings are drawn as text, never read as markup.
#[derive(Default, IntoElement)]
pub struct Sentence(Vec<(bool, SharedString)>);

impl Sentence {
    pub fn new() -> Self { Self::default() }
    /// Plain words.
    pub fn text(mut self, text: impl Into<SharedString>) -> Self { self.0.push((false, text.into())); self }
    /// A path, command or name in the mono chip.
    pub fn code(mut self, code: impl Into<SharedString>) -> Self { self.0.push((true, code.into())); self }
}

impl gpui::RenderOnce for Sentence {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let name: String = self.0.iter().map(|(_, text)| &**text).collect();
        gpui::div().id("sentence").role(Role::Label).aria_label(name).w_full().min_w_0().child(Inline { pieces: self.0, tracking: 0. })
    }
}

/// `text` with `em` of letter spacing, on one line.
pub(crate) fn tracked(text: impl Into<SharedString>, size: f32, em: f32) -> impl IntoElement {
    gpui::div().text_size(u(size)).child(Inline { pieces: vec![(false, text.into())], tracking: size * em })
}

struct Inline { pieces: Vec<(bool, SharedString)>, tracking: f32 }

struct Placed { line: ShapedLine, x: Pixels, row: usize, code: bool }

impl Inline {
    /// Places every word within `width`; returns them with the size used.
    fn place(&self, width: Pixels, style: &TextStyle, window: &mut Window, cx: &App) -> (Vec<Placed>, Pixels, usize) {
        let rem = window.rem_size() / 13.;
        let font_size = style.font_size.to_pixels(window.rem_size());
        let mono = Tokens::of(cx).font_mono;
        let shape = |text: &str, code: bool, window: &mut Window| {
            let mut font = style.font();
            if code { font.family = mono.clone(); }
            let run = TextRun { len: text.len(), font, color: style.color, background_color: None, underline: None, strikethrough: None };
            window.text_system().shape_line(text.to_owned().into(), font_size, &[run], None)
        };
        let (mut placed, mut x, mut row, mut widest) = (Vec::new(), px(0.), 0, px(0.));
        for (code, text) in &self.pieces {
            let (code, pad) = (*code, if *code { rem * 12. } else { px(0.) });
            let text = text.replace('\n', " ");
            let words: Vec<&str> = if code { vec![&text] } else { text.split_inclusive(' ').collect() };
            for word in words {
                let mut rest = word;
                while !rest.is_empty() {
                    let line = shape(rest, code, window);
                    let tracking = rem * self.tracking * rest.chars().count() as f32;
                    let space = if rest.ends_with(' ') { shape(" ", code, window).width } else { px(0.) };
                    let ink = line.width + tracking + pad - space;
                    if x > px(0.) && x + ink > width + px(0.5) { x = px(0.); row += 1; continue; }
                    // A word longer than the line breaks where it must.
                    let cut = if ink > width + px(0.5) {
                        let fits = line.closest_index_for_x((width - pad).max(px(0.)));
                        fits.max(rest.chars().next().map_or(rest.len(), char::len_utf8))
                    } else { rest.len() };
                    let line = if cut < rest.len() { shape(&rest[..cut], code, window) } else { line };
                    let advance = line.width + pad + rem * self.tracking * rest[..cut].chars().count() as f32;
                    placed.push(Placed { line, x, row, code });
                    x += advance;
                    widest = widest.max(if cut < rest.len() { x } else { x - space });
                    rest = &rest[cut..];
                }
            }
        }
        (placed, widest, row + 1)
    }
}

impl IntoElement for Inline {
    type Element = Self;
    fn into_element(self) -> Self { self }
}

impl Element for Inline {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> { None }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> { None }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, _: &mut App) -> (LayoutId, ()) {
        let style = window.text_style();
        let line_height = style.line_height.to_pixels(style.font_size, window.rem_size());
        let this = Inline { pieces: self.pieces.clone(), tracking: self.tracking };
        let layout = window.request_measured_layout(Style::default(), move |known, available, window, cx| {
            let width = known.width.unwrap_or(match available.width {
                AvailableSpace::Definite(width) => width,
                AvailableSpace::MinContent => px(0.),
                AvailableSpace::MaxContent => px(1e6),
            });
            let (_, widest, rows) = this.place(width, &style, window, cx);
            size(widest, line_height * rows as f32)
        });
        (layout, ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut Window, _: &mut App) {}

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        let style = window.text_style();
        let rem = window.rem_size() / 13.;
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line_height = style.line_height.to_pixels(style.font_size, window.rem_size());
        let chip = Tokens::of(cx).muted;
        for Placed { line, x, row, code } in self.place(bounds.size.width, &style, window, cx).0 {
            let mut origin = point(bounds.left() + x, bounds.top() + line_height * row as f32);
            if code {
                // `py-0.5` around the text's content area, 22 px on a 20 px line.
                let chip_bounds = Bounds::new(point(origin.x, origin.y - rem), size(line.width + rem * 12., line_height + rem * 2.));
                window.paint_quad(fill(chip_bounds, chip).corner_radii(rem * 4.));
                origin.x += rem * 6.;
            }
            if self.tracking == 0. {
                let _ = line.paint(origin, line_height, TextAlign::Left, None, window, cx);
                continue;
            }
            let baseline = origin.y + (line_height - line.ascent - line.descent) / 2. + line.ascent;
            let glyphs = line.runs.iter().flat_map(|run| run.glyphs.iter().map(|g| (run.font_id, g.id, g.position.x)));
            for (i, (font, glyph, at)) in glyphs.enumerate() {
                let _ = window.paint_glyph(point(origin.x + at + rem * self.tracking * i as f32, baseline), font, glyph, font_size, style.color);
            }
        }
    }
}
