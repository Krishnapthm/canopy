//! Panes stay where the person is looking: opening one, and leaving a grid.
use super::{AppWindow, canophy, json};
use crate::window::tests::{in_own_process, open_window, running_alone};
use gpui::{TestAppContext, VisualTestContext};

const ADOPT: &str = "window::canvas_view::placement_tests::adopted";
const EXIT: &str = "window::canvas_view::placement_tests::grid_exit";

/// Whether pane `id` is on screen.
fn on_screen(this: &AppWindow, id: &str) -> bool {
    let pane = this.canvas_state.doc.panes.iter().find(|p| p.id == id).unwrap();
    canophy::units::intersects(this.canvas_state.doc.camera.rect_to_screen(pane.footprint()), this.canvas_state.viewport.open)
}

fn terminals(this: &mut AppWindow, panes: &[(&str, [f32; 2])]) {
    this.canvas_state.doc.panes = panes.iter().enumerate().map(|(z, (id, [x, y]))| serde_json::from_value(json!(
        {"id":id,"kind":"terminal","props":{"size":[600,400]},"rect":[x,y,600,400],"z":z})).unwrap()).collect();
    for (id, _) in panes { this.live.insert((*id).into(), json!({})); }
}

fn settle(view: &gpui::Entity<AppWindow>, cx: &mut VisualTestContext) {
    view.update(cx, |this, cx| { this.canvas_state.settle_for_test(); this.canvas_state.finish_camera_for_test(); cx.notify(); });
    cx.run_until_parked();
}

#[test]
fn a_terminal_the_window_finds_opens_in_view() { in_own_process(ADOPT); }

/// A terminal started elsewhere lands where the person is looking, not by far-off panes.
#[gpui::test]
fn adopted(cx: &mut TestAppContext) {
    if !running_alone(ADOPT) { return; }
    let (view, cx) = open_window(cx, "adopted", "", json!({"id":"root","type":"canvas"}));
    cx.simulate_resize(gpui::size(gpui::px(1500.), gpui::px(900.)));
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        terminals(this, &[("far", [-6000., -6000.])]);
        this.canvas_state.step(canophy::Intent::Camera(canophy::Camera::new(5000., 5000., 1.)));
        this.model.add_space("s", "S", &crate::window::home(), crate::model::Tab::new("tab", "", "pane", "new"));
        this.live.insert("new".into(), json!({"address":"new","state":"live"}));
        this.canvas_state.doc.room = Some("s".into());
        this.sync_canvas(window, cx);
        assert!(on_screen(this, "new"), "{:?}", this.canvas_state.doc.panes);
    });
}

#[test]
fn leaving_a_grid_keeps_its_panes_in_view() { in_own_process(EXIT); }

/// Zoom out of a grid, open it again and leave it: no pane flies off to where it once stood.
#[gpui::test]
fn grid_exit(cx: &mut TestAppContext) {
    if !running_alone(EXIT) { return; }
    let (view, cx) = open_window(cx, "grid-exit", "", json!({"id":"root","type":"canvas"}));
    cx.simulate_resize(gpui::size(gpui::px(1500.), gpui::px(900.)));
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        terminals(this, &[("t1", [0., 0.]), ("t2", [700., 0.])]);
        this.canvas_state.selected = vec!["t1".into(), "t2".into()];
        this.tile_canvas(true, window, cx);
        this.canvas_state.settle_for_test();
        this.canvas_command("canvas.fit_all", window, cx);
    });
    settle(&view, cx);
    view.update_in(cx, |this, window, cx| {
        // The block is moved far from where its panes stood, and looked at there.
        this.canvas_state.step(canophy::Intent::Move { ids: vec!["t1".into()], world: [8000., 8000.], screen: [0., 0.] });
        let at = this.canvas_state.doc.panes[0].rect;
        this.canvas_state.step(canophy::Intent::Camera(canophy::Camera::new(at.x - 50., at.y - 50., 1.)));
        this.canvas_state.selected = vec!["t1".into()];
        this.open_grid("t1", window, cx);
        assert!(this.canvas_state.locked());
        this.canvas_state.settle_for_test();
    });
    settle(&view, cx);
    view.update_in(cx, |this, window, cx| this.tile_canvas(true, window, cx));
    settle(&view, cx);
    view.update(cx, |this, _| {
        assert!(!this.canvas_state.locked() && this.canvas_state.doc.grids.is_empty());
        assert!(on_screen(this, "t1") && on_screen(this, "t2"), "{:?}", this.canvas_state.doc.panes);
        let [a, b] = [0, 1].map(|i| this.canvas_state.doc.panes[i].footprint());
        assert!(!canophy::units::intersects(a, b), "side by side, not stacked: {a:?} {b:?}");
    });
}

const TABBED: &str = "window::canvas_view::placement_tests::tabbed";

#[test]
fn a_terminal_opens_as_a_tab_and_back() { in_own_process(TABBED); }

/// Its tab shows the same terminal view and takes the keyboard; the canvas gives it its place
/// back; a program that ends takes its tab with it.
#[gpui::test]
fn tabbed(cx: &mut TestAppContext) {
    if !running_alone(TABBED) { return; }
    let (view, cx) = open_window(cx, "tabbed", "", json!({"id":"root","type":"canvas"}));
    cx.simulate_resize(gpui::size(gpui::px(1500.), gpui::px(900.)));
    cx.run_until_parked();
    let slot = super::cell_slot("t1");
    let (terminal, rect) = view.update_in(cx, |this, window, cx| {
        terminals(this, &[("t1", [0., 0.])]);
        this.model.add_space("s", "S", &crate::window::home(), crate::model::Tab::new("tab", "", "pane", "t1"));
        this.canvas_state.doc.panes[0].space = Some("s".into());
        this.canvas_state.doc.room = Some("s".into());
        this.sync(window, cx);
        let before = (this.terms[&slot].view.clone(), this.canvas_state.doc.panes[0].rect);
        let reply = this.run_as("canvas.pane_dock", json!({"pane":"t1"}), true, window, cx);
        assert_eq!(reply["docked"], true, "{reply}");
        before
    });
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        let s = &this.canvas_state;
        assert_eq!(s.active_panel_pane(), Some("t1"), "room {:?} active {:?} tabs {:?} file {:?} pane {:?}", s.doc.room, s.active_dock_space(), s.doc.panel.tabs, s.file, s.doc.panes);
        assert_eq!(this.terms[&slot].view, terminal, "one view, moved");
        assert!(this.focused_cell().unwrap().focus.is_focused(window), "typing goes to the tab");
        // Another surface takes over: the hidden terminal lets the keyboard go.
        this.canvas_state.file = None;
        assert!(this.focused_cell().is_none());
        this.run_as("canvas.pane_dock", json!({"pane":"t1","docked":false}), true, window, cx);
        assert_eq!((this.canvas_state.doc.panes[0].rect, this.canvas_state.doc.docked("t1")), (rect, false));
        this.run_as("canvas.pane_dock", json!({"pane":"t1"}), true, window, cx);
        this.live.remove("t1");
        this.born.borrow_mut().clear();
        this.sync_canvas(window, cx);
        assert!(this.canvas_state.doc.panel.tabs.is_empty() && this.canvas_state.file.is_none());
    });
}

const ARROWS: &str = "window::canvas_view::placement_tests::arrows";

#[test]
fn arrows_leave_a_grid_and_come_back() { in_own_process(ARROWS); }

/// Right from a grid's cell fits the next pane outside it; Left from there opens the grid again.
#[gpui::test]
fn arrows(cx: &mut TestAppContext) {
    if !running_alone(ARROWS) { return; }
    let (view, cx) = open_window(cx, "arrows", "", json!({"id":"root","type":"canvas"}));
    cx.simulate_resize(gpui::size(gpui::px(1500.), gpui::px(900.)));
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        terminals(this, &[("t1", [0., 0.]), ("t2", [700., 0.]), ("t3", [1400., 0.])]);
        this.canvas_state.selected = vec!["t1".into(), "t2".into()];
        this.tile_canvas(true, window, cx);
        this.focus_canvas_pane("t1".into(), window, cx);
        this.canvas_state.settle_for_test();
    });
    settle(&view, cx);
    view.update_in(cx, |this, window, cx| { this.run_as("pane.go", json!({"direction":"right"}), true, window, cx); });
    settle(&view, cx);
    view.update_in(cx, |this, window, cx| {
        assert!(!this.canvas_state.locked(), "the grid is left, not walked");
        assert_eq!((this.fitted(), this.canvas_state.entered()), (Some("t3"), Some("t3")));
        assert_eq!(this.canvas_state.doc.grids.len(), 1, "and stays on the canvas");
        this.run_as("pane.go", json!({"direction":"left"}), true, window, cx);
    });
    settle(&view, cx);
    view.update(cx, |this, _| {
        assert!(this.canvas_state.locked());
        assert_eq!(this.canvas_state.selected, ["t2"], "the neighbor's side of the grid");
    });
}

const SPLIT: &str = "window::canvas_view::placement_tests::split";

#[test]
fn splitting_a_pane_opens_a_grid() { in_own_process(SPLIT); }

/// The user's split puts the pane and its new terminal in a grid of their own, side by side
/// or stacked as asked; the other panes stay out of it.
#[gpui::test]
fn split(cx: &mut TestAppContext) {
    if !running_alone(SPLIT) { return; }
    let (view, cx) = open_window(cx, "split", "", json!({"id":"root","type":"canvas"}));
    cx.simulate_resize(gpui::size(gpui::px(1500.), gpui::px(900.)));
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        terminals(this, &[("t1", [0., 0.]), ("t2", [700., 0.]), ("new", [1400., 0.])]);
        assert!(this.split_into_grid("t1", "new", canophy::Direction::Down, window, cx));
        let tile = this.canvas_state.tile.as_ref().unwrap();
        assert!(tile.contains("t1") && tile.contains("new") && !tile.contains("t2"));
        let cells = tile.rects(0.);
        let at = |id: &str| cells.iter().find(|(k, _)| k == id).unwrap().1;
        assert!(at("new")[1] > at("t1")[1], "{cells:?}");
        assert_eq!(this.canvas_state.selected, ["new"]);
    });
}
