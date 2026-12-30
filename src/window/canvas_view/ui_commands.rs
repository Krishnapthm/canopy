//! Commands for what a click or drag does. The handler runs the command, or for a drag calls the
//! same function the command does, so both take one path. See docs/canopy/ui-actions.md.
use super::*;
use super::file_column::Segment;

/// The commands [`AppWindow::ui_command`] answers.
pub(in crate::window) const NAMES: &[&str] = &[
    "canvas.select", "canvas.pane_move", "canvas.space_move", "canvas.pane_resize", "canvas.pane_go",
    "canvas.visual_live", "canvas.browser_wake", "canvas.sim_point", "canvas.annotate_delete",
    "canvas.comments_send_all", "canvas.pane_comment_edit", "canvas.pane_comment_delete",
    "changes.reveal", "chat.draft", "pane.move", "panel.move_tab", "panel.resize", "panel.spaces",
    "panel.segment", "window.fullscreen",
];

/// A column beside the canvas that can be dragged wider.
#[derive(Clone, Copy)]
pub(super) enum Column { Files, Chat }

impl AppWindow {
    pub(in crate::window) fn ui_command(&mut self, name: &str, a: &Value, person: bool, window: &mut Window, cx: &mut Context<Self>) {
        // The gate refuses agents first; a script with no terminal comes this far.
        if !person && crate::commands::find(name).is_some_and(|c| c.authority == crate::tier::Authority::User) {
            return self.fail(format!("{name}: only the user can run this"));
        }
        let result = self.ui_action(name, a, person, window, cx);
        // Something called on the way may already have said why it failed.
        if self.reply.is_none() { self.answer(result.map(|()| json!({}))); }
    }

    fn ui_action(&mut self, name: &str, a: &Value, person: bool, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let text = |key: &str| a[key].as_str().unwrap_or_default().to_owned();
        let number = |key: &str| a[key].as_f64().map(|n| n as f32).filter(|n| n.is_finite()).ok_or_else(|| format!("{name}: {key} must be a number"));
        let pane = |this: &Self| {
            let id = text("pane");
            this.canvas_state.doc.panes.iter().any(|p| p.id == id).then_some(id.clone()).ok_or_else(|| format!("no pane {id}"))
        };
        match name {
            "canvas.select" => {
                let ids: Vec<String> = a["panes"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
                if let Some(missing) = ids.iter().find(|id| !self.canvas_state.doc.panes.iter().any(|p| &p.id == *id)) {
                    return Err(format!("no pane {missing}"));
                }
                if !self.canvas_state.mode { self.leave_entered(window, cx); }
                self.canvas_state.mode = true;
                self.canvas_state.selected = ids;
                self.canvas_state.wire.selected = None;
                self.focus.focus(window, cx);
                self.tile_canvas(false, window, cx);
            }
            "canvas.pane_move" | "canvas.pane_resize" => {
                let id = pane(self)?;
                let resize = name == "canvas.pane_resize";
                let [x, y, w, h] = self.canvas_state.doc.panes.iter().find(|p| p.id == id).map(|p| p.pinned.unwrap_or(p.rect.array())).unwrap_or_default();
                let (keys, from) = if resize { (["width", "height"], [w, h]) } else { (["x", "y"], [x, y]) };
                let by = [number(keys[0])? - from[0], number(keys[1])? - from[1]];
                if self.canvas_state.locked() { return Err("the canvas is locked in tile view".into()); }
                // A fitted pane's size is borrowed; a move or resize of it is dropped.
                if self.fitted() == Some(id.as_str()) { return Err(format!("{id} is fitted to the view: canvas.fit first")); }
                self.end_canvas_drag(cx);
                self.begin_layout();
                let intent = if resize {
                    canophy::Intent::Resize { id: id.clone(), zone: (1, 1), world: by, screen: by }
                } else {
                    // Law 14: a grid moves whole.
                    let ids = self.canvas_state.doc.with_grids(vec![id.clone()]);
                    canophy::Intent::Move { ids, world: by, screen: by }
                };
                self.canvas_state.step(intent);
                self.solve_layout(Some(&id), None, cx);
                self.canvas_state.end_drag();
                self.canvas_changed(cx);
            }
            "canvas.space_move" => {
                let id = text("space");
                let to = [number("x")?, number("y")?];
                if !self.canvas_state.doc.spaces.iter().any(|s| s.space == id) { return Err(format!("no space {id}")); }
                if self.canvas_state.locked() { return Err("the canvas is locked in tile view".into()); }
                self.end_canvas_drag(cx);
                self.begin_layout();
                if let Some(card) = self.canvas_state.doc.spaces.iter_mut().find(|s| s.space == id) {
                    [card.rect[0], card.rect[1]] = to;
                }
                self.solve_layout(None, Some(&id), cx);
                self.canvas_state.end_drag();
                self.canvas_changed(cx);
            }
            "canvas.pane_go" => { let id = pane(self)?; self.pick_pane(&id, window, cx); }
            "canvas.visual_live" => { let id = pane(self)?; self.go_live(&id, window, cx); }
            "canvas.browser_wake" => {
                let id = pane(self)?;
                // For the user the page is also entered, as a click on its still does.
                if person { self.wake_browser(&id, window, cx); } else { self.wake_browser_result(&id, window, cx)?; }
            }
            "canvas.sim_point" => {
                let id = pane(self)?;
                self.point_sim(&id, Some(crate::sim::Target::parse(&text("udid"))), window, cx)?;
            }
            "canvas.annotate_delete" => {
                let index = a["index"].as_u64().ok_or("index must be a whole number")? as usize;
                #[cfg(target_os = "macos")]
                self.delete_annotation_comment(&text("pane"), index)?;
                #[cfg(not(target_os = "macos"))]
                return Err(format!("comment {index}: annotating a page needs macOS"));
            }
            "canvas.comments_send_all" => {
                let mut targets: Vec<crate::comments::Target> = vec![];
                for (target, _) in self.space_comments() {
                    if !targets.contains(target) { targets.push(target.clone()); }
                }
                if targets.is_empty() { return Err("there are no comments to send".into()); }
                let to = a["to"].as_str().map(str::to_owned).or_else(|| self.send_all_recipient(&targets));
                if to.is_none() && !self.ranked_agents(None, None).is_empty() { return Err("name the agent to send to (to)".into()); }
                self.send_all_comments(targets, to, window, cx);
            }
            "canvas.pane_comment_edit" | "canvas.pane_comment_delete" => {
                let target: crate::comments::Target = serde_json::from_value(a["target"].clone()).map_err(|e| format!("invalid comment target: {e}"))?;
                let id: crate::comments::CommentId = serde_json::from_value(a["id"].clone()).map_err(|e| format!("invalid comment id: {e}"))?;
                self.load_comment_set(target.clone(), window, cx)?;
                let stored = self.canvas_state.comment_sets.get(&target).and_then(|set| set.comments.iter().find(|c| c.id == id)).map(|c| c.text.clone());
                let draft = self.canvas_state.comment_drafts.get(&target).is_some_and(|(draft, _)| *draft == id);
                if stored.is_none() && !draft { return Err("there is no such comment".into()); }
                if name == "canvas.pane_comment_delete" {
                    self.delete_comment(&target, &id, cx);
                } else {
                    let new = text("text");
                    if new.trim().is_empty() { return Err("Enter some text first".into()); }
                    let input = self.ensure_comment_input(target.clone(), id.clone(), &stored.unwrap_or_default(), window, cx);
                    if input.read(cx).value() != new.as_str() { input.update(cx, |input, cx| input.set_value(new, window, cx)); }
                    self.save_comment_edit(&target, &id, window, cx);
                }
            }
            "changes.reveal" => {
                let path = text("path");
                let read = self.column_changes(cx).ok_or("the changes are not read yet: open the Changes segment")??;
                if !read.files.iter().any(|f| f.path == path) { return Err(format!("{path} has no uncommitted change")); }
                self.open_change(path.clone(), format!("{}/{path}", read.root), window, cx);
            }
            "chat.draft" => self.ask_orchestrator(&text("text"), window, cx),
            "pane.move" => {
                let edge = serde_json::from_value::<Option<crate::layout::Edge>>(a["edge"].clone()).map_err(|e| format!("invalid edge: {e}"))?;
                if !self.model.move_pane(&text("pane"), &text("target"), edge) {
                    return Err("pane.move needs two different panes of one tab".into());
                }
                self.sync(window, cx);
            }
            "panel.move_tab" => {
                // Tab numbers as in canvas.tab: 1 is the canvas, then a page expanded from it.
                let fixed = 1 + u64::from(self.canvas_state.browser_tab.is_some());
                let count = self.canvas_state.panel_tabs().count() as u64;
                let at = |key: &str| a[key].as_u64().and_then(|n| n.checked_sub(fixed + 1)).filter(|n| *n < count)
                    .map(|n| n as usize).ok_or_else(|| format!("{key} is not a tab that moves"));
                let (from, to) = (at("from")?, at("to")?);
                self.move_panel_tab(from, to, cx);
            }
            "panel.resize" => {
                let column = if text("side") == "files" { Column::Files } else { Column::Chat };
                self.resize_column(column, number("px")?, window, cx);
            }
            "panel.spaces" => {
                let open = &mut self.canvas_state.doc.panel.strip_open;
                *open = a["open"].as_bool().unwrap_or(!*open);
                self.canvas_changed(cx);
            }
            "panel.segment" => Segment::parse(Some(&a["name"])).show(),
            "window.fullscreen" => {
                if a["on"].as_bool().is_none_or(|on| on != window.is_fullscreen()) { window.toggle_fullscreen(); }
            }
            _ => return Err(format!("unknown command {name:?}")),
        }
        cx.notify();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{AppWindow, Value, json};
    use crate::caller::Source;
    use crate::settings::RunActivity;
    use crate::window::tests::{in_own_process, running_alone};
    use super::super::input_tests::panes;
    use gpui::{Context, TestAppContext, Window};

    const TEST: &str = "window::canvas_view::ui_commands::tests::agent_commands_headless";

    #[test]
    fn an_agent_moves_only_its_own_pane_and_its_run_shows() { in_own_process(TEST); }

    #[gpui::test]
    fn agent_commands_headless(cx: &mut TestAppContext) {
        if !running_alone(TEST) { return; }
        let (view, cx) = panes(cx);
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes.retain(|p| p.id == "t1");
            this.canvas_state.doc.panes.push(serde_json::from_value(json!({"id":"t2","kind":"terminal","props":{"size":[400,250]},"rect":[600,120,400,250],"z":0})).unwrap());
            for t in ["t1", "t2"] { this.live.insert(t.into(), json!({"state":"live","program":{"agent":true,"key":"claude"},"labels":{}})); }
            let agent = Source::Agent("t1".into());
            let ask = |this: &mut AppWindow, name: &str, args: Value, source: &Source, window: &mut Window, cx: &mut Context<AppWindow>| {
                this.control(json!({"do":name,"args":args}), source.clone(), window, cx)
            };
            let rect = |this: &AppWindow, id: &str| this.canvas_state.doc.panes.iter().find(|p| p.id == id).unwrap().rect.array();

            for (name, args) in [("canvas.pane_move", json!({"x":100,"y":600})), ("canvas.pane_resize", json!({"width":500,"height":300}))] {
                let mut own = args.clone();
                own["pane"] = json!("t1");
                assert!(ask(this, name, own, &agent, window, cx).get("error").is_none(), "{name}");
                let mut other = args;
                other["pane"] = json!("t2");
                let before = rect(this, "t2");
                assert!(ask(this, name, other, &agent, window, cx)["error"].as_str().unwrap().contains("t1 may not"), "{name}");
                assert_eq!(rect(this, "t2"), before);
            }
            assert_eq!(rect(this, "t1"), [100., 600., 500., 300.]);
            let refused = ask(this, "canvas.pane_comment_delete", json!({"target":{"kind":"file","value":"/a"},"id":"c1"}), &agent, window, cx);
            assert!(refused["error"].as_str().unwrap().contains("only the"), "{refused}");
            assert!(ask(this, "canvas.select", json!({"panes":["t1","t2"]}), &Source::User(None), window, cx).get("error").is_none());
            assert_eq!(this.canvas_state.selected, ["t1", "t2"]);

            // The pill, and nothing at all when off.
            let done = json!({"run":"r1","ok":false,"steps":[{"do":"read","error":"gone"}]});
            this.run_activity("t1", Some(&done), window, cx);
            assert_eq!(this.activity_pill("t1"), Some(("stopped at step 1", true)));
            this.run_activity("t1", None, window, cx);
            assert_eq!(this.activity_pill("t1"), None, "the next run takes it away");
            this.person.run_activity = RunActivity::Off;
            let toasts = this.overlays.len();
            this.run_activity("t1", Some(&done), window, cx);
            assert_eq!((this.activity_pill("t1"), this.overlays.len()), (None, toasts));
        });
    }
}
