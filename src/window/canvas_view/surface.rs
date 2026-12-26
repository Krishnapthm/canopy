//! The orchestrator's own surface at the window's right edge: beside the canvas and its tabs, or
//! floating over them in a layout whose panels keep a gap. It is not a pane or a tab. Whether it
//! shows and its dragged width live in canvas.json (`canvas::OrchestratorDock`); the chat inside
//! is window/chat_view.rs. docs/site/content/orchestrator.md explains it.
//!
//! It wraps the whole layout tree, so anything a layout draws (canvas, status strip) keeps to the
//! rest of the window. The regions of that rest are in shell.rs.
use super::*;
use crate::layout::Titlebar;
use ai_elements::{Button, OnSurface as _, Panel, Resizer, Side, Tokens, u};

/// The narrowest and widest the surface gets, px (`orchestrator.width` has the same range).
const WIDTH: [f32; 2] = [320., 900.];
/// What the surface always leaves beside it. A window too narrow for both is all surface.
const MIN_CANVAS: f32 = 480.;

/// How the surface shares the window this frame. Expanding only changes what is drawn: the layout
/// keeps the size this gives it, so nothing under an expanded surface moves or reflows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Placement {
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
    /// What this frame draws.
    place: Placement,
    focus: FocusHandle,
    /// Where the keyboard was before the surface took it.
    back: Option<FocusHandle>,
}

impl Surface {
    pub(in crate::window) fn new(cx: &mut App) -> Self {
        Self { expanded: false, place: Placement::Hidden, focus: cx.focus_handle(), back: None }
    }

    /// Whether the keyboard is inside the surface.
    pub(super) fn has_focus(&self, window: &Window, cx: &App) -> bool { self.focus.contains_focused(window, cx) }
}

impl AppWindow {
    fn orchestrator_placement(&self, window: &Window) -> Placement {
        let dock = self.canvas_state.doc.orchestrator;
        placement(window.viewport_size().width.into(), dock.open, dock.width.unwrap_or(self.person.orchestrator_width))
    }

    /// Its width while it stands beside the canvas or floats over it.
    pub(super) fn orchestrator_width(&self, window: &Window) -> Option<f32> {
        match self.orchestrator_placement(window) {
            Placement::Beside(width) => Some(width),
            Placement::Hidden | Placement::Narrow => None,
        }
    }

    /// Where it opens in a window `window` px wide.
    pub(super) fn orchestrator_rest(&self, window: f32) -> Placement {
        placement(window, true, self.canvas_state.doc.orchestrator.width.unwrap_or(self.person.orchestrator_width))
    }

    /// Which of the window's left and right edges the header holds this frame, and with them the
    /// traffic lights or window buttons there.
    pub(super) fn orchestrator_edges(&self) -> [bool; 2] {
        match self.surface.place {
            Placement::Hidden => [false, false],
            Placement::Narrow => [true, true],
            Placement::Beside(_) => [self.surface.expanded, true],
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
        self.surface.expanded = false;
        self.canvas_changed(cx);
        let back = self.surface.back.take();
        if had_keyboard { back.unwrap_or_else(|| self.focus.clone()).focus(window, cx); }
        cx.notify();
    }

    pub(in crate::window) fn toggle_orchestrator(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.canvas_state.doc.orchestrator.open { self.close_orchestrator(window, cx) } else { self.open_orchestrator(true, window, cx) }
    }

    /// Fills the window with the surface, or puts it back.
    pub(in crate::window) fn expand_orchestrator(&mut self, cx: &mut Context<Self>) {
        self.surface.expanded = !self.surface.expanded;
        cx.notify();
    }

    /// Gets the surface out of the way of something the user asked to see.
    pub(in crate::window) fn uncover_orchestrator(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.surface.expanded = false;
        if self.orchestrator_placement(window) == Placement::Narrow { self.close_orchestrator(window, cx); }
    }

    /// `tree`, with the surface beside or over it. Beside a flush layout it slides: the layout
    /// takes its new width at once and only the surface moves, so the canvas lays out one time.
    pub(in crate::window) fn with_orchestrator(&mut self, tree: AnyElement, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let floats = settings::get().shell.floats();
        let open = self.surface.place != Placement::Hidden;
        if open { self.sync_seen(cx); } else { self.bounds.borrow_mut().remove("cover:orchestrator"); }
        let layout = div().flex().flex_1().min_w_0().h_full().child(tree);
        let row = div().size_full().relative().flex();
        // Shut, the width it had while open, which it slides out at, or shrinks into its icon at.
        let side = self.sides.right;
        let width = match self.surface.place {
            Placement::Beside(width) => Some(width),
            Placement::Narrow => None,
            Placement::Hidden => {
                match self.orchestrator_rest(window.viewport_size().width.into()) {
                    Placement::Beside(width) if !floats || side.visible() => Some(width),
                    Placement::Beside(_) | Placement::Narrow | Placement::Hidden => return row.child(layout).into_any_element(),
                }
            }
        };
        let panel = Tokens::of(cx).surfaces.panel;
        // Built only when drawn, so a shut surface costs nothing.
        let column = Column(cx.weak_entity());
        let surface = |column: Column| {
            let bounds = self.bounds.clone();
            // "cover:" bounds hide the part of a native web view behind them (browser_mask.rs).
            div().id("orchestrator").debug_selector(|| "orchestrator".into()).track_focus(&self.surface.focus)
                .relative().flex().flex_col().min_w_0()
                .child(canvas(move |b, window, _| { bounds.borrow_mut().insert("cover:orchestrator".into(), window.drawn_bounds(b)); }, |_, _, _, _| {}).absolute().size_full())
                .child(column)
        };
        let over = |surface: Stateful<Div>| surface.absolute().inset_0().occlude().bg(panel.background);
        let Some(width) = width else { return row.child(layout).child(over(surface(column))).into_any_element() };
        let most = WIDTH[1].min(f32::from(window.viewport_size().width) - MIN_CANVAS).max(WIDTH[0]);
        let edge = Resizer::new("orchestrator-resize", Side::Right, width, WIDTH[0]..=most).on_resize(self.act(cx, |this, width: f32, _, cx| {
            this.canvas_state.doc.orchestrator.width = Some(width);
            this.canvas_changed(cx);
            cx.notify();
        }));
        if floats {
            let unit = |n: f32| px(n * shell::scale());
            let gap = unit(panel.gap);
            // The corner it shrinks into: the middle of its icon.
            let half = unit(settings::get().shell.top / 2.);
            let corner = [f32::from(window.viewport_size().width - gap - half), f32::from(gap + half)];
            return row.child(layout).map(|row| if self.surface.expanded { row.child(over(surface(column))) } else {
                let layer = div().child(surface(column).absolute().top(gap).right(gap).bottom(gap).w(px(width)).occlude().surface(&panel, px(settings::ui_font_size())))
                    .when(open, |d| d.child(div().absolute().top(gap + unit(16.)).bottom(gap + unit(16.)).right(gap + px(width)).child(edge)));
                row.child(side.shrink(corner, layer))
            }).into_any_element();
        }
        // Expanded, the surface covers the window and a spacer keeps the layout's size.
        if self.surface.expanded {
            return row.child(layout).child(edge).child(div().flex_none().w(px(width))).child(over(surface(column))).into_any_element();
        }
        row.child(layout)
            .when(open, |row| row.child(edge).child(div().flex_none().w(px(width))))
            .child(div().absolute().top_0().bottom_0().right_0().flex()
                .child(Panel::new("orchestrator-panel", Side::Right, width, open)
                    .child(surface(column).size_full().bg(panel.background))))
            .into_any_element()
    }

    /// Tells the composer how many panes of the space in view are on the canvas and in tabs.
    fn sync_seen(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.chat_view.as_ref().map(|slot| slot.view.clone()) else { return };
        let seen = self.canvas_state.doc.seen();
        view.update(cx, |view, cx| view.set_seen(seen, cx));
    }

    /// The header above the chat.
    fn orchestrator_column(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let header = self.orchestrator_header(window, cx);
        div().size_full().flex().flex_col().child(header)
            // The clip is what the chat's menus measure to stay inside.
            .child(div().flex_1().min_h_0().overflow_hidden().child(self.chat_body()))
            .into_any_element()
    }

    /// The one row above the chat. It drags the window, like the bar it stands beside.
    fn orchestrator_header(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let [left, right] = self.orchestrator_edges();
        let lights = left && cfg!(target_os = "macos") && !self.fullscreen && self.titlebar() == Titlebar::Layout;
        let project = self.chat_view.as_ref().map(|slot| slot.view.clone())
            .map(|view| view.update(cx, |view, cx| view.project_button(cx)));
        // Wrapped for a tooltip that names the shortcut.
        let button = |id: &'static str, icon: &'static str, label: &'static str, command: Option<&'static str>, on_click: Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>| {
            div().id(id).debug_selector(move || id.into()).flex_none().tooltip(top_strip_tooltip(label.into(), command))
                .child(Button::icon(id, icon, label).on_click(on_click))
        };
        let expanded = self.surface.expanded;
        let buttons = div().flex().flex_none().items_center().gap(u(2.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(button("orchestrator-new", "icons/newchat.svg", "New thread", Some("chat.new_thread"),
                Box::new(cx.listener(|this, _, window, cx| this.run_key("chat.new_thread", json!({}), window, cx)))))
            .child(button("orchestrator-more", "icons/ellipsis.svg", "More", None, Box::new(cx.listener(move |this, _, window, cx| {
                let mut items: Vec<Item> = [
                    ("icons/square.svg", "Stop the turn", "chat.stop"),
                    ("icons/bot.svg", "Switch brain", "chat.brain"),
                    ("icons/square-terminal.svg", "Open in terminal", "chat.terminal"),
                    ("icons/layers.svg", "Open memory", "chat.memory"),
                    ("icons/file-text.svg", "Edit instructions", "chat.instructions"),
                ].map(|(icon, label, command)| Item::new(label, command, json!({})).icon(icon, true)).into();
                // A narrow window is already all surface.
                if this.surface.place != Placement::Narrow && !expanded {
                    items.push(Item::new("Expand orchestrator", "chat.toggle", json!({"expand": true})).icon("mods/pane/zoom.svg", true));
                }
                this.open_list_menu(items, None, window, cx);
            }))))
            .when(expanded && self.surface.place != Placement::Narrow, |d| d.child(
                button("orchestrator-expand", "mods/pane/unzoom.svg", "Restore orchestrator", None,
                    Box::new(cx.listener(|this, _, _, cx| this.expand_orchestrator(cx))))))
            .child(button("orchestrator-close", "icons/x.svg", "Hide orchestrator", Some("chat.toggle"),
                Box::new(cx.listener(|this, _, window, cx| this.run_key("chat.toggle", json!({}), window, cx)))));
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let [before, after] = super::super::titlebar::linux::header_buttons(cx.weak_entity(), [left && self.has_canvas(), right && self.has_canvas()], window, cx);
        #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
        let [before, after]: [Option<Div>; 2] = { let _ = (right, window); [None, None] };
        let header = div().debug_selector(|| "chat-header".into()).flex_none().flex().items_center().gap(u(2.))
            .h(u(44.)).w_full().border_b_1().border_color(Tokens::of(cx).border).pl(if lights { px(bar_inset(true, false)) } else { px(8. * shell::scale()) }).pr(u(8.))
            .children(before)
            .child(div().flex().flex_1().min_w_0().children(project))
            .child(buttons)
            .children(after);
        self.window_drag(header, cx)
    }

    /// Before a frame: what the surface takes of it.
    pub(in crate::window) fn place_orchestrator(&mut self, window: &Window) {
        self.surface.place = self.orchestrator_placement(window);
    }
}

/// The surface's header and chat, built when they are drawn: a panel that is shut drops it unbuilt.
#[derive(IntoElement)]
struct Column(WeakEntity<AppWindow>);

impl RenderOnce for Column {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.0.update(cx, |this, cx| this.orchestrator_column(window, cx)).unwrap_or_else(|_| div().into_any_element())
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
        });
        for (window_width, surface, files) in [(1200., 600., None), (1600., 420., Some(500.)), (1200., 420., Some(620.)), (860., 380., None), (900., 900., None)] {
            cx.simulate_resize(size(px(window_width), px(800.)));
            view.update_in(cx, |this, window, cx| {
                this.canvas_state.doc.panel.tree_width = files;
                this.canvas_state.doc.orchestrator.width = Some(surface);
                this.close_orchestrator(window, cx);
            });
            cx.run_until_parked();
            // Opened over a canvas laid out for the whole window: one frame must be enough.
            view.update_in(cx, |this, window, cx| this.open_orchestrator(false, window, cx));
            cx.run_until_parked();
            let at = format!("window {window_width} surface {surface} files {files:?}");
            let room = window_width - view.read_with(cx, |this, _| this.shell.beside);
            let (strip, tabs) = (cx.debug_bounds("region-strip").unwrap(), cx.debug_bounds("region-tabs").unwrap());
            assert_eq!(f32::from(tabs.right()), room, "{at}");
            assert_eq!(f32::from(strip.size.width), 76., "{at}: the spaces always show");
            // The file column gives way before the center gets too narrow.
            let shown = view.read_with(cx, |this, _| this.files_shown());
            assert_eq!(shown, window_width >= 820. && room - 1. - 76. - files.unwrap_or(256.) >= 359., "{at}");
            assert!(f32::from(tabs.size.width) >= if shown { 359. } else { 0. }, "{at}: {tabs:?}");
            // A tool that does not fit wraps out of the row; one in it stays inside.
            let tile = cx.debug_bounds("tab-menu").unwrap();
            assert!(tile.top() >= tabs.bottom() - px(8.) || tile.right() <= tabs.right(), "{at}: {tile:?}");
        }
    }

    const MESSAGE_TEST: &str = "window::canvas_view::surface::tests::the_users_message_headless";

    #[test]
    fn a_sent_message_is_copied_from_beside_its_bubble_and_recalled_by_up() { in_own_process(MESSAGE_TEST); }

    #[gpui::test]
    fn the_users_message_headless(cx: &mut TestAppContext) {
        if !running_alone(MESSAGE_TEST) { return; }
        let (view, cx) = open_window(cx, "message-test", "", json!({"id":"root","type":"canvas","titlebar":"none"}));
        cx.simulate_resize(size(px(1400.), px(900.)));
        cx.update(|_, cx| cx.set_reduce_motion(true));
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
        // The button stands left of the bubble; the pointer gets there without leaving the message.
        let button = cx.debug_bounds("chat-message-0-copy").unwrap();
        let bubble = cx.debug_bounds("chat-user-bubble-0").unwrap();
        assert!(button.right() < bubble.left(), "{button:?} {bubble:?}");
        cx.simulate_mouse_move(bubble.center(), None, Default::default());
        cx.simulate_mouse_move(button.center(), None, Default::default());
        cx.simulate_click(button.center(), Default::default());
        assert_eq!(cx.read_from_clipboard().and_then(|c| c.text()).as_deref(), Some("open **it**"));
        // Typed lines stay lines: markdown would fold these five into two paragraphs.
        chat.update(cx, |chat, cx| chat.apply(vec![json!({"name": "history", "args": {"entries": [
            {"kind": "user", "text": "one"}, {"kind": "user", "text": "one\ntwo\n\n\nfive"}]}})], cx)).unwrap();
        cx.run_until_parked();
        let height = |cx: &mut gpui::VisualTestContext, bubble| cx.debug_bounds(bubble).unwrap().size.height;
        assert_eq!(height(cx, "chat-user-bubble-1") - height(cx, "chat-user-bubble-0"), px(76.));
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
        cx.update(|_, cx| cx.set_reduce_motion(true));
        let settle = |cx: &mut gpui::VisualTestContext| for _ in 0..3 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        };
        view.update_in(cx, |this, window, cx| {
            // The view is in place first, so no `chat.hello` looks for installed CLIs.
            let app = cx.weak_entity();
            let chat = cx.new(|cx| ChatPane::new(app, true, window, cx));
            this.chat_view = Some(ChatSlot { view: chat, stale: false });
            this.canvas_state.doc.orchestrator.width = Some(420.);
            this.canvas_state.doc.panel.tree_hidden = true;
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
        assert_eq!(canvas(cx), (76., 1524., 1524.), "after the spaces strip");
        let camera = view.read_with(cx, |this, _| this.canvas_state.doc.camera);
        assert!(view.update_in(cx, |this, window, cx| this.run_as("chat.toggle", json!({}), false, window, cx))["error"].is_string(), "not for agents");

        toggle(cx);
        assert_eq!(canvas(cx), (76., 1103., 1103.), "420 and its line on the right");
        assert_eq!(cx.debug_bounds("orchestrator").unwrap().left(), px(1180.));
        assert_eq!(cx.debug_bounds("orchestrator").unwrap().size.height, px(900.), "full height");
        assert!(view.update_in(cx, |this, window, cx| this.surface.has_focus(window, cx)), "the input has the keyboard");
        assert_eq!(view.read_with(cx, |this, _| this.canvas_state.doc.camera), camera);
        toggle(cx);
        assert_eq!(canvas(cx), (76., 1524., 1524.));
        assert!(view.update_in(cx, |this, window, _| this.focus.is_focused(window)), "the keyboard is back");

        // The shortcut works from the chat's own input.
        let shortcut = if cfg!(target_os = "macos") { "cmd-shift-o" } else { "ctrl-alt-o" };
        cx.simulate_keystrokes(shortcut);
        settle(cx);
        assert_eq!(canvas(cx).1, 1103.);
        cx.simulate_keystrokes(shortcut);
        settle(cx);
        assert_eq!(canvas(cx).1, 1524.);

        // The files stand on the other side.
        let files = |cx: &mut gpui::VisualTestContext, hidden: bool| {
            view.update_in(cx, |this, _, cx| { this.canvas_state.doc.panel.tree_hidden = hidden; cx.notify(); });
            settle(cx);
        };
        files(cx, false);
        toggle(cx);
        assert_eq!(canvas(cx), (333., 846., 846.), "strip, files, canvas, orchestrator");
        files(cx, true);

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
        assert!(beside <= 1103.);
        toggle(cx);
        assert_eq!(screen(cx), beside + 421.);
        toggle(cx);
        assert_eq!(screen(cx), beside);
        files(cx, false);
        assert_eq!(screen(cx), beside - 257.);
        files(cx, true);
        assert_eq!(screen(cx), beside);

        // Its edge drags both ways over panes, which take the pointer from what is behind them.
        let none = gpui::Modifiers::default();
        let wide = |cx: &mut gpui::VisualTestContext| f32::from(cx.debug_bounds("orchestrator").unwrap().size.width);
        let card = cx.debug_bounds("pane-card").unwrap();
        assert!(card.contains(&gpui::point(px(1040.), px(250.))) && card.contains(&gpui::point(px(900.), px(250.))), "the drag crosses a pane: {card:?}");
        for (from, to) in [(420., 700.), (700., 420.)] {
            assert_eq!(wide(cx), from);
            cx.simulate_mouse_down(gpui::point(px(1600. - from - 3.), px(250.)), gpui::MouseButton::Left, none);
            settle(cx);
            for x in [1600. - (from + to) / 2., 1600. - to] {
                cx.simulate_mouse_move(gpui::point(px(x - 3.), px(250.)), gpui::MouseButton::Left, none);
                settle(cx);
            }
            cx.simulate_mouse_up(gpui::point(px(1600. - to), px(250.)), gpui::MouseButton::Left, none);
            settle(cx);
            assert_eq!(wide(cx), to);
        }
        cx.simulate_mouse_move(gpui::point(px(800.), px(250.)), None, none);
        settle(cx);
        assert_eq!(wide(cx), 420., "letting go ends the drag");
        // The file column's edge is the same.
        files(cx, false);
        let edge = |cx: &mut gpui::VisualTestContext| f32::from(cx.debug_bounds("region-tabs").unwrap().left());
        assert_eq!(edge(cx), 333.);
        for (from, to, expected) in [(333., 393., 393.), (393., 100., 277.)] {
            cx.simulate_mouse_down(gpui::point(px(from - 2.), px(250.)), gpui::MouseButton::Left, none);
            settle(cx);
            cx.simulate_mouse_move(gpui::point(px(to - 2.), px(250.)), gpui::MouseButton::Left, none);
            settle(cx);
            cx.simulate_mouse_up(gpui::point(px(to - 2.), px(250.)), gpui::MouseButton::Left, none);
            settle(cx);
            assert_eq!(edge(cx), expected, "never narrower than 200");
        }
        files(cx, true);

        // Expanded, it covers the window and nothing underneath moves or reflows.
        view.update_in(cx, |this, _, cx| { this.surface.expanded = true; cx.notify(); });
        settle(cx);
        assert_eq!(cx.debug_bounds("orchestrator").unwrap().size.width, px(1600.));
        assert_eq!((canvas(cx).1, screen(cx)), (1103., beside));
        view.update_in(cx, |this, window, cx| { this.run_as("chat.toggle", json!({"expand": true}), true, window, cx); });

        // A narrow window: over the canvas, which keeps its size.
        cx.simulate_resize(size(px(700.), px(900.)));
        settle(cx);
        assert_eq!(cx.debug_bounds("orchestrator").unwrap().size.width, px(700.));
        assert_eq!(canvas(cx).1, 624.);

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
