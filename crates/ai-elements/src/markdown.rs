//! Markdown the way streamdown draws it. `TextViewState` parses (and streams); a block plugin turns
//! every block into [`Block`], drawn here with the measured sizes. Nothing is executed or fetched.

use std::{rc::Rc, sync::Arc};

use gpui::{relative, 
    AnyElement, App, Axis, ElementId, Entity, FontStyle, FontWeight, Hsla, IntoElement, SharedString, StrikethroughStyle, TextRun,
    UnderlineStyle, Window, div, font, prelude::*, px,
};
use gpui_base::{MarkdownNode, MarkdownParseContext, MarkdownPlugin, markdown_ast as ast};

use crate::code_block::{CodeBlock, Highlighter, scroller};
use crate::rich_text::{BREAK, MARKER, Marker, OnLink, PAD, RichText, Tip};
use crate::theme::{RADIUS_LG, RADIUS_MD, no_ligatures};
use crate::{Button, ButtonSize, Icon, Tokens, Variant, shadow_lg, u};

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Style { bold: bool, italic: bool, strike: bool, code: bool, muted: bool, link: Option<Link> }

#[derive(Clone, PartialEq)]
pub(crate) enum Link {
    Url(SharedString),
    /// `[text][id]`, defined elsewhere in the document.
    Reference(SharedString),
}

type Inline = Vec<(String, Style)>;

pub(crate) enum Align { Left, Center, Right }

pub(crate) struct Item { task: Option<bool>, blocks: Vec<Block> }

pub(crate) enum Block {
    Paragraph(Inline),
    Heading(u8, Inline),
    /// `start` is set on ordered lists.
    List { start: Option<u32>, items: Vec<Item> },
    Quote(Vec<Block>),
    Code { language: SharedString, code: SharedString },
    Table { align: Vec<Align>, rows: Vec<Vec<Inline>> },
    Rule,
}

fn inline(nodes: &[ast::Node], style: &Style, out: &mut Inline) {
    use ast::Node as N;
    for node in nodes {
        let (text, style) = match node {
            N::Text(n) => (n.value.replace('\n', " "), style.clone()),
            N::InlineCode(n) => (n.value.replace('\n', " "), Style { code: true, ..style.clone() }),
            N::InlineMath(n) => (format!("${}$", n.value), style.clone()),
            N::Html(n) => (if n.value.starts_with("<br") { "\n".into() } else { n.value.clone() }, style.clone()),
            N::Break(_) => ("\n".into(), style.clone()),
            N::FootnoteReference(n) => (format!("[^{}]", n.identifier), style.clone()),
            // Images are never fetched: their alt text, or their URL, stands in.
            N::Image(n) => (format!("[{}]", if n.alt.is_empty() { &n.url } else { &n.alt }), Style { muted: true, ..style.clone() }),
            N::ImageReference(n) => (format!("[{}]", n.alt), Style { muted: true, ..style.clone() }),
            N::Strong(n) => { inline(&n.children, &Style { bold: true, ..style.clone() }, out); continue }
            N::Emphasis(n) => { inline(&n.children, &Style { italic: true, ..style.clone() }, out); continue }
            N::Delete(n) => { inline(&n.children, &Style { strike: true, ..style.clone() }, out); continue }
            N::Link(n) => { inline(&n.children, &Style { link: Some(Link::Url(n.url.clone().into())), ..style.clone() }, out); continue }
            N::LinkReference(n) => { inline(&n.children, &Style { link: Some(Link::Reference(n.identifier.clone().into())), ..style.clone() }, out); continue }
            _ => { if let Some(children) = node.children() { inline(children, style, out) } continue }
        };
        out.push((text, style));
    }
}

fn pieces(nodes: &[ast::Node]) -> Inline {
    let mut out = vec![];
    inline(nodes, &Style::default(), &mut out);
    out
}

fn block(node: &ast::Node) -> Option<Block> {
    use ast::Node as N;
    let blocks = |nodes: &[ast::Node]| nodes.iter().filter_map(block).collect();
    Some(match node {
        N::Paragraph(n) => Block::Paragraph(pieces(&n.children)),
        N::Heading(n) => Block::Heading(n.depth, pieces(&n.children)),
        N::Blockquote(n) => Block::Quote(blocks(&n.children)),
        N::Code(n) => Block::Code { language: n.lang.clone().unwrap_or_default().into(), code: n.value.clone().into() },
        N::Math(n) => Block::Code { language: "math".into(), code: n.value.clone().into() },
        N::Html(n) => Block::Paragraph(vec![(n.value.clone(), Style::default())]),
        N::ThematicBreak(_) => Block::Rule,
        N::List(n) => Block::List {
            start: n.ordered.then(|| n.start.unwrap_or(1)),
            items: n.children.iter().filter_map(|item| match item {
                N::ListItem(item) => Some(Item { task: item.checked, blocks: blocks(&item.children) }),
                _ => None,
            }).collect(),
        },
        N::Table(n) => Block::Table {
            align: n.align.iter().map(|a| match a {
                ast::AlignKind::Center => Align::Center,
                ast::AlignKind::Right => Align::Right,
                ast::AlignKind::Left | ast::AlignKind::None => Align::Left,
            }).collect(),
            rows: n.children.iter().map(|row| row.children().map(|cells| {
                cells.iter().map(|cell| cell.children().map(|c| pieces(c)).unwrap_or_default()).collect()
            }).unwrap_or_default()).collect(),
        },
        _ => return None,
    })
}

/// What the blocks of one message need when drawn, refreshed by each render of the message.
#[derive(Default)]
pub(crate) struct Ctx {
    pub source: SharedString,
    pub on_link: Option<OnLink>,
    pub file: Option<Tip>,
    pub highlight: Option<Highlighter>,
    pub download: Option<Rc<dyn Fn(&str, &str, &mut Window, &mut App)>>,
    pub expand: Option<Rc<dyn Fn(&str, &mut Window, &mut App)>>,
}

/// Takes every block from `TextView`'s own renderer.
pub(crate) struct Blocks(pub Entity<Ctx>);

impl MarkdownPlugin for Blocks {
    fn is_block(&self) -> bool { true }
    fn name(&self) -> &str { "ai-elements" }

    fn parse(&self, node: &ast::Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        Some(MarkdownNode::new("ai-elements", block(node)?).markdown(cx.node_source(node).unwrap_or_default().to_owned()))
    }

    fn render(&self, node: &MarkdownNode, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (Some(block), Some(range)) = (node.data::<Block>(), node.source_range()) else { return div().into_any_element() };
        let source = self.0.read(cx).source.clone();
        // Each block sets only its top margin, collapsed with the block above as CSS does.
        let before = source.get(..range.start).map(str::trim_end).unwrap_or_default();
        let above = (!before.is_empty()).then(|| before.rsplit('\n').next().is_some_and(|line| line.trim_start().starts_with('#')));
        let draw = Draw { ctx: &self.0, key: range.start, next: 0 };
        div().w_full().min_w_0().pt(u(above.map_or(0., |heading| gap(heading, block))))
            .child(draw.run(block, window, cx)).into_any_element()
    }
}

/// The collapsed margin between a block and the one above it.
fn gap(after_heading: bool, block: &Block) -> f32 {
    let top: f32 = match block {
        Block::Heading(..) | Block::Rule => 24.,
        Block::Table { .. } | Block::Code { .. } | Block::Quote(_) => 16.,
        Block::Paragraph(_) | Block::List { .. } => 0.,
    };
    top.max(if after_heading { 8. } else { 16. })
}

/// Lets a table cell wrap after a hyphen, as CSS does.
fn hyphens(text: &str) -> String { text.replace('-', &format!("-{BREAK}")) }

/// The URL of `[id]: url` somewhere in `source`.
fn definition(source: &str, id: &str) -> Option<SharedString> {
    source.lines().find_map(|line| {
        let (label, url) = line.trim_start().strip_prefix('[')?.split_once("]:")?;
        let url = url.split_whitespace().next()?.trim_matches(['<', '>']);
        label.eq_ignore_ascii_case(id).then(|| url.to_owned().into())
    })
}

/// Walks one top-level block, numbering its text elements for their ids.
struct Draw<'a> { ctx: &'a Entity<Ctx>, key: usize, next: usize }

impl Draw<'_> {
    fn id(&mut self, kind: &'static str) -> ElementId {
        self.next += 1;
        ElementId::NamedInteger(kind.into(), ((self.key as u64) << 16) | self.next as u64)
    }

    fn run(mut self, block: &Block, window: &mut Window, cx: &mut App) -> AnyElement { self.block(block, window, cx) }

    fn text(&mut self, prefix: &str, pieces: &Inline, weight: FontWeight, italic: bool, color: Hsla, marker: Option<Marker>, cx: &App) -> RichText {
        let t = Tokens::of(cx);
        let source = self.ctx.read(cx).source.clone();
        let (mut text, mut runs, mut chips, mut links) = (String::new(), vec![], vec![], Vec::<(std::ops::Range<usize>, SharedString)>::new());
        let base = |family: &SharedString, len: usize, style: &Style| {
            let mut face = font(family.clone());
            face.weight = if style.bold { FontWeight::SEMIBOLD } else if style.link.is_some() { FontWeight::MEDIUM } else { weight };
            if style.italic || italic { face.style = FontStyle::Italic; }
            if style.code { face.features = no_ligatures(); }
            let color = if style.link.is_some() { t.primary } else if style.muted { t.muted_foreground } else if style.code { t.foreground } else { color };
            TextRun { len, font: face, color, background_color: None,
                underline: style.link.is_some().then(|| UnderlineStyle { thickness: px(1.), color: Some(color), wavy: false }),
                strikethrough: style.strike.then(|| StrikethroughStyle { thickness: px(1.), color: Some(color) }) }
        };
        let mut add = |text: &mut String, part: &str, family: &SharedString, style: &Style| {
            if part.is_empty() { return; }
            text.push_str(part);
            runs.push(base(family, part.len(), style));
        };
        add(&mut text, prefix, &t.font_sans, &Style::default());
        for (part, style) in pieces {
            let start = text.len();
            if style.code {
                let plain = Style { code: false, ..style.clone() };
                add(&mut text, PAD, &t.font_sans, &plain);
                add(&mut text, part, &t.font_mono, style);
                add(&mut text, PAD, &t.font_sans, &plain);
                chips.push(start..text.len());
            } else {
                add(&mut text, part, &t.font_sans, style);
            }
            let url = match &style.link {
                Some(Link::Url(url)) => Some(url.clone()),
                Some(Link::Reference(id)) => definition(&source, id),
                // Code that names a file the host knows opens like a link, without looking like one.
                None => self.ctx.read(cx).file.clone().filter(|file| style.code && file(part).is_some()).map(|_| SharedString::from(part.clone())),
            };
            if let Some(url) = url {
                match links.last_mut() {
                    Some((range, last)) if range.end == start && *last == url => range.end = text.len(),
                    _ => links.push((start..text.len(), url)),
                }
            }
        }
        RichText::new(self.id("text"), text, runs).chips(chips).links(links, self.ctx.read(cx).on_link.clone()).tip(self.ctx.read(cx).file.clone()).marker(marker)
    }

    fn blocks(&mut self, blocks: &[Block], italic: bool, color: Hsla, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
        let mut after_heading = None;
        blocks.iter().map(|block| {
            let top = after_heading.map_or(0., |heading| gap(heading, block));
            after_heading = Some(matches!(block, Block::Heading(..)));
            let child = self.styled(block, italic, color, window, cx);
            div().w_full().min_w_0().pt(u(top)).child(child).into_any_element()
        }).collect()
    }

    fn block(&mut self, block: &Block, window: &mut Window, cx: &mut App) -> AnyElement {
        let color = Tokens::of(cx).foreground;
        self.styled(block, false, color, window, cx)
    }

    fn styled(&mut self, block: &Block, italic: bool, color: Hsla, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = Tokens::of(cx);
        match block {
            Block::Paragraph(pieces) => div().child(self.text("", pieces, FontWeight::NORMAL, italic, color, None, cx)).into_any_element(),
            Block::Heading(level, pieces) => {
                let (size, line) = match level { 1 => (30., 36.), 2 => (24., 32.), 3 => (20., 28.), 4 => (18., 28.), 5 => (16., 24.), _ => (14., 20.) };
                div().text_size(u(size)).line_height(u(line)).child(self.text("", pieces, FontWeight::SEMIBOLD, italic, color, None, cx)).into_any_element()
            }
            Block::Quote(blocks) => div().w_full().min_w_0().border_l(u(4.)).border_color(t.muted_foreground.opacity(0.3)).pl(u(16.))
                .children(self.blocks(blocks, true, t.muted_foreground, window, cx)).into_any_element(),
            Block::Rule => div().h(px(1.)).w_full().bg(t.border).into_any_element(),
            Block::List { start, items } => {
                let mut rows = vec![];
                for (n, item) in items.iter().enumerate() {
                    // `list-inside`: the marker is part of the first line, so wrapped lines start under it.
                    let (mut prefix, marker) = match (item.task, start) {
                        (Some(done), _) => (MARKER.to_owned(), Some(Marker::Task(done))),
                        (None, Some(start)) => (format!("{}. ", *start as usize + n), None),
                        (None, None) => (MARKER.to_owned(), Some(Marker::Bullet)),
                    };
                    let mut row = div().w_full().min_w_0().py(u(4.));
                    let mut rest = item.blocks.as_slice();
                    if let Some(Block::Paragraph(pieces)) = item.blocks.first() {
                        row = row.child(self.text(&std::mem::take(&mut prefix), pieces, FontWeight::NORMAL, italic, color, marker, cx));
                        rest = &item.blocks[1..];
                    }
                    if !prefix.is_empty() {
                        row = row.child(self.text(&prefix, &vec![], FontWeight::NORMAL, italic, color, marker, cx));
                    }
                    for child in rest {
                        let nested = matches!(child, Block::List { .. });
                        let child = self.styled(child, italic, color, window, cx);
                        row = row.child(div().w_full().min_w_0().when(nested, |d| d.pl(u(24.))).when(!nested, |d| d.pt(u(8.))).child(child));
                    }
                    rows.push(row);
                }
                div().w_full().min_w_0().children(rows).into_any_element()
            }
            Block::Code { language, code } => {
                let ctx = self.ctx.read(cx);
                let (highlight, download) = (ctx.highlight.clone(), ctx.download.clone());
                let mut view = CodeBlock::new(self.id("code"), code.clone(), language.clone()).framed();
                if let Some(highlight) = highlight { view = view.highlight(highlight); }
                if let Some(save) = download {
                    let (code, name) = (code.clone(), format!("code.{}", if language.is_empty() { "txt" } else { language }));
                    view = view.on_download(move |window, cx| save(&name, &code, window, cx));
                }
                view.into_any_element()
            }
            Block::Table { align, rows } => self.table(align, rows, color, window, cx),
        }
    }

    fn table(&mut self, align: &[Align], rows: &[Vec<Inline>], color: Hsla, window: &mut Window, cx: &mut App) -> AnyElement {
        let t = Tokens::of(cx);
        let z = window.rem_size() / 13.;
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        // CSS auto layout: columns share the width by their content and never go under their longest word.
        let measure = |text: &str, weight: FontWeight, window: &mut Window| {
            if text.is_empty() { return 0.; }
            let mut face = font(t.font_sans.clone());
            face.weight = weight;
            let run = TextRun { len: text.len(), font: face, color, background_color: None, underline: None, strikethrough: None };
            f32::from(window.text_system().shape_line(text.to_owned().into(), z * 14., &[run], None).width)
        };
        let (mut max, mut min) = (vec![0f32; columns], vec![0f32; columns]);
        for (r, row) in rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                let text: String = cell.iter().map(|(s, style)| if style.code { format!("{PAD}{s}{PAD}") } else { hyphens(s) }).collect::<String>().replace('\n', " ");
                let weight = if r == 0 { FontWeight::SEMIBOLD } else { FontWeight::NORMAL };
                let full = measure(&text, weight, window);
                // Header cells do not wrap.
                let word = if r == 0 { full } else { text.split([' ', '\u{200b}']).map(|w| measure(w, weight, window)).fold(0., f32::max) };
                let pad = f32::from(z * 32.) + 1.;
                max[c] = max[c].max(full + pad);
                min[c] = min[c].max(word + pad);
            }
        }
        let min_width: f32 = min.iter().sum();
        let mut body = vec![];
        for (r, row) in rows.iter().enumerate() {
            let mut cells = vec![];
            for c in 0..columns {
                let empty = vec![];
                let cell = row.get(c).unwrap_or(&empty);
                let weight = if r == 0 { FontWeight::SEMIBOLD } else { FontWeight::NORMAL };
                let mut d = div().flex_basis(px(max[c])).flex_shrink(1.).min_w(px(min[c])).px(u(16.)).py(u(8.))
                    .child(self.text("", &cell.iter().map(|(s, style)| (hyphens(s), style.clone())).collect(), weight, false, color, None, cx));
                d.style().flex_grow = Some(max[c]);
                cells.push(match align.get(c) {
                    Some(Align::Center) => d.text_center(),
                    Some(Align::Right) => d.text_right(),
                    Some(Align::Left) | None => d,
                });
            }
            body.push(div().flex().w_full()// GPUI clips no rounded corners: the header's fill rounds its own.
                .when(r == 0, |d| d.bg(t.muted.opacity(0.8)).rounded_t(u(RADIUS_MD - 1.)))
                .when(r > 0, |d| d.border_t_1().border_color(t.border)).children(cells));
        }
        let grid = div().flex_none().min_w_full().w(px(min_width)).flex().flex_col().children(body);
        let id = self.id("table");
        let grid = scroller(id.clone(), Axis::Horizontal, None, grid, window, cx);
        div().w_full().min_w_0().flex().flex_col().gap(u(8.)).p(u(8.)).rounded(u(RADIUS_LG)).border_1().border_color(t.border)
            .child(self.toolbar(id, rows, window, cx))
            .child(div().min_w_0().overflow_hidden().rounded(u(RADIUS_MD)).border_1().border_color(t.border).bg(t.background).child(grid))
            .into_any_element()
    }

    /// Copy, and when the host takes them, download and full screen.
    fn toolbar(&mut self, id: ElementId, rows: &[Vec<Inline>], window: &mut Window, cx: &mut App) -> AnyElement {
        let t = Tokens::of(cx);
        let ctx = self.ctx.read(cx);
        let (download, expand) = (ctx.download.clone(), ctx.expand.clone());
        let cells: Arc<Vec<Vec<String>>> = Arc::new(rows.iter().map(|row| row.iter().map(|c| c.iter().map(|(s, _)| s.as_str()).collect()).collect()).collect());
        let open = window.use_keyed_state((id.clone(), "menu"), cx, |_, _| None::<Menu>);
        let showing = *open.read(cx);
        let dropdown = |menu: Menu, window: &mut Window| {
            let formats: &[Format] = match menu {
                Menu::Copy => &[Format::Markdown, Format::Csv, Format::Tsv],
                Menu::Download => &[Format::Csv, Format::Markdown],
            };
            let close = open.clone();
            div().id((id.clone(), "dropdown")).occlude().absolute().top(relative(1.)).mt(u(4.)).right_0()
                .min_w(u(120.)).overflow_hidden().rounded(u(RADIUS_MD)).border_1().border_color(t.border).bg(t.background)
                .shadow(shadow_lg(window.rem_size()))
                .on_mouse_down_out(move |_, _, cx| close.update(cx, |o, cx| { *o = None; cx.notify(); }))
                .children(formats.iter().map(|&format| {
                    let (open, cells, download) = (open.clone(), cells.clone(), download.clone());
                    gpui_base::Button::new((id.clone(), format.name())).w_full().px(u(12.)).py(u(8.)).text_size(u(14.)).line_height(u(20.))
                        .cursor_pointer().hover(|s| s.bg(t.muted.opacity(0.4))).focus_visible(|s| s.bg(t.muted))
                        .on_click(move |_, window, cx| {
                            let text = format.write(&cells);
                            match (menu, &download) {
                                (Menu::Copy, _) => cx.write_to_clipboard(gpui::ClipboardItem::new_string(text)),
                                (Menu::Download, Some(save)) => save(format.file(), &text, window, cx),
                                (Menu::Download, None) => {}
                            }
                            open.update(cx, |o, cx| { *o = None; cx.notify(); });
                        })
                        .child(format.name())
                }))
        };
        // A button with its menu under it. The press toggles: the menu's outside press has already
        // closed it by the time a click would land.
        let button = |menu: Menu, icon: &'static str, label: &'static str, size: f32, window: &mut Window| {
            let (press, key, escape) = (open.clone(), open.clone(), open.clone());
            let next = (showing != Some(menu)).then_some(menu);
            // Over the table below, which is painted after this row.
            let shown = (showing == Some(menu)).then(|| gpui::deferred(dropdown(menu, window)));
            div().relative()
                .on_mouse_down(gpui::MouseButton::Left, move |_, _, cx| press.update(cx, |o, cx| { *o = next; cx.notify(); }))
                .on_key_down(move |event, _, cx| if event.keystroke.key == "escape" { escape.update(cx, |o, cx| { *o = None; cx.notify(); }) })
                .child(Button::new((id.clone(), label)).variant(Variant::Ghost).size(ButtonSize::IconXs).label(label).tooltip(label)
                    .selected(showing == Some(menu))
                    .on_click(move |event, _, cx| if matches!(event, gpui::ClickEvent::Keyboard(_)) { key.update(cx, |o, cx| { *o = next; cx.notify(); }) })
                    .child(Icon::new(icon).size(size).color(t.muted_foreground)))
                .children(shown)
        };
        let has_download = self.ctx.read(cx).download.is_some();
        let markdown = Format::Markdown.write(&cells);
        div().relative().h(u(25.)).flex().items_center().justify_end().gap(u(4.))
            .child(button(Menu::Copy, "copy-lucide", "Copy table", 14., window))
            .children(has_download.then(|| button(Menu::Download, "download", "Download table", 16., window)))
            .children(expand.map(|f| Button::new((id.clone(), "expand")).variant(Variant::Ghost).size(ButtonSize::IconXs)
                .label("View fullscreen").tooltip("View fullscreen").on_click(move |_, window, cx| f(&markdown, window, cx))
                .child(Icon::new("maximize").color(t.muted_foreground))))
            .into_any_element()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Menu { Copy, Download }

#[derive(Clone, Copy)]
enum Format { Markdown, Csv, Tsv }

impl Format {
    fn name(self) -> &'static str { match self { Self::Markdown => "Markdown", Self::Csv => "CSV", Self::Tsv => "TSV" } }
    fn file(self) -> &'static str { match self { Self::Markdown => "table.md", Self::Csv => "table.csv", Self::Tsv => "table.tsv" } }

    fn write(self, rows: &[Vec<String>]) -> String {
        let line = |row: &Vec<String>| match self {
            Self::Markdown => format!("| {} |", row.iter().map(|c| c.replace('|', "\\|")).collect::<Vec<_>>().join(" | ")),
            Self::Csv => row.iter().map(|c| if c.contains([',', '"', '\n']) { format!("\"{}\"", c.replace('"', "\"\"")) } else { c.clone() })
                .collect::<Vec<_>>().join(","),
            Self::Tsv => row.iter().map(|c| c.replace(['\t', '\n'], " ")).collect::<Vec<_>>().join("\t"),
        };
        let mut lines: Vec<String> = rows.iter().map(line).collect();
        if let (Self::Markdown, Some(head)) = (self, rows.first()) {
            lines.insert(1, format!("|{}", " --- |".repeat(head.len())));
        }
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_export_as_markdown_csv_and_tsv() {
        let rows = vec![vec!["a".to_owned(), "b".to_owned()], vec!["1,2".to_owned(), "x|y".to_owned()]];
        assert_eq!(Format::Csv.write(&rows), "a,b\n\"1,2\",x|y");
        assert_eq!(Format::Tsv.write(&rows), "a\tb\n1,2\tx|y");
        assert_eq!(Format::Markdown.write(&rows), "| a | b |\n| --- | --- |\n| 1,2 | x\\|y |");
    }

    #[test]
    fn reference_links_find_their_definition() {
        assert_eq!(definition("see [w][1]\n\n[1]: <https://a.b/c> \"t\"", "1"), Some("https://a.b/c".into()));
        assert_eq!(definition("no definition", "1"), None);
    }

    #[test]
    fn margins_collapse_like_css() {
        assert_eq!(gap(false, &Block::Heading(2, vec![])), 24.);
        assert_eq!(gap(true, &Block::Paragraph(vec![])), 8.);
        assert_eq!(gap(false, &Block::Paragraph(vec![])), 16.);
        assert_eq!(gap(true, &Block::Rule), 24.);
    }
}
