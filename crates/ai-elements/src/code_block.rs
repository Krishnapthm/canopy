//! `CodeBlock`: code with an optional header, a copy button that turns into a check, optional line
//! numbers and a height to scroll in. Highlighting is the host's, through [`Highlighter`].

use std::{ops::Range, rc::Rc, time::Duration};

use gpui::{
    AnyElement, App, Axis, ClipboardItem, ElementId, Font, HighlightStyle, IntoElement, RenderOnce, ScrollHandle, SharedString,
    TextRun, Window, div, font, prelude::*, relative,
};
use gpui_base::ScrollableMask;

use crate::rich_text::RichText;
use crate::theme::{RADIUS_MD, RADIUS_LG};
use crate::{Button, ButtonSize, Icon, Tokens, Variant, u};

/// Colors `code` of language `lang`: sorted, non-overlapping byte ranges. Without one, code is plain.
pub type Highlighter = Rc<dyn Fn(&str, &str) -> Vec<(Range<usize>, HighlightStyle)>>;

/// How long the copy button shows its check.
const COPIED: Duration = Duration::from_secs(2);

/// A block of code. Plain, it is AI Elements' `CodeBlock`; [`Self::framed`] is the padded frame
/// streamdown draws inside markdown.
#[derive(IntoElement)]
pub struct CodeBlock {
    id: ElementId,
    code: SharedString,
    language: SharedString,
    title: Option<SharedString>,
    framed: bool,
    line_numbers: bool,
    max_height: Option<f32>,
    highlight: Option<Highlighter>,
    download: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
}

impl CodeBlock {
    pub fn new(id: impl Into<ElementId>, code: impl Into<SharedString>, language: impl Into<SharedString>) -> Self {
        Self { id: id.into(), code: code.into(), language: language.into(), title: None, framed: false, line_numbers: false,
            max_height: None, highlight: None, download: None }
    }
    /// Adds the header with this title and the copy button.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self { self.title = Some(title.into()); self }
    /// Streamdown's look: language label, floating actions, numbered lines.
    pub fn framed(mut self) -> Self { self.framed = true; self.line_numbers = true; self }
    pub fn line_numbers(mut self, on: bool) -> Self { self.line_numbers = on; self }
    /// Scrolls beyond this many CSS px.
    pub fn max_height(mut self, height: f32) -> Self { self.max_height = Some(height); self }
    pub fn highlight(mut self, highlight: Highlighter) -> Self { self.highlight = Some(highlight); self }
    /// Adds a download button beside the framed block's copy button; the host saves the file.
    pub fn on_download(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self { self.download = Some(Rc::new(f)); self }
}

/// A button that copies `text` and shows a check for two seconds. A timer runs only meanwhile.
pub(crate) fn copy_button(id: ElementId, text: SharedString, label: &'static str, window: &mut Window, cx: &mut App) -> (Button, bool) {
    let copied = window.use_keyed_state((id.clone(), "copied"), cx, |_, _| false);
    let on = *copied.read(cx);
    let button = Button::new(id).variant(Variant::Ghost).label(label).on_click(move |_, _, cx| {
        if *copied.read(cx) { return; }
        cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
        copied.update(cx, |c, cx| { *c = true; cx.notify(); });
        let copied = copied.downgrade();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(COPIED).await;
            copied.update(cx, |c, cx| { *c = false; cx.notify(); }).ok();
        }).detach();
    });
    (button, on)
}

/// `element` scrolling on one axis, leaving the other axis' wheel to the conversation.
pub(crate) fn scroller(id: ElementId, axis: Axis, max_height: Option<f32>, content: impl IntoElement, window: &mut Window, cx: &mut App) -> AnyElement {
    let handle = window.use_keyed_state((id.clone(), "scroll"), cx, |_, _| ScrollHandle::default()).read(cx).clone();
    let frame = div().id((id.clone(), "view")).w_full().min_w_0().track_scroll(&handle).map(|d| match axis {
        Axis::Horizontal => d.flex().overflow_hidden(),
        Axis::Vertical => d.overflow_hidden().when_some(max_height, |d, h| d.max_h(u(h))),
    });
    div().relative().w_full().min_w_0().child(frame.child(content)).child(ScrollableMask::new(axis, &handle).id((id, "mask"))).into_any_element()
}

pub(crate) fn runs(code: &str, spans: Vec<(Range<usize>, HighlightStyle)>, mono: Font, t: &Tokens) -> Vec<TextRun> {
    let run = |len: usize, style: HighlightStyle| {
        let mut font = mono.clone();
        font.weight = style.font_weight.unwrap_or(font.weight);
        font.style = style.font_style.unwrap_or(font.style);
        TextRun { len, font, color: style.color.unwrap_or(t.foreground), background_color: style.background_color,
            underline: style.underline, strikethrough: style.strikethrough }
    };
    let (mut out, mut at) = (vec![], 0);
    for (range, style) in spans {
        // The hook is the host's: ranges that overlap or split a character are skipped.
        if range.start < at || range.end > code.len() || !code.is_char_boundary(range.start) || !code.is_char_boundary(range.end) { continue; }
        if range.start > at { out.push(run(range.start - at, HighlightStyle::default())); }
        out.push(run(range.len(), style));
        at = range.end;
    }
    if at < code.len() { out.push(run(code.len() - at, HighlightStyle::default())); }
    out
}

impl RenderOnce for CodeBlock {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let code: SharedString = self.code.strip_suffix('\n').map_or_else(|| self.code.clone(), |c| c.to_owned().into());
        let spans = self.highlight.as_ref().map(|h| h(&code, &self.language)).unwrap_or_default();
        let mono = Font { features: crate::theme::no_ligatures(), ..font(t.font_mono.clone()) };
        // Streamdown's numbered lines are 20.5625 px: the counter's 13 px mono shares their baseline.
        let line = if self.framed { 20.5625 } else { 20. };
        let lines = code.split('\n').count();
        let numbers = self.line_numbers.then(|| {
            div().flex_none().w(u(if self.framed { 24. } else { 32. })).mr(u(16.)).flex().flex_col().items_end()
                .text_color(t.muted_foreground.opacity(0.5)).text_size(u(if self.framed { 13. } else { 14. }))
                .children((1..=lines).map(|n| div().h(u(line)).child(n.to_string())))
        });
        let text = RichText::new((self.id.clone(), "code"), code.clone(), runs(&code, spans, mono.clone(), &t));
        let row = div().flex_none().min_w(relative(1.)).flex().px(u(16.)).py(u(16.)).whitespace_nowrap().font(mono.clone())
            .text_size(u(14.)).line_height(u(line)).children(numbers).child(div().child(text));
        let mut body = scroller((self.id.clone(), "x").into(), Axis::Horizontal, None, row, window, cx);
        if let Some(height) = self.max_height {
            body = scroller((self.id.clone(), "y").into(), Axis::Vertical, Some(height), body, window, cx);
        }

        let (copy, copied) = copy_button((self.id.clone(), "copy").into(), code, "Copy Code", window, cx);
        let glyph = if copied { "check-lucide" } else { "copy-lucide" };
        let copy = copy.tooltip(if copied { "Copied" } else { "Copy Code" });

        let outer = div().id(self.id.clone()).relative().w_full().min_w_0().text_color(t.foreground);
        if !self.framed {
            let header = self.title.map(|title| {
                div().flex().items_center().justify_between().gap(u(8.)).px(u(12.)).py(u(8.)).border_b_1().border_color(t.border)
                    .bg(t.muted.opacity(0.8)).rounded_t(u(RADIUS_MD - 1.)).text_color(t.muted_foreground).text_size(u(12.)).line_height(u(16.))
                    .child(div().min_w_0().truncate().font(mono.clone()).child(title))
                    .child(div().flex_none().my(u(-4.)).mr(u(-4.)).child(copy.size(ButtonSize::Icon).child(Icon::new(glyph).size(14.))))
            });
            return outer.overflow_hidden().rounded(u(RADIUS_MD)).border_1().border_color(t.border).bg(t.background)
                .children(header).child(body);
        }
        let action = |button: Button, icon: &'static str| button.size(ButtonSize::IconXs).child(Icon::new(icon).color(t.muted_foreground));
        let actions = div().absolute().top(u(8.)).right(u(8.)).h(u(34.)).flex().items_center().gap(u(8.)).px(u(6.))
            .rounded(u(RADIUS_MD)).border_1().border_color(t.border)
            .children(self.download.map(|f| action(Button::new((self.id.clone(), "download")).variant(Variant::Ghost).label("Download file")
                .tooltip("Download file").on_click(move |_, window, cx| f(window, cx)), "download")))
            .child(action(copy, glyph));
        outer.flex().flex_col().gap(u(8.)).p(u(8.)).rounded(u(RADIUS_LG + 4.)).border_1().border_color(t.border)
            .child(div().h(u(32.)).flex().items_center().pl(u(4.)).font(mono).text_size(u(12.)).line_height(u(16.))
                .text_color(t.muted_foreground).child(div().min_w_0().truncate().child(SharedString::from(self.language.to_lowercase()))))
            .child(div().min_w_0().overflow_hidden().rounded(u(RADIUS_MD)).border_1().border_color(t.border).bg(t.background).child(body))
            .child(actions)
    }
}
