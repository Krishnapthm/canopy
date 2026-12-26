//! The canvas's dot grid: dots of 1 px radius, `SPACING` screen px apart at every zoom, in the text
//! color at 9%, moving with the canvas as it pans. It is one small picture repeated, so a frame
//! costs a couple of dozen textured quads and nothing is rebuilt while the theme and scale stay.
use super::*;
use std::cell::RefCell;

const SPACING: f32 = 22.;
const RADIUS: f32 = 1.;
const ALPHA: f32 = 0.09;
/// Dots along one side of the repeated picture: 264 px, about 1 MB at 2x.
const PERIODS: u32 = 12;
const TILE: f32 = SPACING * PERIODS as f32;

/// The color and scale a tile was drawn for, and the tile.
type Cached = ([u8; 3], u32, Arc<gpui::RenderImage>);

thread_local! { static CACHE: RefCell<Option<Cached>> = const { RefCell::new(None) }; }

/// One tile as BGRA, a dot in the middle of each cell.
fn tile(bgr: [u8; 3], scale: f32) -> image::RgbaImage {
    let side = (TILE * scale).round() as u32;
    let cell = side as f32 / PERIODS as f32;
    let radius = RADIUS * scale;
    image::RgbaImage::from_fn(side, side, |x, y| {
        let at = |v: u32| (v as f32 + 0.5) % cell - cell / 2.;
        let covered = (radius + 0.5 - at(x).hypot(at(y))).clamp(0., 1.);
        image::Rgba([bgr[0], bgr[1], bgr[2], (covered * ALPHA * 255.).round() as u8])
    })
}

/// The top-left corners, from the canvas's, of the tiles that cover a canvas `size` whose world
/// origin is drawn at `at` (screen px).
fn tiles(size: [f32; 2], at: [f32; 2]) -> impl Iterator<Item = [f32; 2]> {
    let start = |v: f32| v.rem_euclid(SPACING) - SPACING;
    let [x0, y0] = [start(at[0]), start(at[1])];
    let count = |from: f32, len: f32| ((len - from) / TILE).ceil().max(0.) as usize;
    let (across, down) = (count(x0, size[0]), count(y0, size[1]));
    (0..down).flat_map(move |row| (0..across).map(move |column| [x0 + column as f32 * TILE, y0 + row as f32 * TILE]))
}

/// The layer under the panes.
pub(super) fn layer(camera: canophy::Camera, color: Hsla) -> impl IntoElement {
    let dots = gpui::canvas(|_, _, _| {}, move |bounds, _, window, cx| {
        let rgba = gpui::Rgba::from(color);
        let bgr = [rgba.b, rgba.g, rgba.r].map(|c| (c * 255.).round() as u8);
        let scale = window.scale_factor();
        let key = (bgr, (scale * 100.) as u32);
        let cached = CACHE.with_borrow(|cache| cache.as_ref().filter(|(c, s, _)| (*c, *s) == key).map(|(.., image)| image.clone()));
        let image = cached.unwrap_or_else(|| {
            let image = Arc::new(gpui::RenderImage::new(smallvec::smallvec![image::Frame::new(tile(bgr, scale))]));
            if let Some((.., old)) = CACHE.replace(Some((key.0, key.1, image.clone()))) { cx.drop_image(old, Some(window)); }
            image
        });
        let at = camera.to_screen([0., 0.]);
        let side = px(TILE);
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            for [x, y] in tiles([bounds.size.width.into(), bounds.size.height.into()], at) {
                let place = Bounds::new(bounds.origin + point(px(x), px(y)), gpui::size(side, side));
                if let Err(e) = window.paint_image(place, place, gpui::Corners::default(), image.clone(), 0, false) {
                    tracing::warn!("canvas dots: {e}");
                    break;
                }
            }
        });
    }).size_full();
    div().debug_selector(|| "canvas-dots".into()).absolute().top_0().left_0().size_full().child(dots)
}

#[cfg(test)]
mod tests {
    use super::{TILE, tile, tiles};

    #[test]
    fn a_frame_of_dots_is_a_few_dozen_quads_of_one_small_picture() {
        // A 2880x1800 window at 2x, however far the canvas is panned.
        for at in [[0., 0.], [-13.5, 7.], [-1e6, 1e6]] {
            let quads: Vec<_> = tiles([1440., 900.], at).collect();
            assert!(quads.len() <= 35, "{}", quads.len());
            assert!(quads.iter().any(|q| q[0] <= 0. && q[1] <= 0.), "the corner is covered");
            assert!(quads.iter().any(|q| q[0] + TILE >= 1440. && q[1] + TILE >= 900.), "and the far one");
        }
        let image = tile([255; 3], 2.);
        assert_eq!(image.as_raw().len(), 528 * 528 * 4);
        // 144 dots of 2 px radius, the rest clear.
        assert!(image.pixels().all(|p| p.0[3] <= 23));
        assert_eq!(image.get_pixel(0, 0).0[3], 0);
        assert_eq!(image.get_pixel(22, 22).0[3], 23);
    }
}
