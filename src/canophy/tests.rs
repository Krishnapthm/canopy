//! Tests for canophy: the unit laws of each rule, then the invariants checked after random
//! operation sequences.
use super::camera::{Camera, ZOOMS, focus_fit, reveal, visible, widen, zoom_range};
use super::rules::*;
use super::check::{self, Violation};
use super::step::{Intent, Viewport, step};
use super::units::{Point, Rect};
use crate::canvas::{Document, Kind, Pane};
use proptest::prelude::*;

/// The gap the layout tests leave between panes.
const GAP: f32 = 24.;

#[test]
fn reveal_centers_a_pane_only_when_it_is_off_screen() {
    let camera = Camera::new(0., 0., 1.);
    assert_eq!(reveal(camera, [10., 10., 100., 100.], [0., 0., 800., 600.], camera.zoom()), None);
    let to = reveal(camera, [1000., 0., 200., 100.], [0., 0., 800., 600.], camera.zoom()).unwrap();
    assert_eq!(to.to_screen([1100., 50.]), [400., 300.]);
}

/// The `Open` law: a pane the person opens comes to 100%, centered in the part no chrome covers,
/// even when it was already on screen at another zoom.
#[test]
fn opening_eases_to_full_size_centered_in_the_open_part() {
    let camera = Camera::new(0., 0., 0.5);
    let open = [200., 40., 600., 560.];
    let to = reveal(camera, [100., 100., 200., 100.], open, 1.).unwrap();
    assert_eq!(to.zoom(), 1.);
    assert_eq!(to.to_screen([200., 150.]), [500., 320.]);
    assert_eq!(reveal(to, [100., 100., 200., 100.], open, 1.), None);
}

fn entry_doc() -> Document {
    let mut doc = Document { camera: Camera::new(0., 0., 0.5), ..Document::default() };
    doc.panes.push(Pane { id: "p1".into(), kind: Kind::File { path: "/a.md".into(), role: crate::canvas::FileRole::Doc },
        rect: [1000., 100., 200., 100.].into(), z: 1, space: None, color: None, pinned: None });
    doc
}

#[test]
fn entering_then_leaving_restores_the_exact_camera() {
    let mut doc = entry_doc();
    let before = doc.camera;
    let view = Viewport::whole([800., 600.]);
    step(&mut doc, Intent::EnterZoom { id: "p1".into(), enabled: true }, &view);
    let fitted = doc.camera;
    assert_eq!(fitted.zoom(), 1.);
    step(&mut doc, Intent::LeaveZoom { before, fitted }, &view);
    assert_eq!(doc.camera, before);
}

#[test]
fn leaving_after_a_pan_keeps_the_new_camera() {
    let mut doc = entry_doc();
    let before = doc.camera;
    let view = Viewport::whole([800., 600.]);
    step(&mut doc, Intent::EnterZoom { id: "p1".into(), enabled: true }, &view);
    let fitted = doc.camera;
    step(&mut doc, Intent::Pan([40., 0.]), &view);
    let moved = doc.camera;
    step(&mut doc, Intent::LeaveZoom { before, fitted }, &view);
    assert_eq!(doc.camera, moved);
}

#[test]
fn disabled_zoom_on_enter_keeps_the_camera() {
    let mut doc = entry_doc();
    let before = doc.camera;
    step(&mut doc, Intent::EnterZoom { id: "p1".into(), enabled: false }, &Viewport::whole([800., 600.]));
    assert_eq!(doc.camera, before);
}

#[test]
fn spacing_is_deterministic_pinned_and_returns_to_rest() {
    let rest = [[0.,0.,100.,50.],[124.,0.,100.,50.],[248.,0.,100.,50.],[124.,74.,100.,50.]];
    let pin = [100.,0.,100.,50.];
    let result = solve(&rest,0,pin,GAP, |_| false);
    assert_eq!(result,solve(&rest,0,pin,GAP, |_| false));
    assert_eq!(result[0],pin);
    for i in 0..result.len() { for j in 0..i { assert!(separated(result[i],result[j],GAP)); } }
    assert_eq!(solve(&rest,0,rest[0],GAP, |_| false),rest);
    assert_eq!(solve(&[],0,pin,GAP, |_| false),Vec::<Rect>::new());
}

#[test]
fn arrange_layouts_keep_gap_sizes_and_parent_layers() {
    let rects = [[80.,30.,100.,40.],[0.,0.,70.,90.],[0.,50.,150.,60.],[0.,50.,30.,100.]];
    let parents = [None,Some(0),Some(0),Some(1)];
    for layout in ["tidy","row","column","wires"] {
        let result = arrange(&rects,&parents,&[], layout, 24.);
        assert_eq!(result,arrange(&rects,&parents,&[], layout, 24.));
        for i in 0..result.len() {
            assert_eq!(&result[i][2..],&rects[i][2..]);
            for j in 0..i { assert!(separated(result[i],result[j],GAP),"{layout}: {result:?}"); }
        }
        if layout == "wires" { assert!(result[0][0]<result[1][0] && result[1][0]<result[3][0]); assert_eq!(result[1][0],result[2][0]); }
    }
    let cycle = arrange(&rects,&[Some(1),Some(0),Some(2),None],&[], "wires", 24.);
    for i in 0..cycle.len() { for j in 0..i { assert!(separated(cycle[i],cycle[j],GAP)); } }
}

#[test]
fn tidy_puts_wired_cells_next_to_each_other() {
    // Four in reading order; 0 is wired to 3, so 3 comes second, beside 0 in the 2-column grid.
    let rects = [[0.,0.,100.,40.],[200.,0.,100.,40.],[0.,100.,100.,40.],[200.,100.,100.,40.]];
    let out = arrange(&rects,&[None;4],&[(3,0)],"tidy", 24.);
    assert_eq!(out[3][1],out[0][1]);
    assert!(out[3][0] > out[0][0]);
}

#[test]
fn fifty_cells_solve_quickly() {
    let rest: Vec<_> = (0..50).map(|i|[(i%10) as f32*124.,(i/10) as f32*74.,100.,50.]).collect();
    let start = std::time::Instant::now();
    for _ in 0..100 { std::hint::black_box(solve(&rest,0,[124.,74.,100.,50.],GAP, |_| false)); }
    eprintln!("50-cell solve: {:?} per pass",start.elapsed()/100);
    let result = solve(&rest,0,[124.,74.,100.,50.],GAP, |_| false);
    for i in 0..result.len() { for j in 0..i { assert!(separated(result[i],result[j],GAP)); } }
}

#[test]
fn camera_round_trip() {
    let c = Camera::new(-200., 32., 0.5);
    assert_eq!(c.to_world(c.to_screen([78., 143.])), [78., 143.]);
}

#[test]
fn zoom_keeps_cursor_anchor() {
    let mut c = Camera::default();
    let anchor = [121., 432.];
    let world = c.to_world(anchor);
    c.zoom_at(1.25, anchor);
    assert_eq!(c.to_world(anchor), world);
}

#[test]
fn zoom_step_snaps() {
    let mut c = Camera::new(0., 0., 0.52);
    c.step(1, [0., 0.], [ZOOMS[0], ZOOMS[11]]);
    assert_eq!(c.zoom(), 0.67);
    c.step(1, [0., 0.], [0.25, 0.7]);
    assert_eq!(c.zoom(), 0.7);
    c.step(-1, [0., 0.], [0.25, 0.7]);
    assert_eq!(c.zoom(), 0.67);
}

#[test]
fn zoom_range_keeps_the_biggest_pane_on_screen() {
    let view = [1080., 880.];
    // Nothing on the canvas: the whole ZOOMS range.
    assert_eq!(zoom_range(&[], view), [ZOOMS[0], ZOOMS[11]]);
    // A 1000 px wide pane fits at 1.0 with padding, not beyond; a small one allows 2.
    assert_eq!(zoom_range(&[[0., 0., 1000., 400.]], view)[1], 1.);
    assert_eq!(zoom_range(&[[0., 0., 100., 100.]], view)[1], 2.);
    // Two panes far apart: zooming out stops at the fit-all step, in at the bigger pane.
    let r = zoom_range(&[[0., 0., 500., 400.], [3000., 0., 200., 200.]], view);
    assert_eq!(r, [0.25, 2.]);
    let r = zoom_range(&[[0., 0., 500., 400.], [1500., 0., 200., 200.]], view);
    assert_eq!(r, [0.5, 2.]);
    // A pane bigger than the window at any zoom: both ends pin to the smallest zoom.
    assert_eq!(zoom_range(&[[0., 0., 99999., 100.]], view), [ZOOMS[0], ZOOMS[0]]);
    // Left at 2 after the limit fell to 1: zooming out moves freely, not straight to 1.
    let mut c = Camera::new(0., 0., 2.);
    c.step(1, [0., 0.], widen([0.25, 1.], 2.));
    assert_eq!(c.zoom(), 2., "zoom in never zooms out");
}

#[test]
fn child_is_beside_parent() {
    assert_eq!(
        child_position([24., 24., 160., 36.], &[], [160., 36.]),
        [264., 24., 160., 36.]
    );
}

#[test]
fn siblings_stack() {
    assert_eq!(
        child_position(
            [24., 24., 160., 36.],
            &[[264., 24., 160., 36.]],
            [160., 36.]
        ),
        [264., 76., 160., 36.]
    );
}

#[test]
fn tile_fills_the_area_without_overlap_and_grows_the_active_tile() {
    let area = [0., 0., 1200., 800.];
    for n in 1..=7 {
        for active in std::iter::once(None).chain((0..n).map(Some)) {
            let (out, _) = tile(area, n, active, &[], 24.);
            for (i, a) in out.iter().enumerate() {
                assert!(a[0] >= 23.9 && a[1] >= 23.9 && a[0] + a[2] <= 1176.1 && a[1] + a[3] <= 776.1, "n={n} {a:?} leaves the area");
                for b in &out[i + 1..] { assert!(separated(*a, *b, 23.9), "n={n} {a:?} {b:?} overlap"); }
            }
            let area_of = |r: &Rect| r[2] * r[3];
            if let Some(k) = active && n > 1 {
                assert!(out.iter().enumerate().all(|(j, r)| j == k || area_of(r) < area_of(&out[k])), "n={n} active {k} is the largest");
            }
            // Filled: the tiles and gaps cover the inner area.
            let covered: f32 = out.iter().map(area_of).sum();
            assert!(covered > 1152. * 752. * 0.85, "n={n} covers {covered}");
        }
    }
}

#[test]
fn tile_keeps_the_given_order_and_lines_pills_along_the_bottom() {
    // The tiles sit in the order given, whichever is active.
    let pills = [[0., 0., 220., 36.], [0., 0., 220., 36.]];
    for active in [None, Some(0), Some(1)] {
        let (out, _) = tile([0., 0., 1000., 600.], 2, active, &pills, 20.);
        assert!(out[0][0] < out[1][0], "{active:?}");
    }
    let (out, placed) = tile([0., 0., 1000., 600.], 2, None, &pills, 20.);
    assert!(placed.iter().all(|p| p[2] == 220. && p[3] == 36. && p[1] + p[3] <= 580.1 && p[1] > out[0][1] + out[0][3]));
    assert!(separated(placed[0], placed[1], 19.9));
    // Pills alone sit at the top of the area.
    let (_, alone) = tile([0., 0., 1000., 600.], 0, None, &pills, 20.);
    assert_eq!(alone[0][1], 20.);
}

#[test]
fn free_spot_skips_occupied() {
    assert_eq!(
        free_spot([0., 0., 960., 640.], &[[24., 24., 160., 36.]], [160., 36.]),
        [232., 24., 160., 36.]
    );
}

#[test]
fn offscreen_card_is_culled() {
    assert!(!visible(
        Camera::default(),
        [2000., 0., 160., 36.],
        [800., 600.]
    ));
}

#[test]
fn fit_uses_largest_fitting_zoom_step() {
    let mut c = Camera::default();
    c.fit(&[[0., 0., 100., 100.]], [800., 600.]);
    assert_eq!(c.zoom(), 2.);
}

#[test]
fn a_fitted_pane_is_centered_between_the_sides() {
    use super::open::smart_fit;
    let pane = |kind: &Kind| super::traits::traits(kind);
    let note = pane(&Kind::Mod { kind: "mod:note".into(), props: Default::default() });
    // The design's docked canvas: no sides over it.
    assert_eq!(smart_fit(&note, [750., 824.], [0.; 4], 64.), [45., 24., 660., 722.]);
    // Sides floating over it: the same padding left and right, whatever their widths.
    for right in [66., 200., 366., 640.] {
        let [x, y, w, h] = smart_fit(&note, [1440., 900.], [342., 50., right, 0.], 64.);
        assert!((x - 342. - (1440. - right - x - w)).abs() < 0.001, "right {right}");
        assert!(w <= super::open::FIT_WIDTH);
        assert_eq!((y, h), (70., 752.));
    }
    // The user's most padding wins over the 6%.
    assert_eq!(smart_fit(&note, [750., 824.], [0.; 4], 0.)[..3], [0., 24., 750.]);
    let phone = pane(&Kind::Sim { udid: String::new() });
    assert_eq!(smart_fit(&phone, [1440., 900.], [0.; 4], 64.)[2], super::open::FIT_PHONE);
}

/// Law 13: the row never overlaps, whatever it holds and however narrow the room.
#[test]
fn a_fitted_row_never_overlaps() {
    use super::open::{fit_row, smart_fit};
    use super::traits::traits;
    let note = traits(&serde_json::from_value::<crate::canvas::Pane>(serde_json::json!({"id":"a","kind":"file","props":{"path":"/a.md"},"rect":[0,0,1,1],"z":0})).unwrap().kind);
    let phone = traits(&crate::canvas::Kind::Sim { udid: "x".into() });
    for count in [2, 4, 9] {
        let row: Vec<_> = (0..count).map(|i| if i % 3 == 1 { phone } else { note }).collect();
        for (width, side) in [(1440., 340.), (700., 0.), (300., 100.)] {
            let free = [side, 50., side, 0.];
            let rects = fit_row(&row, [width, 900.], free, 64.);
            assert_eq!(rects[0], smart_fit(&row[0], [width, 900.], free, 64.), "the first stands as a lone one");
            for pair in rects.windows(2) {
                let [a, b] = [pair[0], pair[1]];
                assert!(a[0] + a[2] + 32. <= b[0] + 0.01, "{count} at {width}: {a:?} {b:?}");
                assert_eq!((a[1], a[3]), (b[1], b[3]), "same top and height");
            }
        }
    }
}

#[test]
fn focus_fit_centres_in_visible_canvas_and_returns_to_exact_camera() {
    let original = Camera::new(-123., 99., 1.25);
    let mut camera = original;
    let mut previous = None;
    let space = [500., 200., 900., 600.];
    let visible = [0., 0., 800., 700.]; // A 1200 px window with a 400 px column beside it.
    focus_fit(&mut camera, &mut previous, &[space], visible);
    assert_eq!(previous.map(|p| p.0), Some(original));
    let center = camera.to_screen([space[0] + space[2] / 2., space[1] + space[3] / 2.]);
    assert!((center[0] - visible[2] / 2.).abs() < 0.001);
    assert!((center[1] - visible[3] / 2.).abs() < 0.001);
    assert!(space[2] * camera.zoom() <= visible[2] - 48.);
    assert!(space[3] * camera.zoom() <= visible[3] - 48.);
    focus_fit(&mut camera, &mut previous, &[space], visible);
    assert_eq!(camera, original);
    assert_eq!(previous, None);
    focus_fit(&mut camera, &mut previous, &[], visible);
    assert_eq!(previous, None);
    // Moved after a fit: the next press fits again instead of jumping back.
    focus_fit(&mut camera, &mut previous, &[space], visible);
    let fitted = camera;
    camera = Camera::new(camera.origin()[0] + 50., camera.origin()[1], camera.zoom());
    focus_fit(&mut camera, &mut previous, &[space], visible);
    assert_eq!(camera, fitted);
    // A toolbar over the top 60 px: the space centres in the open part below it.
    let (mut camera, mut previous) = (original, None);
    focus_fit(&mut camera, &mut previous, &[space], [0., 60., 800., 640.]);
    let center = camera.to_screen([space[0] + space[2] / 2., space[1] + space[3] / 2.]);
    assert!((center[0] - 400.).abs() < 0.001 && (center[1] - 380.).abs() < 0.001);
    let fitted = camera;
    focus_fit(&mut camera, &mut previous, &[space], [0., 60., 800., 640.]);
    assert_eq!(camera, original);
    focus_fit(&mut camera, &mut previous, &[space], [0., 60., 800., 640.]);
    assert_eq!(camera, fitted);
}

#[test]
fn new_panes_step_down_right_wrap_and_never_share_an_origin() {
    let view = [0., 0., 1000., 800.];
    let size = [400., 300.];
    assert_eq!(cascade(None, view, size, &[], 32.), [32., 32.]);
    assert_eq!(cascade(Some([32., 32.]), view, size, &[[32., 32.]], 32.), [64., 64.]);
    // No room at the bottom right: back to the top left.
    assert_eq!(cascade(Some([580., 480.]), view, size, &[], 32.), [32., 32.]);
    // The top left is taken: the next free step.
    assert_eq!(cascade(Some([580., 480.]), view, size, &[[32., 32.], [64., 64.]], 32.), [96., 96.]);
    // A view smaller than a pane still never stacks two exactly.
    assert_eq!(cascade(None, [0., 0., 100., 100.], size, &[[32., 32.]], 32.), [64., 64.]);
}

#[test]
fn every_edge_and_corner_moves_only_its_own_sides() {
    let (o, s, d, min) = ([100., 100.], [400., 300.], [10., 20.], [50., 50.]);
    for (zone, want) in [
        ((1, 1), ([100., 100.], [410., 320.])),
        ((-1, -1), ([110., 120.], [390., 280.])),
        ((1, -1), ([100., 120.], [410., 280.])),
        ((-1, 1), ([110., 100.], [390., 320.])),
        ((1, 0), ([100., 100.], [410., 300.])),
        ((-1, 0), ([110., 100.], [390., 300.])),
        ((0, 1), ([100., 100.], [400., 320.])),
        ((0, -1), ([100., 120.], [400., 280.])),
    ] {
        assert_eq!(resize_from(o, s, zone, d, min), want, "zone {zone:?}");
    }
    // Shrinking past the minimum stops there, and the right/bottom edge stays put.
    assert_eq!(resize_from(o, s, (-1, -1), [1000., 1000.], min), ([450., 350.], [50., 50.]));
}

#[test]
fn traits_keep_the_sizes_the_app_used() {
    use super::traits::{Content, traits};
    use crate::canvas::{Kind, header_height};
    let browser = Kind::Browser { page: crate::canvas::Tab { id: "t1".into(), url: String::new(), title: String::new() }, home: String::new(), viewport: None, source: None };
    let unknown = Kind::Mod { kind: "mod:unknown-traits-test".into(), props: Default::default() };
    let file = Kind::File { path: "/a.md".into(), role: crate::canvas::FileRole::Doc };
    let terminal = Kind::Terminal { size: [400., 250.], view: crate::canvas::TermView::Open, agent: None };
    assert_eq!(<[f32; 2]>::from(traits(&terminal).min), [330., 120.]);
    assert_eq!(<[f32; 2]>::from(traits(&file).min), [240., 120.]);
    assert_eq!(<[f32; 2]>::from(traits(&browser).default), [960., 680.]);
    assert_eq!(<[f32; 2]>::from(traits(&Kind::Sim { udid: String::new() }).default), [340., 700.]);
    assert_eq!(<[f32; 2]>::from(traits(&Kind::Pdf { path: String::new(), highlights: vec![] }).default), [560., 720.]);
    assert_eq!(<[f32; 2]>::from(traits(&unknown).default), [320., 240.]);
    assert_eq!((header_height(&browser), header_height(&unknown), header_height(&file)), (66., 40., 40.));
    assert_eq!((traits(&terminal).content, traits(&browser).dockable, traits(&file).dockable), (Content::Grid, true, false));
}

#[test]
fn expanded_terminal_header_reflows_the_body_at_either_edge() {
    use crate::settings::{self, HeaderPosition::*};
    let original = settings::get();
    let pane = Pane { id: "t1".into(), kind: Kind::Terminal { size: [400., 250.], view: crate::canvas::TermView::Open, agent: None },
        rect: [0., 0., 400., 250.].into(), z: 0, space: None, color: None, pinned: None };
    // The frame is BORDER world px, so 0.5 screen px at this zoom.
    for (position, height, y, body_height) in [(Top, 12., 12.5, 224.), (Bottom, 12., 0.5, 224.), (Hidden, 0., 0.5, 248.)] {
        let mut settings = (*original).clone();
        settings.pane_header_position = position;
        settings.pane_header_height = 24.;
        settings::set(settings);
        let layout = super::layout(Camera::new(0., 0., 0.5), &pane);
        assert_eq!((layout.header, layout.body[1], layout.body_world[1]), (height, y, body_height));
    }
    settings::set((*original).clone());
}

#[test]
fn pdf_open_size_fits_the_first_page() {
    use super::{Natural, WorldSize, open::OPEN_MARGIN, open_size, traits};

    let t = traits(&Kind::Pdf { path: String::new(), highlights: vec![] });
    let (chrome_w, chrome_h) = gpui_pdf::FIT_CHROME;
    let frame = 2. * super::layout::BORDER;
    for [vw, vh] in [[1440., 900.], [800., 600.]] {
        let view = Viewport { size: [vw + 200., vh], open: [200., 0., vw, vh] };
        for (w, h) in [(612., 792.), (595.28, 841.89)] {
            let size = open_size(&t, Some(Natural {
                content: WorldSize::new(gpui_pdf::PAGE_WIDTH, gpui_pdf::PAGE_WIDTH * h / w),
                chrome: WorldSize::new(chrome_w, chrome_h),
            }), &view);
            let page_w = size.w - chrome_w - frame;
            let page_h = size.h - chrome_h - frame - t.header.unwrap();
            assert!((page_h - page_w * h / w).abs() < 0.5);
            assert!(size.w <= vw - 2. * OPEN_MARGIN + 0.01);
            assert!((size.h - (vh - 2. * OPEN_MARGIN)).abs() < 0.01);
        }
        assert_eq!(open_size(&t, None, &view), t.default);
    }
}

#[test]
fn image_open_size_shrinks_by_width_and_leaves_small_images_at_their_size() {
    use super::{Natural, WorldSize, open::OPEN_MARGIN, open_size, traits};

    let t = traits(&Kind::Image { path: String::new() });
    let view = Viewport::whole([1440., 900.]);
    let image = |w, h| Some(Natural { content: WorldSize::new(w, h), chrome: WorldSize::default() });
    let size = open_size(&t, image(4000., 1000.), &view);
    let frame = 2. * super::layout::BORDER;
    let header = t.header.unwrap();
    assert!((size.w - (view.open[2] - 2. * OPEN_MARGIN)).abs() < 0.01);
    assert!((size.h - frame - header - (size.w - frame) / 4.).abs() < 0.01);
    let size = open_size(&t, image(100., 80.), &view);
    // The image uses its own pixels inside the pane's minimum frame.
    assert_eq!(size, WorldSize::new(t.min.w, (80. + frame + header).max(t.min.h)));
    assert_eq!(open_size(&t, image(4000., 1000.), &Viewport::whole([100., 80.])), t.min);
}

#[test]
fn column_open_size_uses_the_canvas_height_and_fixed_size_uses_the_default() {
    use super::{WorldSize, open::OPEN_MARGIN, open_size, traits};
    use super::traits::TEXT_COLUMN;

    let file = traits(&Kind::File { path: String::new(), role: crate::canvas::FileRole::Doc });
    let terminal = traits(&Kind::Terminal { size: [400., 250.], view: crate::canvas::TermView::Open, agent: None });
    for size in [[1440., 900.], [800., 600.], [500., 600.], [100., 80.]] {
        let view = Viewport::whole(size);
        let w = TEXT_COLUMN.min(size[0] - 2. * OPEN_MARGIN).max(file.min.w);
        let h = (size[1] - 2. * OPEN_MARGIN).max(file.min.h);
        assert_eq!(open_size(&file, None, &view), WorldSize::new(w, h));
        assert_eq!(open_size(&terminal, None, &view), terminal.default);
    }
}

#[test]
fn boxed_panes_keep_natural_layout_at_every_gesture_phase() {
    use super::{Motion, layout, pane_camera, picture};
    use std::time::Instant;

    for (kind, props) in [
        ("file", serde_json::json!({"path":"/notes.md"})),
        ("mod:note", serde_json::json!({})),
        ("pdf", serde_json::json!({"path":"/page.pdf"})),
        ("image", serde_json::json!({"path":"/photo.png"})),
        ("browser", serde_json::json!({"url":"about:blank","home":""})),
        ("sim", serde_json::json!({"udid":""})),
    ] {
        if kind == "browser" && cfg!(all(target_os = "linux", feature = "cef-prototype")) { continue; }
        let pane: Pane = serde_json::from_value(serde_json::json!({
            "id":"p1","kind":kind,"props":props,"rect":[20.,40.,560.,720.],"z":1
        })).unwrap();
        let start = Camera::new(0., 0., 1.);
        let natural = layout(start, &pane);
        let mut live = start;
        let now = Instant::now();
        let mut motion = Motion::Rested.gesture(start, now);
        for zoom in [1., 0.6, 1.75] {
            live.zoom_at(zoom, [200., 100.]);
            motion.hold(live);
            for phase in [motion, Motion::Rested] {
                let drawn = pane_camera(&phase, live, &pane);
                let laid_out = layout(drawn, &pane);
                assert_eq!(laid_out.body_size(), natural.body_size(), "{kind} at {zoom}");
                assert_eq!(laid_out.header, natural.header, "{kind} at {zoom}");
                let (scale, [dx, dy]) = picture(drawn, live);
                let [x, y, w, h] = laid_out.body;
                let expected = layout(live, &pane).body;
                for (actual, expected) in [x * scale + dx, y * scale + dy, w * scale, h * scale].into_iter().zip(expected) {
                    assert!((actual - expected).abs() < 0.001, "{kind} at {zoom}: {actual} vs {expected}");
                }
            }
        }
    }
}

/// Law 8: while the camera moves, panes stay laid out under the raster camera and the picture
/// moves and scales them; a pan never lays them out again, a zoom only past `PICTURE`, and
/// they are laid out under the live camera once it rests.
#[test]
fn a_moving_camera_holds_the_raster_within_the_picture_band() {
    use super::{Motion, motion::drawn, picture};
    use std::time::Instant;

    let now = Instant::now();
    let start = Camera::new(0., 0., 1.);
    let mut gesture = Motion::Rested.gesture(start, now);
    assert_eq!(picture(drawn(&gesture, start), start), (1., [0., 0.]), "the first gesture frame matches the rested frame");
    let mut live = start;
    for zoom in [1.1, 1.25, 1.4] {
        live.zoom_at(zoom, [200., 100.]);
        live.pan([30., -12.]);
        gesture = gesture.gesture(live, now);
        gesture.hold(live);
        assert_eq!(drawn(&gesture, live), start, "held at {zoom}");
    }
    live.zoom_at(1.5, [0., 0.]);
    gesture.hold(live);
    assert_eq!(drawn(&gesture, live), live, "laid out again past the band");
    let raster = live;
    live.zoom_at(0.76, [0., 0.]);
    gesture.hold(live);
    assert_eq!(drawn(&gesture, live), raster, "0.76 / 1.5 is still inside the band");
    assert_eq!(drawn(&Motion::Rested, live), live, "a rested camera draws under itself");

    // The picture puts every world point where the live camera does.
    let live = Camera::new(40., -20., 0.6);
    let at = Camera::new(-15., 35., 1.5);
    let (scale, [sx, sy]) = picture(at, live);
    for p in [[300., 120.], [-80., 400.]] {
        let [dx, dy] = at.to_screen(p);
        let [lx, ly] = live.to_screen(p);
        assert!((dx * scale + sx - lx).abs() < 1e-3 && (dy * scale + sy - ly).abs() < 1e-3);
    }
}

/// An ease zooms by the same ratio each frame, so halfway from 0.25 to 1 is 0.5, not 0.625.
#[test]
fn an_ease_zooms_geometrically() {
    use super::{Motion, motion::EASE};
    use std::time::Instant;

    let now = Instant::now();
    let ease = Motion::ease(Camera::new(0., 0., 0.25), Camera::new(0., 0., 1.), [0., 0.], now);
    let t = (1. - 0.5f32.powf(1. / 3.)) * EASE.as_secs_f32(); // ease_out(t) == 0.5
    let (camera, going) = ease.frame(now + std::time::Duration::from_secs_f32(t)).unwrap();
    assert!(going && (camera.zoom() - 0.5).abs() < 1e-3, "{}", camera.zoom());
}

/// A saved canvas with every pane kind, in the exact bytes `Document::save` writes.
const SAVED: &str = include_str!("canvas.fixture.json");

#[test]
fn a_saved_canvas_round_trips_byte_for_byte() {
    let doc = crate::canvas::Document::parse(SAVED.as_bytes()).unwrap().unwrap();
    assert_eq!(doc.panes.len(), 8, "every kind is in the fixture");
    check::document(&doc).unwrap();
    assert_eq!(serde_json::to_string_pretty(&doc).unwrap(), SAVED.trim_end());
}

/// One action on the canvas, as the window would run it through `step`.
#[derive(Clone, Copy, Debug)]
enum Op {
    Pan(Point),
    ZoomAt(f32, Point),
    EntryZoom(bool, Option<Point>),
    Step(bool, Point),
    Fit,
    Reveal(usize),
    Move(usize, Point),
    Resize(usize, (i8, i8), Point),
    Arrange(&'static str),
    Tile(usize, Option<usize>),
    Pin(usize, Option<Rect>),
    /// The window resized with pane `usize` (mod n) entered.
    Resized(Point, usize),
}

const MIN: Point = [240., 120.];

/// A canvas of file panes (one per rect; the first `pinned` of them pinned) in a viewport.
fn world(rects: &[Rect], view: Point) -> (Document, Viewport) {
    let mut doc = Document::default();
    for (i, r) in rects.iter().enumerate() {
        doc.panes.push(Pane { id: format!("p{i}"), kind: Kind::File { path: format!("/{i}.md"), role: crate::canvas::FileRole::Doc }, rect: (*r).into(), z: i as u64, space: None, color: None, pinned: None });
    }
    (doc, Viewport::whole(view))
}

/// The canvas rects (pinned panes left out: they float over it).
fn rects(doc: &Document) -> Vec<Rect> { doc.panes.iter().filter(|p| p.pinned.is_none()).map(|p| p.rect.array()).collect() }
fn screens(doc: &Document) -> Vec<Option<Rect>> { doc.panes.iter().map(|p| p.pinned).collect() }
fn ids(doc: &Document) -> Vec<String> { doc.panes.iter().map(|p| p.id.clone()).collect() }

/// After a push the window places what `solve` returned, pinning the pane `i` moved.
fn push(doc: &mut Document, view: &Viewport, i: usize) -> Result<(), Violation> {
    let free: Vec<usize> = (0..doc.panes.len()).filter(|j| doc.panes[*j].pinned.is_none()).collect();
    let Some(at) = free.iter().position(|j| *j == i) else { return Ok(()) };
    let rs = rects(doc);
    let solved = solve(&rs, at, rs[at], GAP, |_| false);
    check::apart(&solved, GAP)?;
    let places = free.iter().zip(&solved).map(|(j, r)| (doc.panes[*j].id.clone(), (*r).into())).collect();
    step(doc, Intent::Place(places), view);
    Ok(())
}

/// Applies `op` through `step` the way the window does, then checks every invariant that applies.
fn apply(doc: &mut Document, view: &mut Viewport, op: &Op) -> Result<(), Violation> {
    let (before, pinned_before) = (doc.camera, screens(doc));
    let (n, free) = (doc.panes.len(), rects(doc));
    let range = widen(zoom_range(&free, view.size), doc.camera.zoom());
    let rects_before = rects(doc);
    match *op {
        Op::Pan(d) => { step(doc, Intent::Pan(d), view); }
        Op::ZoomAt(zoom, anchor) => {
            step(doc, Intent::ZoomAt { zoom, anchor, range }, view);
            check::anchored(before, doc.camera, anchor)?;
        }
        Op::EntryZoom(enabled, pan) => {
            let saved = doc.camera;
            step(doc, Intent::EnterZoom { id: "p0".into(), enabled }, view);
            let fitted = doc.camera;
            if let Some(delta) = pan { step(doc, Intent::Pan(delta), view); }
            let after = doc.camera;
            step(doc, Intent::LeaveZoom { before: saved, fitted }, view);
            assert_eq!(doc.camera, if pan.is_some_and(|delta| delta != [0., 0.]) { after } else { saved });
        }
        Op::Step(up, anchor) => {
            // The window eases to this target; the last frame is an exact `Camera` intent.
            let mut to = doc.camera;
            to.step(if up { 1 } else { -1 }, anchor, range);
            step(doc, Intent::Camera(to), view);
            check::zoom(doc.camera, range)?;
            check::anchored(before, doc.camera, anchor)?;
        }
        Op::Fit => {
            let mut to = doc.camera;
            to.fit(&free, view.size);
            step(doc, Intent::Camera(to), view);
            if let Some(all) = super::units::union(&free) { check::revealed(doc.camera, all, view.size)?; }
        }
        Op::Reveal(i) => {
            if let Some(rect) = free.get(i % free.len().max(1)).copied() {
                if let Some(to) = reveal(doc.camera, rect, [0., 0., view.size[0], view.size[1]], doc.camera.zoom()) { step(doc, Intent::Camera(to), view); }
                check::revealed(doc.camera, rect, view.size)?;
            }
        }
        Op::Move(i, d) => {
            let i = i % n;
            step(doc, Intent::Move { ids: vec![doc.panes[i].id.clone()], world: d, screen: d }, view);
            push(doc, view, i)?;
        }
        Op::Resize(i, zone, d) => {
            let i = i % n;
            step(doc, Intent::Resize { id: doc.panes[i].id.clone(), zone, world: d, screen: d }, view);
            let p = &doc.panes[i];
            check::at_least(p.pinned.map_or([p.rect.w, p.rect.h], |s| [s[2], s[3]]), MIN)?;
            push(doc, view, i)?;
        }
        Op::Arrange(layout) => {
            let free_ids: Vec<_> = doc.panes.iter().filter(|p| p.pinned.is_none()).map(|p| p.id.clone()).collect();
            let out = arrange(&free, &vec![None; free.len()], &[], layout, 24.);
            check::apart(&out, 24.)?;
            step(doc, Intent::Place(free_ids.into_iter().zip(out.into_iter().map(Into::into)).collect()), view);
        }
        Op::Tile(tiles, active) => {
            // Tile view lays out a picture of the panes; the check is on the picture.
            let (out, _) = tile(view.open, tiles, active.filter(|a| *a < tiles), &[], GAP);
            check::apart(&out, GAP)?;
        }
        Op::Pin(i, screen) => { step(doc, Intent::Pin { id: doc.panes[i % n].id.clone(), screen }, view); }
        Op::Resized(size, i) => {
            *view = Viewport::whole(size);
            let id = doc.panes.get(i % n.max(1)).map(|p| p.id.clone());
            step(doc, Intent::ViewportChanged { reveal: id.clone() }, view);
            if let Some(p) = doc.panes.iter().find(|p| Some(&p.id) == id.as_ref() && p.pinned.is_none()) { check::revealed(doc.camera, p.rect.array(), view.size)?; }
        }
    }
    // I12: camera-only actions never touch panes on the canvas.
    if matches!(op, Op::Pan(_) | Op::ZoomAt(..) | Op::EntryZoom(..) | Op::Step(..) | Op::Fit | Op::Reveal(_) | Op::Tile(..) | Op::Resized(..)) {
        check::untouched(&rects_before, &rects(doc))?;
        // I10: pinned panes keep their screen rect while the camera moves.
        if screens(doc) != pinned_before { return Err(Violation::PanesMoved); }
        // Each is drawn at its saved spot, pulled inside the viewport.
        for p in doc.panes.iter().filter(|p| p.pinned.is_some()) {
            let [x, y, w, h] = p.pinned.unwrap();
            let want = [x.min(view.size[0] - w).max(0.), y.min(view.size[1] - h).max(0.)];
            let drawn = doc.camera.rect_to_screen(p.rect);
            if (drawn[0] - want[0]).abs() > 0.5 || (drawn[1] - want[1]).abs() > 0.5 { return Err(Violation::PanesMoved); }
        }
    }
    check::document(doc)?;
    let r = doc.panes[0].rect;
    check::round_trip(doc.camera, [r.x + r.w / 2., r.y + r.h / 2.])
}

fn op() -> impl Strategy<Value = Op> {
    let point = || (-1500f32..1500., -1500f32..1500.).prop_map(|(x, y)| [x, y]);
    let screen = || (0f32..1200., 0f32..800.).prop_map(|(x, y)| [x, y]);
    let zone = prop_oneof![Just((-1, -1)), Just((0, -1)), Just((1, -1)), Just((-1, 0)), Just((1, 0)), Just((-1, 1)), Just((0, 1)), Just((1, 1))];
    let pin = proptest::option::of((0f32..900., 0f32..600., MIN[0]..600., MIN[1]..500.).prop_map(|(x, y, w, h)| [x, y, w, h]));
    prop_oneof![
        point().prop_map(Op::Pan),
        (ZOOMS[0]..=ZOOMS[11], screen()).prop_map(|(z, a)| Op::ZoomAt(z, a)),
        (any::<bool>(), proptest::option::of(point())).prop_map(|(enabled, pan)| Op::EntryZoom(enabled, pan)),
        (any::<bool>(), screen()).prop_map(|(up, a)| Op::Step(up, a)),
        Just(Op::Fit),
        (0usize..16).prop_map(Op::Reveal),
        (0usize..16, point()).prop_map(|(i, d)| Op::Move(i, d)),
        (0usize..16, zone, point()).prop_map(|(i, z, d)| Op::Resize(i, z, d)),
        prop_oneof![Just("tidy"), Just("row"), Just("column")].prop_map(Op::Arrange),
        (0usize..10, proptest::option::of(0usize..10)).prop_map(|(n, a)| Op::Tile(n, a)),
        (0usize..16, pin).prop_map(|(i, s)| Op::Pin(i, s)),
        (400f32..2400., 300f32..1400., 0usize..16).prop_map(|(w, h, i)| Op::Resized([w, h], i)),
    ]
}

fn rect() -> impl Strategy<Value = Rect> {
    (-2000f32..2000., -2000f32..2000., MIN[0]..1200., MIN[1]..900.).prop_map(|(x, y, w, h)| [x, y, w, h])
}

/// Runs `ops` from `rects`, stopping at the first broken invariant. Returns what a replay
/// must reproduce: the pane ids, rects, pinned screen rects and camera.
fn run(rects: &[Rect], ops: &[Op]) -> Result<(Vec<String>, Vec<Rect>, Vec<Option<Rect>>, Camera), (usize, Violation)> {
    let (mut doc, mut view) = world(rects, [1200., 800.]);
    for (i, op) in ops.iter().enumerate() {
        apply(&mut doc, &mut view, op).map_err(|v| (i, v))?;
    }
    Ok((ids(&doc), doc.panes.iter().map(|p| p.rect.array()).collect(), screens(&doc), doc.camera))
}

proptest! {
    /// Random action sequences through `step` keep every invariant after every step (I1, I3,
    /// I4, I7, I8, I9, I10, I12) and replay to the same canvas (I13). `PROPTEST_CASES=5000`
    /// runs a deeper search.
    #[test]
    fn invariants_hold_after_any_sequence(rects in proptest::collection::vec(rect(), 1..8), ops in proptest::collection::vec(op(), 0..200)) {
        let first = run(&rects, &ops);
        prop_assert!(first.is_ok(), "{:?}", first.as_ref().err());
        prop_assert_eq!(first, run(&rects, &ops));
    }
}

#[test]
fn apart_allows_float_rounding_far_out_but_no_real_overlap() {
    let far = 20_000f32;
    let below = |gap: f32| [[0., far, 240., 120.], [0., far + 120. + gap, 240., 120.]];
    assert!(check::apart(&below(24. - 0.002), 24.).is_ok(), "one rounding step at this distance");
    assert!(check::apart(&below(24. - 0.1), 24.).is_err());
}

#[test]
fn a_viewport_change_keeps_a_pinned_pane_inside_the_window() {
    let (mut doc, view) = world(&[[0., 0., 300., 200.]], [1200., 800.]);
    step(&mut doc, Intent::Pin { id: "p0".into(), screen: Some([1000., 16., 180., 300.]) }, &view);
    let drawn = |doc: &Document| doc.camera.rect_to_screen(doc.panes[0].rect);
    assert_eq!(drawn(&doc)[0], 1000.);
    step(&mut doc, Intent::Pan([300., 40.]), &view);
    assert_eq!(drawn(&doc)[..2], [1000., 16.], "pan leaves it where it sits on screen");
    let narrow = Viewport::whole([900., 800.]);
    step(&mut doc, Intent::ViewportChanged { reveal: None }, &narrow);
    assert_eq!(drawn(&doc)[0], 720., "a narrower window keeps it whole on screen");
    assert_eq!(doc.panes[0].pinned, Some([1000., 16., 180., 300.]), "its saved spot is kept");
}

#[test]
fn a_viewport_change_reveals_the_entered_pane_and_keeps_the_left_edge() {
    let (mut doc, _) = world(&[[0., 0., 300., 200.], [900., 0., 200., 200.]], [1200., 800.]);
    let (left, narrow) = (doc.camera.to_world([0., 0.]), Viewport::whole([600., 800.]));
    step(&mut doc, Intent::ViewportChanged { reveal: Some("p0".into()) }, &narrow);
    assert_eq!(doc.camera.to_world([0., 0.]), left, "a pane still in view leaves the camera");
    step(&mut doc, Intent::ViewportChanged { reveal: Some("p1".into()) }, &narrow);
    assert!(check::revealed(doc.camera, doc.panes[1].rect.array(), narrow.size).is_ok(), "the covered pane comes back");
}

#[test]
fn resize_never_shrinks_a_pane_below_its_kind() {
    let (mut doc, view) = world(&[[0., 0., 300., 200.]], [1200., 800.]);
    step(&mut doc, Intent::Resize { id: "p0".into(), zone: (1, 1), world: [-1000., -1000.], screen: [0., 0.] }, &view);
    assert_eq!([doc.panes[0].rect.w, doc.panes[0].rect.h], MIN);
}

#[test]
fn terminal_view_collapse_keeps_its_saved_size() {
    use crate::canvas::{Document, TermView};

    let view = Viewport::whole([1200., 800.]);
    let mut doc = Document::default();
    doc.place("t1", [20., 30.], [800., 500.]);
    let rect = doc.panes[0].rect;
    step(&mut doc, Intent::TerminalView { id: "t1".into(), view: TermView::Collapsed }, &view);
    assert_eq!(doc.panes[0].size(), None);
    assert_eq!(doc.panes[0].saved_size(), Some([800., 500.]));
    assert_eq!(doc.panes[0].rect, rect);
    step(&mut doc, Intent::TerminalView { id: "t1".into(), view: TermView::Open }, &view);
    assert_eq!(doc.panes[0].size(), Some([800., 500.]));
}


#[test]
fn rect_between_normalizes_all_drag_directions() {
    use super::units::rect_between;
    for (start, end) in [
        ([10., 20.], [40., 60.]),
        ([40., 20.], [10., 60.]),
        ([10., 60.], [40., 20.]),
        ([40., 60.], [10., 20.]),
    ] {
        assert_eq!(rect_between(start, end), [10., 20., 30., 40.]);
    }
}

#[test]
fn nested_split_dividers_resize_only_their_adjacent_children() {
    use crate::layout::Axis;
    use super::{Arrangement, Direction, Split};

    let area = [0., 0., 600., 360.];
    let mut tree = Split::from_order(&["Left".into()], Arrangement::Columns, usize::MAX).unwrap();
    assert!(tree.split("Left", "R1".into(), Direction::Right, 0.5));
    assert!(tree.split("R1", "R2".into(), Direction::Down, 0.5));
    assert!(tree.split("R2", "R3".into(), Direction::Down, 0.5));
    tree.equalize();
    let dividers = tree.dividers(area, 0.);
    let side = &dividers[0];
    let inner = &dividers[1];
    assert_eq!((side.axis, side.rect), (Axis::Row, [300., 0., 0., 360.]));
    assert_eq!((inner.axis, inner.rect), (Axis::Column, [300., 120., 300., 0.]));
    assert_eq!(inner.path, [1]);
    let before = tree.rects(area, 0.);
    assert!(tree.resize(&inner.path, inner.index, 200., area, 0., 80.));
    let after = tree.rects(area, 0.);
    assert_eq!(after[0], before[0]);
    assert_eq!(after[3].0, before[3].0);
    assert!(after[3].1.iter().zip(before[3].1).all(|(a, b)| (a - b).abs() < 0.001));
    assert!((after[1].1[3] - 160.).abs() < 0.001);
    assert!((after[2].1[3] - 80.).abs() < 0.001);
    assert!(tree.resize(&side.path, side.index, 30., area, 0., 80.));
    for ((_, actual), (_, earlier)) in tree.rects(area, 0.).iter().zip(after).skip(1) {
        assert!((actual[0] - 330.).abs() < 0.001);
        assert!((actual[2] - 270.).abs() < 0.001);
        assert_eq!([actual[1], actual[3]], [earlier[1], earlier[3]]);
    }
}

#[test]
fn split_navigation_resize_and_close_follow_the_tree() {
    use super::{Arrangement, Direction, Split};

    let ids = ["a", "b", "c"].map(str::to_owned);
    let area = [0., 0., 400., 300.];
    let mut tree = Split::from_order(&ids, Arrangement::Grid, usize::MAX).unwrap();
    assert_eq!(tree.neighbor("a", Direction::Right, area, 4.).as_deref(), Some("b"));
    assert_eq!(tree.neighbor("a", Direction::Down, area, 4.).as_deref(), Some("c"));
    assert!(tree.neighbor("b", Direction::Up, area, 4.).is_none());

    // The second column has no lower divider of its own. Grow the whole top row.
    assert!(tree.resize_pane("b", Direction::Down, 32., area, 4., 80.));
    let rects = tree.rects(area, 4.);
    assert!((rects[0].1[3] - 180.).abs() < 0.001);
    assert_eq!(rects[0].1[3], rects[1].1[3]);
    assert!(tree.swap("a", "c"));
    assert_eq!(tree.rects(area, 4.)[0].0, "c");
    assert!(tree.remove("b"));
    tree.equalize();
    assert_eq!(tree.rects(area, 4.)[0], ("c".into(), [0., 0., 400., 148.]));
    assert!(tree.remove("a"));
    assert_eq!(tree, Split::Leaf("c".into()));
    assert!(!tree.remove("c"));
}

#[test]
fn a_grid_of_two_to_nine_panes_has_no_empty_cell() {
    use super::{Arrangement, Split};

    let area = [0., 0., 750., 824.];
    for (count, most_cols) in (2..=9).flat_map(|n| [(n, 1), (n, 2), (n, usize::MAX)]) {
        let ids: Vec<_> = (0..count).map(|id| id.to_string()).collect();
        let rects = Split::from_order(&ids, Arrangement::Grid, most_cols).unwrap().rects(area, 0.);
        assert_eq!(rects.len(), count);
        let filled: f32 = rects.iter().map(|(_, [_, _, w, h])| w * h).sum();
        assert!((filled - area[2] * area[3]).abs() < 1., "{count} panes, {most_cols} columns: {rects:?}");
        assert!(rects.iter().all(|(_, [x, _, w, _])| *w >= area[2] / most_cols.min(count) as f32 - 0.01 && x + w <= area[2] + 0.01));
    }
}

#[test]
fn split_grid_starts_with_the_previous_grid_geometry() {
    use super::{Arrangement, Split};

    let area = [10., 20., 913., 711.];
    let ids = (0..7).map(|id| id.to_string()).collect::<Vec<_>>();
    for active in [None, Some(0), Some(6)] {
        let gap = 7.;
        let mut tree = Split::from_order(&ids, Arrangement::Grid, usize::MAX).unwrap();
        if let Some(active) = active { tree.grow_grid_focus(&ids[active]); }
        let (old, _) = super::tile(area, ids.len(), active, &[], gap);
        let (open, _) = super::tile_pills(area, true, &[], gap);
        for ((_, rect), expected) in tree.rects(open, gap).iter().zip(old) {
            assert!(rect.iter().zip(expected).all(|(a, b)| (a - b).abs() < 0.001), "{rect:?} != {expected:?}");
        }
    }
}

#[test]
fn moving_a_pane_next_to_another_lands_on_the_side_it_was_dropped() {
    use super::{Arrangement, Direction, Split};

    let area = [0., 0., 400., 200.];
    let ids = ["a", "b", "c"].map(str::to_owned);
    let rect_of = |tree: &Split, id: &str| tree.rects(area, 0.).into_iter().find(|(k, _)| k == id).unwrap().1;

    // a | b | c: drop c on the left half of a, and it takes the left half of a's space.
    let mut tree = Split::from_order(&ids, Arrangement::Columns, usize::MAX).unwrap();
    assert!(tree.move_pane("c", "a", Direction::Left, 0.5));
    let order: Vec<_> = tree.rects(area, 0.).into_iter().map(|(k, _)| k).collect();
    assert_eq!(order, ["c", "a", "b"]);
    assert!((rect_of(&tree, "c")[2] - rect_of(&tree, "a")[2]).abs() < 0.001);

    // Dropping on the top edge of b stacks c above it, in b's column.
    let mut tree = Split::from_order(&ids, Arrangement::Columns, usize::MAX).unwrap();
    assert!(tree.move_pane("c", "b", Direction::Up, 0.5));
    let (c, b) = (rect_of(&tree, "c"), rect_of(&tree, "b"));
    assert_eq!((c[0], c[2], b[0], b[2]), (b[0], b[2], c[0], c[2]));
    assert!(c[1] < b[1]);

    // Nothing changes for a missing or identical target.
    let before = tree.clone();
    assert!(!tree.move_pane("c", "c", Direction::Left, 0.5));
    assert!(!tree.move_pane("c", "zz", Direction::Left, 0.5));
    assert_eq!(tree, before);
}

#[test]
fn drop_zone_is_the_nearest_edge_band_or_the_middle() {
    use super::{Direction::*, drop_zone};
    let r = [100., 100., 200., 100.];
    assert_eq!(drop_zone(r, [200., 150.]), None);
    assert_eq!(drop_zone(r, [110., 150.]), Some(Left));
    assert_eq!(drop_zone(r, [290., 150.]), Some(Right));
    assert_eq!(drop_zone(r, [200., 105.]), Some(Up));
    assert_eq!(drop_zone(r, [200., 195.]), Some(Down));
    // A corner goes to the side it is proportionally closer to.
    assert_eq!(drop_zone(r, [110., 120.]), Some(Left));
}
