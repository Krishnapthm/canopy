//! `ui.look` and `ui.press`: a test reads the accessibility tree and presses its controls, as a
//! screen reader would. Only in a window on a test home (`caller::test_home`), which the window
//! reads from its own environment. docs/site/content/build-from-source.md explains writing tests with them.
use super::*;
use gpui::accesskit::{Action, ActionRequest, NodeId, TreeId};

const NOT_A_TEST_HOME: &str = "works only in a window on a test home (scripts/ui-test, scripts/dev, scripts/sandbox)";

/// `ListBoxOption` → `list_box_option`, as mods name roles.
fn role_name(role: gpui::Role) -> String {
    let mut out = String::new();
    for c in format!("{role:?}").chars() {
        if c.is_ascii_uppercase() && !out.is_empty() { out.push('_'); }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// Draws a frame now and lists its nodes, bounds in window px.
fn nodes(window: &mut Window, cx: &mut App) -> Vec<Value> {
    window.activate_a11y();
    window.draw(cx).clear(cx);
    let scale = f64::from(window.scale_factor());
    let Some(tree) = window.a11y_tree() else { return vec![] };
    tree.nodes.iter().map(|(id, node)| {
        let mut out = json!({"id": id.0.to_string(), "role": role_name(node.role()), "label": node.label().unwrap_or_default()});
        if let Some(b) = node.bounds() {
            out["bounds"] = json!([b.x0, b.y0, b.x1 - b.x0, b.y1 - b.y0].map(|v| (v / scale).round()));
        }
        if let Some(value) = node.value() { out["value"] = json!(value); }
        if *id == tree.focus { out["focused"] = json!(true); }
        if node.is_disabled() { out["disabled"] = json!(true); }
        if let Some(selected) = node.is_selected() { out["selected"] = json!(selected); }
        out
    }).collect()
}

/// The one node `args` names, or why there is not exactly one.
fn one(nodes: Vec<Value>, args: &Value) -> Result<Value, String> {
    let wanted: Vec<String> = ["id", "role", "label"].into_iter().filter_map(|key| Some(format!("{key} {}", args[key].as_str()?))).collect();
    let mut found = matching(nodes, args);
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err(format!("nothing with {}", wanted.join(", "))),
        n => Err(format!("{n} controls have {}: {}. Press one by id", wanted.join(", "),
            found.iter().map(|m| format!("{} at {}", m["id"].as_str().unwrap_or_default(), m["bounds"])).collect::<Vec<_>>().join(", "))),
    }
}

/// The nodes that have every one of `id`, `role` and `label` that `args` gives.
fn matching(nodes: Vec<Value>, args: &Value) -> Vec<Value> {
    nodes.into_iter().filter(|node| ["id", "role", "label"].iter().all(|key| args[*key].is_null() || node[*key] == args[*key])).collect()
}

fn act(action: Action, node: &Value, window: &mut Window, cx: &mut App) -> Result<(), String> {
    let id = node["id"].as_str().and_then(|id| id.parse().ok()).ok_or("the node has no id")?;
    window.perform_a11y_action(ActionRequest { action, target_tree: TreeId::ROOT, target_node: NodeId(id), data: None }, cx);
    Ok(())
}

fn press(args: &Value, window: &mut Window, cx: &mut App) -> Result<Value, String> {
    let node = one(nodes(window, cx), args)?;
    if node["disabled"] == true { return Err(format!("{} is disabled", node["label"])); }
    // Focus first: a scroll area brings its focused control into view, so the click can reach it.
    act(Action::Focus, &node, window, cx)?;
    // Two frames: the first asks for the scroll, the second shows it.
    nodes(window, cx);
    let node = one(nodes(window, cx), &json!({"id": node["id"]}))?;
    // A click lands at the node's middle: one outside the window would hit nothing and say nothing.
    let size = window.viewport_size();
    let at = |i: usize| node["bounds"][i].as_f64().unwrap_or(0.) + node["bounds"][i + 2].as_f64().unwrap_or(0.) / 2.;
    if !(0.0..f64::from(f32::from(size.width))).contains(&at(0)) || !(0.0..f64::from(f32::from(size.height))).contains(&at(1)) {
        return Err(format!("{} is outside the window", node["label"]));
    }
    act(Action::Click, &node, window, cx)?;
    Ok(json!({"pressed": node}))
}

impl AppWindow {
    pub(in crate::window) fn ui_test_command(&mut self, name: &str, args: &Value, window: &mut Window, cx: &mut Context<Self>) {
        if !crate::caller::test_home() { return self.fail(format!("{name} {NOT_A_TEST_HOME}")); }
        let pressing = name == "ui.press";
        if pressing && args["id"].is_null() && (args["role"].is_null() || args["label"].is_null()) {
            return self.fail("ui.press needs id, or role and label");
        }
        let Some(reply) = self.held_reply.take() else { return self.fail(format!("{name} answers a command line request")) };
        let args = args.clone();
        // After this update: drawing a frame renders the window, which must not be borrowed.
        window.defer(cx, move |window, cx| {
            let answer = if pressing { press(&args, window, cx) } else { Ok(json!({"nodes": matching(nodes(window, cx), &args)})) };
            let _ = reply.send(answer.unwrap_or_else(|error| json!({"error": error})));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{AppWindow, json, one};

    #[test]
    fn a_press_needs_exactly_one_match() {
        let nodes = || vec![json!({"id":"1","role":"button","label":"Close","bounds":[0,0,1,1]}), json!({"id":"2","role":"button","label":"Close"}), json!({"id":"3","role":"tab","label":"Look"})];
        assert_eq!(one(nodes(), &json!({"role":"tab","label":"Look"})).unwrap()["id"], "3");
        assert_eq!(one(nodes(), &json!({"id":"2"})).unwrap()["id"], "2");
        let many = one(nodes(), &json!({"role":"button","label":"Close"})).unwrap_err();
        assert!(many.starts_with("2 controls have role button, label Close: 1 at [0,0,1,1], 2 at "), "{many}");
        assert_eq!(one(nodes(), &json!({"role":"button","label":"Open"})).unwrap_err(), "nothing with role button, label Open");
    }

    /// Plays a run file against the headless window as `canopy test` does: the same CLI code on a
    /// thread of its own, each request over a socket to `control::serve`.
    #[cfg(unix)]
    fn play(view: &gpui::Entity<AppWindow>, cx: &mut gpui::VisualTestContext, path: &str) -> Result<(), String> {
        use std::io::{BufRead, BufReader, Write};
        use std::os::unix::net::UnixStream;
        let (tx, rx) = async_channel::unbounded();
        let path = std::path::PathBuf::from(path);
        let cli = std::thread::spawn(move || crate::run::test::file(&path, std::time::Duration::from_secs(60), move |mut request| {
            request["build"] = json!(crate::control::build());
            let (mut client, server) = UnixStream::pair().map_err(|e| e.to_string())?;
            writeln!(client, "{request}").map_err(|e| e.to_string())?;
            let tx = tx.clone();
            std::thread::spawn(move || crate::control::serve(server, tx));
            let mut line = String::new();
            BufReader::new(client).read_line(&mut line).map_err(|e| e.to_string())?;
            serde_json::from_str(&line).map_err(|e| e.to_string())
        }));
        while !cli.is_finished() {
            match rx.try_recv() {
                Ok(request) => view.update_in(cx, |this, window, cx| this.handle(request, window, cx)),
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(1)),
            }
            cx.run_until_parked();
        }
        cli.join().expect("the CLI side ran")
    }

    const FILES: &str = "window::canvas_view::ui_test::tests::ui_files_headless";

    #[cfg(unix)]
    #[test]
    fn the_ui_test_files_pass_headless() { crate::window::tests::in_test_home(FILES); }

    #[cfg(unix)]
    #[gpui::test]
    fn ui_files_headless(cx: &mut gpui::TestAppContext) {
        if !crate::window::tests::running_alone(FILES) { return; }
        // As scripts/ui-test: no gliding, which only moves as frames are shown.
        std::fs::create_dir_all(crate::mods::app_dir()).unwrap();
        std::fs::write(crate::mods::app_dir().join("config.toml"), "[app]\nlayout = \"test\"\n[canvas]\nanimate_layout = false\n").unwrap();
        let (view, cx) = crate::window::tests::open_window(cx, "unused", "", json!({"id":"root","type":"canvas"}));
        cx.run_until_parked();
        let mut files: Vec<_> = std::fs::read_dir("tests/ui").unwrap().map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "js" || e == "json")).collect();
        files.sort();
        assert!(!files.is_empty());
        let mut failed = vec![];
        for path in files {
            let started = std::time::Instant::now();
            let result = play(&view, cx, path.to_str().unwrap());
            println!("{} {:?}", path.display(), started.elapsed());
            if let Err(why) = result { failed.push(format!("{}: {why}", path.display())); }
        }
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    const REFUSED: &str = "window::canvas_view::ui_test::tests::ui_commands_outside_a_test_home";

    #[test]
    fn a_window_on_a_real_home_refuses_the_test_commands() { crate::window::tests::in_own_process(REFUSED); }

    #[gpui::test]
    fn ui_commands_outside_a_test_home(cx: &mut gpui::TestAppContext) {
        if !crate::window::tests::running_alone(REFUSED) { return; }
        let (view, cx) = crate::window::tests::open_window(cx, "unused", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            for (name, args) in [("ui.look", json!({})), ("ui.press", json!({"id":"1"}))] {
                let reply = this.run_as(name, args, false, window, cx);
                assert!(reply["error"].as_str().unwrap().contains("test home"), "{reply}");
            }
            let refused = this.control(json!({"run_check": [], "test": true}), crate::caller::Source::User(None), window, cx);
            assert!(refused["problems"][0].as_str().unwrap().contains("test home"), "{refused}");
            assert_eq!(this.control(json!({"test_home": true}), crate::caller::Source::User(None), window, cx), json!({"test_home": false}));
        });
    }
}
