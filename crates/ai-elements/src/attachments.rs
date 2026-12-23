//! AI Elements' `Attachments`: a wrapping row of previews, as Claude draws them. A picture is a
//! square thumbnail, a PDF a card with its first page and page count, any other file a card with
//! its extension, name and size. All are one height, so a preview that arrives moves nothing. A
//! round remove button shows at the top right on hover and keyboard focus.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use gpui::{AnyElement, App, ElementId, FontWeight, IntoElement, ObjectFit, RenderImage, RenderOnce, Role, SharedString, StyledImage as _, Window, div, img, prelude::*};

use crate::theme::RADIUS_LG;
use crate::{Icon, Tokens, ring, u};

/// What an attachment is, by its name: what a card draws before its preview is made.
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

/// What the host made of the file, off the UI thread.
#[derive(Clone, Debug, Default)]
pub enum Preview {
    /// Not made yet: the card already has its size.
    #[default] Loading,
    Image(Arc<RenderImage>),
    Pdf { page: Arc<RenderImage>, pages: usize },
    /// Any other file, or one too large or broken to draw.
    File { size: u64 },
    Missing,
}

/// The preview of an attachment, asked for on every draw: the host caches.
pub type Previews = Rc<dyn Fn(&Attachment, &mut App) -> Preview>;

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

/// A size as a file manager writes it.
fn size_text(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{} KB", bytes / 1_000),
        1_000_000..1_000_000_000 => format!("{:.1} MB", bytes as f64 / 1e6),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}

type OnRemove = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;
type OnOpen = Rc<dyn Fn(&Attachment, &mut Window, &mut App)>;

/// The attachment row. Cards are never wider than the row; long names truncate.
#[derive(IntoElement)]
pub struct Attachments {
    items: Vec<Attachment>,
    previews: Option<Previews>,
    on_open: Option<OnOpen>,
    on_remove: Option<OnRemove>,
    end: bool,
}

impl Attachments {
    pub fn new(items: impl IntoIterator<Item = Attachment>) -> Self { Self { items: items.into_iter().collect(), previews: None, on_open: None, on_remove: None, end: false } }
    pub fn previews(mut self, previews: Previews) -> Self { self.previews = Some(previews); self }
    /// A card was clicked, or activated from the keyboard.
    pub fn on_open(mut self, f: impl Fn(&Attachment, &mut Window, &mut App) + 'static) -> Self { self.on_open = Some(Rc::new(f)); self }
    /// Gives every card a remove button, called with the attachment's id.
    pub fn on_remove(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self { self.on_remove = Some(Rc::new(f)); self }
    /// Aligns the row to the right, as under a sent message.
    pub fn end(mut self) -> Self { self.end = true; self }
}

/// The height of every card, and the side of a picture.
const SIDE: f32 = 64.;

impl RenderOnce for Attachments {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { items, previews, on_open, on_remove, end } = self;
        let cards: Vec<_> = items.into_iter().map(|data| {
            let preview = previews.as_ref().map_or_else(Preview::default, |f| f(&data, cx));
            Card { data, preview, on_open: on_open.clone(), on_remove: on_remove.clone() }
        }).collect();
        // The padding holds the remove buttons, which hang over the corners.
        let removable = on_remove.is_some();
        div().flex().flex_wrap().items_start().gap(u(8.)).w_full().min_w_0()
            .when(removable, |d| d.pt(u(6.)).pr(u(6.)))
            .when(end, |d| d.justify_end())
            .children(cards)
    }
}

#[derive(IntoElement)]
struct Card { data: Attachment, preview: Preview, on_open: Option<OnOpen>, on_remove: Option<OnRemove> }

impl RenderOnce for Card {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let Self { data, preview, on_open, on_remove } = self;
        let id = ElementId::Name(format!("attachment-{}", data.id).into());
        let hovered = window.use_keyed_state((id.clone(), "hover"), cx, |_, _| false);
        let focus = window.use_keyed_state((id.clone(), "focus"), cx, |_, cx| cx.focus_handle()).read(cx).clone();
        let shown = *hovered.read(cx) || focus.contains_focused(window, cx);
        let rem = window.rem_size();
        let ring_color = t.ring.opacity(0.5);

        let thumb = |image: Arc<RenderImage>| img(image).size_full().object_fit(ObjectFit::Cover).rounded(u(RADIUS_LG - 4.));
        let square = matches!(preview, Preview::Image(_)) || matches!(preview, Preview::Loading) && data.kind == AttachmentKind::Image;
        let ext = data.path.extension().map(|e| e.to_string_lossy().to_uppercase()).filter(|e| e.len() <= 5);
        let detail = match &preview {
            Preview::Pdf { pages: 1, .. } => "1 page".to_owned(),
            Preview::Pdf { pages, .. } => format!("{pages} pages"),
            Preview::File { size } => size_text(*size),
            Preview::Missing => "File is gone".to_owned(),
            Preview::Image(_) | Preview::Loading => String::new(),
        };
        let spoken = [data.name.as_ref(), &detail].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
        let body: AnyElement = match preview {
            Preview::Image(image) => thumb(image).rounded(u(RADIUS_LG)).into_any_element(),
            _ if square => div().size_full().flex().items_center().justify_center().child(Icon::new("image").color(t.muted_foreground)).into_any_element(),
            preview => {
                let picture = div().w(u(40.)).h(u(48.)).flex_none().flex().flex_col().items_center().justify_center().gap(u(4.)).rounded(u(RADIUS_LG - 4.)).overflow_hidden();
                let picture = match &preview {
                    Preview::Pdf { page, .. } => picture.bg(gpui::white()).border_1().border_color(t.border).child(thumb(page.clone())),
                    other => picture.border_1().border_color(t.input)
                        .child(Icon::new(if matches!(other, Preview::Missing) { "triangle-alert" } else { data.kind.icon() }).color(t.muted_foreground))
                        .children(ext.map(|ext| div().text_size(u(9.)).line_height(u(11.)).font_weight(FontWeight::SEMIBOLD).text_color(t.muted_foreground).child(ext))),
                };
                div().size_full().flex().items_center().gap(u(10.)).px(u(8.))
                    .child(picture)
                    .child(div().flex().flex_col().flex_1().min_w_0()
                        .child(div().truncate().text_size(u(13.)).line_height(u(18.)).font_weight(FontWeight::MEDIUM).child(data.name.clone()))
                        .child(div().truncate().text_size(u(12.)).line_height(u(16.)).text_color(t.muted_foreground).child(detail)))
                    .into_any_element()
            }
        };
        let open = data.clone();
        let card = gpui_base::Button::new((id.clone(), "open")).accessibility_label(spoken)
            .size_full().rounded(u(RADIUS_LG)).overflow_hidden().bg(t.secondary).text_color(t.foreground)
            .border_1().border_color(t.border).text_left()
            .when(on_open.is_some(), |b| b.cursor_pointer())
            .focus_visible(move |s| s.shadow(vec![ring(ring_color, rem)]))
            .when_some(on_open, |b, f| b.on_click(move |_, window, cx| { cx.stop_propagation(); f(&open, window, cx) }))
            .child(body);
        let remove = on_remove.map(|f| {
            let target = data.id.clone();
            gpui_base::Button::new((id.clone(), "remove"))
                .accessibility_label(format!("Remove {}", data.name))
                .debug_selector(|| "attachment-remove".into())
                .absolute().top(u(-6.)).right(u(-6.)).size(u(20.)).flex().items_center().justify_center().rounded_full()
                .bg(t.background).border_1().border_color(t.input).text_color(t.foreground)
                .cursor_pointer().opacity(if shown { 1. } else { 0. })
                .focus_visible(move |s| s.opacity(1.).shadow(vec![ring(ring_color, rem)]))
                .on_click(move |_, window, cx| { cx.stop_propagation(); f(&target, window, cx) })
                .child(Icon::new("x").size(12.))
        });
        div().id(id).role(Role::Group).aria_label(data.name.clone()).track_focus(&focus)
            .debug_selector(|| "attachment".into())
            .relative().flex_none().h(u(SIDE)).w(u(if square { SIDE } else { 196. })).max_w_full()
            .on_hover(move |over, _, cx| hovered.update(cx, |h, cx| if *h != *over { *h = *over; cx.notify(); }))
            .child(card)
            .children(remove)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_name_and_size_come_from_the_file() {
        let shot = Attachment::from_path("/tmp/Canvas-Shot.PNG");
        assert_eq!((shot.kind, shot.name.as_ref()), (AttachmentKind::Image, "Canvas-Shot.PNG"));
        assert_eq!(Attachment::from_path("/tmp/notes.pdf").kind, AttachmentKind::Document);
        assert_eq!(Attachment::from_path("/tmp/blob").kind, AttachmentKind::Unknown);
        assert_ne!(Attachment::from_path("a").id, Attachment::from_path("a").id);
        assert_eq!([size_text(5), size_text(2_400), size_text(13_700_000)], ["5 B", "2 KB", "13.7 MB"]);
    }
}
