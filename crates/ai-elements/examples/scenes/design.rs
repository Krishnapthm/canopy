//! The shared parts of the app's frame, one scene each.

use super::*;
use ai_elements::Surface;
use ai_elements::*;

/// A part on the surface it is drawn on.
fn on(cx: &App, surface: fn(&Surfaces) -> Surface) -> Div {
    div().size_full().p(u(16.)).bg(surface(&Tokens::of(cx).surfaces).background)
}
fn bar(cx: &App) -> Div { on(cx, |s| s.bar) }
fn panel(cx: &App) -> Div { on(cx, |s| s.panel) }

fn rows(cx: &App, n: usize) -> impl Iterator<Item = Div> + use<> {
    let text = Tokens::of(cx).muted_foreground;
    (1..=n).map(move |i| div().flex_none().h(u(30.)).px(u(8.)).flex().items_center().text_color(text).child(format!("file_{i}.rs")))
}

fn scroll(window: &mut Window, cx: &mut App) {
    window.dispatch_event(PlatformInput::ScrollWheel(ScrollWheelEvent { position: point(px(80.), px(80.)), delta: ScrollDelta::Pixels(point(px(0.), px(-60.))), ..Default::default() }), cx);
}

fn rename(window: &mut Window, cx: &mut App) {
    let down = MouseDownEvent { button: MouseButton::Left, position: point(px(40.), px(30.)), click_count: 1, ..Default::default() };
    let up = MouseUpEvent { button: down.button, position: down.position, click_count: 1, ..Default::default() };
    window.dispatch_event(PlatformInput::MouseDown(down), cx);
    window.dispatch_event(PlatformInput::MouseUp(up), cx);
}

fn hover_tab(window: &mut Window, cx: &mut App) {
    window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: point(px(360.), px(30.)), ..Default::default() }), cx);
}

fn tabs(_: &mut Window, cx: &mut App) -> Div {
    let tab = |id: &'static str, icon: &'static str, label: &'static str| Tab::new(id, label).icon(icon).on_click(|_, _| {}).on_close(|_, _| {});
    bar(cx).child(TabStrip::new("strip", 30., 2).tabs([
        Tab::new("canvas", "Canvas").icon("layout-grid").on_click(|_, _| {}), tab("changes", "file-text", "Changes"), tab("camera", "file-code", "camera.rs").dirty(true),
        tab("long", "file-code", "a_file_name_that_does_not_fit.rs"), tab("web", "globe", "localhost:3000 - the page title"), tab("sim", "smartphone", "iPhone 17 Pro"),
    ]))
}

/// A side panel beside the canvas, as `gap` makes it: its line, or its handle.
fn side(cx: &App, open: bool) -> Div {
    let t = Tokens::of(cx);
    div().size_full().flex().bg(t.surfaces.canvas.background)
        .child(Panel::new("panel", Side::Left, 200., open).child(div().size_full().bg(t.surfaces.panel.background).p(u(8.)).children(rows(cx, 4))))
        .child(Resizer::new("edge", Side::Left, 200., 160. ..=320.).on_resize(|_, _, _| {}))
}

/// A flat pane (ring) beside a glowing one (light), in one state. `colored` scenes and the rest
/// share the panes: the first is colored.
fn panes(window: &mut Window, cx: &mut App, state: PaneState, actions: bool, connect: bool) -> Div {
    panes_tinted(window, cx, state, actions, connect, None)
}

fn panes_tinted(window: &mut Window, cx: &mut App, state: PaneState, actions: bool, connect: bool, tint: Option<Tint>) -> Div {
    let t = Tokens::of(cx);
    let rem = window.rem_size();
    let flat = Surface { elevation: Elevation::Flat, radius: 12., ..t.surfaces.pane };
    let glow = Surface { elevation: Elevation::Glow, radius: 16., ..t.surfaces.pane };
    let mut row = div().size_full().p(u(24.)).flex().gap(u(24.)).bg(t.surfaces.canvas.background);
    for (surface, color) in [(flat, Some(t.info)), (glow, Some(t.info))] {
        let header = PaneHeader {
            number: Some(NumberBadge::new(1).into_any_element()), title: Some(div().child("Claude Code").into_any_element()), detail: "~/canopy".into(),
            icon: Some(Icon::new("bot").into_any_element()), status: Some(StatusDot::new(Status::NeedsUser).into_any_element()),
            actions: if actions { vec![pane_action("close", "close", "icons/x.svg", "Close pane", false, cx).into_any_element()] } else { vec![] },
            ..Default::default()
        }.build(surface.background, cx).h(u(40.));
        let body = PaneFrame { state, color, target: false, cell: None, tint }.paint(div().relative().w(u(270.)).h(u(120.)).rounded(u(surface.radius)), &surface, &t, rem).child(header);
        let ports = connect.then(|| wire_port(("port", surface.radius as usize), cx).absolute().top(u(-19.)).left(u(127.)));
        row = row.child(div().relative().child(body).children(ports));
    }
    row
}

/// A grid sheet's cells, parted by one line, with their color shown as `tint`: the first is in use.
fn cells(window: &mut Window, cx: &mut App, tint: Option<Tint>) -> Div {
    let t = Tokens::of(cx);
    let rem = window.rem_size();
    let surface = Surface { elevation: Elevation::Glow, ..t.surfaces.pane };
    let cell = |state, color: Option<Hsla>, tint| {
        let frame = PaneFrame { state, color, target: false, cell: Some(Cell::default()), tint };
        let header = PaneHeader { number: Some(NumberBadge::new(1).into_any_element()), title: Some(div().child("zsh").into_any_element()), ..Default::default() }
            .build(frame.background(&surface, &t), cx).h(u(40.));
        frame.paint(div().relative().w(u(270.)).h(u(150.)), &surface, &t, rem).child(header).children(frame.cell_tint(rem))
    };
    div().size_full().p(u(24.)).flex().bg(t.surfaces.canvas.background)
        .child(cell(PaneState::Selected, Some(t.info), tint)).child(div().w(px(1.)).h(u(150.)).bg(t.border)).child(cell(PaneState::Rest, Some(t.info), tint))
}

const NAMES: [(&str, &str, Status); 3] = [("Claude Code", "bot", Status::Working), ("Codex", "bot", Status::NeedsUser), ("zsh", "file-code", Status::Idle)];

fn pane_list(cx: &App, compact: bool) -> Div {
    let chips = NAMES.iter().enumerate().map(|(i, &(name, _, status))| PaneChip { number: i + 1, name: name.into(), status, current: i == 0 }).collect();
    bar(cx).child(PaneList::new(chips).compact(compact).names(if compact { ChipNames::None } else { ChipNames::All }))
}

fn form(_: &mut Window, cx: &mut App) -> Div {
    let text = |s: &'static str| div().text_size(u(13.)).child(s);
    on(cx, |s| s.raised).w_full().h_full().p(u(16.)).flex().flex_col().gap(u(12.))
        .child(div().flex().flex_col().w(u(190.)).child(ListRow::new("look", "Look").selected(true)).child(ListRow::new("keys", "Shortcuts")))
        .child(div().flex().gap(u(12.))
            .child(ChoiceCard::new("docked", "Docked").selected(true).w(u(160.)).child(text("Docked")))
            .child(ChoiceCard::new("islands", "Islands").w(u(160.)).child(text("Islands"))))
        .child(Card::new().w(u(332.)).p(u(12.)).child(text("A card of related rows")))
        .child(Field::new().w(u(220.)).child("A field"))
}

pub fn scenes() -> Vec<Scene> {
    let scene = |name, size, build| Scene { name, size, act: None, build };
    vec![
        scene("segments", (300., 62.), |_, cx| still(cx, |_, cx| panel(cx).child(Segments::new("s", 1).item("Files").counted("Changes", 12).item("Comments").on_pick(|_, _, _| {})))),
        scene("tabs", (760., 62.), |_, cx| still(cx, tabs)),
        scene("form", (380., 320.), |_, cx| still(cx, form)),
        Scene { name: "tabs-hover", size: (760., 62.), act: Some(hover_tab), build: |_, cx| still(cx, tabs) },
        scene("panel", (420., 180.), |_, cx| still(cx, |_, cx| side(cx, true))),
        scene("panel-shut", (420., 180.), |_, cx| still(cx, |_, cx| side(cx, false))),
        scene("scroll", (220., 180.), |_, cx| still(cx, |_, cx| {
            let background = Tokens::of(cx).surfaces.panel.background;
            panel(cx).child(ScrollFade::new("list", background).h_full().children(rows(cx, 12)))
        })),
        Scene { name: "scroll-middle", size: (220., 180.), act: Some(scroll), build: |_, cx| still(cx, |_, cx| {
            let background = Tokens::of(cx).surfaces.panel.background;
            panel(cx).child(ScrollFade::new("list", background).h_full().children(rows(cx, 12)))
        }) },
        scene("label", (240., 90.), |_, cx| still(cx, |_, cx| {
            let t = Tokens::of(cx);
            let label = |id: &'static str, text: &'static str| Label::new(id, text, t.surfaces.panel.background).w(u(140.)).text_size(u(13.)).text_color(t.foreground);
            panel(cx).flex().flex_col().gap(u(8.)).child(label("short", "canopy")).child(label("long", "a branch with quite a long name"))
        })),
        scene("name-field", (240., 60.), |_, cx| {
            let field = cx.new(|_| NameField::new("canopy", "Space name"));
            still(cx, move |_, cx| bar(cx).child(field.clone()))
        }),
        Scene { name: "name-field-editing", size: (240., 60.), act: Some(rename), build: |_, cx| {
            let field = cx.new(|_| NameField::new("canopy", "Space name"));
            still(cx, move |_, cx| bar(cx).child(field.clone()))
        } },
        scene("number-badge", (160., 52.), |_, cx| still(cx, |_, cx| {
            panel(cx).flex().gap(u(8.)).child(NumberBadge::new(1)).child(NumberBadge::new(2).selected(true)).child(NumberBadge::new(12))
        })),
        scene("status-dot", (140., 48.), |_, cx| still(cx, |_, cx| {
            panel(cx).flex().items_center().gap(u(16.)).children([Status::Idle, Status::Working, Status::NeedsUser].map(StatusDot::new))
        })),
        scene("icon-button", (160., 60.), |_, cx| still(cx, |_, cx| {
            bar(cx).flex().gap(u(4.)).child(Button::icon("plus", "plus", "New")).child(Button::icon("search", "search", "Search").selected(true))
                .child(Button::icon("off", "x", "Close").disabled(true))
        })),
        scene("badge", (260., 56.), |_, cx| still(cx, |_, cx| {
            panel(cx).flex().gap(u(8.)).child(Badge::new().child("New")).child(Badge::new().variant(Variant::Secondary).child("Running")).child(Badge::new().variant(Variant::Outline).child("Draft"))
        })),
        scene("tooltip", (180., 60.), |_, cx| {
            let bubble = cx.new(|_| Tooltip("New terminal".into()));
            still(cx, move |_, cx| panel(cx).flex().child(bubble.clone()))
        }),
        scene("pane-rest", (640., 200.), |_, cx| still(cx, |window, cx| panes(window, cx, PaneState::Rest, false, false))),
        scene("pane-hover", (640., 200.), |_, cx| still(cx, |window, cx| panes(window, cx, PaneState::Rest, true, false))),
        scene("pane-selected", (640., 200.), |_, cx| still(cx, |window, cx| panes(window, cx, PaneState::Selected, false, false))),
        scene("pane-entered", (640., 200.), |_, cx| still(cx, |window, cx| panes(window, cx, PaneState::Entered, false, false))),
        scene("pane-colored", (640., 200.), |_, cx| still(cx, |window, cx| panes(window, cx, PaneState::Rest, false, false))),
        scene("pane-cells", (600., 200.), |_, cx| still(cx, |window, cx| cells(window, cx, None))),
        scene("pane-cells-border", (600., 200.), |_, cx| still(cx, |window, cx| cells(window, cx, Some(Tint::Border)))),
        scene("pane-cells-haze", (600., 200.), |_, cx| still(cx, |window, cx| cells(window, cx, Some(Tint::Haze)))),
        scene("pane-border", (640., 200.), |_, cx| still(cx, |window, cx| panes_tinted(window, cx, PaneState::Selected, false, false, Some(Tint::Border)))),
        scene("pane-haze", (640., 200.), |_, cx| still(cx, |window, cx| panes_tinted(window, cx, PaneState::Selected, false, false, Some(Tint::Haze)))),
        scene("pane-connect", (640., 200.), |_, cx| still(cx, |window, cx| panes(window, cx, PaneState::Rest, false, true))),
        scene("surfaces", (560., 180.), |_, cx| still(cx, |window, cx| {
            let t = Tokens::of(cx);
            let s = t.surfaces;
            let rem = window.rem_size();
            // The islands' own values, whatever layout the tokens carry.
            let island = Surface { radius: 16., border: Some(t.border), elevation: Elevation::Island, gap: 10., ..s.panel };
            let blue = t.info;
            let mut row = div().size_full().p(u(24.)).flex().gap(u(24.)).bg(s.canvas.background)
                .child(div().size(u(100.)).surface(&island, window.rem_size())).child(div().size(u(100.)).surface(&s.raised, window.rem_size()));
            for state in [PaneState::Rest, PaneState::Entered] {
                row = row.child(div().size(u(100.)).surface(&Surface { radius: 16., ..s.pane }, window.rem_size()).shadow(pane_glow(Some(blue), state, t.dark, rem)));
            }
            row
        })),
        scene("pane-list", (360., 60.), |_, cx| still(cx, |_, cx| pane_list(cx, false))),
        scene("pane-list-compact", (200., 60.), |_, cx| still(cx, |_, cx| pane_list(cx, true))),
        scene("pane-switcher", (420., 140.), |_, cx| still(cx, |_, cx| {
            let cards = NAMES.iter().enumerate()
                .map(|(i, &(name, icon, _))| PaneCard { number: i + 1, name: name.into(), icon: Logo::new(format!("icons/{icon}.svg"), true), current: i == 0 }).collect();
            panel(cx).child(PaneSwitcher::new(cards))
        })),
    ]
}
