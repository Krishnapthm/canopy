//! The small pictures of attached files, for the composer and sent messages: made off the UI
//! thread from local files only, kept at card size. A file too large or broken to draw is a
//! plain card, never an error.

use std::path::Path;
use std::sync::Arc;

use ai_elements::Preview;
use gpui::RenderImage;
use image::{DynamicImage, ImageFormat};

use crate::brain::files;

/// Twice the card's picture, for a dense screen.
const THUMB: u32 = 128;
/// Larger files are not decoded for a preview.
const IMAGE_LIMIT: u64 = 40_000_000;
const PDF_LIMIT: u64 = 20_000_000;

fn render_image(picture: DynamicImage) -> Arc<RenderImage> {
    let mut rgba = picture.into_rgba8();
    // GPUI draws BGRA.
    rgba.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    Arc::new(RenderImage::new(vec![image::Frame::new(rgba)]))
}

fn picture(path: &Path) -> Option<Preview> {
    let data = std::fs::read(path).ok()?;
    let format = image::guess_format(&data).ok().filter(|f| *f != ImageFormat::Ico)?;
    let (picture, _) = files::decode(&data, format).ok()?;
    Some(Preview::Image(render_image(picture.resize_to_fill(THUMB, THUMB, image::imageops::FilterType::Triangle))))
}

/// The first page, drawn as the PDF pane draws it, and the page count.
fn pdf(path: &Path) -> Option<Preview> {
    let data = std::fs::read(path).ok()?;
    // The renderer reads untrusted bytes: a panic in it is a broken file.
    std::panic::catch_unwind(|| {
        let doc = gpui_pdf::parse(Arc::new(data)).ok()?;
        let &(width, height) = gpui_pdf::page_dims(&doc).first()?;
        // A page of any shape stays near the card's size.
        let scale = THUMB as f32 / width.max(height);
        if !(scale.is_finite() && scale > 0.) { return None; }
        let page = gpui_pdf::render_page(&doc, 0, scale).ok()?;
        Some(Preview::Pdf { page, pages: doc.pages().len() })
    }).ok()?
}

/// Reads and draws `path`. Blocking: call it off the UI thread.
pub(in crate::window) fn preview(path: &Path) -> Preview {
    let Ok(meta) = std::fs::metadata(path) else { return Preview::Missing };
    let size = meta.len();
    let kind = ai_elements::AttachmentKind::of(path);
    let drawn = if !meta.is_file() {
        None
    } else if kind == ai_elements::AttachmentKind::Image && size <= IMAGE_LIMIT {
        picture(path)
    } else if size <= PDF_LIMIT && super::canvas_view::has_pdf_header(path) {
        pdf(path)
    } else {
        None
    };
    drawn.unwrap_or(Preview::File { size })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_file_gets_its_card_and_a_broken_one_a_plain_card() {
        let dir = std::env::temp_dir().join(format!("canopy-previews-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str, bytes: &[u8]| { let path = dir.join(name); std::fs::write(&path, bytes).unwrap(); path };
        let shot = dir.join("shot.png");
        image::RgbImage::new(300, 100).save(&shot).unwrap();
        let Preview::Image(thumb) = preview(&shot) else { panic!("no thumbnail") };
        assert_eq!((thumb.size(0).width.0, thumb.size(0).height.0), (THUMB as i32, THUMB as i32));
        let doc = file("doc.pdf", b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 300]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n");
        assert!(matches!(preview(&doc), Preview::Pdf { pages: 1, .. }));
        assert!(matches!(preview(&file("broken.pdf", b"%PDF-1.4 nonsense")), Preview::File { .. }));
        assert!(matches!(preview(&file("broken.png", b"not a picture")), Preview::File { size: 13 }));
        assert!(matches!(preview(&file("deck.pptx", b"PK")), Preview::File { size: 2 }));
        assert!(matches!(preview(&dir.join("gone.png")), Preview::Missing));
    }
}
