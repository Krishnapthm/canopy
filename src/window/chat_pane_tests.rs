//! The orchestrator chat in a real window: a fake agent CLI (a shell script) as its brain, a core
//! that only hands out terminal names, and the brain's events fed in by hand.

// Named imports: a glob would bring gpui's `test` macro with it.
use super::{AppWindow, BrainEvent, Context, Fix, Window};
use crate::window::Source;
use crate::brain::{TokenUsage, ToolCallId};
use crate::orchestrator::Tool;
use crate::thread::{Entry, Project, ThreadId};
use crate::window::tests::{in_own_process, open_window, running_alone};
use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use std::path::PathBuf;

/// Reads what it is sent and says nothing, except to a request for a summary.
const BRAIN: &str = r#"while read -r line; do
  case "$line" in
  *'"request_id":"models"'*) exit ;; # No model list: answer at once, not after the 20 s limit.
  *'(none yet)'*)
    printf '%s\n' '{"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"text","text":"Summary."}]}}' '{"type":"result","subtype":"success","is_error":false,"result":"Summary."}' ;;
  esac
done
"#;

struct Home {
    old: PathBuf,
    new: PathBuf,
    /// The core's name of the old space, once shown.
    old_space: String,
}

/// A window whose chat follows a space in the folder `old`, with `claude` as the fake CLI.
fn chat_window<'a>(cx: &'a mut TestAppContext, label: &str) -> (Entity<AppWindow>, &'a mut VisualTestContext, Home) {
    let app = crate::mods::app_dir();
    std::fs::create_dir_all(&app).unwrap();
    // Nothing of the user's home is read or written, and `claude` is the fake: no real CLI can
    // start from here. Set before any other thread reads them.
    let bin = app.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("claude"), format!("#!/bin/sh\n{BRAIN}")).unwrap();
    std::fs::set_permissions(bin.join("claude"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    unsafe {
        std::env::set_var("HOME", &app);
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));
    }
    // Which agents are installed is asked once: no login shell, and only claude.
    let commands = crate::chat::agent_commands().into_values().collect();
    crate::mods::installed_cached(None, commands, |_, _| Ok(vec!["claude".into()])).unwrap();
    for folder in ["old", "new"] { std::fs::create_dir_all(app.join(folder)).unwrap(); }
    let home = Home { old: app.join("old").canonicalize().unwrap(), new: app.join("new").canonicalize().unwrap(), old_space: String::new() };
    // The fake brain's threads wake the window as a real one's would.
    cx.executor().allow_parking();
    let (view, cx) = open_window(cx, label, "", json!({"id":"root","type":"canvas"}));
    let folder = home.old.clone();
    let old_space = view.update_in(cx, |this, window, cx| {
        this.core = crate::hc::answering();
        this.listed_once = true;
        let document = this.documents.entry("".into()).or_default();
        (document.read_attempted, document.available) = (true, true);
        this.chat.listing = Some(crate::chat::Listing { installed: vec!["claude".into()], ..Default::default() });
        this.person.confirm_close_terminal = false;
        // A tidy is a job of its own, which the fake would leave unanswered.
        this.person.memory_review = crate::settings::ReviewMode::Off;
        let reply = this.run_as("space.new", json!({"folder": folder}), true, window, cx);
        let space = reply["space"].as_str().unwrap().to_owned();
        this.run_as("space.select", json!({"id": space}), true, window, cx);
        space
    });
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert_eq!(this.chat.current(), &Project::folder(&home.old), "the chat follows the old space"));
    (view, cx, Home { old_space, ..home })
}

/// The records the core's listing would bring for terminals started by a command.
fn listed(this: &mut AppWindow, window: &mut Window, cx: &mut Context<AppWindow>) {
    for addr in this.model.spaces.iter().flat_map(|s| &s.tabs).flat_map(|t| crate::model::addresses(&t.root)) {
        this.live.entry(addr.clone()).or_insert_with(|| json!({"address": addr, "state": "live", "labels": {}}));
    }
    this.sync(window, cx);
}

/// A message of the user's, which starts the fake brain and a turn.
fn say(this: &mut AppWindow, text: &str, window: &mut Window, cx: &mut Context<AppWindow>) {
    this.chat_command("chat.send", &json!({"text": text}), window, cx);
}

fn event(this: &mut AppWindow, event: BrainEvent, window: &mut Window, cx: &mut Context<AppWindow>) {
    this.chat_event(this.chat.generation(), Some(event), window, cx);
}

fn act(this: &mut AppWindow, actions: Value, window: &mut Window, cx: &mut Context<AppWindow>) {
    let call = ToolCallId("call".into());
    event(this, BrainEvent::Tool { id: call, tool: Tool::Act, args: json!({"actions": actions, "then": "continue"}) }, window, cx);
}

fn done(this: &mut AppWindow, window: &mut Window, cx: &mut Context<AppWindow>) {
    event(this, BrainEvent::TurnDone { usage: TokenUsage::default(), cost: None }, window, cx);
}

fn thread(folder: &std::path::Path) -> Vec<Entry> {
    let store = crate::thread::Store::new(crate::thread::default_root());
    store.open(&Project::folder(folder), &ThreadId::main()).unwrap().entries().into_iter().map(|e| e.entry).collect()
}

fn helpers(n: usize) -> Vec<Value> {
    (1..=n).map(|i| json!({"do": "delegate", "agent": "claude", "name": format!("h{i}"), "brief": "look"})).collect()
}

const HELPERS: &str = "window::chat_pane::window_tests::helpers_across_a_switch_headless";

#[test]
fn helpers_started_after_a_switch_are_counted_and_heard() { in_own_process(HELPERS); }

#[gpui::test]
fn helpers_across_a_switch_headless(cx: &mut TestAppContext) {
    if !running_alone(HELPERS) { return; }
    let (view, cx, home) = chat_window(cx, "chat-helpers");
    let panes = view.update_in(cx, |this, window, cx| {
        say(this, "open new and start helpers", window, cx);
        let mut list = vec![json!({"do": "open", "kind": "space", "folder": home.new})];
        list.extend(helpers(this.person.orchestrator_max_helpers as usize));
        act(this, json!(list), window, cx);
        assert_eq!(this.chat.current(), &Project::folder(&home.old), "the turn keeps its thread");
        let panes: Vec<String> = this.chat.helpers().into_iter().map(|h| h.0).collect();
        assert_eq!(panes.len(), 4);
        assert_eq!(this.orchestrator_scene().helpers, 4);
        // One more is over the limit while the chat is still on the old thread.
        act(this, json!(helpers(1)), window, cx);
        assert_eq!(this.chat.helpers().len(), 4, "orchestrator.max_helpers holds");
        this.chat_helper_notice(&panes[0], crate::notice::Kind::Question, 1, window, cx);
        panes
    });
    cx.run_until_parked();
    let report = |entries: &[Entry], name: &str| entries.iter().any(|e| matches!(e, Entry::Report { line } if line.starts_with(name)));
    view.update_in(cx, |this, window, cx| {
        assert!(report(&thread(&home.new), "h1"), "a report before the follow is in the new thread");
        assert!(!report(&thread(&home.old), "h1"));
        done(this, window, cx);
        assert_eq!(this.chat.current(), &Project::folder(&home.new));
        assert_eq!(this.chat.helpers().len(), 4);
        assert_eq!(this.orchestrator_scene().helpers, 4);
        this.chat_helper_notice(&panes[1], crate::notice::Kind::Finished, 1, window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |this, _, _| {
        assert!(report(&thread(&home.new), "h2"));
        // The report held over the follow goes with the next message.
        let (command, _) = this.chat.send("and?", "claude", this.orchestrator_scene());
        assert!(format!("{command:?}").contains("h1 has a question"), "{command:?}");
    });
}

const AWAY: &str = "window::chat_pane::window_tests::a_turn_left_running_headless";

#[test]
fn a_turn_opens_things_in_its_own_space_and_leaves_the_keyboard() { in_own_process(AWAY); }

/// The user goes to another space and writes on while a turn runs.
#[gpui::test]
fn a_turn_left_running_headless(cx: &mut TestAppContext) {
    if !running_alone(AWAY) { return; }
    let (view, cx, home) = chat_window(cx, "chat-away");
    let new_space = view.update_in(cx, |this, window, cx| {
        let new_space = this.run_as("space.new", json!({"folder": home.new}), true, window, cx)["space"].as_str().unwrap().to_owned();
        this.run_as("space.select", json!({"id": home.old_space}), true, window, cx);
        new_space
    });
    cx.run_until_parked();
    std::fs::write(home.old.join("notes.txt"), "kept").unwrap();
    std::fs::write(home.old.join("plan.md"), "# Plan\n").unwrap();
    view.update_in(cx, |this, window, cx| {
        this.chat_follow_space(window, cx);
        say(this, "start a helper", window, cx);
        this.run_as("space.select", json!({"id": new_space}), true, window, cx);
        let writing = cx.focus_handle();
        writing.focus(window, cx);
        act(this, json!([
            {"do": "delegate", "agent": "claude", "name": "there", "brief": "review"},
            {"do": "open", "kind": "file", "path": "notes.txt"},
        ]), window, cx);
        let helper = this.chat.helpers().pop().expect("this thread's helper").0;
        let space = |this: &AppWindow, id: &str| this.canvas_state.doc.panes.iter().find(|p| p.id == id || p.path().is_some_and(|path| path.ends_with(id))).unwrap().space.clone();
        assert_eq!(space(this, &helper), Some(home.old_space.clone()));
        assert_eq!(space(this, "notes.txt"), Some(home.old_space.clone()));
        assert_eq!(this.canvas_state.doc.room, Some(new_space.clone()), "the user stays where they are");
        // An agent's docked pane, and a plan in a tab, leave the keyboard too.
        this.person.agents_plan_view = crate::settings::PlanView::Tab;
        this.run_as("canvas.pane_new", json!({"kind": "browser", "place": "panel"}), false, window, cx);
        this.run_as("canvas.pane_new", json!({"kind": "plan", "path": home.old.join("plan.md")}), false, window, cx);
        assert!(this.canvas_state.file.is_some());
        assert!(writing.is_focused(window), "nothing an agent opens takes the keyboard");
    });
}

const ELSEWHERE: &str = "window::chat_pane::window_tests::a_helper_after_go_headless";

#[test]
fn a_helper_after_go_or_open_starts_in_that_space() { in_own_process(ELSEWHERE); }

#[gpui::test]
fn a_helper_after_go_headless(cx: &mut TestAppContext) {
    if !running_alone(ELSEWHERE) { return; }
    let (view, cx, home) = chat_window(cx, "chat-elsewhere");
    let new_space = view.update_in(cx, |this, window, cx| {
        let new_space = this.run_as("space.new", json!({"folder": home.new}), true, window, cx)["space"].as_str().unwrap().to_owned();
        this.run_as("space.select", json!({"id": home.old_space}), true, window, cx);
        new_space
    });
    cx.run_until_parked();
    let third = home.new.parent().unwrap().join("third");
    std::fs::create_dir_all(&third).unwrap();
    for (list, folder) in [
        (json!([{"do": "go", "space": new_space}, {"do": "delegate", "agent": "claude", "name": "there", "brief": "review"}]), home.new.clone()),
        (json!([{"do": "open", "kind": "space", "folder": third}, {"do": "delegate", "agent": "claude", "name": "there", "brief": "review"}]), third.clone()),
    ] {
        let pane = view.update_in(cx, |this, window, cx| {
            this.run_as("space.select", json!({"id": home.old_space}), true, window, cx);
            this.chat_follow_space(window, cx);
            say(this, "review the other project", window, cx);
            act(this, list, window, cx);
            let pane = this.chat.helpers().pop().expect("this thread's helper").0;
            let shown = this.canvas_state.doc.room.clone();
            assert_ne!(shown.as_deref(), Some(home.old_space.as_str()));
            assert_eq!(this.canvas_state.doc.panes.iter().find(|p| p.id == pane).unwrap().space, shown, "on that space's canvas");
            assert_eq!(this.cwds.get(&pane).map(PathBuf::from), Some(folder.clone()), "in that space's folder");
            this.chat_helper_notice(&pane, crate::notice::Kind::Question, 1, window, cx);
            pane
        });
        cx.run_until_parked();
        view.update_in(cx, |this, window, cx| {
            done(this, window, cx);
            assert_eq!(this.chat.current(), &Project::folder(&folder));
            assert!(this.chat.helpers().iter().any(|h| h.0 == pane));
            assert!(thread(&folder).iter().any(|e| matches!(e, Entry::Report { line } if line.starts_with("there"))), "the report is in that thread");
            assert!(!thread(&home.old).iter().any(|e| matches!(e, Entry::Report { .. } | Entry::Helper { .. })));
        });
    }
}

const RETRY_FILES: &str = "window::chat_pane::window_tests::retry_while_files_load_headless";

#[test]
fn a_retry_goes_although_other_files_are_loading() { in_own_process(RETRY_FILES); }

#[gpui::test]
fn retry_while_files_load_headless(cx: &mut TestAppContext) {
    if !running_alone(RETRY_FILES) { return; }
    let (view, cx, home) = chat_window(cx, "chat-retry-load");
    let notes = home.old.join("notes.txt");
    std::fs::write(&notes, "text").unwrap();
    view.update_in(cx, |this, window, cx| {
        say(this, "first", window, cx);
        done(this, window, cx);
        say(this, &crate::brain::files::with_files("read it", [notes.as_path()]), window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        event(this, BrainEvent::Error { message: "too long".into(), fix: Fix::Compact }, window, cx);
        // Another message's files are still being read when the fold ends.
        this.chat.loading = true;
        done(this, window, cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert!(this.chat.running(), "the message went again"));
}

const BROKEN: &str = "window::chat_pane::window_tests::broken_config_headless";

#[test]
fn a_broken_config_still_answers_a_tool_call_and_stops() { in_own_process(BROKEN); }

#[gpui::test]
fn broken_config_headless(cx: &mut TestAppContext) {
    if !running_alone(BROKEN) { return; }
    let (view, cx, home) = chat_window(cx, "chat-broken");
    view.update_in(cx, |this, window, cx| {
        say(this, "look around", window, cx);
        std::fs::write(crate::config::path(), "[brains").unwrap();
        event(this, BrainEvent::Tool { id: ToolCallId("call".into()), tool: Tool::Look, args: json!({"what": "memory", "target": "x"}) }, window, cx);
        assert!(matches!(thread(&home.old).last(), Some(Entry::Tool { ok: Some(false), .. })), "answered, and the step says so");
        this.chat_command("chat.stop", &json!({}), window, cx);
        done(this, window, cx);
        assert!(!this.chat.running());
    });
}

const SWITCHED_FILES: &str = "window::chat_pane::window_tests::brain_switch_while_files_load_headless";

#[test]
fn a_brain_switched_while_files_load_says_what_it_cannot_take() { in_own_process(SWITCHED_FILES); }

#[gpui::test]
fn brain_switch_while_files_load_headless(cx: &mut TestAppContext) {
    if !running_alone(SWITCHED_FILES) { return; }
    let (view, cx, home) = chat_window(cx, "chat-switch-files");
    let pdf = home.old.join("deck.pdf");
    // A real one, so that only the brain can refuse it.
    std::fs::write(&pdf, b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 300]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n").unwrap();
    view.update_in(cx, |this, window, cx| {
        this.chat.listing = Some(crate::chat::Listing { installed: vec!["claude".into(), "codex".into()], ..Default::default() });
        say(this, &crate::brain::files::with_files("read it", [pdf.as_path()]), window, cx);
        // Codex reads no PDF.
        this.chat.request(crate::chat::Switch::Brain("codex".into()));
    });
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert!(!this.chat.running(), "nothing was sent");
        let toast = this.copies[&this.overlays.last().unwrap().slot].inst.props.to_string();
        assert!(toast.contains("cannot read PDF") && toast.contains("deck.pdf"), "{toast}");
    });
}

const LOADING: &str = "window::chat_pane::window_tests::switch_while_files_load_headless";

#[test]
fn a_space_switch_while_files_load_sends_to_the_thread_written_in() { in_own_process(LOADING); }

#[gpui::test]
fn switch_while_files_load_headless(cx: &mut TestAppContext) {
    if !running_alone(LOADING) { return; }
    let (view, cx, home) = chat_window(cx, "chat-switch-load");
    let (notes, deck) = (home.old.join("notes.txt"), home.old.join("deck.pptx"));
    std::fs::write(&notes, "text").unwrap();
    std::fs::write(&deck, b"PK\x03\x04\0\0").unwrap();
    let send = |this: &mut AppWindow, file: &std::path::Path, window: &mut Window, cx: &mut Context<AppWindow>| {
        say(this, &crate::brain::files::with_files("read it", [file]), window, cx);
    };
    let new_space = view.update_in(cx, |this, window, cx| {
        send(this, &notes, window, cx);
        let new_space = this.run_as("space.new", json!({"folder": home.new}), true, window, cx)["space"].as_str().unwrap().to_owned();
        this.run_as("space.select", json!({"id": new_space}), true, window, cx);
        this.chat_follow_space(window, cx);
        assert_eq!(this.chat.current(), &Project::folder(&home.old), "held while the file is read");
        new_space
    });
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        assert!(matches!(thread(&home.old).as_slice(), [Entry::User { .. }]) && this.chat.running());
        done(this, window, cx);
        assert_eq!(this.chat.current(), &Project::folder(&home.new));
        // A file that cannot be read starts no turn: the chat moves on all the same.
        this.run_as("space.select", json!({"id": home.old_space}), true, window, cx);
        this.chat_follow_space(window, cx);
        send(this, &deck, window, cx);
        this.run_as("space.select", json!({"id": new_space}), true, window, cx);
        this.chat_follow_space(window, cx);
        assert_eq!(this.chat.current(), &Project::folder(&home.old));
    });
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert_eq!(this.chat.current(), &Project::folder(&home.new)));
}

const SPACES: &str = "window::chat_pane::window_tests::a_turn_that_switches_headless";

#[test]
fn a_turn_that_switches_spaces_follows_at_its_end() { in_own_process(SPACES); }

#[gpui::test]
fn a_turn_that_switches_headless(cx: &mut TestAppContext) {
    if !running_alone(SPACES) { return; }
    let (view, cx, home) = chat_window(cx, "chat-spaces");
    view.update_in(cx, |this, window, cx| {
        say(this, "there, back and there", window, cx);
        act(this, json!([{"do": "open", "kind": "space", "folder": home.new}]), window, cx);
        let new_space = this.canvas_state.doc.room.clone().unwrap();
        act(this, json!([{"do": "go", "space": home.old_space}]), window, cx);
        act(this, json!([{"do": "go", "space": new_space}]), window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        assert_eq!(this.chat.current(), &Project::folder(&home.old));
        assert!(this.chat.running());
        done(this, window, cx);
        assert_eq!(this.chat.current(), &Project::folder(&home.new));
    });
}

const UNDO: &str = "window::chat_pane::window_tests::undo_keeps_a_new_space_headless";

#[test]
fn undo_of_a_new_space_keeps_it_and_all_it_holds() { in_own_process(UNDO); }

#[gpui::test]
fn undo_keeps_a_new_space_headless(cx: &mut TestAppContext) {
    if !running_alone(UNDO) { return; }
    let (view, cx, home) = chat_window(cx, "chat-undo");
    view.update_in(cx, |this, window, cx| {
        say(this, "open new", window, cx);
        act(this, json!([{"do": "open", "kind": "space", "folder": home.new}]), window, cx);
        done(this, window, cx);
        // The new space is used: an agent, a second terminal and a file.
        let space = this.canvas_state.doc.room.clone().unwrap();
        let first = this.model.space(&space).unwrap().tabs[0].clone();
        let first = crate::model::addresses(&first.root).remove(0);
        this.live.insert(first.clone(), json!({"address": first, "state": "live", "program": {"agent": true, "key": "claude"}, "labels": {}}));
        this.run_as("tab.new", json!({"space": space}), true, window, cx);
        std::fs::write(home.new.join("notes.txt"), "kept").unwrap();
        this.run_as("canvas.pane_new", json!({"kind": "file", "path": home.new.join("notes.txt"), "place": "canvas"}), true, window, cx);
        listed(this, window, cx);
        let panes = |this: &AppWindow| this.canvas_state.doc.panes.iter().filter(|p| p.space.as_deref() == Some(&space)).count();
        assert_eq!(panes(this), 3);
        // Back where the list was asked for, where its line offers Undo.
        this.run_as("space.select", json!({"id": home.old_space}), true, window, cx);
        this.chat_command("chat.undo", &json!({}), window, cx);
        assert!(this.model.space(&space).is_some(), "the space stays");
        assert_eq!(panes(this), 3, "with everything in it");
        assert!(this.closing_terminals.is_empty());
        assert_eq!(this.canvas_state.doc.room.as_deref(), Some(home.old_space.as_str()));
        let toast = this.copies[&this.overlays.last().unwrap().slot].inst.props.to_string();
        assert!(toast.contains("was kept"), "{toast}");
    });
}

const LATER: &str = "window::chat_pane::window_tests::overflow_and_brain_switch_headless";

#[test]
fn an_overflow_or_a_brain_switch_keeps_a_switched_turns_thread() { in_own_process(LATER); }

#[gpui::test]
fn overflow_and_brain_switch_headless(cx: &mut TestAppContext) {
    if !running_alone(LATER) { return; }
    let (view, cx, home) = chat_window(cx, "chat-overflow");
    view.update_in(cx, |this, window, cx| {
        say(this, "first", window, cx);
        done(this, window, cx);
        say(this, "open new, at length", window, cx);
        act(this, json!([{"do": "open", "kind": "space", "folder": home.new}]), window, cx);
        event(this, BrainEvent::Error { message: "too long".into(), fix: Fix::Compact }, window, cx);
        done(this, window, cx);
        assert_eq!(this.chat.current(), &Project::folder(&home.old), "held while the old turns are folded");
    });
    // The fold is the fake brain's answer; then the message goes again.
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        assert!(this.chat.running(), "the message went again: {:?}", this.overlays.last().map(|o| this.copies[&o.slot].inst.props.to_string()));
        assert_eq!(this.chat.current(), &Project::folder(&home.old), "held during the retry");
        assert!(thread(&home.new).is_empty(), "nothing is resent into the new thread");
        done(this, window, cx);
        assert_eq!(this.chat.current(), &Project::folder(&home.new));
    });
    // A brain switch queued in a turn that switched, applied while its list still types.
    view.update_in(cx, |this, window, cx| {
        this.run_as("space.select", json!({"id": home.old_space}), true, window, cx);
        say(this, "go and switch the model", window, cx);
        act(this, json!([{"do": "open", "kind": "space", "folder": home.new}]), window, cx);
        let generation = this.chat.start_act();
        this.chat_command("chat.brain", &json!({"name": "claude", "model": "opus"}), window, cx);
        this.chat_command("chat.apply_now", &json!({}), window, cx);
        // Any event of the core's syncs the window meanwhile.
        this.sync(window, cx);
        assert_eq!(this.chat.current(), &Project::folder(&home.old), "the list's line is not written yet");
        let outcome = crate::orchestrator::Outcome { text: String::new(), ok: true, line: "Messaged api".into(), detail: String::new(), undo: vec![], steps: vec![] };
        let profiles = crate::brain::profile::Profiles::load().unwrap();
        this.chat_act_done(generation, outcome, &profiles, window, cx);
        assert_eq!(this.chat.current(), &Project::folder(&home.new));
        let line = |entries: Vec<Entry>| entries.iter().any(|e| matches!(e, Entry::Act { line, .. } if line == "Messaged api"));
        assert!(line(thread(&home.old)) && !line(thread(&home.new)));
    });
}

const PICKS: &str = "window::chat_pane::window_tests::header_picks_during_a_turn_headless";

#[test]
fn a_header_pick_during_a_turn_waits_and_says_so() { in_own_process(PICKS); }

#[gpui::test]
fn header_picks_during_a_turn_headless(cx: &mut TestAppContext) {
    if !running_alone(PICKS) { return; }
    let (view, cx, home) = chat_window(cx, "chat-picks");
    view.update_in(cx, |this, window, cx| {
        let toast = |this: &AppWindow| this.copies[&this.overlays.last().unwrap().slot].inst.props.to_string();
        let shown = |this: &mut AppWindow| this.chat.history().to_string();
        say(this, "first question", window, cx);
        this.chat_command("chat.project", &json!({"slug": "general"}), window, cx);
        assert!(this.chat.running() && shown(this).contains("first question"), "the turn goes on in view");
        assert!(toast(this).contains("Switching to General after this turn") && toast(this).contains("chat.apply_now"), "{}", toast(this));
        // A brain change waits beside it: both happen when the turn ends.
        this.chat_command("chat.brain", &json!({"name": "claude", "model": "opus"}), window, cx);
        done(this, window, cx);
        assert!(!shown(this).contains("first question"), "the picked thread");
        assert_eq!(this.chat.resolve(&crate::brain::profile::Profiles::load().unwrap(), &this.person).unwrap().model, "opus");
        // Apply now stops the turn and moves at once.
        say(this, "second question", window, cx);
        this.chat_command("chat.project", &json!({"follow": true}), window, cx);
        this.chat_command("chat.apply_now", &json!({}), window, cx);
        assert!(!this.chat.running() && this.chat.waiting_pick().is_none() && !shown(this).contains("second question"));
        assert!(thread(&home.old).iter().any(|e| matches!(e, Entry::User { text } if text == "first question")));
    });
}

const OPEN_CARDS: &str = "window::chat_pane::window_tests::stop_and_switch_with_cards_headless";

#[test]
fn stop_closes_open_cards_and_a_space_switch_keeps_them() { in_own_process(OPEN_CARDS); }

#[gpui::test]
fn stop_and_switch_with_cards_headless(cx: &mut TestAppContext) {
    if !running_alone(OPEN_CARDS) { return; }
    let (view, cx, home) = chat_window(cx, "chat-cards");
    let ask = || BrainEvent::Tool { id: ToolCallId("q".into()), tool: Tool::Ask, args: json!({"questions": [{"text": "Which?", "choices": [{"label": "a"}, {"label": "b"}]}]}) };
    let new_space = view.update_in(cx, |this, window, cx| {
        let picked = json!({"id": "q", "answers": [["a"]]});
        say(this, "ask me", window, cx);
        event(this, ask(), window, cx);
        this.chat_command("chat.stop", &json!({}), window, cx);
        assert!(this.chat.answer("q", &[vec!["a".into()]]).is_err(), "Stop closed the question");
        done(this, window, cx);
        // A report turn may not change anything, until the user clicks an answer.
        this.chat.add_helper(Entry::Helper { pane: "t9".into(), name: "h".into(), task: "look".into() }).unwrap();
        this.chat.report(crate::orchestrator::HelperReport { pane: "t9".into(), name: "h".into(), need: crate::orchestrator::Need::Answer, proof: None, tail: String::new() });
        assert!(this.chat.report_turn());
        event(this, ask(), window, cx);
        assert!(this.chat.answer("q", &[vec!["nope".into()]]).is_err() && this.chat.report_turn());
        this.chat_command("chat.answer", &picked, window, cx);
        assert!(!this.chat.report_turn(), "a click is the user writing");
        done(this, window, cx);
        // An approval card: it runs what it showed, or nothing.
        this.person.orchestrator_confirm = crate::tier::Confirm::Always;
        let terminals = |this: &AppWindow| this.canvas_state.doc.panes.len();
        let approve = |this: &mut AppWindow, id: &str, window: &mut Window, cx: &mut Context<AppWindow>| this.chat_command("chat.approve", &json!({"id": id, "decision": "allow"}), window, cx);
        this.chat.set_follow(false);
        say(this, "go to new", window, cx);
        let before = terminals(this);
        act(this, json!([{"do": "open", "kind": "terminal", "folder": "."}, {"do": "go", "space": home.old_space}]), window, cx);
        // The space is renamed while the card waits: it would read differently.
        this.run_as("space.rename", json!({"id": home.old_space, "name": "other"}), true, window, cx);
        approve(this, "act-1", window, cx);
        assert_eq!(terminals(this), before, "nothing ran");
        done(this, window, cx);
        // A relative folder stays the one of the space the card was made in.
        say(this, "open a terminal here", window, cx);
        act(this, json!([{"do": "open", "kind": "terminal", "folder": "."}]), window, cx);
        this.run_as("space.new", json!({"folder": home.new}), true, window, cx);
        let before = terminals(this);
        approve(this, "act-2", window, cx);
        assert_eq!(terminals(this), before + 1);
        let ran = this.canvas_state.doc.panes.last().unwrap().id.clone();
        assert_eq!(this.cwds.get(&ran).map(PathBuf::from), Some(home.old.clone()));
        done(this, window, cx);
        // Following again, the user's own switch leaves the turn, its card and its folder alone.
        this.run_as("space.select", json!({"id": home.old_space}), true, window, cx);
        this.chat.set_follow(true);
        this.chat_follow_space(window, cx);
        say(this, "ask again", window, cx);
        event(this, ask(), window, cx);
        act(this, json!([{"do": "open", "kind": "terminal"}]), window, cx);
        assert!(this.chat.act_waiting());
        let new_space = this.model.spaces.iter().find(|s| s.folder == home.new.display().to_string()).unwrap().id.clone();
        this.run_as("space.select", json!({"id": new_space}), true, window, cx);
        new_space
    });
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        assert_eq!(this.chat.current(), &Project::folder(&home.old));
        assert!(this.chat.running() && this.chat.act_waiting());
        let before = this.canvas_state.doc.panes.len();
        this.chat_command("chat.approve", &json!({"id": "act-4", "decision": "allow"}), window, cx);
        assert_eq!(this.canvas_state.doc.panes.len(), before + 1, "the card still runs");
        let ran = this.canvas_state.doc.panes.last().unwrap().id.clone();
        assert_eq!(this.cwds.get(&ran).map(PathBuf::from), Some(home.old.clone()), "in the turn's folder");
        // Closing another space is not the turn going anywhere.
        this.person.orchestrator_confirm = crate::tier::Confirm::Never;
        let third = home.new.parent().unwrap().join("third");
        std::fs::create_dir_all(&third).unwrap();
        let third = this.run_as("space.new", json!({"folder": third}), true, window, cx)["space"].as_str().unwrap().to_owned();
        listed(this, window, cx);
        this.run_as("space.select", json!({"id": new_space}), true, window, cx);
        act(this, json!([{"do": "close", "space": third}]), window, cx);
        assert!(this.model.space(&third).is_none());
        assert_eq!(this.chat.going(), None);
        done(this, window, cx);
        assert_eq!(this.chat.current(), &Project::folder(&home.new), "the chat follows once the turn ends");
    });
}

const ARRANGE: &str = "window::chat_pane::window_tests::undo_of_go_and_arrange_headless";

#[test]
fn undo_of_go_then_arrange_restores_the_canvas_it_changed() { in_own_process(ARRANGE); }

#[gpui::test]
fn undo_of_go_and_arrange_headless(cx: &mut TestAppContext) {
    if !running_alone(ARRANGE) { return; }
    let (view, cx, home) = chat_window(cx, "chat-arrange");
    let (new_space, before) = view.update_in(cx, |this, window, cx| {
        let new_space = this.run_as("space.new", json!({"folder": home.new}), true, window, cx)["space"].as_str().unwrap().to_owned();
        this.run_as("tab.new", json!({"space": new_space}), true, window, cx);
        listed(this, window, cx);
        for (i, pane) in this.canvas_state.doc.panes.iter_mut().filter(|p| p.space.as_deref() == Some(&new_space)).enumerate() {
            (pane.rect.x, pane.rect.y) = (i as f32 * 700., i as f32 * 450.);
        }
        let before = rects(this, &new_space);
        this.run_as("space.select", json!({"id": home.old_space}), true, window, cx);
        say(this, "go there and put them in a column", window, cx);
        act(this, json!([{"do": "go", "space": new_space}, {"do": "arrange", "layout": "column"}]), window, cx);
        assert_ne!(rects(this, &new_space), before, "arranged");
        done(this, window, cx);
        (new_space, before)
    });
    view.update_in(cx, |this, window, cx| {
        this.run_as("space.select", json!({"id": home.old_space}), true, window, cx);
        let old = rects(this, &home.old_space);
        this.chat_command("chat.undo", &json!({}), window, cx);
        assert_eq!(rects(this, &new_space), before);
        assert_eq!(rects(this, &home.old_space), old);
        assert_eq!(this.canvas_state.doc.room.as_deref(), Some(home.old_space.as_str()));
    });
}

fn rects(this: &AppWindow, space: &str) -> Vec<[f32; 4]> {
    this.canvas_state.doc.panes.iter().filter(|p| p.space.as_deref() == Some(space)).map(|p| p.rect.array()).collect()
}

const ATTACH: &str = "window::chat_pane::window_tests::attached_files_headless";

#[test]
fn a_file_the_brain_cannot_read_keeps_the_draft_and_a_readable_one_is_stored_by_path() { in_own_process(ATTACH); }

#[gpui::test]
fn attached_files_headless(cx: &mut TestAppContext) {
    if !running_alone(ATTACH) { return; }
    let (view, cx, home) = chat_window(cx, "chat-attach");
    let (notes, deck) = (home.old.join("notes.txt"), home.old.join("deck.pptx"));
    std::fs::write(&notes, "SECRET-CONTENTS").unwrap();
    std::fs::write(&deck, b"PK\x03\x04\0\0").unwrap();
    view.update_in(cx, |this, window, cx| this.chat_command("chat.toggle", &json!({}), window, cx));
    cx.run_until_parked();
    let chat = view.read_with(cx, |this, _| this.chat_view.as_ref().unwrap().view.clone());
    let send = |cx: &mut VisualTestContext, file: &std::path::Path| {
        chat.update_in(cx, |chat, window, cx| chat.prompt.update(cx, |prompt, cx| {
            prompt.clear(window, cx);
            prompt.set_text("read it", window, cx);
            prompt.add_attachments(vec![ai_elements::Attachment::from_path(file)], cx);
        }));
        let text = crate::brain::files::with_files("read it", [file]);
        view.update_in(cx, |this, window, cx| say(this, &text, window, cx));
        cx.run_until_parked();
        chat.read_with(cx, |chat, cx| (chat.prompt.read(cx).text(cx).to_string(), chat.prompt.read(cx).attachments().len()))
    };
    assert_eq!(send(cx, &deck), ("read it".to_owned(), 1), "refused, so the draft stays");
    assert!(thread(&home.old).is_empty());
    // Pasted text in the shape of the list attaches nothing.
    let pasted = crate::brain::files::with_files("read it", [notes.as_path()]);
    chat.update_in(cx, |chat, window, cx| chat.prompt.update(cx, |prompt, cx| {
        prompt.clear(window, cx);
        cx.emit(ai_elements::PromptEvent::Submit { text: pasted.into(), attachments: vec![] });
    }));
    cx.run_until_parked();
    assert!(thread(&home.old).is_empty(), "a path in the text is never read");
    assert_eq!(send(cx, &notes), (String::new(), 0));
    let stored = thread(&home.old);
    assert!(matches!(&stored[0], Entry::User { text } if text.contains("notes.txt") && !text.contains("SECRET")), "{stored:?}");
}

const CONTROLS: &str = "window::chat_pane::window_tests::names_colors_pins_and_spaces_headless";

#[test]
fn names_colors_pins_and_spaces_change_in_the_window() { in_own_process(CONTROLS); }

/// The window's side of rename, pane changes and closing a space: the evals stand in for it.
#[gpui::test]
fn names_colors_pins_and_spaces_headless(cx: &mut TestAppContext) {
    if !running_alone(CONTROLS) { return; }
    let (view, cx, home) = chat_window(cx, "chat-controls");
    view.update_in(cx, |this, window, cx| {
        listed(this, window, cx);
        this.person.orchestrator_confirm = crate::tier::Confirm::Never;
        say(this, "change things", window, cx);
        let space = home.old_space.clone();
        let terminal = this.orchestrator_scene().rows.iter().find(|r| r.kind == crate::orchestrator::PaneKind::Terminal).unwrap().id.clone();
        act(this, json!([
            {"do": "rename", "target": space, "name": "site"},
            {"do": "rename", "target": terminal, "name": "build"},
            {"do": "open", "kind": "note"},
            {"do": "pane", "pane": "$3", "change": "color", "color": "orange"},
            {"do": "pane", "pane": "$3", "change": "pin"}
        ]), window, cx);
        assert_eq!(this.model.space(&space).unwrap().name, "site");
        assert_eq!(this.terminal_name(&terminal), "build");
        let note = this.canvas_state.doc.panes.iter().find(|p| p.kind_name() == "mod:note").unwrap();
        assert_eq!((note.color, note.pinned.is_some()), (Some(crate::canvas::Hue::Orange), true));
        let note = note.id.clone();
        // A note with text keeps its space open; an empty one does not.
        this.run_as("canvas.pane_set", json!({"pane": note, "props": {"text": "mine"}}), true, window, cx);
        act(this, json!([{"do": "close", "space": space}]), window, cx);
        assert!(this.model.space(&space).is_some(), "the note's text keeps the space");
        this.run_as("canvas.pane_set", json!({"pane": note, "props": {"text": ""}}), true, window, cx);
        act(this, json!([{"do": "close", "space": space}]), window, cx);
        assert!(this.model.space(&space).is_none());
        done(this, window, cx);
    });
}

// ---- an agent's question (quiet.rs) ------------------------------------------------------

type Replies = std::sync::mpsc::Receiver<Value>;

/// A command from the agent in terminal `caller`, as the socket would bring it.
fn from_agent(this: &mut AppWindow, caller: &str, name: &str, args: Value, window: &mut Window, cx: &mut Context<AppWindow>) -> Replies {
    this.live.entry(caller.into()).or_insert_with(|| json!({"address": caller, "state": "live", "program": {"agent": true}, "labels": {}}));
    let (tx, rx) = std::sync::mpsc::channel();
    this.held_reply = Some(tx.clone());
    let answer = this.control(json!({"do": name, "args": args}), Source::Agent(caller.into()), window, cx);
    if this.held_reply.take().is_some() { tx.send(answer).unwrap(); }
    rx
}

fn ask(this: &mut AppWindow, caller: &str, question: &str, window: &mut Window, cx: &mut Context<AppWindow>) -> Replies {
    from_agent(this, caller, "agent.ask", json!({"question": question, "options": ["npm", "pnpm"]}), window, cx)
}

/// What the command got, past the note that it waits.
fn got(replies: &Replies) -> Option<Value> {
    std::iter::from_fn(|| replies.try_recv().ok()).find(|r| r["waiting"] != true)
}

/// The dialog that asks the user, if one waits.
fn dialog(this: &AppWindow) -> Option<String> {
    assert!(this.asks.len() <= 1);
    this.asks.keys().next().cloned()
}

#[track_caller]
fn answer(this: &mut AppWindow, text: &str, window: &mut Window, cx: &mut Context<AppWindow>) -> Value {
    let id = dialog(this).expect("the user is asked");
    this.run_as("agent.answer", json!({"ask": id, "answer": text}), true, window, cx)
}

/// The fake brain replies `text` and ends the turn.
fn reply(this: &mut AppWindow, text: &str, window: &mut Window, cx: &mut Context<AppWindow>) {
    event(this, BrainEvent::Text(text.into()), window, cx);
    done(this, window, cx);
}

fn relay_lines(folder: &std::path::Path) -> Vec<(Option<String>, String)> {
    thread(folder).into_iter().filter_map(|e| match e { Entry::Asked { answer, note, .. } => Some((answer, note)), _ => None }).collect()
}

const QUIET: &str = "window::chat_pane::window_tests::an_agents_question_headless";

#[test]
fn an_agents_question_goes_to_the_orchestrator_or_the_user() { in_own_process(QUIET); }

#[gpui::test]
fn an_agents_question_headless(cx: &mut TestAppContext) {
    if !running_alone(QUIET) { return; }
    let (view, cx, home) = chat_window(cx, "quiet");
    // No brain runs yet: it is not started, the user is asked, and only an option is taken.
    let replies = view.update_in(cx, |this, window, cx| {
        let replies = ask(this, "t9", "Which?", window, cx);
        assert!(!this.chat.is_live() && !this.chat.relaying());
        // The same question joins; another one is refused.
        let again = ask(this, "t9", "Which?", window, cx);
        assert!(got(&replies).unwrap()["error"].is_string(), "the newer command takes over");
        assert!(got(&ask(this, "t9", "Other?", window, cx)).unwrap()["error"].as_str().unwrap().contains("already have an open question"));
        assert!(answer(this, "yarn", window, cx)["error"].is_string());
        assert_eq!(got(&again), None);
        answer(this, "pnpm", window, cx);
        assert_eq!(dialog(this), None);
        again
    });
    let result = got(&replies).unwrap();
    assert_eq!((&result["answer"], &result["from"]), (&json!("pnpm"), &json!("user")));
    // An idle brain is asked first; its tools are refused; its answer is one line in the chat.
    let replies = view.update_in(cx, |this, window, cx| {
        say(this, "we use pnpm", window, cx);
        done(this, window, cx);
        this.person.orchestrator_confirm = crate::tier::Confirm::Never;
        let replies = ask(this, "t9", "npm or pnpm?", window, cx);
        assert!(this.chat.relaying() && !this.chat.running() && dialog(this).is_none());
        let panes = this.canvas_state.doc.panes.len();
        act(this, json!([{"do": "open", "kind": "terminal"}]), window, cx);
        event(this, BrainEvent::Tool { id: ToolCallId("q".into()), tool: Tool::Ask, args: json!({"questions": [{"text": "?", "choices": [{"label": "a"}, {"label": "b"}]}]}) }, window, cx);
        assert_eq!((this.canvas_state.doc.panes.len(), this.chat.question_waiting(), this.chat.act_waiting()), (panes, false, false));
        reply(this, r#"{"answer": "pnpm"}"#, window, cx);
        replies
    });
    cx.run_until_parked();
    let result = got(&replies).unwrap();
    assert_eq!((&result["answer"], &result["from"]), (&json!("pnpm"), &json!("orchestrator")));
    assert_eq!(relay_lines(&home.old), [(Some("pnpm".into()), String::new())]);
    // The answer unlocks nothing: a gated command still asks.
    view.update_in(cx, |this, window, cx| {
        let replies = from_agent(this, "t9", "canvas.tile", json!({}), window, cx);
        assert!(dialog(this).is_some() && got(&replies).is_none());
        this.close_overlay(&dialog(this).unwrap(), window, cx);
    });
    // Passed on, then a reply that is not the object asked for.
    for (text, note) in [(r#"{"user": "that is your taste"}"#, "that is your taste"), ("pnpm, surely", "could not be used")] {
        let replies = view.update_in(cx, |this, window, cx| {
            let replies = ask(this, "t9", note, window, cx);
            reply(this, text, window, cx);
            replies
        });
        cx.run_until_parked();
        view.update_in(cx, |this, window, cx| {
            assert!(relay_lines(&home.old).last().unwrap().1.contains(note));
            this.close_overlay(&dialog(this).expect("passed on"), window, cx);
        });
        assert_eq!(got(&replies).unwrap()["error"], "the user declined to answer");
    }
    // The user writes while it runs: their message goes on a fresh process.
    let replies = view.update_in(cx, |this, window, cx| {
        let replies = ask(this, "t9", "while you type", window, cx);
        let generation = this.chat.generation();
        say(this, "hello", window, cx);
        assert!(!this.chat.relaying() && this.chat.running() && this.chat.generation() > generation);
        replies
    });
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        answer(this, "npm", window, cx);
        // A turn of the user's runs: no model call.
        let busy = ask(this, "t9", "while busy", window, cx);
        assert!(!this.chat.relaying() && dialog(this).is_some());
        answer(this, "npm", window, cx);
        assert_eq!(got(&busy).unwrap()["from"], "user");
        done(this, window, cx);
    });
    assert_eq!(got(&replies).unwrap()["from"], "user");
    // No reply in time.
    view.update_in(cx, |this, window, cx| {
        ask(this, "t9", "slow", window, cx);
        assert!(this.chat.relaying());
    });
    cx.executor().advance_clock(std::time::Duration::from_secs(91));
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        assert!(!this.chat.relaying() && !this.chat.is_live());
        answer(this, "npm", window, cx);
        say(this, "again", window, cx);
        done(this, window, cx);
        // Off, and past the limit: no model call.
        for (relay, limit, question) in [(crate::settings::RelayWhen::Off, 5, "off"), (crate::settings::RelayWhen::Running, 0, "none left")] {
            (this.person.orchestrator_relay, this.person.orchestrator_relay_limit) = (relay, limit);
            ask(this, "t9", question, window, cx);
            assert!(!this.chat.relaying() && this.chat.is_live());
            answer(this, "npm", window, cx);
        }
        // The one relayed since the user's last message is the limit.
        this.person.orchestrator_relay_limit = 1;
        ask(this, "t9", "first", window, cx);
        assert!(this.chat.relaying());
        reply(this, r#"{"answer": "npm"}"#, window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |this, window, cx| {
        let last = ask(this, "t9", "second", window, cx);
        assert!(!this.chat.relaying() && dialog(this).is_some());
        // The answer outlives a command that was killed: asking again returns it.
        drop(last);
        answer(this, "npm", window, cx);
        assert_eq!(got(&ask(this, "t9", "second", window, cx)).unwrap()["answer"], "npm");
        assert_eq!(dialog(this), None);
        // An agent that is gone takes its question along.
        let gone = ask(this, "t9", "last", window, cx);
        this.live.remove("t9");
        this.close_stale_asks(window, cx);
        assert!(got(&gone).unwrap()["error"].is_string() && dialog(this).is_none());
    });
}

const DRAW: &str = "window::chat_pane::window_tests::draw_and_undo_headless";

#[test]
fn a_drawing_shows_at_once_and_undo_takes_it_back() { in_own_process(DRAW); }

#[gpui::test]
fn draw_and_undo_headless(cx: &mut TestAppContext) {
    if !running_alone(DRAW) { return; }
    let (view, cx, home) = chat_window(cx, "chat-draw");
    let file = |name: &str| crate::mods::app_dir().join(format!("drawings/{name}.json"));
    let art = |color: &str| json!({"color": color, "layers": [{"kind": "grid", "every": 40, "color": "foreground"}]});
    let color = |view: &Entity<AppWindow>, cx: &mut VisualTestContext| {
        cx.run_until_parked();
        view.read_with(cx, |this, cx| this.canvas_color(cx))
    };
    view.update_in(cx, |this, window, cx| {
        assert_eq!(this.run_as("canvas.draw", json!({"drawing": art("#112233"), "name": "mine"}), true, window, cx)["drawing"], "mine");
    });
    assert_eq!(color(&view, cx).as_deref(), Some("#112233"));
    let before = std::fs::read_to_string(file("mine")).unwrap();

    // The orchestrator changes it: its file and the canvas follow, and Undo puts both back.
    view.update_in(cx, |this, window, cx| {
        say(this, "greener", window, cx);
        act(this, json!([{"do": "draw", "drawing": art("#1d6350"), "name": "mine", "replace": true}]), window, cx);
        done(this, window, cx);
    });
    assert_eq!(color(&view, cx).as_deref(), Some("#1d6350"), "{:?}", thread(&home.old));
    view.update_in(cx, |this, window, cx| this.chat_command("chat.undo", &json!({}), window, cx));
    assert_eq!(color(&view, cx).as_deref(), Some("#112233"));
    assert_eq!(std::fs::read_to_string(file("mine")).unwrap(), before);

    // A space's own choice wins, follows a rename, and goes with the drawing.
    let space = home.old_space.clone();
    let run = |view: &Entity<AppWindow>, cx: &mut VisualTestContext, name: &str, args: Value| view.update_in(cx, |this, window, cx| this.run_as(name, args, true, window, cx));
    run(&view, cx, "canvas.draw", json!({"drawing": "none"}));
    assert_eq!(color(&view, cx), None);
    run(&view, cx, "canvas.draw", json!({"drawing": "mine", "space": space}));
    assert_eq!(color(&view, cx).as_deref(), Some("#112233"));
    assert_eq!(run(&view, cx, "canvas.drawing_rename", json!({"name": "mine", "to": "my mat"}))["drawing"], "my-mat");
    assert_eq!(color(&view, cx).as_deref(), Some("#112233"));
    run(&view, cx, "canvas.drawing_remove", json!({"name": "my-mat"}));
    assert_eq!(color(&view, cx), None);
    assert!(!file("my-mat").exists() && !file("mine").exists());

    // Refused, with nothing written: Canopy's own names, a taken one, and a shape that is wrong.
    run(&view, cx, "canvas.draw", json!({"drawing": art("#445566"), "name": "kept"}));
    for args in [json!({"drawing": art("#000000"), "name": "graph"}), json!({"drawing": art("#000000"), "name": "kept"}), json!({"drawing": {"layers": [{"kind": "blob"}]}, "name": "bad"}), json!({"drawing": "nowhere"})] {
        assert!(run(&view, cx, "canvas.draw", args.clone())["error"].is_string(), "{args}");
    }
    assert_eq!(color(&view, cx).as_deref(), Some("#445566"));
    assert!(!file("bad").exists() && !file("graph").exists());
}
