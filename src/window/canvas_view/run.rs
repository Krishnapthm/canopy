//! The window's side of `canopy run` (src/run.rs, src/control.rs): the check of a whole list before
//! any step runs, the last runs, and `canvas.expect`, which waits on the changes the window already
//! reacts to. Nothing here polls: an expect has one timer, for its deadline.
use super::*;
use crate::caller::Source;
use crate::run::{self, Target};
use std::collections::VecDeque;
use std::time::Duration;

/// Runs kept in memory.
const KEPT: usize = 50;
/// The most of one text in a kept result.
const KEPT_TEXT: usize = 4096;

#[derive(Default)]
pub(in crate::window) struct Runs {
    next: u64,
    log: VecDeque<Run>,
    expects: Vec<Expect>,
    next_expect: u64,
}

struct Run {
    id: String,
    /// The terminal that made it; none for a process outside Canopy's terminals.
    owner: Option<String>,
    result: Value,
}

/// What an expect waits for.
#[derive(serde::Deserialize)]
struct Want {
    pane: String,
    loaded: Option<bool>,
    status: Option<String>,
    title: Option<String>,
    url: Option<String>,
    text: Option<String>,
    within: Option<f64>,
}

/// A page's state when it was read: it is read again only when this changes.
type PageKey = (String, String, bool);

struct Expect {
    id: u64,
    want: Want,
    reply: std::sync::mpsc::Sender<Value>,
    /// A web page's text as last read, or why it could not be.
    page: Option<(PageKey, Result<String, String>)>,
    reading: bool,
    /// The deadline passed: answer after the read under way.
    last: bool,
    _terminal: Option<Subscription>,
    _timer: Option<Task<()>>,
}

/// Adds a result to what a run already has: a script's steps arrive one at a time.
fn append(kept: &mut Value, mut more: Value) {
    if kept.is_null() {
        *kept = more;
        return;
    }
    if let (Some(rows), Some(new)) = (kept["steps"].as_array_mut(), more["steps"].as_array_mut()) { rows.append(new); }
    if more["ok"] != true {
        kept["ok"] = json!(false);
        kept["note"] = more["note"].take();
    }
}

fn cut(value: &mut Value) {
    match value {
        Value::String(s) if s.len() > KEPT_TEXT => {
            s.truncate(s.floor_char_boundary(KEPT_TEXT));
            s.push('…');
        }
        Value::Array(list) => list.iter_mut().for_each(cut),
        Value::Object(map) => map.values_mut().for_each(cut),
        _ => {}
    }
}

impl AppWindow {
    fn canvas_pane(&self, id: &str) -> Option<&canvas::Pane> {
        self.canvas_state.doc.panes.iter().find(|p| p.id == id)
    }

    /// What an id names, for the short names that run another command by their target.
    fn target_kind(&self, id: &str) -> Target {
        if self.model.space(id).is_some() { return Target::Space; }
        if self.live.contains_key(id) { return Target::Terminal; }
        match self.canvas_pane(id) {
            Some(pane) if pane.terminal().is_none() => Target::Pane(pane.kind_name().to_owned()),
            _ => Target::Other,
        }
    }

    fn pane_exists(&self, id: &str) -> bool {
        // A sub-agent's cell is drawn, not stored.
        id.starts_with("sub:") || self.live.contains_key(id) || self.canvas_pane(id).is_some() || self.model.pane_of(id).is_some() || self.model.tab_of(id).is_some()
    }

    /// What a parsed step names that is not there.
    fn step_missing(&self, step: &run::Step) -> Option<String> {
        use crate::commands::Type;
        let command = crate::commands::find(&step.command)?;
        for arg in command.args {
            let Some(value) = step.args.get(arg.name) else { continue };
            let named: Vec<&str> = match value {
                Value::Array(list) => list.iter().filter_map(Value::as_str).collect(),
                value => value.as_str().into_iter().collect(),
            };
            for id in named.into_iter().filter(|id| !id.is_empty() && run::placeholder(id).is_none()) {
                let found = match arg.ty {
                    Type::Pane | Type::List(Type::Pane) => self.pane_exists(id),
                    Type::Terminal | Type::List(Type::Terminal) => self.live.contains_key(id),
                    _ if step.command == "tab.rename" && arg.name == "id" => self.model.tab(id).is_some() || self.model.tab_of(id).is_some() || self.model.pane_of(id).is_some(),
                    _ if step.command == "space.rename" && arg.name == "id" => self.model.space(id).is_some(),
                    _ => true,
                };
                let what = match arg.ty {
                    Type::Terminal | Type::List(Type::Terminal) => "terminal",
                    Type::Pane | Type::List(Type::Pane) => "pane",
                    _ if step.command == "space.rename" => "space",
                    _ => "tab",
                };
                if !found { return Some(format!("there is no {what} {id}")); }
            }
        }
        None
    }

    /// The whole list before any of it runs: names, types, `$n`, the panes it names and the
    /// permission rules, asking nobody and telling nobody. `{problems}`, or the steps to run.
    /// `script` marks a `--js` step, which may join a run of the caller's.
    pub(in crate::window) fn run_check(&mut self, list: &Value, source: &Source, script: Option<&Value>) -> Value {
        if !self.person.run_enabled { return json!({"problems": ["canopy run is off (run.enabled = false)"]}); }
        let script: Option<run::Script> = match script.map(|s| serde_json::from_value(s.clone())).transpose() {
            Ok(script) => script,
            Err(error) => return json!({"problems": [format!("bad script request: {error}")]}),
        };
        if script.is_some() && !self.person.run_js { return json!({"problems": ["canopy run --js is off (run.js = false)"]}); }
        let joins = script.and_then(|s| s.run);
        let owned = |run: &Run, id: &str| run.id == id && run.owner.as_deref() == source.terminal();
        if let Some(id) = &joins && !self.runs.log.iter().any(|r| owned(r, id)) {
            return json!({"problems": [format!("no run {id} of yours to add to")]});
        }
        let steps = match run::parse(list, source.terminal(), &|id| self.target_kind(id)) {
            Ok(steps) => steps,
            Err(error) => return json!({"problems": [error]}),
        };
        let agent = match source {
            Source::Agent(caller) => Some(caller.as_str()),
            Source::User(_) | Source::Unknown => None,
        };
        let mut problems = vec![];
        let mut checked = vec![];
        for (i, step) in steps.into_iter().enumerate() {
            let problem = match &step {
                Err((_, error)) => Some(error.clone()),
                Ok(step) => self.step_missing(step).or_else(|| {
                    let caller = agent?;
                    let args = run::concrete(&step.args);
                    // A target an earlier step makes is checked when this one runs.
                    let waits = args.as_object().is_some_and(|a| a.len() < step.args.len()) && crate::tier::targets(&args).is_empty() && !["a", "b", "wire"].iter().any(|k| args[*k].is_string());
                    self.may_run(caller, &step.command, &args, !waits).err().map(|(error, _)| error)
                }),
            };
            let verb = match &step { Ok(step) => &step.verb, Err((verb, _)) => verb };
            if let Some(problem) = problem { problems.push(format!("step {} ({verb}): {problem}", i + 1)); }
            if let Ok(step) = step { checked.push(step); }
        }
        if !problems.is_empty() {
            // A script's refused step is still part of its run.
            if let Some(run) = joins.and_then(|id| self.runs.log.iter_mut().find(|r| owned(r, &id))) {
                let rows: Vec<Value> = problems.iter().map(|p| json!({"do": list[0]["do"], "error": p})).collect();
                append(&mut run.result, json!({"run": run.id, "ok": false, "steps": rows, "note": "finished steps stay done"}));
            }
            return json!({"problems": problems});
        }
        if let Some(id) = joins { return json!({"run": id, "timeout": self.person.run_timeout, "steps": checked}); }
        self.runs.next += 1;
        let id = format!("r{}", self.runs.next);
        if self.runs.log.len() == KEPT { self.runs.log.pop_front(); }
        self.runs.log.push_back(Run { id: id.clone(), owner: source.terminal().map(str::to_owned), result: Value::Null });
        json!({"run": id, "timeout": self.person.run_timeout, "steps": checked})
    }

    /// Keeps a finished run's result, for the one that started it.
    pub(in crate::window) fn run_record(&mut self, result: &Value, source: &Source) -> Value {
        if let Some(run) = self.runs.log.iter_mut().find(|r| result["run"] == r.id.as_str() && r.owner.as_deref() == source.terminal()) {
            let mut more = result.clone();
            cut(&mut more);
            // shortcut: a script's run keeps up to 1,000 rows of cut text; bound the whole if that shows in memory.
            append(&mut run.result, more);
        }
        json!({})
    }

    /// `canopy run --show`: the user, or the agent that made it.
    pub(in crate::window) fn run_show(&mut self, id: &str, source: &Source) -> Value {
        let found = self.runs.log.iter().find(|r| r.id == id && match source {
            Source::User(_) => true,
            Source::Agent(caller) => r.owner.as_deref() == Some(caller),
            Source::Unknown => false,
        });
        match found {
            Some(run) if run.result.is_null() => json!({"error": format!("{id} is still running")}),
            Some(run) => run.result.clone(),
            None => json!({"error": format!("no run {id} of yours: the last {KEPT} are kept while the window is open")}),
        }
    }

    /// The result of `terminal`'s latest finished run, for showing what it did (`run.activity`).
    #[allow(dead_code)]
    pub(in crate::window) fn last_run(&self, terminal: &str) -> Option<&Value> {
        self.runs.log.iter().rev().find(|r| r.owner.as_deref() == Some(terminal) && !r.result.is_null()).map(|r| &r.result)
    }

    // ---- canvas.expect ------------------------------------------------------------------

    /// Holds the reply until the pane is as described, or `within` passes.
    pub(in crate::window) fn expect(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let want: Want = match serde_json::from_value(a.clone()) { Ok(want) => want, Err(e) => return self.fail(format!("canvas.expect: {e}")) };
        let pane = self.canvas_pane(&want.pane);
        if pane.is_none() && !self.live.contains_key(&want.pane) { return self.fail(format!("no pane {}", want.pane)); }
        let kind = pane.map_or("terminal", canvas::Pane::kind_name);
        if want.text.is_some() && matches!(kind, "image" | "pdf" | "sim" | "visual") {
            return self.fail(format!("canvas.expect: text is not read from a {kind} pane"));
        }
        let within = want.within.unwrap_or(10.);
        if !(0.0..=120.0).contains(&within) { return self.fail("canvas.expect: within is in 0..120 seconds"); }
        // The terminal draws itself: its output does not redraw the window, so watch its view.
        let terminal = want.text.is_some().then(|| self.terminal_views(cx).into_iter().find(|(address, _)| *address == want.pane)).flatten()
            .map(|(_, view)| cx.observe_in(&view, window, |this, _, window, cx| this.check_expects(window, cx)));
        let Some(reply) = self.held_reply.take() else { return self.fail("canvas.expect answers a command line request") };
        self.runs.next_expect += 1;
        let id = self.runs.next_expect;
        let timer = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs_f64(within)).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(expect) = this.runs.expects.iter_mut().find(|e| e.id == id) {
                    expect.last = true;
                    // A page can change without a sign: read it once more before giving up.
                    expect.page = None;
                }
                this.check_expects(window, cx);
            });
        });
        self.runs.expects.push(Expect { id, want, reply, page: None, reading: false, last: false, _terminal: terminal, _timer: Some(timer) });
        self.check_expects(window, cx);
    }

    /// Answers every expect that came true or ran out of time. Cheap when none waits.
    pub(in crate::window) fn check_expects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.runs.expects.is_empty() { return; }
        for mut expect in std::mem::take(&mut self.runs.expects) {
            self.read_page(&mut expect, window, cx);
            let unmet = self.unmet(&expect, cx);
            if unmet.is_empty() {
                let _ = expect.reply.send(json!({"pane": expect.want.pane}));
            } else if expect.last && !expect.reading {
                let within = expect.want.within.unwrap_or(10.);
                let _ = expect.reply.send(json!({"error": format!("{} was not as expected within {within} s: {}", expect.want.pane, unmet.join("; "))}));
            } else {
                self.runs.expects.push(expect);
            }
        }
    }

    /// A web page's text and load result come from the page itself: asks again when it changed.
    fn read_page(&mut self, expect: &mut Expect, window: &mut Window, cx: &mut Context<Self>) {
        let want = &expect.want;
        if expect.reading || (want.text.is_none() && want.loaded.is_none()) { return; }
        let id = want.pane.clone();
        let Some(pane) = self.canvas_pane(&id).filter(|p| p.is_browser()) else { return };
        let title = match &pane.kind { canvas::Kind::Browser { page, .. } => page.title.clone(), _ => return };
        let key = (pane.url().unwrap_or_default().to_owned(), title, self.page_loading(&id));
        if expect.page.as_ref().is_some_and(|(read, _)| *read == key) { return; }
        let (tx, rx) = std::sync::mpsc::channel();
        let held = self.held_reply.replace(tx);
        let asked = self.browser_reply(&id, None, window, cx);
        self.held_reply = held;
        if let Err(error) = asked {
            expect.page = Some((key, Err(error)));
            return;
        }
        expect.reading = true;
        // Blocks a background thread until the page answers, which its load limit bounds.
        let answer = cx.background_executor().spawn(async move { rx.recv().unwrap_or_else(|_| json!({"error": "the pane closed"})) });
        let id = expect.id;
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(expect) = this.runs.expects.iter_mut().find(|e| e.id == id) else { return };
                expect.reading = false;
                let text = match answer["error"].as_str() { Some(e) => Err(e.to_owned()), None => Ok(answer["text"].as_str().unwrap_or_default().to_owned()) };
                expect.page = Some((key, text));
                this.check_expects(window, cx);
            });
        }).detach();
    }

    /// The facts that do not hold yet, each with what is there instead.
    fn unmet(&self, expect: &Expect, cx: &App) -> Vec<String> {
        let want = &expect.want;
        let id = want.pane.as_str();
        let pane = self.canvas_pane(id);
        let browser = pane.is_some_and(canvas::Pane::is_browser);
        let mut out = vec![];
        if let Some(loaded) = want.loaded {
            let seen = if browser {
                !self.page_loading(id) && matches!(&expect.page, Some((_, Ok(_))))
            } else {
                !self.sim_loading(id)
            };
            if seen != loaded {
                let why = match &expect.page { Some((_, Err(e))) => format!(" ({e})"), _ => String::new() };
                out.push(format!("expected loaded {loaded}, seen {seen}{why}"));
            }
        }
        if let Some(status) = &want.status {
            let seen = self.model.status(id);
            if seen != Some(status.as_str()) { out.push(format!("expected status {status:?}, seen {:?}", seen.unwrap_or("none"))); }
        }
        let mut contains = |what: &str, wanted: &str, seen: &str| {
            if !seen.contains(wanted) {
                let tail: String = { let all: Vec<char> = seen.trim_end().chars().collect(); all[all.len().saturating_sub(120)..].iter().collect() };
                out.push(format!("expected {what} containing {wanted:?}, seen {tail:?}"));
            }
        };
        if let Some(title) = &want.title {
            let seen = match pane { Some(p) if p.terminal().is_none() => super::orchestrator::pane_title(p), _ => self.terminal_name(id) };
            contains("title", title, &seen);
        }
        if let Some(url) = &want.url {
            contains("url", url, pane.and_then(canvas::Pane::url).unwrap_or_default());
        }
        if let Some(text) = &want.text {
            let seen = match pane.map(|p| &p.kind) {
                Some(canvas::Kind::Mod { props, .. }) => props["text"].as_str().unwrap_or_default().to_owned(),
                Some(canvas::Kind::File { path, .. }) => canvas::read_preview(std::path::Path::new(path)).unwrap_or_default(),
                Some(canvas::Kind::Browser { .. }) => match &expect.page { Some((_, Ok(text))) => text.clone(), _ => String::new() },
                _ => self.terminal_views(cx).into_iter().find(|(address, _)| address == id).map(|(_, view)| view.read(cx).screen_text()).unwrap_or_default(),
            };
            contains("text", text, &seen);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::{AppWindow, Source, Value, Duration, json};
    use gpui::{Context, Window};
    use crate::window::tests::{in_own_process, running_alone};
    use super::super::input_tests::panes;
    use gpui::TestAppContext;

    const TEST: &str = "window::canvas_view::run::tests::run_and_expect_headless";

    #[test]
    fn a_run_is_checked_and_an_expect_waits() { in_own_process(TEST); }

    #[gpui::test]
    fn run_and_expect_headless(cx: &mut TestAppContext) {
        if !running_alone(TEST) { return; }
        let (view, cx) = panes(cx);
        let ask = |this: &mut AppWindow, args: Value, window: &mut Window, cx: &mut Context<AppWindow>| {
            let (tx, rx) = std::sync::mpsc::channel();
            this.held_reply = Some(tx);
            this.expect(&args, window, cx);
            // Answered at once without a held reply: what `fail` left.
            if let Some(tx) = this.held_reply.take() { let _ = tx.send(this.reply.take().unwrap()); }
            rx
        };
        let (later, never) = view.update_in(cx, |this, window, cx| {
            for t in ["t1", "t2"] { this.live.insert(t.into(), json!({"state":"live","program":{"agent":true,"key":"claude"},"labels":{}})); }
            this.canvas_state.doc.panes.push(serde_json::from_value(json!({"id":"n1","kind":"mod:note","props":{"text":"hello"},"rect":[0,0,200,100],"z":2})).unwrap());
            let agent = Source::Agent("t1".into());

            // A bad last step: every problem is told, and there is no run.
            let toasts = this.overlays.len();
            let checked = this.run_check(&json!([
                {"do":"read","pane":"n1"},
                {"do":"send","terminal":"t2","text":"hi"},
                {"do":"close","pane":"gone"},
            ]), &agent, None);
            let problems: Vec<&str> = checked["problems"].as_array().unwrap().iter().map(|p| p.as_str().unwrap()).collect();
            assert_eq!(problems.len(), 2, "{problems:?}");
            assert!(problems[0].starts_with("step 2 (send): agent.send: t1 may not send t2"), "{problems:?}");
            assert_eq!(problems[1], "step 3 (close): there is no pane gone");
            assert_eq!((this.overlays.len(), this.runs.log.len()), (toasts, 0), "nothing told, nothing kept");
            // The same message outside a list is refused by the gate.
            let refused = this.control(json!({"do":"agent.send","args":{"terminal":"t2","text":"hi"}}), agent.clone(), window, cx);
            assert!(refused["error"].as_str().unwrap().contains("Ask the user to wire"), "{refused}");

            // A good list: the run is the caller's, and `$n` steps wait for theirs.
            let plan = this.run_check(&json!([{"do":"open","kind":"terminal"},{"do":"send","terminal":"$1","text":"ls"}]), &agent, None);
            assert_eq!(plan["run"], "r1", "{plan}");
            assert_eq!(plan["steps"][0]["command"], "tab.new");
            assert_eq!(this.run_show("r1", &agent)["error"], "r1 is still running");
            this.run_record(&json!({"run":"r1","ok":true}), &Source::Agent("t2".into()));
            assert_eq!(this.run_show("r1", &agent)["error"], "r1 is still running", "another agent cannot write it");
            this.run_record(&json!({"run":"r1","ok":true,"steps":[]}), &agent);
            assert_eq!(this.run_show("r1", &agent)["ok"], true);
            assert_eq!(this.last_run("t1").unwrap()["run"], "r1");
            assert!(this.run_show("r1", &Source::Agent("t2".into()))["error"].is_string());
            assert_eq!(this.run_show("r1", &Source::User(None))["ok"], true);
            // A script's steps join its run; nobody else's.
            let step = json!([{"do":"list"}]);
            let script = json!({"run": "r1", "left_ms": 1000});
            assert_eq!(this.run_check(&step, &agent, Some(&script))["run"], "r1");
            this.run_record(&json!({"run":"r1","ok":true,"steps":[{"do":"list"}]}), &agent);
            let other = this.run_check(&step, &Source::Agent("t2".into()), Some(&script));
            assert_eq!(other["problems"][0], "no run r1 of yours to add to");
            this.run_check(&json!([{"do":"close","pane":"gone"}]), &agent, Some(&script));
            let kept = this.run_show("r1", &agent);
            assert_eq!(kept["ok"], false, "{kept}");
            assert!(kept["steps"][1]["error"].as_str().unwrap().contains("no pane gone"), "{kept}");
            this.person.run_js = false;
            assert!(this.run_check(&step, &agent, Some(&script))["problems"][0].as_str().unwrap().contains("run.js"));
            this.person.run_js = true;
            this.person.run_enabled = false;
            assert!(this.run_check(&json!([]), &agent, None)["problems"][0].as_str().unwrap().contains("run.enabled"));
            this.person.run_enabled = true;

            // True at once.
            assert_eq!(ask(this, json!({"pane":"n1","text":"hell"}), window, cx).try_recv().unwrap(), json!({"pane":"n1"}));
            assert!(ask(this, json!({"pane":"nope"}), window, cx).try_recv().unwrap()["error"].is_string());
            (ask(this, json!({"pane":"n1","text":"bye"}), window, cx), ask(this, json!({"pane":"n1","title":"zzz","within":2}), window, cx))
        });
        assert!(later.try_recv().is_err() && never.try_recv().is_err());
        // True later, on the change itself.
        view.update_in(cx, |this, window, cx| { this.run_as("canvas.pane_set", json!({"pane":"n1","props":{"text":"hello, bye"}}), true, window, cx); });
        cx.run_until_parked();
        assert_eq!(later.try_recv().unwrap(), json!({"pane":"n1"}));
        // Never: says what was expected and seen.
        cx.executor().advance_clock(Duration::from_secs(3));
        cx.run_until_parked();
        let error = never.try_recv().unwrap()["error"].as_str().unwrap().to_owned();
        assert!(error.contains("within 2 s") && error.contains("expected title containing \"zzz\""), "{error}");
        view.read_with(cx, |this, _| assert!(this.runs.expects.is_empty()));
    }
}
