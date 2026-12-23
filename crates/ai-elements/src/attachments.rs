//! AI Elements' `Attachments` in its `inline` variant: a wrapping row of chips, each with an image
//! preview or a file icon, the name and a remove button that shows while the chip is hovered.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use gpui::{App, ElementId, FontWeight, IntoElement, ObjectFit, RenderOnce, Role, SharedString, StyledImage as _, Window, div, img, prelude::*};
use gpui_base::transition;

use crate::theme::RADIUS_MD;
use crate::{Icon, Tokens, color_transition, ring, u};

/// What an attachment is, which decides its preview and fallback icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachmentKind { Image, Video, Audio, Document, Unknown }

impl AttachmentKind {
    /// The kind a file name says it is, as a browser guesses a media type from the extension.
    pub fn of(path: &Path) -> Self {
        let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        match ext.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "tif" | "tiff" | "avif" | "ico" => Self::Image,
            "mp4" | "mov" | "webm" | "mkv" | "avi" | "m4v" => Self::Video,
            "mp3" | "wav" | "ogg" | "flac" | "m4a" | "aac" | "opus" => Self::Audio,
            "pdf" | "txt" | "md" | "json" | "csv" | "html" | "xml" | "toml" | "yaml" | "yml" | "rs" | "js" | "ts" | "tsx" | "jsx" | "py" | "go" | "c" | "h" | "cpp" | "java" | "sh" | "css" | "log" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "zip" => Self::Document,
            _ => Self::Unknown,
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Video => "video",
            Self::Audio => "music-2",
            Self::Document => "file-text",
            Self::Unknown => "paperclip",
        }
    }
}

/// One file waiting to be sent, or shown with a sent message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    pub id: SharedString,
    pub name: SharedString,
    pub path: PathBuf,
    pub kind: AttachmentKind,
}

impl Attachment {
    /// The attachment for a local file, with a fresh id so the same file can be added twice.
    pub fn from_path(path: impl Into<PathBuf>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = path.into();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let kind = AttachmentKind::of(&path);
        let name = match (name.is_empty(), kind) {
            (false, _) => name,
            (true, AttachmentKind::Image) => "Image".into(),
            (true, _) => "Attachment".into(),
        };
        Self { id: format!("file-{}", NEXT.fetch_add(1, Ordering::Relaxed)).into(), name: name.into(), path, kind }
    }
}

type OnRemove = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// The `inline` attachment row. Chips are never wider than the row; long names truncate.
#[derive(IntoElement)]
pub struct Attachments {
    items: Vec<Attachment>,
    names: bool,
    on_remove: Option<OnRemove>,
}

impl Attachments {
    pub fn new(items: impl IntoIterator<Item = Attachment>) -> Self { Self { items: items.into_iter().collect(), names: true, on_remove: None } }
    /// Whether chips carry `AttachmentInfo`, the file name. The chatbot example leaves it out.
    pub fn names(mut self, names: bool) -> Self { self.names = names; self }
    /// Gives every chip a remove button, called with the attachment's id.
    pub fn on_remove(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self { self.on_remove = Some(Rc::new(f)); self }
}

impl RenderOnce for Attachments {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (names, on_remove) = (self.names, self.on_remove);
        div().flex().flex_wrap().items_start().gap(u(8.)).min_w_0().max_w_full()
            .children(self.items.into_iter().map(|data| Chip { data, names, on_remove: on_remove.clone() }))
    }
}

#[derive(IntoElement)]
struct Chip { data: Attachment, names: bool, on_remove: Option<OnRemove> }

impl RenderOnce for Chip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let id = ElementId::Name(format!("attachment-{}", self.data.id).into());
        let hovered = window.use_keyed_state((id.clone(), "hover"), cx, |_, _| false);
        let over = *hovered.read(cx);
        let hover_bg = if t.dark { t.accent.opacity(0.5) } else { t.accent };
        let bg = transition((id.clone(), "bg"), if over { hover_bg } else { hover_bg.opacity(0.) }, color_transition(), window, cx);
        let text = transition((id.clone(), "text"), if over { t.accent_foreground } else { window.text_style().color }, color_transition(), window, cx);
        let shown = transition((id.clone(), "remove"), if over { 1.0f32 } else { 0. }, color_transition(), window, cx);
        let rem = window.rem_size();
        let muted = t.muted_foreground;
        let fallback = move |kind: AttachmentKind| Icon::new(kind.icon()).size(12.).color(muted).into_any_element();
        let kind = self.data.kind;
        let preview = div().size(u(20.)).flex_none().flex().items_center().justify_center().overflow_hidden().rounded(u(4.)).bg(t.background)
            .child(if kind == AttachmentKind::Image {
                img(self.data.path.clone()).size(u(20.)).rounded(u(4.)).object_fit(ObjectFit::Cover).with_fallback(move || fallback(kind)).into_any_element()
            } else {
                fallback(kind)
            });
        let ring_shadow = vec![ring(t.ring.opacity(0.5), rem)];
        let remove = self.on_remove.map(|f| {
            let target = self.data.id.clone();
            gpui_base::Button::new((id.clone(), "remove"))
                .accessibility_label("Remove")
                .w(u(24.)).h(u(20.)).flex_none().flex().items_center().justify_center().rounded(u(4.))
                .cursor_pointer().opacity(shown)
                .hover(move |s| s.bg(hover_bg))
                .focus_visible(move |s| s.opacity(1.).shadow(ring_shadow))
                .on_click(move |_, window, cx| { cx.stop_propagation(); f(&target, window, cx) })
                .child(Icon::new("x").size(10.))
        });
        div().id(id).role(Role::Group).aria_label(self.data.name.clone())
            .flex().items_center().gap(u(6.)).h(u(32.)).min_w_0().max_w_full().px(u(6.))
            .rounded(u(RADIUS_MD)).border_1().border_color(t.border).bg(bg).text_color(text)
            .text_size(u(14.)).line_height(u(20.)).font_weight(FontWeight::MEDIUM).cursor_pointer()
            .on_hover(move |over, _, cx| hovered.update(cx, |h, cx| if *h != *over { *h = *over; cx.notify(); }))
            .child(preview)
            .when(self.names, |d| d.child(div().min_w_0().flex_1().truncate().child(self.data.name.clone())))
            .children(remove)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_and_name_come_from_the_path() {
        let shot = Attachment::from_path("/tmp/Canvas-Shot.PNG");
        assert_eq!((shot.kind, shot.name.as_ref()), (AttachmentKind::Image, "Canvas-Shot.PNG"));
        assert_eq!(Attachment::from_path("/tmp/notes.pdf").kind, AttachmentKind::Document);
        assert_eq!(Attachment::from_path("/tmp/blob").kind, AttachmentKind::Unknown);
        assert_ne!(Attachment::from_path("a").id, Attachment::from_path("a").id);
    }
}
