//! Draws the assembled chat pane to PNG files with the app's real renderer, to look at after a
//! change: `CANOPY_PICTURES=<dir> cargo test chat_pictures -- --ignored`. The window has no core
//! and no agent; the thread and models below are samples.

use crate::canvas;
use crate::window::AppWindow;
use crate::window::chat_pane::ChatSlot;
use crate::window::chat_view::{ChatPane, Menu};
use crate::programs::{Note, Tone};
use crate::window::tests::{in_own_process, running_alone, write_test_home};
use crate::brain::{TokenUsage, catalog::{Access, Kind, Model, ModelGroup}};
use crate::chat::{BrainInfo, BrainKind, ChatState, ThreadRow};
use crate::thread::{ProjectSlug, Status};
use gpui::{AppContext as _, HeadlessAppContext, px, size};
use serde_json::{Value, json};

const NAME: &str = "window::canvas_view::chat_pictures::chat_pictures_headless";

/// Which brains the listing holds.
#[derive(Clone, Copy)]
enum Listed { Mixed, Codex, Api, SignedOut }

fn state(running: bool, listed: Listed) -> ChatState {
    let model = |id: &str, name: &str, default| Model { id: id.into(), name: name.into(), default, last: id == "fable", note: (id == "fable").then(|| Note { text: "Requires usage credits".into(), tone: Tone::Info }) };
    let group = |brain: &str, label: &str, kind, access, models| ModelGroup { brain: brain.into(), label: label.into(), kind, icon: None, tint: false, access, models };
    let claude = || group("claude", "Claude Code", Kind::Cli, Access::Ready,
        vec![model("opus", "Opus 5.6", true), model("sonnet", "Sonnet 5.6", false), model("haiku", "Haiku 5.5", false), model("fable", "Fable 5.2", false)]);
    let codex = || group("codex", "Codex", Kind::Cli, Access::Ready, vec![model("gpt-6.1", "GPT-6.1-Codex", true), model("gpt-6.1-mini", "GPT-6.1-Codex-Mini", false)]);
    let groups = match listed {
        Listed::Mixed => vec![claude(), codex(), group("anthropic", "Claude API", Kind::Api, Access::Ready, vec![model("claude-opus-5-6", "Opus 5.6", true)])],
        Listed::Codex => vec![codex()],
        Listed::Api => vec![group("local", "local", Kind::Api, Access::Ready, vec![model("qwen", "qwen3-coder:30b", true), model("llama", "llama4:8b", false)])],
        Listed::SignedOut => vec![claude(), group("local", "local", Kind::Api, Access::Ready, vec![]), group("codex", "Codex", Kind::Cli, Access::SignedOut, vec![]),
            group("anthropic", "Claude API", Kind::Api, Access::NeedsKey, vec![])],
    };
    let first = &groups[0];
    let info = BrainInfo { name: first.brain.clone(), label: first.label.clone(), icon: None, kind: if first.kind == Kind::Cli { BrainKind::Cli } else { BrainKind::Api { model: String::new(), local: false } } };
    let efforts: Vec<String> = match listed {
        Listed::Api => vec![],
        Listed::Codex => ["low", "medium", "high", "xhigh"].map(Into::into).into(),
        Listed::Mixed | Listed::SignedOut => ["low", "medium", "high", "xhigh", "max"].map(Into::into).into(),
    };
    let effort_notes = if matches!(listed, Listed::Mixed | Listed::SignedOut) {
        [("medium", "Recommended", Tone::Plain), ("max", "5× or more usage", Tone::Warning)]
            .map(|(e, text, tone)| (e.to_owned(), Note { text: text.into(), tone })).into()
    } else { Default::default() };
    ChatState {
        brain: Some(info.clone()), brains: vec![info], model: String::new(), model_groups: groups,
        effort: if efforts.is_empty() { String::new() } else { "medium".into() }, efforts, effort_notes,
        project: ThreadRow { slug: ProjectSlug::general(), name: "canopy".into(), status: if running { Status::Working } else { Status::Idle } },
        threads: vec![ThreadRow { slug: ProjectSlug::general(), name: "canopy".into(), status: Status::Idle }],
        follow: true, running, steer: true,
        usage: Some(TokenUsage { input: 12_400, output: 1_830, cache_read: 48_000, cache_write: 2_000, window: 200_000, turn_total: 64_230 }), undo: None,
    }
}

const REPLY: &str = "The settings page overflows below **360 px** because the row has a fixed width.\n\n1. Let the row wrap\n2. Check it on a small phone\n\n```css\n.settings-row {\n  flex-wrap: wrap;\n}\n```\n\nI started a helper for it and will check its screenshot.";

fn thread() -> Vec<Value> {
    vec![
        json!({"kind": "user", "text": "The settings page breaks on small phones. Fix it and show me it working."}),
        json!({"kind": "tool", "id": "tool-1", "name": "Bash", "input": "canopy pane list", "summary": "t1 claude idle\nt2 shell idle", "ok": true}),
        json!({"kind": "assistant", "text": REPLY}),
        json!({"kind": "helper", "terminal": "t3", "name": "fix-settings"}),
        json!({"kind": "approval", "id": "a1", "tool": "Bash", "detail": "git commit -am \"fix(settings): wrap the row\"", "state": "pending"}),
    ]
}

/// What a picture shows: the pane's size on the canvas (none: docked) and its thread.
struct Shot { name: &'static str, size: Option<[f32; 2]>, entries: fn() -> Vec<Value>, running: bool }

const SHOTS: [Shot; 7] = [
    Shot { name: "canvas", size: Some([560., 800.]), entries: thread, running: true },
    Shot { name: "docked", size: None, entries: thread, running: true },
    Shot { name: "narrow", size: Some([280., 800.]), entries: thread, running: true },
    Shot { name: "wide", size: Some([1000., 800.]), entries: thread, running: true },
    Shot { name: "empty", size: Some([560., 640.]), entries: Vec::new, running: false },
    Shot { name: "thinking", size: Some([560., 480.]), entries: || thread()[..1].to_vec(), running: true },
    Shot { name: "done", size: Some([560., 800.]), running: false, entries: || {
        let mut entries = thread();
        entries[4]["state"] = json!("allowed");
        entries.push(json!({"kind": "verify", "check": "Settings at 320 px", "ok": true, "shots": ["/tmp/settings-320.png"], "steps": "Opened Settings and scrolled to the end."}));
        entries.push(json!({"kind": "notice", "text": "Handed over from claude to codex"}));
        entries.push(json!({"kind": "assistant", "text": "It wraps now and nothing is cut off at 320 px. The change is committed, **not pushed**."}));
        entries
    } },
];

/// The model menu opened by keyboard, after `keys`; each in a regular pane and at 280 px.
const MENUS: [(&str, Listed, &str); 7] = [
    ("menu", Listed::Mixed, ""),
    ("menu-hover", Listed::Mixed, "down down"),
    ("menu-effort", Listed::Mixed, "down down down down down down down right"),
    ("menu-codex", Listed::Codex, ""),
    ("menu-api", Listed::Api, ""),
    ("menu-signed-out", Listed::SignedOut, ""),
    ("menu-short", Listed::SignedOut, "down down down down down"),
];

#[test]
#[ignore = "writes pictures to look at; needs CANOPY_PICTURES"]
fn chat_pictures() { in_own_process(NAME); }

#[test]
fn chat_pictures_headless() {
    if !running_alone(NAME) { return; }
    let out = std::path::PathBuf::from(std::env::var("CANOPY_PICTURES").expect("CANOPY_PICTURES names a folder"));
    std::fs::create_dir_all(&out).unwrap();
    let dark = std::env::var("CANOPY_PICTURES_DARK").is_ok();
    write_test_home("unused", "", json!({"id": "root", "type": "canvas"}));
    let home = crate::mods::app_dir();
    std::fs::write(home.join("config.toml"), format!("[theme]\nappearance = \"{}\"\n", if dark { "dark" } else { "light" })).unwrap();
    let mut cx = HeadlessAppContext::with_platform(gpui_platform::current_platform(true).text_system(),
        std::sync::Arc::new(gpui_shell::AppAssets::new(home).following_links()), gpui_platform::current_headless_renderer);
    cx.allow_parking();
    let requests = cx.update(|cx| {
        crate::mods::init(cx);
        cx.set_reduce_motion(true);
        cx.text_system().add_fonts(crate::settings::BUNDLED_FONTS.iter().map(|f| std::borrow::Cow::Borrowed(*f)).collect()).unwrap();
        crate::mods::install_policy()
    });
    let window = cx.open_window(size(px(1400.), px(900.)), |window, cx| cx.new(|cx| AppWindow::new(crate::hc::offline(), requests, window, cx))).unwrap();
    let plain = SHOTS.iter().map(|shot| (shot.name.to_owned(), shot.size, shot.entries, shot.running, None));
    let menus = MENUS.iter().flat_map(|&(name, listed, keys)| [560., 280.].map(|w| {
        let height = if name == "menu-short" { 360. } else { 640. };
        let entries: fn() -> Vec<Value> = Vec::new;
        (format!("{name}-{w}"), Some([w, height]), entries, false, Some((listed, keys)))
    }));
    for (name, size, entries, running, menu) in plain.chain(menus) {
        let id = cx.update_window(window.into(), |root, window, cx| {
            root.downcast::<AppWindow>().unwrap().update(cx, |this, cx| {
                let app = cx.weak_entity();
                let chat = cx.new(|cx| ChatPane::new(app, true, window, cx));
                this.chat_view = Some(ChatSlot { view: chat.clone(), stale: false });
                let id = this.pane_new(&json!({"kind": "chat", "place": "canvas"}), true, window, cx).unwrap()["pane"].as_str().unwrap().to_owned();
                if let Some([w, h]) = size {
                    let pane = this.canvas_state.doc.panes.iter_mut().find(|p| p.id == id).unwrap();
                    pane.rect = [0., 0., w, h].into();
                    this.show_full_size(&id, window, cx);
                } else {
                    this.pane_dock(&id, Some(true), window, cx).unwrap();
                    this.select_panel_tab(Some(canvas::PanelTab::Pane(id.clone())), window, cx);
                }
                chat.update(cx, |chat, cx| {
                    chat.apply(vec![json!({"name": "history", "args": {"entries": entries()}})], cx).unwrap();
                    chat.set_state(state(running, menu.map_or(Listed::Mixed, |m| m.0)), cx);
                });
                (id, chat)
            })
        }).unwrap();
        let (id, chat) = id;
        let settle = |cx: &mut HeadlessAppContext| for _ in 0..8 {
            cx.run_until_parked();
            cx.advance_clock(std::time::Duration::from_millis(400));
            cx.update_window(window.into(), |_, window, cx| { window.refresh(); window.draw(cx).clear(cx); }).unwrap();
        };
        settle(&mut cx);
        if let Some((_, keys)) = menu {
            cx.update_window(window.into(), |_, window, cx| chat.update(cx, |chat, cx| chat.toggle_menu(Menu::Model, true, window, cx))).unwrap();
            settle(&mut cx);
            for key in keys.split_whitespace() {
                cx.update_window(window.into(), |_, window, cx| window.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx)).unwrap();
                settle(&mut cx);
            }
        }
        let image = cx.update_window(window.into(), |_, window, _| window.render_to_image().unwrap()).unwrap();
        image.save(out.join(format!("{name}-{}.png", if dark { "dark" } else { "light" }))).unwrap();
        cx.update_window(window.into(), |root, window, cx| {
            root.downcast::<AppWindow>().unwrap().update(cx, |this, cx| this.close_canvas_cell(&json!({"panes": [id]}), window, cx));
        }).unwrap();
        cx.run_until_parked();
    }
}
