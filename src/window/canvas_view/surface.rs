//! The orchestrator's own surface: full height at the window's edge (`orchestrator.side`), beside
//! the canvas and the Files panel, under one header. It is not a pane or a panel tab. Whether it
//! shows and its dragged width live in canvas.json (`canvas::OrchestratorDock`); the chat inside
//! is window/chat_view.rs. docs/site/content/orchestrator.md explains it.
//!
//! It wraps the whole layout tree, so anything a layout draws (canvas, status strip) keeps to the
//! rest of the window.
use super::*;
use crate::layout::Titlebar;
use crate::settings::Side;

/// The narrowest and widest the surface gets, px (`orchestrator.width` has the same range).
const WIDTH: [f32; 2] = [320., 900.];
/// What the surface always leaves beside it. A window too narrow for both is all surface.
const MIN_CANVAS: f32 = 480.;

/// How the surface shares the window this frame. Expanding only changes what is drawn: the layout
/// keeps the size this gives it, so nothing under an expanded surface moves or reflows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Placement {
    #[default]
    Hidden,
    /// Beside the layout, this wide.
    Beside(f32),
    /// Over the whole of a window too narrow for both; the layout keeps all of it underneath.
    Narrow,
}

fn placement(window: f32, open: bool, width: f32) -> Placement {
    if !open { return Placement::Hidden; }
    let width = width.clamp(WIDTH[0], WIDTH[1]).min(window - MIN_CANVAS);
    if width < WIDTH[0] { Placement::Narrow } else { Placement::Beside(width) }
}

/// The surface's state that does not outlive the window.
pub(in crate::window) struct Surface {
    pub(super) expanded: bool,
    resizing: bool,
    /// What this frame draws.
    place: Placement,
    /// The window's width this frame, less what the surface takes of it.
    pub(super) room: f32,
    focus: FocusHandle,
    /// Where the keyboard was before the surface took it.
    back: Option<FocusHandle>,
}

impl Surface {
    pub(in crate::window) fn new(cx: &mut App) -> Self {
        Self { expanded: false, resizing: false, place: Placement::Hidden, room: 0., focus: cx.focus_handle(), back: None }
    }

    /// Whether the keyboard is inside the surface.
    pub(super) fn has_focus(&self, window: &Window, cx: &App) -> bool { self.focus.contains_focused(window, cx) }
}

/// Covers its parent while an edge is dragged. Panes and tiles take the pointer from whatever is
/// behind them, so only something above them hears the whole drag. `moved` gets the pointer's
/// window x; `done` runs when the button is up, also when it came up outside the window.
pub(super) fn edge_drag(
    moved: fn(&mut AppWindow, f32, &mut Window, &mut Context<AppWindow>), done: fn(&mut AppWindow), cx: &mut Context<AppWindow>,
) -> Div {
    div().absolute().inset_0().occlude().cursor(CursorStyle::ResizeLeftRight)
        .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, window, cx| {
            if e.pressed_button == Some(MouseButton::Left) { moved(this, f32::from(e.position.x), window, cx) } else { done(this) }
            cx.notify();
        }))
        .on_mouse_up(MouseButton::Left, cx.listener(move |this, _, _, cx| { done(this); cx.notify(); }))
}

impl AppWindow {
    fn orchestrator_placement(&self, window: &Window) -> Placement {
        let dock = self.canvas_state.doc.orchestrator;
        placement(window.viewport_size().width.into(), dock.open, dock.width.unwrap_or(self.person.orchestrator_width))
    }

    /// The window width the surface takes away from the layout.
    pub(super) fn orchestrator_inset(&self, window: &Window) -> f32 {
        match self.orchestrator_placement(window) {
            // The 1 px border too.
            Placement::Beside(width) => width + 1.,
            Placement::Hidden | Placement::Narrow => 0.,
        }
    }

    /// `orchestrator_inset`, when the surface stands to the right of the layout.
    pub(super) fn orchestrator_right_inset(&self, window: &Window) -> f32 {
        match self.person.orchestrator_side {
            Side::Right => self.orchestrator_inset(window),
            Side::Left => 0.,
        }
    }

    /// Which of the window's left and right edges the header holds this frame, and with them the
    /// traffic lights or window buttons there.
    pub(super) fn orchestrator_edges(&self) -> [bool; 2] {
        match (self.surface.place, self.person.orchestrator_side) {
            (Placement::Hidden, _) => [false, false],
            (Placement::Narrow, _) => [true, true],
            _ if self.surface.expanded => [true, true],
            (Placement::Beside(_), Side::Left) => [true, false],
            (Placement::Beside(_), Side::Right) => [false, true],
        }
    }

    /// Whether the surface covers `position`.
    pub(super) fn orchestrator_at(&self, position: Point<Pixels>) -> bool {
        self.bounds.borrow().get("cover:orchestrator").is_some_and(|b| b.contains(&position))
    }

    /// Shows the surface. For the user (`person`) its input takes the keyboard; an agent's ask
    /// only shows it.
    pub(super) fn open_orchestrator(&mut self, person: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.canvas_state.doc.orchestrator.open {
            self.canvas_state.doc.orchestrator.open = true;
            self.canvas_changed(cx);
        }
        self.sync_chat(window, cx);
        // The view outlives closing, but its agent process may have been stopped meanwhile.
        self.chat_warm(window, cx);
        if person && let Some(prompt) = self.chat_view.as_ref().map(|slot| slot.view.read(cx).prompt.clone()) {
            if !self.surface.has_focus(window, cx) { self.surface.back = window.focused(cx); }
            prompt.update(cx, |prompt, cx| prompt.focus(window, cx));
        }
        cx.notify();
    }

    /// Hides the surface. The keyboard goes back where it was, unless the user has since taken it
    /// somewhere else.
    pub(super) fn close_orchestrator(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let had_keyboard = self.surface.has_focus(window, cx) || window.focused(cx).is_none();
        self.canvas_state.doc.orchestrator.open = false;
        (self.surface.expanded, self.surface.resizing) = (false, false);
        self.canvas_changed(cx);
        let back = self.surface.back.take();
        if had_keyboard { back.unwrap_or_else(|| self.focus.clone()).focus(window, cx); }
        cx.notify();
    }

    pub(in crate::window) fn toggle_orchestrator(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.canvas_state.doc.orchestrator.open { self.close_orchestrator(window, cx) } else { self.open_orchestrator(true, window, cx) }
    }

    /// Gets the surface out of the way of something the user asked to see.
    pub(in crate::window) fn uncover_orchestrator(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.surface.expanded = false;
        if self.orchestrator_placement(window) == Placement::Narrow { self.close_orchestrator(window, cx); }
    }

    /// `tree`, with the surface beside or over it.
    pub(in crate::window) fn with_orchestrator(&mut self, tree: AnyElement, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.surface.place == Placement::Hidden {
            self.bounds.borrow_mut().remove("cover:orchestrator");
            return tree;
        }
        let bounds = self.bounds.clone();
        let header = self.orchestrator_header(window, cx);
        // "cover:" bounds hide the part of a native web view behind them (browser_mask.rs).
        let surface = div().id("orchestrator").debug_selector(|| "orchestrator".into()).track_focus(&self.surface.focus)
            .relative().flex().flex_col().h_full().min_w_0().bg(c("background"))
            .child(canvas(move |b, _, _| { bounds.borrow_mut().insert("cover:orchestrator".into(), b); }, |_, _, _, _| {}).absolute().size_full())
            .child(header)
            // The clip is what the chat's menus measure to stay inside.
            .child(div().flex_1().min_h_0().overflow_hidden().child(self.chat_body()));
        let layout = div().flex().flex_1().min_w_0().h_full().child(tree);
        let row = div().size_full().relative().flex();
        let over = |surface: Stateful<Div>| surface.absolute().inset_0().occlude().into_any_element();
        let row = match self.surface.place {
            Placement::Beside(width) => {
                // Expanded, the surface covers the window and a spacer keeps the layout's size.
                let (column, cover) = if self.surface.expanded {
                    (div().flex_none().w(px(width)).into_any_element(), Some(over(surface)))
                } else {
                    (surface.flex_none().w(px(width)).into_any_element(), None)
                };
                // A 1 px border, with its grab area over the neighbor painted before it.
                let edge = div().group("orchestrator-resize").relative().flex_none().h_full().w(px(1.))
                    .bg(c(if self.surface.resizing { "ring" } else { "border" }))
                    .group_hover("orchestrator-resize", |d| d.bg(c("ring")))
                    .child(div().id("orchestrator-resize").absolute().top_0().bottom_0().left(px(-5.)).w(px(6.)).occlude()
                        .cursor(CursorStyle::ResizeLeftRight)
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                            this.surface.resizing = true;
                            cx.notify();
                            cx.stop_propagation();
                        })));
                match self.person.orchestrator_side {
                    Side::Right => row.child(layout).child(edge).child(column),
                    Side::Left => row.child(column).child(edge).child(layout),
                }.children(cover)
            }
            Placement::Narrow | Placement::Hidden => row.child(layout).child(over(surface)),
        };
        row.when(self.surface.resizing, |d| d.child(edge_drag(Self::drag_orchestrator, |this| this.surface.resizing = false, cx)))
            .into_any_element()
    }

    /// Sets the width from the pointer at window `x` and saves it.
    fn drag_orchestrator(&mut self, x: f32, window: &mut Window, cx: &mut Context<Self>) {
        let total = f32::from(window.viewport_size().width);
        let width = match self.person.orchestrator_side { Side::Right => total - x, Side::Left => x };
        self.canvas_state.doc.orchestrator.width = Some(width.clamp(WIDTH[0], WIDTH[1].min(total - MIN_CANVAS).max(WIDTH[0])));
        self.canvas_changed(cx);
    }

    /// The one row above the chat. It drags the window, like the bar it stands beside.
    fn orchestrator_header(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let [left, right] = self.orchestrator_edges();
        let lights = left && cfg!(target_os = "macos") && !self.fullscreen && self.titlebar() == Titlebar::Layout;
        let project = self.chat_view.as_ref().map(|slot| slot.view.clone())
            .map(|view| view.update(cx, |view, cx| view.project_button(cx)));
        let button = |id: &'static str, icon: &'static str, label: &'static str, command: Option<&'static str>| {
            panel_button(id, icon, c("muted-foreground"), c("hover")).flex_none().debug_selector(move || id.into())
                .aria_label(label).tooltip(top_strip_tooltip(label.into(), command))
        };
        let expanded = self.surface.expanded;
        let buttons = div().flex().flex_none().items_center().gap(px(4.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(button("orchestrator-new", "icons/message-square-plus.svg", "New thread", Some("chat.new_thread"))
                .on_click(cx.listener(|this, _, window, cx| this.run_key("chat.new_thread", json!({}), window, cx))))
            .child(button("orchestrator-more", "icons/ellipsis.svg", "More", None)
                .on_click(cx.listener(|this, _, window, cx| {
                    let items = [
                        ("icons/square.svg", "Stop the turn", "chat.stop"),
                        ("icons/bot.svg", "Switch brain", "chat.brain"),
                        ("icons/square-terminal.svg", "Open in terminal", "chat.terminal"),
                        ("icons/layers.svg", "Open memory", "chat.memory"),
                        ("icons/file-text.svg", "Edit instructions", "chat.instructions"),
                    ].map(|(icon, label, command)| Item::new(label, command, json!({})).icon(icon, true));
                    this.open_list_menu(items.into(), None, window, cx);
                })))
            // A narrow window is already all surface.
            .when(self.surface.place != Placement::Narrow, |d| d.child(
                button("orchestrator-expand", if expanded { "mods/pane/unzoom.svg" } else { "mods/pane/zoom.svg" },
                    if expanded { "Restore orchestrator" } else { "Expand orchestrator" }, None)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.surface.expanded = !this.surface.expanded;
                        cx.notify();
                    }))))
            .child(button("orchestrator-close", "mods/pane/close.svg", "Close orchestrator", Some("chat.toggle"))
                .on_click(cx.listener(|this, _, window, cx| this.run_key("chat.toggle", json!({}), window, cx))));
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let [before, after] = super::super::titlebar::linux::header_buttons(cx.weak_entity(), [left && self.has_canvas(), right && self.has_canvas()], window, cx);
        #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
        let [before, after]: [Option<Div>; 2] = { let _ = (right, window); [None, None] };
        let header = div().debug_selector(|| "chat-header".into()).flex_none().flex().items_center().gap(px(4.))
            .h(px(BAR)).w_full().pl(px(if lights { bar_inset(true, false) } else { 8. })).pr(px(8.))
            .border_b_1().border_color(c("border"))
            .children(before)
            .child(div().flex().flex_1().min_w_0().children(project))
            .child(buttons)
            .children(after);
        self.window_drag(header, cx)
    }

    /// Before a frame: what the surface takes of it.
    pub(in crate::window) fn place_orchestrator(&mut self, window: &Window) {
        self.surface.place = self.orchestrator_placement(window);
        self.surface.room = f32::from(window.viewport_size().width) - self.orchestrator_inset(window);
    }
}

#[cfg(test)]
mod tests {
    use super::{Placement, placement};
    use crate::window::chat_pane::ChatSlot;
    use crate::window::chat_view::ChatPane;
    use crate::window::tests::{in_own_process, open_window, running_alone};
    use gpui::{AppContext as _, TestAppContext, px, size};
    use serde_json::json;

    #[test]
    fn the_width_is_clamped_and_a_narrow_window_is_all_surface() {
        assert_eq!(placement(1600., false, 420.), Placement::Hidden);
        assert_eq!(placement(1600., true, 420.), Placement::Beside(420.));
        assert_eq!(placement(1600., true, 100.), Placement::Beside(320.));
        assert_eq!(placement(2000., true, 1500.), Placement::Beside(900.));
        // It gives way to the canvas down to its minimum, then takes the whole window.
        assert_eq!(placement(850., true, 420.), Placement::Beside(370.));
        assert_eq!(placement(800., true, 420.), Placement::Beside(320.));
        assert_eq!(placement(799., true, 420.), Placement::Narrow);
    }

    const DOCK_TEST: &str = "window::canvas_view::surface::tests::the_files_dock_headless";

    #[test]
    fn the_files_dock_fits_what_the_surface_leaves() { in_own_process(DOCK_TEST); }

    #[gpui::test]
    fn the_files_dock_headless(cx: &mut TestAppContext) {
        if !running_alone(DOCK_TEST) { return; }
        let (view, cx) = open_window(cx, "dock-test", "", json!({"id":"root","type":"canvas","titlebar":"none"}));
        view.update_in(cx, |this, window, cx| {
            let app = cx.weak_entity();
            let chat = cx.new(|cx| ChatPane::new(app, true, window, cx));
            this.chat_view = Some(ChatSlot { view: chat, stale: false });
            this.canvas_state.files = true;
        });
        for side in [crate::settings::Side::Right, crate::settings::Side::Left] {
            for (window_width, surface, dock) in [(1200., 600., None), (1200., 600., Some(900.)), (860., 380., None), (1600., 420., Some(700.)), (900., 900., None)] {
                cx.simulate_resize(size(px(window_width), px(800.)));
                view.update_in(cx, |this, window, cx| {
                    this.person.orchestrator_side = side;
                    this.canvas_state.doc.panel.width = dock;
                    this.canvas_state.doc.orchestrator.width = Some(surface);
                    this.close_orchestrator(window, cx);
                });
                cx.run_until_parked();
                // Opened over a panel laid out for the whole window: one frame must be enough.
                view.update_in(cx, |this, window, cx| this.open_orchestrator(false, window, cx));
                cx.run_until_parked();
                let at = format!("{side:?} window {window_width} surface {surface} dock {dock:?}");
                let room = window_width - view.update_in(cx, |this, window, _| this.orchestrator_inset(window));
                let start = match side { crate::settings::Side::Left => window_width - room, crate::settings::Side::Right => 0. };
                let panel = cx.debug_bounds("canvas-panel").unwrap();
                let tree = cx.debug_bounds("panel-tree").unwrap();
                let separator = cx.debug_bounds("panel-separator").unwrap();
                assert!(f32::from(panel.right()) <= start + room + 0.5, "{at}: panel {panel:?} past {}", start + room);
                assert!(f32::from(panel.size.width) <= room * 0.75 + 0.5, "{at}: panel {panel:?}");
                assert!(tree.right() <= panel.right() + px(0.5) && tree.left() >= panel.left() - px(0.5), "{at}: tree {tree:?} panel {panel:?}");
                assert_eq!(separator.right(), panel.left(), "{at}: separator");
                // A tool that does not fit wraps out of the bar; one in it stays clear of Home.
                let (home, tile) = (cx.debug_bounds("canvas-home").unwrap(), cx.debug_bounds("canvas-tile").unwrap());
                assert!(tile.top() >= home.bottom() || (tile.left() >= home.right() && tile.right() <= panel.left()), "{at}: home {home:?} tile {tile:?}");
                // No file is open: without room for both, the tree is the panel.
                if f32::from(panel.size.width) < 515. { assert_eq!(tree.size.width, panel.size.width, "{at}"); }
            }
        }
    }

    const MESSAGE_TEST: &str = "window::canvas_view::surface::tests::the_users_message_headless";

    #[test]
    fn a_sent_message_is_copied_from_under_its_bubble_and_recalled_by_up() { in_own_process(MESSAGE_TEST); }

    #[gpui::test]
    fn the_users_message_headless(cx: &mut TestAppContext) {
        if !running_alone(MESSAGE_TEST) { return; }
        let (view, cx) = open_window(cx, "message-test", "", json!({"id":"root","type":"canvas","titlebar":"none"}));
        cx.simulate_resize(size(px(1400.), px(900.)));
        let chat = view.update_in(cx, |this, window, cx| {
            let app = cx.weak_entity();
            let chat = cx.new(|cx| ChatPane::new(app, true, window, cx));
            this.chat_view = Some(ChatSlot { view: chat.clone(), stale: false });
            this.open_orchestrator(true, window, cx);
            chat.update(cx, |chat, cx| chat.apply(vec![json!({"name": "history", "args": {"entries": [
                {"kind": "user", "text": "open **it**\n\nAttached files:\n- `/tmp/a.png`"}, {"kind": "assistant", "text": "Done."}]}})], cx)).unwrap();
            chat
        });
        cx.run_until_parked();
        // The button hangs under the bubble; the pointer gets there without leaving the message.
        let button = cx.debug_bounds("chat-user-copy-0").unwrap();
        let bubble = cx.debug_bounds("chat-user-bubble-0").unwrap();
        let gap = button.top() - bubble.bottom();
        assert!(gap >= px(5.) && gap <= px(8.), "a clear gap under the bubble: {gap:?}");
        cx.simulate_mouse_move(button.center() - gpui::point(px(0.), button.size.height), None, Default::default());
        cx.simulate_mouse_move(gpui::point(button.center().x, bubble.bottom() + gap / 2.), None, Default::default());
        cx.simulate_mouse_move(button.center(), None, Default::default());
        cx.simulate_click(button.center(), Default::default());
        assert_eq!(cx.read_from_clipboard().and_then(|c| c.text()).as_deref(), Some("open **it**"));
        // Typed lines stay lines: markdown would fold these five into two paragraphs.
        chat.update(cx, |chat, cx| chat.apply(vec![json!({"name": "history", "args": {"entries": [
            {"kind": "user", "text": "one"}, {"kind": "user", "text": "one\ntwo\n\n\nfive"}]}})], cx)).unwrap();
        cx.run_until_parked();
        let height = |cx: &mut gpui::VisualTestContext, bubble| cx.debug_bounds(bubble).unwrap().size.height;
        assert_eq!(height(cx, "chat-user-bubble-1") - height(cx, "chat-user-bubble-0"), px(80.));
        chat.update(cx, |chat, cx| chat.apply(vec![json!({"name": "history", "args": {"entries": [
            {"kind": "user", "text": "open **it**"}]}})], cx)).unwrap();
        view.update_in(cx, |this, window, cx| this.open_orchestrator(true, window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("up");
        assert_eq!(chat.read_with(cx, |chat, cx| chat.prompt.read(cx).text(cx).to_string()), "open **it**");
    }

    const SURFACE_TEST: &str = "window::canvas_view::surface::tests::the_surface_headless";

    #[test]
    fn the_surface_shares_the_window_and_gives_the_keyboard_back() { in_own_process(SURFACE_TEST); }

    #[gpui::test]
    fn the_surface_headless(cx: &mut TestAppContext) {
        if !running_alone(SURFACE_TEST) { return; }
        let (view, cx) = open_window(cx, "surface-test", "", json!({"id":"root","type":"canvas","titlebar":"none"}));
        cx.simulate_resize(size(px(1600.), px(900.)));
        let settle = |cx: &mut gpui::VisualTestContext| for _ in 0..3 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        };
        view.update_in(cx, |this, window, cx| {
            // The view is in place first, so no `chat.hello` looks for installed CLIs.
            let app = cx.weak_entity();
            let chat = cx.new(|cx| ChatPane::new(app, true, window, cx));
            this.chat_view = Some(ChatSlot { view: chat, stale: false });
            this.focus.focus(window, cx);
        });
        let canvas = |cx: &mut gpui::VisualTestContext| {
            let b = view.read_with(cx, |this, _| this.bounds.borrow()["canopy-canvas"]);
            (f32::from(b.origin.x), f32::from(b.size.width), view.read_with(cx, |this, _| this.canvas_state.viewport.size[0]))
        };
        let toggle = |cx: &mut gpui::VisualTestContext| {
            view.update_in(cx, |this, window, cx| { this.run_as("chat.toggle", json!({}), true, window, cx); });
            settle(cx);
        };
        settle(cx);
        assert_eq!(canvas(cx), (0., 1600., 1600.));
        let camera = view.read_with(cx, |this, _| this.canvas_state.doc.camera);
        assert!(view.update_in(cx, |this, window, cx| this.run_as("chat.toggle", json!({}), false, window, cx))["error"].is_string(), "not for agents");

        toggle(cx);
        assert_eq!(canvas(cx), (0., 1179., 1179.), "420 and its border on the right");
        assert_eq!(cx.debug_bounds("orchestrator").unwrap().left(), px(1180.));
        assert_eq!(cx.debug_bounds("orchestrator").unwrap().size.height, px(900.), "full height");
        assert!(view.update_in(cx, |this, window, cx| this.surface.has_focus(window, cx)), "the input has the keyboard");
        assert_eq!(view.read_with(cx, |this, _| this.canvas_state.doc.camera), camera);
        toggle(cx);
        assert_eq!(canvas(cx), (0., 1600., 1600.));
        assert!(view.update_in(cx, |this, window, _| this.focus.is_focused(window)), "the keyboard is back");

        // The shortcut works from the chat's own input.
        let shortcut = if cfg!(target_os = "macos") { "cmd-shift-o" } else { "ctrl-alt-o" };
        cx.simulate_keystrokes(shortcut);
        settle(cx);
        assert_eq!(canvas(cx).1, 1179.);
        cx.simulate_keystrokes(shortcut);
        settle(cx);
        assert_eq!(canvas(cx).1, 1600.);

        // With the Files panel open, both stand beside the canvas.
        view.update_in(cx, |this, window, cx| { this.canvas_state.files = true; cx.notify(); let _ = window; });
        settle(cx);
        let docked = canvas(cx).1;
        assert!(docked < 1600.);
        toggle(cx);
        assert!(canvas(cx).1 < docked);
        let panel = view.read_with(cx, |this, _| this.bounds.borrow()["canvas-panel"]);
        assert_eq!(panel.right(), px(1179.), "canvas, panel, orchestrator");
        let line = cx.debug_bounds("panel-separator").unwrap();
        assert_eq!((line.right(), line.top()), (panel.left(), px(0.)), "the panel's edge runs from the top of the window");
        view.update_in(cx, |this, _, cx| { this.canvas_state.files = false; cx.notify(); });

        view.update_in(cx, |this, _, cx| { this.person.orchestrator_side = crate::settings::Side::Left; cx.notify(); });
        settle(cx);
        assert_eq!(canvas(cx), (421., 1179., 1179.));

        // Tiles keep to the canvas, and follow the surface as it comes and goes.
        let screen = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |this, _| this.canvas_state.tile.as_ref().unwrap().screen[2]);
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes.push(crate::canvas::Pane {
                id: "s1".into(), kind: crate::canvas::Kind::Sub { parent: "gone".into(), sub: "a".into() },
                rect: [0., 0., 600., 400.].into(), z: 1, space: None, color: None, pinned: None });
            this.canvas_state.doc.panes.push(crate::canvas::Pane {
                id: "f1".into(), kind: crate::canvas::Kind::File { path: "/nowhere.md".into(), role: crate::canvas::FileRole::Doc },
                rect: [700., 0., 600., 400.].into(), z: 2, space: None, color: None, pinned: None });
            this.tile_canvas(true, window, cx);
        });
        settle(cx);
        let beside = screen(cx);
        assert!(beside <= 1179.);
        toggle(cx);
        assert_eq!(screen(cx), beside + 421.);
        toggle(cx);
        assert_eq!(screen(cx), beside);

        // Its edge drags both ways over panes, which take the pointer from what is behind them.
        view.update_in(cx, |this, _, cx| { this.person.orchestrator_side = crate::settings::Side::Right; cx.notify(); });
        settle(cx);
        let none = gpui::Modifiers::default();
        let wide = |cx: &mut gpui::VisualTestContext| f32::from(cx.debug_bounds("orchestrator").unwrap().size.width);
        let card = cx.debug_bounds("pane-card").unwrap();
        assert!(card.contains(&gpui::point(px(1040.), px(250.))) && card.contains(&gpui::point(px(900.), px(250.))), "the drag crosses a pane: {card:?}");
        for (from, to) in [(420., 700.), (700., 420.)] {
            assert_eq!(wide(cx), from);
            cx.simulate_mouse_down(gpui::point(px(1600. - from - 3.), px(250.)), gpui::MouseButton::Left, none);
            settle(cx);
            for x in [1600. - (from + to) / 2., 1600. - to] {
                cx.simulate_mouse_move(gpui::point(px(x), px(250.)), gpui::MouseButton::Left, none);
                settle(cx);
            }
            cx.simulate_mouse_up(gpui::point(px(1600. - to), px(250.)), gpui::MouseButton::Left, none);
            settle(cx);
            assert_eq!(wide(cx), to);
        }
        cx.simulate_mouse_move(gpui::point(px(800.), px(250.)), None, none);
        settle(cx);
        assert_eq!(wide(cx), 420., "letting go ends the drag");
        // The Files panel's edge is the same.
        view.update_in(cx, |this, _, cx| { this.canvas_state.files = true; cx.notify(); });
        settle(cx);
        let edge = |cx: &mut gpui::VisualTestContext| f32::from(view.read_with(cx, |this, _| this.bounds.borrow()["canvas-panel"]).left());
        let start = edge(cx);
        cx.simulate_mouse_down(gpui::point(px(start - 3.), px(250.)), gpui::MouseButton::Left, none);
        settle(cx);
        cx.simulate_mouse_move(gpui::point(px(start - 60.), px(250.)), gpui::MouseButton::Left, none);
        settle(cx);
        cx.simulate_mouse_up(gpui::point(px(start - 60.), px(250.)), gpui::MouseButton::Left, none);
        settle(cx);
        assert!((edge(cx) - (start - 60.)).abs() <= 1., "{start} -> {}", edge(cx));
        view.update_in(cx, |this, _, cx| { this.canvas_state.files = false; cx.notify(); });
        view.update_in(cx, |this, _, cx| { this.person.orchestrator_side = crate::settings::Side::Left; cx.notify(); });
        settle(cx);

        // Expanded, it covers the window and nothing underneath moves or reflows.
        view.update_in(cx, |this, _, cx| { this.surface.expanded = true; cx.notify(); });
        settle(cx);
        assert_eq!(cx.debug_bounds("orchestrator").unwrap().size.width, px(1600.));
        assert_eq!((canvas(cx).1, screen(cx)), (1179., beside));
        view.update_in(cx, |this, _, cx| { this.surface.expanded = false; cx.notify(); });

        // A narrow window: over the canvas, which keeps its size.
        cx.simulate_resize(size(px(700.), px(900.)));
        settle(cx);
        assert_eq!(cx.debug_bounds("orchestrator").unwrap().size.width, px(700.));
        assert_eq!(canvas(cx).1, 700.);

        // A narrow window: what the user asks to see is not left behind the surface.
        let open = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |this, _| this.canvas_state.doc.orchestrator.open);
        view.update_in(cx, |this, window, cx| this.show_full_size("f1", window, cx));
        assert!(!open(cx), "an opened pane");
        toggle(cx);
        view.update_in(cx, |this, window, cx| { this.run_as("pane.focus", json!({"pane": "f1"}), false, window, cx); });
        assert!(open(cx), "an agent's ask leaves it");
        view.update_in(cx, |this, window, cx| { this.run_as("pane.focus", json!({"pane": "f1"}), true, window, cx); });
        assert!(!open(cx), "a jump to a pane");
        toggle(cx);

        // Closing from elsewhere leaves the keyboard where the user put it.
        view.update_in(cx, |this, window, cx| this.panel_paste_focus.focus(window, cx));
        toggle(cx);
        assert!(view.read_with(cx, |this, _| !this.canvas_state.doc.orchestrator.open));
    }
}
