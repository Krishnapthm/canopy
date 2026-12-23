//! Draws the assembled chat pane to PNG files with the app's real renderer, to look at after a
//! change: `CANOPY_PICTURES=<dir> cargo test chat_pictures -- --ignored`. The window has no core
//! and no agent; the thread and models below are samples.

use crate::canvas;
use crate::window::AppWindow;
use crate::window::chat_pane::ChatSlot;
use crate::window::chat_view::ChatPane;
use crate::window::tests::{in_own_process, running_alone, write_test_home};
use crate::brain::{TokenUsage, catalog::{Access, Kind, Model, ModelGroup}};
use crate::chat::{BrainInfo, BrainKind, ChatState, ThreadRow};
use crate::thread::{ProjectSlug, Status};
use gpui::{AppContext as _, HeadlessAppContext, px, size};
use serde_json::{Value, json};

const NAME: &str = "window::canvas_view::chat_pictures::chat_pictures_headless";

fn state(running: bool) -> ChatState {
    let model = |id: &str, name: &str, default| Model { id: id.into(), name: name.into(), default };
    let group = |brain: &str, label: &str, kind, icon: Option<&str>, access, models| ModelGroup { brain: brain.into(), label: label.into(), kind, icon: icon.map(Into::into), tint: false, access, models };
    let info = BrainInfo { name: "claude".into(), label: "Claude Code".into(), icon: Some(("icons/claude.svg".into(), false)), kind: BrainKind::Cli };
    ChatState {
        brain: Some(info.clone()), brains: vec![info], model: String::new(),
        model_groups: vec![
            group("claude", "Claude Code", Kind::Cli, Some("icons/claude.svg"), Access::Ready,
                vec![model("opus", "Opus 5.6", true), model("sonnet", "Sonnet 5.6", false), model("haiku", "Haiku 5.5", false), model("fable", "Fable 5.2", false)]),
            group("codex", "Codex", Kind::Cli, Some("icons/codex.svg"), Access::SignedOut, vec![]),
            group("anthropic", "Claude API", Kind::Api, Some("icons/claude.svg"), Access::NeedsKey, vec![]),
        ],
        effort: "high".into(), efforts: vec!["low".into(), "medium".into(), "high".into()],
        project: ThreadRow { slug: ProjectSlug::general(), name: "canopy".into(), status: if running { Status::Working } else { Status::Idle } },
        threads: vec![ThreadRow { slug: ProjectSlug::general(), name: "canopy".into(), status: Status::Idle }],
        follow: true, running, steer: true,
        usage: Some(TokenUsage { input: 12_400, output: 1_830, cache_read: 48_000, cache_write: 2_000, window: 200_000 }),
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

/// What a picture shows: the pane's size on the canvas (none: docked), its thread, and what is open.
struct Shot { name: &'static str, size: Option<[f32; 2]>, entries: fn() -> Vec<Value>, running: bool, selector: bool }

const SHOTS: [Shot; 9] = [
    Shot { name: "canvas", size: Some([560., 800.]), entries: thread, running: true, selector: false },
    Shot { name: "docked", size: None, entries: thread, running: true, selector: false },
    Shot { name: "narrow", size: Some([280., 800.]), entries: thread, running: true, selector: false },
    Shot { name: "wide", size: Some([1000., 800.]), entries: thread, running: true, selector: false },
    Shot { name: "empty", size: Some([560., 640.]), entries: Vec::new, running: false, selector: false },
    Shot { name: "models", size: Some([560., 640.]), entries: Vec::new, running: false, selector: true },
    Shot { name: "models-narrow", size: Some([280., 640.]), entries: Vec::new, running: false, selector: true },
    Shot { name: "thinking", size: Some([560., 480.]), entries: || thread()[..1].to_vec(), running: true, selector: false },
    Shot { name: "done", size: Some([560., 800.]), running: false, selector: false, entries: || {
        let mut entries = thread();
        entries[4]["state"] = json!("allowed");
        entries.push(json!({"kind": "verify", "check": "Settings at 320 px", "ok": true, "shots": ["/tmp/settings-320.png"], "steps": "Opened Settings and scrolled to the end."}));
        entries.push(json!({"kind": "notice", "text": "Handed over from claude to codex"}));
        entries.push(json!({"kind": "assistant", "text": "It wraps now and nothing is cut off at 320 px. The change is committed, **not pushed**."}));
        entries
    } },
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
    for shot in SHOTS {
        let id = cx.update_window(window.into(), |root, window, cx| {
            root.downcast::<AppWindow>().unwrap().update(cx, |this, cx| {
                let app = cx.weak_entity();
                let chat = cx.new(|cx| ChatPane::new(app, true, window, cx));
                this.chat_view = Some(ChatSlot { view: chat.clone(), stale: false });
                let id = this.pane_new(&json!({"kind": "chat", "place": "canvas"}), true, window, cx).unwrap()["pane"].as_str().unwrap().to_owned();
                if let Some([w, h]) = shot.size {
                    let pane = this.canvas_state.doc.panes.iter_mut().find(|p| p.id == id).unwrap();
                    pane.rect = [0., 0., w, h].into();
                    this.show_full_size(&id, window, cx);
                } else {
                    this.pane_dock(&id, Some(true), window, cx).unwrap();
                    this.select_panel_tab(Some(canvas::PanelTab::Pane(id.clone())), window, cx);
                }
                chat.update(cx, |chat, cx| {
                    chat.apply(vec![json!({"name": "history", "args": {"entries": (shot.entries)()}})], cx).unwrap();
                    chat.set_state(state(shot.running), cx);
                    if shot.selector { chat.models.update(cx, |models, cx| models.open(window, cx)); }
                });
                id
            })
        }).unwrap();
        for _ in 0..8 {
            cx.run_until_parked();
            cx.advance_clock(std::time::Duration::from_millis(400));
            cx.update_window(window.into(), |_, window, cx| { window.refresh(); window.draw(cx).clear(cx); }).unwrap();
        }
        let image = cx.update_window(window.into(), |_, window, _| window.render_to_image().unwrap()).unwrap();
        image.save(out.join(format!("{}-{}.png", shot.name, if dark { "dark" } else { "light" }))).unwrap();
        cx.update_window(window.into(), |root, window, cx| {
            root.downcast::<AppWindow>().unwrap().update(cx, |this, cx| this.close_canvas_cell(&json!({"panes": [id]}), window, cx));
        }).unwrap();
        cx.run_until_parked();
    }
}
