//! Draws the assembled chat pane to PNG files with the app's real renderer, to look at after a
//! change: `CANOPY_PICTURES=<dir> cargo test chat_pictures -- --ignored`. The window has no core
//! and no agent; the thread and models below are samples.

use crate::window::AppWindow;
use crate::window::chat_pane::ChatSlot;
use crate::window::chat_view::ChatPane;
use crate::programs::{Note, Tone};
use crate::settings::Side;
use crate::window::tests::{in_own_process, running_alone, write_test_home};
use crate::brain::{TokenUsage, catalog::{Access, Kind, Model, ModelGroup}};
use crate::chat::{BrainInfo, BrainKind, ChatState, ThreadRow};
use crate::thread::{ProjectSlug, Status};
use gpui::{AppContext as _, HeadlessAppContext, px, size};
use serde_json::{Value, json};

const NAME: &str = "window::canvas_view::chat_pictures::chat_pictures_headless";

/// Which brains the listing holds.
#[cfg_attr(test, allow(dead_code))] // only the app build uses it
#[derive(Clone, Copy)]
pub(super) enum Listed { Mixed, Codex, Api, SignedOut }

pub(super) fn state(running: bool, listed: Listed) -> ChatState {
    let model = |id: &str, name: &str, default| Model { effort: Some("high".into()), id: id.into(), name: name.into(), default, last: id == "fable", note: (id == "fable").then(|| Note { text: "Requires usage credits".into(), tone: Tone::Info }) };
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
        effort: String::new(), applied_effort: None, efforts, effort_notes,
        project: ThreadRow { slug: ProjectSlug::general(), id: crate::thread::ThreadId::main(), name: "canopy".into(), status: if running { Status::Working } else { Status::Idle } },
        threads: vec![ThreadRow { slug: ProjectSlug::general(), id: crate::thread::ThreadId::main(), name: "canopy".into(), status: Status::Idle }],
        follow: true, running, steer: true,
        usage: Some(TokenUsage { input: 12_400, output: 1_830, cache_read: 48_000, cache_write: 2_000, window: 200_000, turn_total: 64_230 }), undo: Some("act-1".into()),
        folder: Some(env!("CARGO_MANIFEST_DIR").into()),
    }
}

const REPLY: &str = "The settings page overflows below **360 px** because the row in `src/chat.rs` has a fixed width, not `cargo test`.\n\n1. Let the row wrap\n2. Check it on a small phone\n\n```css\n.settings-row {\n  flex-wrap: wrap;\n}\n```\n\nI started a helper for it and will check its screenshot.";

const THOUGHT: &str = "**Looking at the canvas**\n\nThe row has a fixed width. A helper can fix it and take a screenshot at 320 px.";

fn thread() -> Vec<Value> {
    vec![
        json!({"kind": "user", "text": "The settings page breaks on small phones. Fix it and show me it working."}),
        json!({"kind": "reasoning", "text": THOUGHT, "seconds": 4}),
        json!({"kind": "tool", "id": "tool-1", "name": "Read pane", "summary": "t1", "ok": true}),
        json!({"kind": "assistant", "text": REPLY}),
        json!({"kind": "act", "id": "act-1", "line": "Opened terminal, started Codex on fix-settings"}),
        json!({"kind": "report", "line": "fix-settings finished, check passed"}),
        json!({"kind": "approval", "id": "a1", "tool": "act", "detail": "Close pane t2 (a running shell)\nOpen a browser at localhost:3000", "state": "pending"}),
    ]
}

fn working() -> Vec<Value> {
    vec![
        json!({"kind": "user", "text": "What is everyone doing?"}),
        json!({"kind": "reasoning", "text": THOUGHT, "seconds": 3}),
        json!({"kind": "tool", "id": "tool-1", "name": "Read pane", "summary": "t2", "ok": null}),
    ]
}

fn failed() -> Vec<Value> {
    vec![
        json!({"kind": "user", "text": "Run the tests."}),
        json!({"kind": "reasoning", "text": THOUGHT, "seconds": 2}),
        json!({"kind": "tool", "id": "tool-1", "name": "Read pane", "summary": "t2", "ok": true}),
        json!({"kind": "tool", "id": "tool-2", "name": "WebSearch", "summary": "no network", "ok": false}),
        json!({"kind": "assistant", "text": "The search failed, so I could not look it up."}),
    ]
}

fn question() -> Vec<Value> {
    let options = json!([{"label": "Wrap the row", "description": "Keeps every control visible"}, {"label": "Scroll sideways", "description": ""}]);
    vec![
        json!({"kind": "user", "text": "Fix the settings page."}),
        json!({"kind": "question", "id": "q1", "answers": null, "questions": [{"text": "How should the row fit a small phone?", "multi": false, "options": options}]}),
        json!({"kind": "question", "id": "q2", "answers": null, "questions": [{"text": "Which phones should I check?", "multi": true,
            "options": [{"label": "iPhone SE", "description": ""}, {"label": "Pixel 8", "description": ""}]}]}),
    ]
}

fn hard() -> Vec<Value> {
    let long = "a".repeat(140);
    vec![
        json!({"kind": "user", "text": long.clone()}),
        json!({"kind": "report", "line": format!("helper {long} finished")}),
        json!({"kind": "assistant", "text": format!("See `{long}`.\n\n```sh\ncargo test --locked --workspace -- --nocapture --test-threads=1 chat_pictures another_very_long_filter\n```\n\n| Agent | Task | State |\n| --- | --- | --- |\n| Opus | Fix the layout of the settings page | Done |\n\n{long}")}),
    ]
}

fn long_thread() -> Vec<Value> {
    (0..200).map(|n| if n % 2 == 0 { json!({"kind": "user", "text": format!("Message {n}")}) } else { json!({"kind": "assistant", "text": format!("Answer {n}")}) }).collect()
}

/// Where [`sample_files`] writes what the attachment pictures show.
fn samples() -> std::path::PathBuf { std::env::temp_dir().join("canopy-chat-pictures") }

/// A screenshot, a PDF of 78 pages, a slide deck and a picture that is not there.
const SAMPLES: [&str; 3] = ["testing-bro.png", "2438-2026 1.pdf", "ignsight.pptx"];

fn sample_files() -> Vec<std::path::PathBuf> {
    let dir = samples();
    std::fs::create_dir_all(&dir).unwrap();
    image::RgbImage::from_fn(300, 240, |x, y| {
        let bubble = (40..220).contains(&x) && (50..120).contains(&y);
        let button = (180..220).contains(&x) && (140..170).contains(&y);
        image::Rgb(if bubble { [70, 70, 70] } else if button { [230, 230, 230] } else { [18, 18, 18] })
    }).save(dir.join(SAMPLES[0])).unwrap();
    let kids = (10..88).map(|n| format!("{n} 0 R ")).collect::<String>();
    let pages = (10..88).map(|n| format!("{n} 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 290]/Contents 4 0 R>>endobj\n")).collect::<String>();
    let lines = (0..22).map(|n| format!("20 {} {} 4 re f ", 262 - n * 11, if n % 4 == 3 { 90 } else { 160 })).collect::<String>();
    std::fs::write(dir.join(SAMPLES[1]), format!("%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[{kids}]/Count 78>>endobj\n{pages}4 0 obj<</Length {}>>stream\n0.3 g {lines}\nendstream endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n", lines.len() + 7)).unwrap();
    std::fs::File::create(dir.join(SAMPLES[2])).unwrap().set_len(13_700_000).unwrap();
    SAMPLES.iter().map(|name| dir.join(name)).collect()
}

fn attached() -> Vec<Value> {
    let files: Vec<_> = SAMPLES.iter().copied().chain(["gone.png"]).map(|name| samples().join(name)).collect();
    vec![
        json!({"kind": "user", "text": crate::brain::files::with_files("testing bro", files.iter().map(std::path::PathBuf::as_path))}),
        json!({"kind": "assistant", "text": "I can see them."}),
        json!({"kind": "user", "text": "and a message with no files"}),
        json!({"kind": "assistant", "text": "Done."}),
    ]
}

/// The composer with files waiting: name, width, how many, and where the pointer rests.
const DRAFTS: [(&str, f32, usize, Option<(f32, f32)>); 6] = [
    ("draft-320", 320., 3, None),
    ("draft-420", 420., 3, None),
    ("draft-900", 900., 3, None),
    ("draft-many-320", 320., 12, None),
    ("draft-many-900", 900., 12, None),
    ("draft-hover-900", 900., 3, Some((244., 606.))),
];

/// What a picture shows: the pane's width and height, its thread, and whether traces start open.
struct Shot { name: &'static str, size: [f32; 2], entries: fn() -> Vec<Value>, running: bool, open: bool }

const SHOTS: [Shot; 17] = [
    Shot { name: "sent-320", size: [320., 760.], entries: attached, running: false, open: false },
    Shot { name: "sent-420", size: [420., 760.], entries: attached, running: false, open: false },
    Shot { name: "sent-900", size: [900., 760.], entries: attached, running: false, open: false },
    Shot { name: "thread-320", size: [320., 860.], entries: thread, running: false, open: false },
    Shot { name: "thread-420", size: [420., 860.], entries: thread, running: false, open: false },
    Shot { name: "thread-900", size: [900., 860.], entries: thread, running: false, open: false },
    Shot { name: "trace-open-420", size: [420., 860.], entries: thread, running: false, open: true },
    Shot { name: "working-420", size: [420., 560.], entries: working, running: true, open: false },
    Shot { name: "failed-420", size: [420., 560.], entries: failed, running: false, open: false },
    Shot { name: "question-320", size: [320., 640.], entries: question, running: true, open: false },
    Shot { name: "question-420", size: [420., 640.], entries: question, running: true, open: false },
    Shot { name: "hard-320", size: [320., 760.], entries: hard, running: false, open: false },
    Shot { name: "hard-900", size: [900., 760.], entries: hard, running: false, open: false },
    Shot { name: "long-420", size: [420., 640.], entries: long_thread, running: false, open: false },
    Shot { name: "empty-320", size: [320., 640.], entries: Vec::new, running: false, open: false },
    Shot { name: "empty-420", size: [420., 640.], entries: Vec::new, running: false, open: false },
    Shot { name: "empty-900", size: [900., 640.], entries: Vec::new, running: false, open: false },
];

/// The model menu opened by keyboard, after `keys`; each in a regular pane and at 320 px.
const MENUS: [(&str, Listed, &str); 4] = [
    ("menu", Listed::Mixed, ""),
    ("menu-effort", Listed::Mixed, "down down down down down down down down down down right"),
    ("menu-codex", Listed::Codex, ""),
    ("menu-signed-out", Listed::SignedOut, ""),
];

/// The window with the Files dock open beside the surface: name, window and surface widths, side.
const DOCKS: [(&str, f32, f32, Side); 5] = [
    ("dock-1600", 1600., 600., Side::Right),
    ("dock-1200-600", 1200., 600., Side::Right),
    ("dock-1200-left", 1200., 600., Side::Left),
    ("dock-860", 860., 420., Side::Right),
    ("dock-860-left", 860., 420., Side::Left),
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
    let window = cx.open_window(size(px(1400.), px(900.)), |window, cx| cx.new(|cx| AppWindow::new(crate::hc::offline(), requests, window, cx))).unwrap();
    let samples = sample_files();
    let drafts = DRAFTS.iter().map(|&(name, w, count, pointer)| {
        let entries: fn() -> Vec<Value> = Vec::new;
        (name.to_owned(), [w, 760.], entries, false, false, None, None, count, pointer)
    });
    let plain = SHOTS.iter().map(|shot| (shot.name.to_owned(), shot.size, shot.entries, shot.running, shot.open, None, None, 0, None));
    let menus = MENUS.iter().flat_map(|&(name, listed, keys)| [320., 420., 900.].map(|w| {
        let entries: fn() -> Vec<Value> = Vec::new;
        (format!("{name}-{w}"), [w, 640.], entries, false, false, Some((listed, keys)), None, 0, None)
    }));
    let docks = DOCKS.iter().map(|&(name, window, surface, side)| {
        let entries: fn() -> Vec<Value> = thread;
        (name.to_owned(), [surface, 700.], entries, false, false, None, Some((window, side)), 0, None)
    });
    for (name, size, entries, running, open, menu, dock, files, pointer) in plain.chain(menus).chain(docks).chain(drafts) {
        let chat = cx.update_window(window.into(), |root, window, cx| {
            root.downcast::<AppWindow>().unwrap().update(cx, |this, cx| {
                let app = cx.weak_entity();
                let chat = cx.new(|cx| ChatPane::new(app, true, window, cx));
                this.chat_view = Some(ChatSlot { view: chat.clone(), stale: false });
                this.canvas_state.doc.orchestrator.width = Some(size[0]);
                this.canvas_state.files = dock.is_some();
                this.person.orchestrator_side = dock.map_or(Side::Right, |d| d.1);
                this.open_orchestrator(true, window, cx);
                chat.update(cx, |chat, cx| {
                    let mut person = crate::settings::Person::default();
                    if open { (person.chat_trace, person.chat_reasoning) = (crate::settings::Fold::Expanded, crate::settings::Fold::Expanded); }
                    chat.set_prefs(&person, cx);
                    chat.apply(vec![json!({"name": "history", "args": {"entries": entries()}})], cx).unwrap();
                    chat.set_state(state(running, menu.map_or(Listed::Mixed, |m| m.0)), cx);
                    let waiting = samples.iter().cycle().take(files).map(ai_elements::Attachment::from_path).collect();
                    chat.prompt.update(cx, |prompt, cx| prompt.add_attachments(waiting, cx));
                });
                chat
            })
        }).unwrap();
        // The window's height, so each picture has the height asked for.
        cx.update_window(window.into(), |_, window, cx| {
            window.resize(gpui::size(px(dock.map_or(1400., |d| d.0)), px(size[1])));
            window.bounds_changed(cx);
        }).unwrap();
        let settle = |cx: &mut HeadlessAppContext| for _ in 0..8 {
            cx.run_until_parked();
            cx.advance_clock(std::time::Duration::from_millis(400));
            cx.update_window(window.into(), |_, window, cx| { window.refresh(); window.draw(cx).clear(cx); }).unwrap();
        };
        settle(&mut cx);
        if let Some((_, keys)) = menu {
            cx.update_window(window.into(), |_, window, cx| { let model = chat.read(cx).model.clone(); model.update(cx, |model, cx| model.toggle(true, window, cx)) }).unwrap();
            settle(&mut cx);
            for key in keys.split_whitespace() {
                cx.update_window(window.into(), |_, window, cx| window.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx)).unwrap();
                settle(&mut cx);
            }
        }
        if let Some((x, y)) = pointer {
            // From the pane's left edge.
            cx.update_window(window.into(), |_, window, cx| {
                let position = gpui::point(px(1400. - size[0] + x), px(y));
                window.dispatch_event(gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent { position, pressed_button: None, modifiers: Default::default() }), cx);
            }).unwrap();
            settle(&mut cx);
        }
        let image = cx.update_window(window.into(), |_, window, _| window.render_to_image().unwrap()).unwrap();
        image.save(out.join(format!("{name}-{}.png", if dark { "dark" } else { "light" }))).unwrap();
        cx.update_window(window.into(), |root, window, cx| {
            root.downcast::<AppWindow>().unwrap().update(cx, |this, cx| this.close_orchestrator(window, cx));
        }).unwrap();
        cx.run_until_parked();
    }
}
