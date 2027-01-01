//! Draws the docs' pictures with the app's real renderer, from the scenes in docs/site/shots/scenes.json:
//! `CANOPY_PICTURES=<dir> cargo test docs_pictures -- --ignored` (add `CANOPY_SHOT=<name>` for one).
//! Each scene is drawn in the light and the dark theme: `<name>.png` and `<name>-dark.png`.
//! The window has no core and no agent; what the terminals and the chat show comes from the scene.

use super::chat_pictures::{Listed, state};
use super::cell_slot;
use crate::model::Tab;
use crate::window::AppWindow;
use crate::window::chat_pane::ChatSlot;
use crate::window::chat_view::ChatPane;
use crate::window::tests::{in_own_process, running_alone, write_test_home};
use gpui::{AppContext as _, HeadlessAppContext, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, WindowHandle, point, px, size};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const NAME: &str = "window::canvas_view::docs_pictures::docs_pictures_headless";

/// Fixtures the scenes show, and the scenes themselves.
const SHOTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/docs/site/shots");

/// The space's folder. It sits in the home the pictures' process gets, or in `CANOPY_PICTURES_HOME`
/// (some headers show whole paths, and /Users/sam reads better than a temporary folder).
const FOLDER: &str = "canopy";

fn person_home() -> PathBuf {
    std::env::var_os("CANOPY_PICTURES_HOME").map_or_else(crate::mods::app_dir, PathBuf::from)
}

/// One picture: what the canvas holds, then what the person does before it is taken.
/// In any text `$DIR` is the space's folder and `$SHOTS` is docs/site/shots.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scene {
    name: String,
    size: [f32; 2],
    /// Lines added to config.toml.
    #[serde(default)]
    config: String,
    /// Files to write first, by path under the space's folder.
    #[serde(default)]
    files: std::collections::BTreeMap<String, String>,
    /// Files to copy in from docs/site/shots, by path under the space's folder.
    #[serde(default)]
    copy: std::collections::BTreeMap<String, String>,
    /// Panes as canvas.json saves them.
    #[serde(default)]
    panes: Value,
    #[serde(default)]
    wires: Vec<[String; 2]>,
    /// The tabs and side columns as canvas.json saves them.
    #[serde(default)]
    panel: Value,
    /// Other spaces the strip lists after this one.
    #[serde(default)]
    spaces: Vec<String>,
    /// The core's listing of each terminal, by address, plus `output`: what it printed.
    #[serde(default)]
    terminals: std::collections::BTreeMap<String, Value>,
    /// Agents in the strip's meters: key, name, and the percent used of the 5-hour and weekly limits.
    #[serde(default)]
    usage: Vec<(String, String, [f32; 2])>,
    chat: Option<Chat>,
    #[serde(default)]
    steps: Vec<Step>,
    /// The part of the window to keep: x, y, width, height.
    crop: Option<[f32; 4]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Chat {
    width: Option<f32>,
    entries: Vec<Value>,
    #[serde(default)]
    running: bool,
    /// The id of the act that offers Undo.
    undo: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Step {
    Run(String, Value),
    Overlay(Value),
    Hover(f32, f32),
    Click(f32, f32),
    DoubleClick(f32, f32),
    RightClick(f32, f32),
    Drag([f32; 2], [f32; 2]),
    /// A press that is still held in the picture.
    Hold([f32; 2], [f32; 2]),
    Keys(String),
    ModelMenu,
}

#[test]
#[ignore = "writes the docs' pictures; needs CANOPY_PICTURES"]
fn docs_pictures() {
    let only = std::env::var("CANOPY_SHOT").ok();
    for scene in scenes().iter().filter(|s| only.as_ref().is_none_or(|o| *o == s.name)) {
        for theme in ["light", "dark"] {
            // One window process per picture; tests here run one at a time (`--test-threads=1` in it).
            unsafe {
                std::env::set_var("CANOPY_SHOT", &scene.name);
                std::env::set_var("CANOPY_SHOT_THEME", theme);
            }
            in_own_process(NAME);
        }
    }
}

fn scenes() -> Vec<Scene> {
    let dir = person_home().join(FOLDER);
    let file = std::env::var("CANOPY_SCENES").unwrap_or_else(|_| format!("{SHOTS}/scenes.json"));
    let text = std::fs::read_to_string(file).unwrap().replace("$DIR", dir.to_str().unwrap()).replace("$SHOTS", SHOTS);
    serde_json::from_str(&text).unwrap()
}

fn settle(cx: &mut HeadlessAppContext, window: WindowHandle<AppWindow>) {
    for _ in 0..8 {
        cx.run_until_parked();
        cx.advance_clock(std::time::Duration::from_millis(400));
        std::thread::sleep(std::time::Duration::from_millis(30));
        cx.update_window(window.into(), |_, window, cx| { window.refresh(); window.draw(cx).clear(cx); }).unwrap();
    }
}

fn input(cx: &mut HeadlessAppContext, window: WindowHandle<AppWindow>, event: PlatformInput) {
    cx.update_window(window.into(), |_, window, cx| { window.dispatch_event(event, cx); }).unwrap();
    settle(cx, window);
}

fn moved(cx: &mut HeadlessAppContext, window: WindowHandle<AppWindow>, [x, y]: [f32; 2], pressed: Option<MouseButton>) {
    input(cx, window, PlatformInput::MouseMove(MouseMoveEvent { position: point(px(x), px(y)), pressed_button: pressed, modifiers: Modifiers::default() }));
}

fn down(cx: &mut HeadlessAppContext, window: WindowHandle<AppWindow>, [x, y]: [f32; 2], button: MouseButton, clicks: usize) {
    moved(cx, window, [x, y], None);
    input(cx, window, PlatformInput::MouseDown(MouseDownEvent { button, position: point(px(x), px(y)), modifiers: Modifiers::default(), click_count: clicks, first_mouse: false }));
}

fn up(cx: &mut HeadlessAppContext, window: WindowHandle<AppWindow>, [x, y]: [f32; 2], button: MouseButton, clicks: usize) {
    input(cx, window, PlatformInput::MouseUp(MouseUpEvent { button, position: point(px(x), px(y)), modifiers: Modifiers::default(), click_count: clicks }));
}

/// Shows what each terminal printed. There is no core, so the view gives up on it; this is its answer.
fn print(cx: &mut HeadlessAppContext, window: WindowHandle<AppWindow>, scene: &Scene) {
    window.update(cx, |this, _, cx| for (address, t) in &scene.terminals {
        let Some(text) = t["output"].as_str() else { continue };
        let Some(term) = this.terms.get(&cell_slot(address)) else { continue };
        term.view.update(cx, |t, cx| {
            (t.lost, t.ended) = (false, None);
            t.ingest_test(format!("\x1b[2J\x1b[H{text}").as_bytes(), cx);
        });
    }).unwrap();
    cx.run_until_parked();
    cx.update_window(window.into(), |_, window, cx| { window.refresh(); window.draw(cx).clear(cx); }).unwrap();
}

fn click(cx: &mut HeadlessAppContext, window: WindowHandle<AppWindow>, at: [f32; 2], button: MouseButton, clicks: usize) {
    down(cx, window, at, button, clicks);
    up(cx, window, at, button, clicks);
}

/// The app paints on a shared cadence, so a drag is a few moves, as a hand makes it.
fn drag(cx: &mut HeadlessAppContext, window: WindowHandle<AppWindow>, from: [f32; 2], to: [f32; 2]) {
    down(cx, window, from, MouseButton::Left, 1);
    for i in 1..=4 {
        let t = i as f32 / 4.;
        moved(cx, window, [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t], Some(MouseButton::Left));
    }
}

fn set_up(this: &mut AppWindow, scene: &Scene, dir: &str, window: &mut gpui::Window, cx: &mut gpui::Context<AppWindow>) {
    this.listed_once = true;
    let limit = |used_percent, hours: u64| Some(crate::usage::Limit { used_percent, resets_at: std::time::SystemTime::now() + std::time::Duration::from_secs(hours * 3600 + 60) });
    this.usage = scene.usage.iter().map(|(agent, name, [five_hour, week])| crate::usage::Reading {
        agent: agent.clone(), name: name.clone(), five_hour: limit(*five_hour, 3), week: limit(*week, 96), as_of: None,
    }).collect();
    let document = this.documents.entry("".into()).or_default();
    document.read_attempted = true;
    document.available = true;
    // Each terminal is a tab of the space its `herdr.space` label names, this one when it has none.
    let tabs = |id: &str| scene.terminals.iter().filter(|(_, t)| t["labels"]["herdr.space"].as_str().unwrap_or("sp1") == id)
        .map(|(a, _)| Tab::new(&format!("tab-{a}"), "", &format!("pane-{a}"), a)).collect::<Vec<_>>();
    let names = std::iter::once(FOLDER).chain(scene.spaces.iter().map(String::as_str));
    for (i, name) in names.enumerate() {
        let id = format!("sp{}", i + 1);
        let mut tabs = tabs(&id).into_iter();
        let first = tabs.next().unwrap_or_else(|| Tab::new(&format!("other-{i}"), "", &format!("empty-{i}"), "none"));
        this.model.add_space(&id, name, dir, first);
        this.model.spaces[i].tabs.extend(tabs);
    }
    this.model.active = Some("sp1".into());
    let mut panes = scene.panes.clone();
    // Home's cards need panes in other spaces too; the rest are in this one.
    for pane in panes.as_array_mut().into_iter().flatten() {
        if pane["space"].is_null() { pane["space"] = json!("sp1"); }
    }
    if !panes.is_null() { this.canvas_state.doc.panes = serde_json::from_value(panes).unwrap(); }
    if !scene.panel.is_null() {
        this.canvas_state.doc.panel = serde_json::from_value(scene.panel.clone()).unwrap();
        this.canvas_state.doc.panel.file_spaces = scene.panel["tabs"].as_array().into_iter().flatten()
            .filter_map(Value::as_str).filter(|t| !t.starts_with("pane:")).map(|t| (t.to_string(), vec![Some(crate::canvas::SpaceId("sp1".into()))])).collect();
    }
    this.canvas_state.doc.wires = scene.wires.iter().map(|[a, b]| crate::canvas::Wire { a: a.clone(), b: b.clone(), born: false }).collect();
    this.canvas_state.doc.room = Some("sp1".into());
    let listed: Vec<Value> = scene.terminals.iter().map(|(address, t)| {
        let mut t = t.clone();
        for (key, value) in [("address", json!(address)), ("state", json!("live")), ("pid", json!(1)), ("cwd", json!(dir))] {
            if t[key].is_null() { t[key] = value; }
        }
        if t["labels"]["herdr.space"].is_null() { t["labels"]["herdr.space"] = json!("sp1"); }
        t
    }).collect();
    this.terminals_listed(json!({"terminals": listed}), window, cx);
    this.sync(window, cx);
    // As a space the user makes: gray, so panes have no color until a scene gives one.
    this.canvas_state.doc.spaces.iter_mut().for_each(|s| s.color = crate::canvas::Hue::Gray);
    this.canvas_state.settle_for_test();
    cx.notify();
}

/// The macOS window buttons, which the system draws and a headless window lacks: three 14 px
/// circles 9 px apart, as macOS 27 has them, the first one's corner at `at` (window px).
fn draw_lights(image: &mut image::RgbaImage, [x, y]: [f32; 2], scale: f32) {
    let radius = 7. * scale;
    for (i, color) in [[0xff_u8, 0x5f, 0x57], [0xfe, 0xbc, 0x2e], [0x28, 0xc8, 0x40]].into_iter().enumerate() {
        let (cx, cy) = ((x + 7. + 23. * i as f32) * scale, (y + 7.) * scale);
        for py in (cy - radius) as u32..=(cy + radius) as u32 {
            for px in (cx - radius) as u32..=(cx + radius) as u32 {
                // How much of the pixel the circle covers, for a smooth edge.
                let cover = (radius + 0.5 - (px as f32 + 0.5 - cx).hypot(py as f32 + 0.5 - cy)).clamp(0., 1.);
                let pixel = image.get_pixel_mut(px, py);
                for (old, new) in pixel.0.iter_mut().zip(color) {
                    *old = (f32::from(*old) * (1. - cover) + f32::from(new) * cover).round() as u8;
                }
            }
        }
    }
}

fn take(scene: &Scene, theme: &str, out: &Path) {
    write_test_home("unused", "", Value::Null);
    let home = crate::mods::app_dir();
    // Paths under it read as ~/canopy. This process is the scene's own.
    unsafe { std::env::set_var("HOME", person_home()) };
    std::fs::remove_file(home.join("layouts/test.json")).unwrap();
    // The scene's config picks the layout, docked when it names none.
    crate::mods::set_shared("layout".into(), Value::Null);
    crate::mods::set_shared("files.auto_save_tip".into(), json!("seen"));
    let dir = person_home().join(FOLDER);
    for (path, text) in &scene.files {
        // Memory lives in Canopy's home, which is not where the space is with CANOPY_PICTURES_HOME.
        let path = path.strip_prefix("../memory/").map_or_else(|| dir.join(path), |p| home.join("memory").join(p));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    for (path, from) in &scene.copy {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::copy(Path::new(SHOTS).join(from), path).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(home.join("config.toml"), format!("[theme]\nappearance = \"{theme}\"\n{}", scene.config)).unwrap();
    // The Mac platform is only made on the main thread, which no test runs on: its text system is enough.
    #[cfg(target_os = "macos")]
    let text = std::sync::Arc::new(gpui_macos::MacTextSystem::new());
    #[cfg(not(target_os = "macos"))]
    let text = gpui_platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(text,
        std::sync::Arc::new(gpui_shell::AppAssets::new(home).following_links()), gpui_platform::current_headless_renderer);
    cx.allow_parking();
    let requests = cx.update(|cx| {
        crate::mods::init(cx);
        cx.set_reduce_motion(true);
        cx.text_system().add_fonts(crate::settings::BUNDLED_FONTS.iter().map(|f| std::borrow::Cow::Borrowed(*f)).collect()).unwrap();
        crate::mods::install_policy()
    });
    let window = cx.open_window(size(px(scene.size[0]), px(scene.size[1])), |window, cx| cx.new(|cx| AppWindow::new(crate::hc::offline(), requests, window, cx))).unwrap();
    settle(&mut cx, window);
    window.update(&mut cx, |this, window, cx| set_up(this, scene, dir.to_str().unwrap(), window, cx)).unwrap();
    settle(&mut cx, window);
    let chat = scene.chat.as_ref().map(|c| window.update(&mut cx, |this, window, cx| {
        let app = cx.weak_entity();
        let chat = cx.new(|cx| ChatPane::new(app, true, window, cx));
        this.chat_view = Some(ChatSlot { view: chat.clone(), stale: false });
        this.canvas_state.doc.orchestrator.width = c.width;
        this.open_orchestrator(true, window, cx);
        chat.update(cx, |chat, cx| {
            chat.apply(vec![json!({"name": "history", "args": {"entries": c.entries}})], cx).unwrap();
            let mut state = state(c.running, Listed::Mixed);
            state.undo = c.undo.clone();
            state.project.name = FOLDER.into();
            state.threads.iter_mut().for_each(|t| t.name = FOLDER.into());
            chat.set_state(state, cx);
        });
        chat
    }).unwrap());
    settle(&mut cx, window);
    for step in &scene.steps {
        match step {
            Step::Run(name, args) => window.update(&mut cx, |this, window, cx| {
                this.run(name, args.clone(), window, cx);
                this.canvas_state.finish_camera_for_test();
                this.canvas_state.settle_for_test();
            }).unwrap(),
            Step::Overlay(spec) => window.update(&mut cx, |this, window, cx| this.open_overlay(crate::mods::new_overlay_id(), spec.clone(), window, cx)).unwrap(),
            Step::Hover(x, y) => moved(&mut cx, window, [*x, *y], None),
            Step::Click(x, y) => click(&mut cx, window, [*x, *y], MouseButton::Left, 1),
            Step::DoubleClick(x, y) => (1..=2).for_each(|n| click(&mut cx, window, [*x, *y], MouseButton::Left, n)),
            Step::RightClick(x, y) => click(&mut cx, window, [*x, *y], MouseButton::Right, 1),
            Step::Drag(from, to) => { drag(&mut cx, window, *from, *to); up(&mut cx, window, *to, MouseButton::Left, 1); }
            Step::Hold(from, to) => drag(&mut cx, window, *from, *to),
            Step::Keys(keys) => for key in keys.split_whitespace() {
                cx.update_window(window.into(), |_, window, cx| window.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx)).unwrap();
                settle(&mut cx, window);
            },
            Step::ModelMenu => {
                let chat = chat.as_ref().expect("a chat scene");
                cx.update_window(window.into(), |_, window, cx| { let model = chat.read(cx).model.clone(); model.update(cx, |model, cx| model.toggle(true, window, cx)) }).unwrap();
            }
        }
        settle(&mut cx, window);
    }
    print(&mut cx, window, scene);
    let mut image = cx.update_window(window.into(), |_, window, _| window.render_to_image().unwrap()).unwrap();
    let scale = image.width() as f32 / scene.size[0];
    let lights = window.update(&mut cx, |this, _, _| this.titlebar_applied.and_then(|(_, at)| at)).unwrap();
    draw_lights(&mut image, lights.expect("a shipped layout places the window buttons"), scale);
    let image = match scene.crop.map(|c| c.map(|v| (v * scale) as u32)) {
        Some([x, y, w, h]) => image::imageops::crop_imm(&image, x, y, w, h).to_image(),
        None => image,
    };
    let suffix = if theme == "dark" { "-dark" } else { "" };
    image.save(out.join(format!("{}{suffix}.png", scene.name))).unwrap();
}

#[test]
fn docs_pictures_headless() {
    if !running_alone(NAME) { return; }
    let out = PathBuf::from(std::env::var("CANOPY_PICTURES").expect("CANOPY_PICTURES names a folder"));
    let only = std::env::var("CANOPY_SHOT").expect("CANOPY_SHOT names a scene");
    let theme = std::env::var("CANOPY_SHOT_THEME").expect("CANOPY_SHOT_THEME is light or dark");
    take(scenes().iter().find(|s| s.name == only).expect("the scene is in scenes.json"), &theme, &out);
}

const KEYBOARD: &str = "window::canvas_view::docs_pictures::settings_by_keyboard_headless";

#[test]
fn settings_work_by_keyboard() { in_own_process(KEYBOARD); }

/// The real Settings page in a window on real threads (it reads files), driven by keys alone:
/// Enter and Space do what a click does on a segment, a button, a row and a card; Escape closes.
#[test]
fn settings_by_keyboard_headless() {
    if !running_alone(KEYBOARD) { return; }
    write_test_home("unused", "", Value::Null);
    let home = crate::mods::app_dir();
    std::fs::remove_file(home.join("layouts/test.json")).unwrap();
    crate::mods::set_shared("layout".into(), Value::Null);
    std::fs::write(home.join("config.toml"), "").unwrap();
    #[cfg(target_os = "macos")]
    let text = std::sync::Arc::new(gpui_macos::MacTextSystem::new());
    #[cfg(not(target_os = "macos"))]
    let text = gpui_platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(text,
        std::sync::Arc::new(gpui_shell::AppAssets::new(home.clone()).following_links()), gpui_platform::current_headless_renderer);
    cx.allow_parking();
    let requests = cx.update(|cx| {
        crate::mods::init(cx);
        cx.set_reduce_motion(true);
        crate::mods::install_policy()
    });
    let window = cx.open_window(size(px(1440.), px(900.)), |window, cx| cx.new(|cx| AppWindow::new(crate::hc::offline(), requests, window, cx))).unwrap();
    settle(&mut cx, window);
    window.update(&mut cx, |this, window, cx| { this.run("app.settings", json!({"section":"canvas"}), window, cx); }).unwrap();
    settle(&mut cx, window);
    let press = |cx: &mut HeadlessAppContext, keys: &str| for key in keys.split_whitespace() {
        let keystroke = gpui::Keystroke::parse(key).unwrap();
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_keystroke(keystroke.clone(), cx);
            // A focused control is pressed as the key comes up.
            window.dispatch_event(PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke: keystroke.clone() }), cx);
        }).unwrap();
        settle(cx, window);
    };
    let config = || std::fs::read_to_string(home.join("config.toml")).unwrap();
    let tabs = |n: usize| vec!["tab"; n].join(" ");
    // The page list has a Keyboard row on macOS only.
    let pages = if cfg!(target_os = "macos") { 8 } else { 7 };

    // The gallery comes first: None and Canopy's drawings, Add picture, Move and Stay still, the
    // strength's - and +.
    let gallery = crate::drawing::SHIPPED.len() + 6;

    // A segment (Pane numbers, Hidden), by Enter.
    press(&mut cx, &format!("{} enter", tabs(pages + gallery + 2)));
    assert!(config().contains("show_number = false"), "{}", config());
    // A button (Fit padding, +), by Space. Focus stayed on the segment, and Tab still moves
    // after the write rebinds the app's keys.
    press(&mut cx, &format!("{} space", tabs(6)));
    assert!(config().contains("fit_padding = 72"), "{}", config());
    // A row (General in the page list): back to the top of the list, by Enter.
    press(&mut cx, &format!("{} enter", vec!["shift-tab"; pages + gallery + 4].join(" ")));
    press(&mut cx, &format!("{} enter", tabs(pages - 4 + 2)));
    assert!(config().contains("view = \"split\""), "General's Diff view: {}", config());
    // A card (Look, the Islands layout), by Space.
    press(&mut cx, &format!("{} enter", vec!["shift-tab"; pages - 3 + 2 + 2].join(" ")));
    press(&mut cx, &format!("{} space", tabs(pages - 1 + 2)));
    assert!(config().contains("layout = \"islands\""), "{}", config());

    let open = |cx: &mut HeadlessAppContext| window.update(cx, |this, _, _| this.overlays.iter().any(|o| o.id == "settings")).unwrap();
    assert!(open(&mut cx));
    press(&mut cx, "escape");
    assert!(!open(&mut cx), "Escape closes Settings");
}
