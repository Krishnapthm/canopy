//! A diff: the lines of one file parsed from `git diff`, the exact part of a line that changed,
//! the rows a list draws (unified or split, unchanged stretches folded) and the parts that draw
//! them. The host reads the repository, colors the code and keeps what is folded.

use std::{collections::HashSet, ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, Font, HighlightStyle, Hsla, MouseButton, MouseDownEvent, Pixels, Point, SharedString,
    Stateful, TextRun, Window, div, font, linear_color_stop, linear_gradient, prelude::*,
};

use crate::code_block::runs;
use crate::rich_text::RichText;
use crate::{Button, ButtonSize, Icon, Tokens, Variant, u};

/// Unchanged lines kept beside a change; the rest folds.
const CONTEXT: usize = 3;
/// The most of one line that is kept.
const LINE: usize = 4000;
/// The longest changed middle, in words, that is matched word by word.
const WORDS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind { Context, Added, Removed }

/// Which version of the file a line number counts in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiffSide { Old, New }

#[derive(Clone, Debug)]
pub struct DiffLine {
    pub kind: LineKind,
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub text: SharedString,
    /// Syntax colors: sorted, non-overlapping byte ranges of `text`.
    pub spans: Vec<(Range<usize>, HighlightStyle)>,
    /// The exact parts that changed against the line this one replaced, or was replaced by.
    pub changed: Vec<Range<usize>>,
}

impl DiffLine {
    /// The side and number a comment on this line is kept under.
    pub fn place(&self) -> (DiffSide, u32) {
        match self.kind {
            LineKind::Removed => (DiffSide::Old, self.old.unwrap_or(0)),
            LineKind::Added | LineKind::Context => (DiffSide::New, self.new.unwrap_or(0)),
        }
    }
    /// The line's number on `side`, if it is on that side.
    pub fn number(&self, side: DiffSide) -> Option<u32> {
        match side { DiffSide::Old => self.old, DiffSide::New => self.new }
    }
}

/// One file's lines, with the whole file as context so any stretch can unfold.
#[derive(Clone, Debug, Default)]
pub struct FileDiff {
    pub lines: Vec<DiffLine>,
    /// The file has no text to compare.
    pub binary: bool,
    /// Lines beyond the limit were left out.
    pub cut: bool,
}

/// Text draws a tab as nothing: pad each to the next 4-column stop.
fn untab(line: &str) -> String {
    let (line, cut) = match line.char_indices().nth(LINE) { Some((at, _)) => (&line[..at], true), None => (line, false) };
    let mut out = String::with_capacity(line.len());
    for (i, part) in line.trim_end_matches('\r').split('\t').enumerate() {
        if i > 0 { out.push_str(&" ".repeat(4 - out.chars().count() % 4)); }
        out.push_str(part);
    }
    if cut { out.push_str("… (line truncated)"); }
    out
}

impl FileDiff {
    /// Reads one file's `git diff` output, keeping at most `max` lines.
    pub fn parse(text: &str, max: usize) -> Self {
        let mut diff = Self::default();
        let (mut old, mut new, mut in_hunk) = (0, 0, false);
        for line in text.split('\n') {
            if let Some(header) = line.strip_prefix("@@ -") {
                let number = |part: &str| part.split([',', ' ']).next().and_then(|n| n.parse().ok()).unwrap_or(0u32);
                old = number(header);
                new = header.split_once(" +").map_or(0, |(_, rest)| number(rest));
                in_hunk = true;
                continue;
            }
            if !in_hunk {
                diff.binary |= line.starts_with("Binary files ") || line.starts_with("GIT binary patch");
                continue;
            }
            let Some(mark) = line.chars().next() else { continue };
            let (kind, old_at, new_at) = match mark {
                ' ' => (LineKind::Context, Some(old), Some(new)),
                '-' => (LineKind::Removed, Some(old), None),
                '+' => (LineKind::Added, None, Some(new)),
                '\\' => continue,
                _ => { in_hunk = false; continue; }
            };
            if diff.lines.len() == max { diff.cut = true; break; }
            old += u32::from(old_at.is_some());
            new += u32::from(new_at.is_some());
            diff.lines.push(DiffLine { kind, old: old_at, new: new_at, text: untab(&line[1..]).into(), spans: vec![], changed: vec![] });
        }
        diff.mark_changed();
        diff
    }

    /// Marks, in each pair of a replaced line and its replacement, the part that differs.
    fn mark_changed(&mut self) {
        let mut at = 0;
        while at < self.lines.len() {
            let removed = self.lines[at..].iter().take_while(|l| l.kind == LineKind::Removed).count();
            let added = self.lines[at + removed..].iter().take_while(|l| l.kind == LineKind::Added).count();
            for i in 0..removed.min(added) {
                let (old, new) = changed_ranges(&self.lines[at + i].text, &self.lines[at + removed + i].text);
                self.lines[at + i].changed = old;
                self.lines[at + removed + i].changed = new;
            }
            at += (removed + added).max(1);
        }
    }
}

/// Words, single punctuation marks and runs of spaces, as byte ranges.
fn words(text: &str) -> Vec<Range<usize>> {
    let class = |c: char| if c.is_alphanumeric() || c == '_' { 0 } else if c == ' ' { 1 } else { 2 };
    let mut out: Vec<Range<usize>> = vec![];
    let mut last = 2;
    for (at, c) in text.char_indices() {
        let kind = class(c);
        match out.last_mut() {
            Some(word) if kind == last && kind != 2 => word.end = at + c.len_utf8(),
            _ => out.push(at..at + c.len_utf8()),
        }
        last = kind;
    }
    out
}

/// The parts of `old` and of `new` that differ: what the two share at both ends is left out, and
/// shared words between are too. Two lines with little in common get no marks: the whole line's
/// tint already says it changed.
pub fn changed_ranges(old: &str, new: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    let same = |a: (usize, char), b: (usize, char)| a.1 == b.1;
    let head = old.char_indices().zip(new.char_indices()).take_while(|(a, b)| same(*a, *b)).map(|(a, _)| a.1.len_utf8()).sum::<usize>();
    let tail = old[head..].chars().rev().zip(new[head..].chars().rev()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum::<usize>();
    let (a, b) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);
    let indent = old.len() - old.trim_start().len();
    let (wa, wb) = (words(a), words(b));
    let mut kept = vec![];
    if wa.len() <= WORDS && wb.len() <= WORDS {
        // The longest common subsequence of the words between.
        let width = wb.len() + 1;
        let mut length = vec![0u16; (wa.len() + 1) * width];
        for i in (0..wa.len()).rev() {
            for j in (0..wb.len()).rev() {
                length[i * width + j] = if a[wa[i].clone()] == b[wb[j].clone()] { length[(i + 1) * width + j + 1] + 1 }
                    else { length[(i + 1) * width + j].max(length[i * width + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < wa.len() && j < wb.len() {
            if a[wa[i].clone()] == b[wb[j].clone()] {
                kept.push((wa[i].clone(), wb[j].clone()));
                (i, j) = (i + 1, j + 1);
            } else if length[(i + 1) * width + j] >= length[i * width + j + 1] { i += 1; } else { j += 1; }
        }
    }
    // A shared scrap of a byte or two is no help to the reader: it counts as changed.
    let mut run = 0;
    for i in 0..=kept.len() {
        if i < kept.len() && i > 0 && kept[i - 1].0.end == kept[i].0.start && kept[i - 1].1.end == kept[i].1.start { continue; }
        if i > run && kept[i - 1].0.end - kept[run].0.start < 3 { for k in &mut kept[run..i] { *k = (0..0, 0..0); } }
        run = i;
    }
    kept.retain(|k| !k.0.is_empty());
    let shared = head.saturating_sub(indent) + tail + kept.iter().map(|(a, _)| a.len()).sum::<usize>();
    if shared * 2 < old.trim().len().max(new.trim().len()) { return (vec![], vec![]); }
    // The gaps between shared words; a shared scrap under three bytes joins its neighbours.
    let gaps = |len: usize, kept: &mut dyn Iterator<Item = Range<usize>>| {
        let mut out: Vec<Range<usize>> = vec![];
        let mut at = 0;
        let mut push = |range: Range<usize>| {
            if range.is_empty() { return; }
            match out.last_mut() {
                Some(last) if range.start - last.end < 3 => last.end = range.end,
                _ => out.push(range),
            }
        };
        for word in kept {
            push(at..word.start);
            at = word.end;
        }
        push(at..len);
        out.into_iter().map(|r| r.start + head..r.end + head).collect::<Vec<_>>()
    };
    (gaps(a.len(), &mut kept.iter().map(|k| k.0.clone())), gaps(b.len(), &mut kept.iter().map(|k| k.1.clone())))
}

/// One row of a file's body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffRow {
    /// `len` unchanged lines from line `start`, folded.
    Gap { start: usize, len: usize },
    Line(usize),
    /// Split view: the old line and the new one, level.
    Pair(Option<usize>, Option<usize>),
}

/// The body's rows. A stretch of unchanged lines folds unless its first line is in `open`, and
/// never around a line in `keep` (a commented one).
pub fn diff_rows(lines: &[DiffLine], split: bool, open: &HashSet<usize>, keep: &HashSet<usize>) -> Vec<DiffRow> {
    let mut rows = vec![];
    let mut at = 0;
    while at < lines.len() {
        let same = lines[at..].iter().take_while(|l| l.kind == LineKind::Context).count();
        if same > 0 {
            let from = if at == 0 { at } else { at + CONTEXT };
            let to = if at + same == lines.len() { at + same } else { (at + same).saturating_sub(CONTEXT) };
            let folds = to > from + 1 && !open.contains(&from) && !keep.iter().any(|k| (from..to).contains(k));
            let row = |i: usize| if split { DiffRow::Pair(Some(i), Some(i)) } else { DiffRow::Line(i) };
            if folds {
                rows.extend((at..from).map(row));
                rows.push(DiffRow::Gap { start: from, len: to - from });
                rows.extend((to..at + same).map(row));
            } else {
                rows.extend((at..at + same).map(row));
            }
            at += same;
            continue;
        }
        let removed = lines[at..].iter().take_while(|l| l.kind == LineKind::Removed).count();
        let added = lines[at + removed..].iter().take_while(|l| l.kind == LineKind::Added).count();
        if split {
            rows.extend((0..removed.max(added)).map(|i| {
                DiffRow::Pair((i < removed).then(|| at + i), (i < added).then(|| at + removed + i))
            }));
        } else {
            rows.extend((at..at + removed + added).map(DiffRow::Line));
        }
        at += removed + added;
    }
    rows
}

/// The colors of added and removed lines: the sign, the line's tint and the changed part's.
#[derive(Clone, Copy, Debug)]
pub struct DiffColors { pub added: Hsla, pub removed: Hsla, pub added_line: Hsla, pub removed_line: Hsla }

impl DiffColors {
    fn of(&self, kind: LineKind) -> Option<(Hsla, Hsla, &'static str)> {
        match kind {
            LineKind::Added => Some((self.added, self.added_line, "+")),
            LineKind::Removed => Some((self.removed, self.removed_line, "-")),
            LineKind::Context => None,
        }
    }
}

/// Opens a comment on a line.
pub type OnComment = Rc<dyn Fn(DiffSide, u32, Point<Pixels>, &mut Window, &mut App)>;
type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A line's mono row height, `12.5px / 1.65`.
const ROW: f32 = 20.625;

/// The sides of a file's block: every row between its header and its end stands in one.
pub fn diff_body(cx: &App) -> Div {
    let t = Tokens::of(cx);
    div().w_full().flex().flex_col().border_l_1().border_r_1().border_color(t.border).bg(t.surfaces.pane.background)
}

/// The foot of a file's block: its bottom padding, rounded corners and the space under it. A
/// folded block is its header alone, closed by this.
pub fn diff_end(folded: bool, cx: &App) -> Div {
    let t = Tokens::of(cx);
    let end = diff_body(cx).border_b_1().rounded_b(u(12.)).when(!folded, |d| d.h(u(7.)));
    div().w_full().pb(u(12.)).child(end.when(folded, |d| d.h(u(1.)).border_color(t.border)))
}

/// A file's header: it folds the file, and `Open file` goes to it. A right click opens the rest.
#[derive(IntoElement)]
pub struct DiffHeader {
    id: ElementId,
    name: SharedString,
    folder: SharedString,
    icon: SharedString,
    folded: bool,
    added: u32,
    removed: u32,
    colors: DiffColors,
    on_toggle: Option<OnClick>,
    on_open: Option<OnClick>,
    on_menu: Option<Rc<dyn Fn(Point<Pixels>, &mut Window, &mut App)>>,
}

impl DiffHeader {
    pub fn new(id: impl Into<ElementId>, path: &str, icon: impl Into<SharedString>, colors: DiffColors) -> Self {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        Self { id: id.into(), name: name.to_owned().into(), folder: folder.to_owned().into(), icon: icon.into(), folded: false,
            added: 0, removed: 0, colors, on_toggle: None, on_open: None, on_menu: None }
    }
    pub fn folded(mut self, folded: bool) -> Self { self.folded = folded; self }
    pub fn counts(mut self, added: u32, removed: u32) -> Self { self.added = added; self.removed = removed; self }
    pub fn on_toggle(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self { self.on_toggle = Some(Rc::new(f)); self }
    pub fn on_open(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self { self.on_open = Some(Rc::new(f)); self }
    pub fn on_menu(mut self, f: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static) -> Self { self.on_menu = Some(Rc::new(f)); self }
}

impl RenderOnce for DiffHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let toggle = self.on_toggle;
        let menu = self.on_menu;
        let title = div().id("fold").flex().flex_1().min_w_0().h(u(28.)).items_center().gap(u(8.)).cursor_pointer()
            .child(Icon::new(if self.folded { "chevron-right" } else { "chevron-down" }).size(12.).color(t.faint))
            .child(Icon::new(self.icon))
            .child(div().flex_none().max_w_full().truncate().child(self.name))
            .child(div().min_w_0().truncate().text_color(t.faint).child(self.folder))
            .when_some(toggle, |d, f| d.on_click(move |e, w, cx| f(e, w, cx)));
        div().id(self.id).w_full().h(u(41.)).flex().flex_none().items_center().gap(u(8.)).pl(u(10.)).pr(u(6.))
            .border_1().border_color(t.border).rounded_t(u(12.)).bg(t.surfaces.raised.background)
            .font_family(t.font_sans.clone()).text_size(u(13.)).line_height(u(18.85)).text_color(t.foreground)
            .when_some(menu, |d, f| d.on_mouse_down(MouseButton::Right, move |e: &MouseDownEvent, w, cx| { cx.stop_propagation(); f(e.position, w, cx) }))
            .child(title)
            .when(self.added > 0, |d| d.child(div().flex_none().text_color(self.colors.added).child(format!("+{}", self.added))))
            .when(self.removed > 0, |d| d.child(div().flex_none().text_color(self.colors.removed).child(format!("-{}", self.removed))))
            .when_some(self.on_open, |d, f| d.child(Button::new("open").variant(Variant::Ghost).size(ButtonSize::Sm).label("Open file")
                .child("Open file").on_click(move |e, w, cx| f(e, w, cx))))
    }
}

/// The folded line: how many lines it holds, and a click shows them.
pub fn diff_gap(id: impl Into<ElementId>, len: usize, on_open: impl Fn(&mut Window, &mut App) + 'static, cx: &App) -> Stateful<Div> {
    let t = Tokens::of(cx);
    div().id(id.into()).w_full().h(u(28.)).pt(u(4.)).pb(u(6.)).pl(u(24.)).pr(u(16.)).cursor_pointer()
        .font_family(t.font_sans.clone()).text_size(u(12.)).line_height(u(18.)).text_color(t.faint)
        .hover(|d| d.text_color(t.foreground))
        .child(format!("{len} unchanged line{}", if len == 1 { "" } else { "s" }))
        .on_click(move |_, window, cx| on_open(window, cx))
}

/// The `+` that shows beside a hovered line.
fn plus(group: SharedString, side: DiffSide, line: u32, on_comment: OnComment, t: &Tokens) -> Stateful<Div> {
    div().id("comment").absolute().left(u(4.)).top_0().size(u(20.)).flex().items_center().justify_center().rounded(u(6.))
        .bg(t.primary).cursor_pointer().occlude().opacity(0.).group_hover(group, |s| s.opacity(1.))
        .role(gpui::Role::Button).aria_label("Comment on this line")
        .child(Icon::new("plus").size(13.).color(t.primary_foreground))
        .on_click(move |e, window, cx| on_comment(side, line, e.position(), window, cx))
}

fn number(n: Option<u32>, width: f32, color: Hsla) -> Div {
    div().flex_none().w(u(width)).pr(u(10.)).flex().justify_end().text_color(color).children(n.map(|n| n.to_string()))
}

/// The line's text with its colors, the changed parts on a stronger tint. It wraps.
fn code(id: ElementId, line: &DiffLine, tint: Option<Hsla>, mono: &Font, t: &Tokens) -> AnyElement {
    let text: SharedString = if line.text.is_empty() { " ".into() } else { line.text.clone() };
    let spans = if line.text.is_empty() { vec![] } else { line.spans.clone() };
    let runs: Vec<TextRun> = runs(&text, spans, mono.clone(), t);
    let tints = tint.map(|color| line.changed.iter().map(|r| (r.clone(), color)).collect()).unwrap_or_default();
    RichText::new(id, text, runs).tints(tints).into_any_element()
}

fn mono(t: &Tokens) -> Font { Font { features: crate::theme::no_ligatures(), ..font(t.font_mono.clone()) } }

fn row(id: ElementId, t: &Tokens) -> Stateful<Div> {
    div().id(id).relative().w_full().flex().items_stretch().font_family(t.font_mono.clone()).text_size(u(12.5)).line_height(u(ROW)).text_color(t.foreground)
}

/// A unified row: the old number, the new one, the sign and the text.
pub fn diff_line(id: impl Into<ElementId>, line: &DiffLine, colors: DiffColors, on_comment: impl Into<Option<OnComment>>, cx: &App) -> Stateful<Div> {
    let t = Tokens::of(cx);
    let id = id.into();
    let group: SharedString = format!("{id:?}").into();
    let tint = colors.of(line.kind);
    let (side, at) = line.place();
    row(id, &t).group(group.clone()).min_h(u(ROW))
        .when_some(tint, |d, (_, line, _)| d.bg(line))
        .when(tint.is_none(), |d| d.hover(|d| d.bg(t.foreground.opacity(0.025))))
        .child(div().flex_none().w(u(14.)))
        .child(number(line.old, 36., t.faint))
        .child(number(line.new, 44., t.faint))
        .child(div().flex_none().w(u(18.)).text_color(tint.map_or(t.faint, |t| t.0)).children(tint.map(|t| t.2)))
        .child(div().flex_1().min_w_0().pr(u(14.)).child(code("text".into(), line, tint.map(|t| t.0.opacity(0.28)), &mono(&t), &t)))
        .children(on_comment.into().map(|on_comment| plus(group, side, at, on_comment, &t)))
}

/// A split row: the old line on the left, the new one on the right.
pub fn diff_pair(id: impl Into<ElementId>, old: Option<&DiffLine>, new: Option<&DiffLine>, colors: DiffColors, on_comment: OnComment, cx: &App) -> Stateful<Div> {
    let t = Tokens::of(cx);
    let id = id.into();
    let half = |side: DiffSide, line: Option<&DiffLine>| {
        let group: SharedString = format!("{id:?}-{side:?}").into();
        let tint = line.and_then(|l| colors.of(l.kind));
        let half = div().id(match side { DiffSide::Old => "old", DiffSide::New => "new" }).group(group.clone()).relative().flex_1().min_w_0().flex()
            .when(side == DiffSide::New, |d| d.border_l_1().border_color(t.border))
            .when_some(tint, |d, (_, line, _)| d.bg(line));
        let Some(line) = line else { return half };
        half.child(number(line.number(side), 42., t.faint))
            .child(div().flex_none().w(u(18.)).text_color(tint.map_or(t.faint, |t| t.0)).children(tint.map(|t| t.2)))
            .child(div().flex_1().min_w_0().pr(u(10.)).child(code("text".into(), line, tint.map(|t| t.0.opacity(0.28)), &mono(&t), &t)))
            .children(line.number(side).map(|at| plus(group, side, at, on_comment.clone(), &t)))
    };
    let (old, new) = (half(DiffSide::Old, old), half(DiffSide::New, new));
    row(id, &t).min_h(u(ROW)).child(old).child(new)
}

/// A changed file in a list: its icon, name, folder and line counts (or `mark`, when it has no
/// lines to count). The host adds the clicks.
pub fn change_row(id: impl Into<ElementId>, path: &str, icon: impl Into<SharedString>, added: u32, removed: u32, mark: &'static str,
    colors: DiffColors, selected: bool, cx: &App,
) -> Stateful<Div> {
    let t = Tokens::of(cx);
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let panel = t.surfaces.panel.background;
    let (rest, hover) = (if selected { panel.blend(t.selected) } else { panel }, panel.blend(if selected { t.selected } else { t.accent }));
    let id = id.into();
    let group: SharedString = format!("{id:?}").into();
    let fade = |color: Hsla| linear_gradient(90., linear_color_stop(color.opacity(0.), 0.), linear_color_stop(color, 1.));
    let tone = if selected { t.foreground } else { t.muted_foreground };
    div().id(id).group(group.clone()).w_full().h(u(30.)).flex().items_center().gap(u(7.)).px(u(8.)).rounded(u(8.)).cursor_pointer()
        .text_size(u(13.)).line_height(u(18.)).text_color(tone).bg(rest).hover(|d| d.bg(hover))
        .child(Icon::new(icon).color(tone))
        .child(div().relative().flex_1().min_w_0().h(u(18.)).overflow_hidden().flex().gap(u(4.)).whitespace_nowrap()
            .child(div().flex_none().child(name.to_owned()))
            .child(div().flex_none().text_color(t.faint).child(folder.to_owned()))
            // Text that runs under the counts fades into the row.
            .child(div().absolute().top_0().bottom_0().right_0().w(u(14.)).bg(fade(rest)).group_hover(group, |d| d.bg(fade(hover)))))
        .child(div().flex_none().flex().gap(u(3.)).text_color(t.faint).map(|d| if added + removed == 0 { d.child(mark) } else {
            d.child(div().text_color(colors.added).child(format!("+{added}")))
                .child(div().text_color(colors.removed).child(format!("-{removed}")))
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIFF: &str = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,12 +1,13 @@\n a\n b\n c\n d\n e\n f\n g\n-let x = old(1);\n-gone\n+let x = new(1);\n+more\n+\ttabbed\n h\n i\n j\n k\n\\ No newline at end of file\n";

    fn texts(ranges: &[Range<usize>], line: &str) -> Vec<String> { ranges.iter().map(|r| line[r.clone()].to_owned()).collect() }

    #[test]
    fn lines_are_numbered_on_their_own_side() {
        let diff = FileDiff::parse(DIFF, 100);
        let at = |i: usize| { let l = &diff.lines[i]; (l.kind, l.old, l.new, l.text.to_string()) };
        assert_eq!(diff.lines.len(), 16);
        assert_eq!(at(7), (LineKind::Removed, Some(8), None, "let x = old(1);".into()));
        assert_eq!(at(9), (LineKind::Added, None, Some(8), "let x = new(1);".into()));
        assert_eq!(at(11), (LineKind::Added, None, Some(10), "    tabbed".into()));
        assert_eq!(at(12), (LineKind::Context, Some(10), Some(11), "h".into()));
        assert!(!diff.cut && !diff.binary);
        assert!(FileDiff::parse(DIFF, 3).cut);
        assert!(FileDiff::parse("diff --git a/x b/x\nBinary files a/x and b/x differ\n", 10).binary);
    }

    #[test]
    fn only_the_part_that_changed_is_marked() {
        for (old, new, was, is) in [
            ("pub fn pan(&mut self, dx: f32, dy: f32) {", "pub fn pan(&mut self, d: Point) {", vec!["x: f32, dy: f32"], vec![": Point"]),
            ("    self.x -= dx / self.zoom;", "    self.x -= d[0] / self.zoom;", vec!["x"], vec!["[0]"]),
            ("fit(viewport: Point) -> f32", "fit(viewport: Point, left: f32) -> f32", vec![], vec![", left: f32"]),
            ("alpha(one) + beta", "gamma(one) + delta", vec!["alpha", "be"], vec!["gamma", "del"]),
            ("completely different", "nothing alike here", vec![], vec![]),
            ("    viewport[0] - 2. * FIT_PAD", "    let free = viewport[0] - left - right;", vec![], vec![]),
            ("héllo wörld", "héllo wérld", vec!["ö"], vec!["é"]),
        ] {
            let (a, b) = changed_ranges(old, new);
            assert_eq!(texts(&a, old), was, "{old}");
            assert_eq!(texts(&b, new), is, "{new}");
        }
    }

    #[test]
    fn unchanged_stretches_fold_and_split_lines_stand_level() {
        let diff = FileDiff::parse(DIFF, 100);
        let (none, lines) = (HashSet::new(), &diff.lines);
        let unified = diff_rows(lines, false, &none, &none);
        assert_eq!(unified[0], DiffRow::Gap { start: 0, len: 4 });
        assert_eq!(unified.last(), Some(&DiffRow::Line(15)), "one line past the context is not worth folding");
        assert_eq!(diff_rows(lines, false, &HashSet::from([0]), &none).len(), lines.len(), "opened");
        assert_eq!(diff_rows(lines, false, &none, &HashSet::from([1])).len(), lines.len(), "a commented line shows");
        let split = diff_rows(lines, true, &none, &none);
        assert_eq!(&split[4..7], &[DiffRow::Pair(Some(7), Some(9)), DiffRow::Pair(Some(8), Some(10)), DiffRow::Pair(None, Some(11))]);
    }
}
