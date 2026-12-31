//! The whole path in a window: a command, the confirm mod's card, a click and the files.
use crate::caller::Source;
use crate::window::AppWindow;
use crate::window::tests::{in_test_home, open_window, running_alone};
use gpui::{TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use std::sync::mpsc::{Receiver, channel};

const TEST: &str = "window::canvas_view::propose::tests::proposals";

#[test]
fn an_agent_proposes_and_the_user_applies() { in_test_home(TEST); }

fn theme(background: &str) -> String {
    let ansi = vec!["\"#000000\""; 16].join(",");
    format!("{{\"background\":\"{background}\",\"foreground\":\"#ffffff\",\"selection\":\"#333333\",\"ansi\":[{ansi}]}}\n")
}

fn run(view: &gpui::Entity<AppWindow>, cx: &mut VisualTestContext, caller: Source, name: &str, args: Value) -> Receiver<Value> {
    let (tx, rx) = channel();
    view.update_in(cx, |this, window, cx| {
        this.held_reply = Some(tx);
        let now = this.control(json!({"do": name, "args": args, "build": crate::control::build()}), caller, window, cx);
        if let Some(reply) = this.held_reply.take() { let _ = reply.send(now); }
    });
    cx.run_until_parked();
    rx
}

/// Clicks a button of the card, as a screen reader would.
fn press(view: &gpui::Entity<AppWindow>, cx: &mut VisualTestContext, label: &str) {
    let rx = run(view, cx, Source::User(None), "ui.press", json!({"role": "button", "label": label}));
    let reply = rx.try_recv().unwrap();
    assert!(reply["pressed"].is_object(), "{reply}");
    cx.run_until_parked();
}

fn card(view: &gpui::Entity<AppWindow>, cx: &mut VisualTestContext) -> Option<Value> {
    view.update_in(cx, |this, _, _| this.overlays.iter().find(|o| this.asks.contains_key(&o.id)).map(|o| this.copies[&o.slot].inst.props.clone()))
}

fn errors(view: &gpui::Entity<AppWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    view.update_in(cx, |this, _, _| this.copies.values().filter_map(|c| c.error.clone()).collect())
}

#[gpui::test]
fn proposals(cx: &mut TestAppContext) {
    if !running_alone(TEST) { return; }
    let home = crate::mods::app_dir();
    let (view, cx) = open_window(cx, "confirm", include_str!("../../../../defaults/mods/confirm/main.js"), json!({"id":"root","type":"canvas"}));
    std::fs::create_dir_all(home.join("themes")).unwrap();
    std::fs::write(home.join("themes/mine.json"), theme("#111111")).unwrap();
    view.update_in(cx, |this, _, _| {
        for (id, pid) in [("t1", 1), ("t2", 2)] {
            this.live.insert(id.into(), json!({"state":"live", "pid":pid, "cwd": format!("/work/{id}"), "program":{"agent":true,"key":"claude"}, "labels":{}}));
        }
    });
    let t1 = || Source::Agent("t1".into());
    let read = |path: &str| std::fs::read_to_string(home.join(path)).ok();
    let propose = |changes: Value| json!({"title": "Wider gaps", "why": "You asked for room.", "changes": changes});

    // Off, or wrong: the agent is told and the user sees nothing.
    view.update_in(cx, |this, _, _| this.person.agents_propose = false);
    let rx = run(&view, cx, t1(), "app.propose", propose(json!([{"set": "canvas.gap", "value": 30}])));
    assert!(rx.try_recv().unwrap()["error"].as_str().unwrap().contains("agents.propose = false"));
    view.update_in(cx, |this, _, _| this.person.agents_propose = true);
    let rx = run(&view, cx, t1(), "app.propose", propose(json!([{"set": "canvas.gap", "value": -1}])));
    assert_eq!(rx.try_recv().unwrap()["problems"].as_array().unwrap().len(), 1);
    assert!(card(&view, cx).is_none());

    // Asked, shown, clicked: written, and only that agent or the user takes it back.
    let changes = json!([{"set": "canvas.gap", "value": 30}, {"file": "themes/mine.json", "text": theme("#444444")}]);
    let rx = run(&view, cx, t1(), "app.propose", propose(changes.clone()));
    assert_eq!(rx.try_recv().unwrap(), json!({"waiting": true}));
    let shown = card(&view, cx).unwrap();
    assert_eq!((shown["clickOnly"].clone(), shown["changes"].as_array().unwrap().len()), (json!(true), 2), "{shown}");
    assert_eq!(errors(&view, cx), Vec::<String>::new(), "the card draws");
    assert_eq!(read("themes/mine.json"), Some(theme("#111111")), "nothing before the yes");
    press(&view, cx, "Apply");
    let reply = rx.try_recv().unwrap();
    assert_eq!((reply["applied"].clone(), reply["approved"].clone()), (json!(true), json!(true)), "{reply}");
    assert_eq!(read("themes/mine.json"), Some(theme("#444444")));
    assert!(read("config.toml").unwrap().contains("gap = 30"));
    let id = reply["undo"].as_str().unwrap().to_owned();
    let rx = run(&view, cx, Source::Agent("t2".into()), "app.propose_undo", json!({"id": id}));
    assert!(rx.try_recv().unwrap()["error"].as_str().unwrap().contains("only the user or the agent"));
    let rx = run(&view, cx, t1(), "app.propose_undo", json!({"id": id}));
    assert_eq!(rx.try_recv().unwrap()["undone"], id.as_str());
    assert_eq!(read("themes/mine.json"), Some(theme("#111111")));

    // A mod is checked first, then asked about every time; a no writes nothing.
    let rx = run(&view, cx, t1(), "app.propose", propose(json!([{"file": "mods/hello/main.js", "text": "BROKEN"}])));
    assert!(rx.try_recv().unwrap()["error"].as_str().unwrap().contains("BROKEN"));
    assert!(card(&view, cx).is_none());
    let rx = run(&view, cx, t1(), "app.propose", propose(json!([{"file": "mods/hello/main.js", "text": "export default 1"}])));
    assert_eq!(rx.try_recv().unwrap(), json!({"waiting": true}));
    let shown = card(&view, cx).unwrap();
    assert!(shown["dontAsk"] == false && shown["detail"].as_str().unwrap().contains("A mod is code"), "{shown}");
    press(&view, cx, "Cancel");
    assert_eq!(rx.try_recv().unwrap()["approved"], false);
    assert_eq!(read("mods/hello/main.js"), None);

    // Always allow: the same settings and files again are applied without a card.
    let rx = run(&view, cx, t1(), "app.propose", propose(changes));
    rx.try_recv().unwrap();
    let ask = card(&view, cx).unwrap()["command"]["args"].clone();
    let mut yes = ask.clone();
    yes["dont_ask"] = json!(true);
    view.update_in(cx, |this, window, cx| this.run_as("orchestrator.run", yes, true, window, cx));
    cx.run_until_parked();
    assert_eq!(rx.try_recv().unwrap()["applied"], true);
    let rx = run(&view, cx, t1(), "app.propose", propose(json!([{"set": "canvas.gap", "value": 31}, {"file": "themes/mine.json", "text": theme("#555555")}])));
    assert_eq!(rx.try_recv().unwrap()["applied"], true);
    assert!(card(&view, cx).is_none());
    assert_eq!(read("themes/mine.json"), Some(theme("#555555")));
}
