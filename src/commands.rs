// Modified for Canopy.
//! Every command the app runs, defined once. Keys, menus, mods and
//! `canopy do` all run these; key checks, `canopy commands` and the docs come
//! from this list. Mods' own commands are `<mod>.<command>`.

use crate::tier::{Authority, Effect};
use Authority::{Anyone, Orchestrator, Peer, Spawner, User};
use Effect::{Changes, Creates, Destroys, Harmless};
use serde_json::{Value, json};

pub struct Arg {
    pub name: &'static str,
    pub required: bool,
    pub ty: Type,
}

/// What an argument's value may be. JSON null is never checked: it means the argument is omitted.
/// `act` in src/orchestrator/act.rs types its fields with this too.
#[derive(Clone, Copy, Debug)]
pub enum Type {
    Text,
    /// Text that may be blank, even where the argument is required.
    Name,
    /// A pane id (a terminal's address is its pane's id).
    Pane,
    /// A terminal address.
    Terminal,
    Space,
    /// The id of anything else: a tab, layout node, comment, question, device.
    Id,
    Path,
    Url,
    /// An integer.
    Whole,
    Number,
    Flag,
    List(&'static Type),
    /// `[x, y]` in canvas coordinates.
    Point,
    OneOf(&'static [&'static str]),
    Object,
    /// Text or an integer: a visual's version.
    TextOrWhole,
    /// Text or an object: a panel tab, a plan review's answer.
    TextOrObject,
    Any,
}

impl Type {
    pub fn accepts(self, v: &Value) -> bool {
        match self {
            Self::Text | Self::Name | Self::Pane | Self::Terminal | Self::Space | Self::Id | Self::Path | Self::Url => v.is_string(),
            Self::Whole => v.is_i64() || v.is_u64(),
            Self::Number => v.is_number(),
            Self::Flag => v.is_boolean(),
            Self::List(of) => v.as_array().is_some_and(|a| a.iter().all(|v| of.accepts(v))),
            Self::Point => v.as_array().is_some_and(|a| a.len() == 2 && a.iter().all(Value::is_number)),
            Self::OneOf(words) => v.as_str().is_some_and(|s| words.contains(&s)),
            Self::Object => v.is_object(),
            Self::TextOrWhole => v.is_string() || v.is_i64() || v.is_u64(),
            Self::TextOrObject => v.is_string() || v.is_object(),
            Self::Any => true,
        }
    }

    /// Any string is one of these, so the CLI never reads it as JSON.
    pub fn is_string(self) -> bool {
        matches!(self, Self::Text | Self::Name | Self::Pane | Self::Terminal | Self::Space | Self::Id | Self::Path | Self::Url | Self::OneOf(_))
    }

    /// What a refused value should have been.
    fn expected(self) -> String {
        match self {
            Self::Text | Self::Name | Self::Pane | Self::Terminal | Self::Space | Self::Id | Self::Path | Self::Url => "a string".into(),
            Self::Whole => "a whole number".into(),
            Self::Number => "a number".into(),
            Self::Flag => "true or false".into(),
            Self::List(Self::List(_)) => "a list of lists of strings".into(),
            Self::List(_) => "a list of strings".into(),
            Self::Point => "a point [x, y]".into(),
            Self::OneOf(words) => format!("one of {}", words.join(", ")),
            Self::Object => "an object".into(),
            Self::TextOrWhole => "a string or a whole number".into(),
            Self::TextOrObject => "a string or an object".into(),
            Self::Any => "a value".into(),
        }
    }

    /// The type as `canopy commands` prints it.
    pub(crate) fn label(self) -> String {
        match self {
            Self::Text => "text".into(),
            Self::Name => "name".into(),
            Self::Pane => "pane".into(),
            Self::Terminal => "terminal".into(),
            Self::Space => "space".into(),
            Self::Id => "id".into(),
            Self::Path => "path".into(),
            Self::Url => "url".into(),
            Self::Whole => "whole".into(),
            Self::Number => "number".into(),
            Self::Flag => "flag".into(),
            Self::List(of) => format!("list of {}", of.label()),
            Self::Point => "point".into(),
            Self::OneOf(words) => words.join("|"),
            Self::Object => "object".into(),
            Self::TextOrWhole => "text or whole".into(),
            Self::TextOrObject => "text or object".into(),
            Self::Any => "any".into(),
        }
    }
}

pub struct Command {
    pub name: &'static str,
    pub args: &'static [Arg],
    pub about: &'static str,
    /// The least an agent caller must be to run it on its target (see src/tier.rs).
    pub authority: Authority,
    /// What it does to the world, for `agents.confirm` and `orchestrator.confirm`.
    pub effect: Effect,
}

pub(crate) const fn req(name: &'static str, ty: Type) -> Arg {
    Arg { name, required: true, ty }
}

pub(crate) const fn opt(name: &'static str, ty: Type) -> Arg {
    Arg { name, required: false, ty }
}

/// One command. Who may run it and what it does have no default: src/tier.rs decides from them
/// whether an agent's request runs, asks the user or is refused.
const fn cmd(name: &'static str, authority: Authority, effect: Effect, args: &'static [Arg], about: &'static str) -> Command {
    Command { name, args, about, authority, effect }
}

use Type::{Any, Flag, Id, List, Name, Number, Object, OneOf, Pane, Path, Point, Space, Terminal, Text, TextOrObject, TextOrWhole, Url, Whole};

/// `left`, `right`, `up` or `down`.
const DIRECTIONS: Type = OneOf(&["left", "right", "up", "down"]);
/// The list `argv`: a program and its arguments.
const ARGV: Type = List(&Text);

pub const COMMANDS: &[Command] = &[
    cmd("ui.look", User, Harmless, &[opt("role", Text), opt("label", Text)], "For tests, in a window on a test home only: the accessibility tree as nodes [{id, role, label, value, bounds, focused, disabled, selected}], optionally those of one role and label. Only the user can run it."),
    cmd("ui.press", User, Changes, &[opt("id", Id), opt("role", Text), opt("label", Text)], "For tests, in a window on a test home only: press the control with this id, or the one with this role and label. Only the user can run it."),
    cmd("canvas.zoom_in", Anyone, Harmless, &[], "Zoom the canvas in one step."),
    cmd("canvas.zoom_out", Anyone, Harmless, &[], "Zoom the canvas out one step."),
    cmd("canvas.zoom_reset", Anyone, Harmless, &[], "Reset canvas zoom."),
    cmd("canvas.arrange", Anyone, Changes, &[opt("layout", OneOf(&["tidy", "row", "column", "wires"])), opt("picker", Flag), opt("space", Space)], "Arrange selected cells or the current space: tidy, row, column or wires. Omit layout to repeat the last; picker opens the layout menu."),
    cmd("canvas.undo", Anyone, Changes, &[], "Restore geometry before the last canvas move, resize or arrange."),
    cmd("canvas.tile", Anyone, Changes, &[], "Toggle tile view. Fit the panes on the canvas (two or more selected ones, else all but pinned and popped out ones) into one grid and lock the camera and their places, or open the kept grid a selected pane is in. Drag a divider to resize its split. Toggle again to ungroup: the panes stay where the grid was, side by side at their own sizes. canvas.fit_all zooms out and keeps the grid on the canvas."),
    cmd("canvas.ungroup", Anyone, Changes, &[opt("pane", Pane)], "Take apart the grid the named or last selected pane is in, open or kept on the canvas. Its panes stay where the grid was, side by side at their own sizes."),
    cmd("canvas.fit", Anyone, Harmless, &[], "Fit the selection, else everything in the current space or Home; repeat to restore the previous camera."),
    cmd("canvas.mode", Anyone, Harmless, &[], "Leave the entered pane and give the canvas the keyboard: its keys come first and unbound plain keys are swallowed until a pane is entered."),
    cmd("canvas.leave", Anyone, Harmless, &[], "Cancel a keyboard connection, or leave canvas mode with selection unchanged."),
    cmd("canvas.enter", Anyone, Harmless, &[opt("pane", Pane)], "Complete a keyboard connection, or expand a cell (pane, else the selected one) and leave canvas mode."),
    cmd("canvas.switch", User, Harmless, &[req("direction", OneOf(&["next", "prev"]))], "Open the pane switcher, or move it to the next or prev pane. Letting go of the key's modifier picks and Escape leaves things as they were. Only a person can run it."),
    cmd("canvas.go", Anyone, Harmless, &[req("direction", DIRECTIONS)], "Select the nearest shown cell left, right, up or down without expanding it."),
    cmd("canvas.space", Anyone, Harmless, &[req("direction", Text)], "Go into the next or prev space, space N (1-based, in the spaces strip's order) or a space id, or the recent / oldest one entered; its cells fill the canvas."),
    cmd("canvas.tab", Anyone, Harmless, &[req("index", Whole)], "Show tab N of the tab row above the canvas (1-based). 1 is the canvas."),
    cmd("canvas.home", Anyone, Harmless, &[], "Leave the space for Home: space cards and cells outside any space."),
    cmd("canvas.select_all", Anyone, Harmless, &[], "Select every terminal and agent cell in the current place; only with canvas focus, so an entered terminal keeps its own select-all."),
    cmd("canvas.fit_all", Anyone, Harmless, &[], "Fit everything in the current place, whatever is selected; repeat to restore the previous camera."),
    cmd("canvas.connect", Anyone, Changes, &[], "Start a keyboard connection from the selected cell; move to the other cell and press Enter."),
    cmd("canvas.nudge", Anyone, Changes, &[req("direction", DIRECTIONS)], "Move the selected cell left, right, up or down by one canvas gap, with one undo step."),
    cmd("canvas.new", Anyone, Creates, &[opt("like", Flag)], "Create a terminal beside the selected cell, in its space. With like: true, start what the selected cell runs (an agent or other startable program), else a plain terminal."),
    cmd("canvas.agents", Anyone, Harmless, &[], "Open the installed agent list beside the selected cell."),
    cmd("canvas.resume", User, Changes, &[req("pane", Pane)], "Resume the saved agent session in its terminal pane. Only the person can run it."),
    cmd("canvas.close_focused", User, Destroys, &[], "Close the tab in front, or on the canvas the one selected pane. A web page expanded from the canvas goes back to it; with several or no panes selected, nothing closes. Only the user can run it."),
    cmd("canvas.close", Peer, Destroys, &[opt("terminal", Terminal), opt("terminals", List(&Terminal)), opt("confirmed", OneOf(&["agent", "terminal"])), opt("dont_ask", Flag), opt("pane", Pane), opt("panes", List(&Pane)), opt("wired", OneOf(&["cut", "all", "confirmed"]))], "Close panes and terminals. It takes every selected pane (else the focused one) behind one dialog listing them, the named terminal, or one file or mod pane by id (pane; a mod pane holding text refuses); terminals and panes are the confirmed lists, closed without asking (an agent's list that names a mod pane holding text is refused whole). Terminals with wired panes always ask first: helpers that end with them, and panes joined by drawn wires. Dialogs pass wired as cut (close only these, cutting drawn wires), all (ask the last time) or confirmed (close every listed terminal and pane), confirmed as agent or terminal, and dont_ask disables future plain-terminal prompts."),
    cmd("canvas.note_new", Anyone, Creates, &[opt("point", Point)], "Open a sticky note on the canvas. The optional point is in world coordinates."),
    cmd("canvas.pane_new", Anyone, Creates, &[req("kind", Text), opt("path", Path), opt("url", Url), opt("udid", Id), opt("wire", Terminal), opt("point", Point), opt("place", OneOf(&["panel", "canvas", "pinned"])), opt("space", Space), opt("pinned", Flag), opt("opener", Terminal), opt("reuse", Flag), opt("device", Text)], "Open a file, browser, sim (on a Mac with Xcode), phone (a Simulator pane showing the QR code that pairs an Android phone; only the user can scan it), plan preview, chat (the orchestrator, one per window: it opens as its own surface at the window's edge, not as a pane, so place and wire do not apply and the reply names no pane), or mod:<name> pane. Files and plans require path. A plan opens rendered beside its session in one grid, or as a tab when agents.plan_view is tab or its session is not on the canvas. space names the space it opens in, by default the one on screen. A browser accepts an HTTP(S) address, an absolute local path or a file URL, and opens New tab when url is omitted. A sim opens udid (a simulator or \"booted\") or lists devices to pick; with udid, url (http(s) or an app link) opens on it once booted, and the reply waits for the device: name, runtime, state and url, or a screenshot path when no url was opened (read the pane to see the page). place is \"panel\" (a tab in the Files panel, the default for browsers, sims and dockable mod panes such as mod:changes), \"canvas\" (at point; without one, where canvas.new_pane_at says) or \"pinned\" (the top right of the screen; pinned: true is the same). Pass wire to place it beside a terminal and wire it in that terminal's space. A control-socket request with reuse: true can use an existing browser or simulator wired to that terminal and replies with reused: true. device (a helper's name) marks a pane opened for `canopy spawn --device`: it is held for that helper until its terminal shows up (or the lease times out), with reuse it takes only a wired pane nobody holds, and a new simulator is refused while free memory is low. A file path already open moves its pane. The reply includes pane, kind, wired and the pane's path or url when applicable; for a browser with a url it waits until the page has loaded and adds title. `canopy pane new` puts browsers and sims on the canvas unless place says otherwise."),
    cmd("canvas.pane_comment_add", Anyone, Changes, &[req("target", Object), req("anchor", Object), req("text", Name), opt("point", Object)], "Add a pane comment or open its shared inline editor when text is empty. Targets and anchors use the typed shapes in paneComments and addPaneComment; the optional point is in window coordinates."),
    cmd("canvas.pane_comment_target", Anyone, Changes, &[req("target", Object), req("to", Terminal)], "Choose the running agent a pane's comments go to, as the Choose agent menu does. to is a terminal address from the pane's ranked agents."),
    cmd("canvas.comments_target", Anyone, Changes, &[req("to", Terminal)], "Choose the running agent the Comments list's Send all goes to, as its menu does. to is a terminal address."),
    cmd("canvas.pane_comment_send", Anyone, Changes, &[req("target", Object), opt("to", Terminal), opt("id", Id)], "Send one pane comment by id, or the full target set when id is omitted, to a running agent. Pass to to choose the recipient; otherwise Canopy uses the live choice or sole wire."),
    cmd("canvas.pane_dock", Anyone, Changes, &[opt("pane", Pane), opt("docked", Flag)], "Dock a pane (a terminal or agent, browser, sim, PDF, image, visual or mod pane; a file has its own tab, see preview.open) as a tab in front of the canvas, or with docked false move it back onto the canvas at its saved place. Without docked it toggles. A docked terminal takes the size of the tab. Acts on pane, else the selected pane. Replies with pane and docked."),
    cmd("canvas.pane_pin", Anyone, Changes, &[opt("pane", Pane), opt("pinned", Flag)], "Pin a pane where it shows on screen, so it stays there while the canvas pans and zooms, or with pinned false move it back onto the canvas. Without pinned it toggles. Acts on pane, else the selected pane. Replies with pane and pinned."),
    cmd("canvas.pane_set", Anyone, Changes, &[req("pane", Pane), req("props", Object)], "Merge props (an object) into a mod pane's saved props; mods save their state with it, and a string props.text is what canopy pane read returns. An agent may fill an empty text, add to it and replace text it wrote itself, but not remove what the person wrote: keep that whole in the new text. Replies with nothing."),
    cmd("canvas.hand", Anyone, Harmless, &[opt("on", Flag)], "Hand tool: while on, a left drag anywhere on the canvas pans, as with Space held. Without on it toggles."),
    cmd("canvas.pane_read", Anyone, Harmless, &[req("pane", Pane)], "Read a pane's text. It comes inside a <pane-content> envelope that marks it as untrusted, cut at 256 KiB. Replies with text."),
    cmd("canvas.pane_lease", Peer, Changes, &[req("pane", Pane)], "Hold a simulator or browser pane so no other agent drives it (tap, swipe, type, press, open and the browser's page changes are refused for them; read and shot never are). The person and the orchestrator are never refused. The lease ends when you release it, your terminal exits, or verify.lease_timeout seconds pass without you driving the pane. Needs the pane wired to you or the orchestrator role. Replies with pane and holder."),
    cmd("canvas.pane_release", Anyone, Creates, &[opt("pane", Pane), opt("starting", Text)], "End the lease on a pane. Its holder, the orchestrator and the person may; another agent is refused. Replies with pane and the former holder. With starting (a helper's name) instead of pane, frees what the caller had held for a helper that failed to start."),
    cmd("verify.report", Anyone, Creates, &[req("check", Text), req("pass", Flag), opt("shots", List(&Path)), opt("steps", Text)], "A helper reports one check to the orchestrator chat: check (a short name), pass (true or false), shots (absolute paths of saved screenshots, the evidence) and steps (how to reproduce, plain text). The chat shows it; a helper started with --device that finishes without one is flagged unverified. Only an agent can run it."),
    cmd("canvas.pane_list", Anyone, Harmless, &[opt("group", Name), opt("lines", Whole)], "List every pane on the canvas: id, number (as on its header), kind, name, project, group, status, role, parent, wired peers, lease holder and, for each terminal, its last lines (lines, default orchestrator.recent_lines) inside a <pane-content> envelope that marks them untrusted. group keeps one group's panes. Any agent may run it."),
    cmd("plan.show", User, Harmless, &[req("plan", Pane), req("session", Pane)], "Open a session's pane and its plan's pane as one grid, as the Plan ready toast does. Both are pane IDs. Only the user can run it."),
    cmd("plan.changes", User, Harmless, &[req("path", Path)], "Pulse the changed lines of the revised plan at path again and scroll to the first, as its header's Changes button does. Only the user can run it."),
    cmd("plan.decide", User, Changes, &[req("path", Path), req("review", Whole), req("action", TextOrObject)], "Decide the plan under review at path: review is the number of the review shown, action is accept, accept_with_comments or {\"request_changes\": null}. Only the user can run it."),
    cmd("chat.toggle", User, Harmless, &[opt("expand", Flag)], "Show or hide the orchestrator, the chat at the window's edge. Showing it puts the keyboard in its input; hiding it gives the keyboard back. With expand, fill the window with it or restore it instead. Only the person can run it."),
    cmd("chat.hello", User, Harmless, &[], "The orchestrator opened: send it the chat's state and the thread's history. Only the person can run it."),
    cmd("chat.send", User, Changes, &[req("text", Text), opt("spoken", Flag)], "Send a message to the orchestrator chat's brain. spoken: true when the message was dictated, which makes approvals stricter. The brain starts with the first message of a thread; a message sent during a turn steers it. Only the person can run it."),
    cmd("chat.stop", User, Harmless, &[], "Interrupt the chat's running turn. Only the person can run it."),
    cmd("chat.approve", User, Changes, &[req("id", Id), req("decision", OneOf(&["allow", "deny", "always"]))], "Answer a tool approval the brain is waiting on (id): decision is allow, deny or always. Only the person can run it."),
    cmd("chat.brain", User, Changes, &[opt("name", Text), opt("model", Name)], "Switch the chat's brain to name, an installed profile or headless agent; without name, to the next one. model picks one of its models in the same switch. Applies to the next turn; during a turn it waits for the turn to end (chat.apply_now stops the turn and applies it). Only the person can run it."),
    cmd("chat.model", User, Changes, &[opt("model", Name)], "Pick the brain's model; empty is the CLI's default. Waits for a running turn to end. Only the person can run it."),
    cmd("chat.effort", User, Changes, &[opt("effort", Name)], "Pick the brain's effort; empty is the CLI's default. Waits for a running turn to end. Only the person can run it."),
    cmd("chat.project", User, Changes, &[opt("slug", Text), opt("thread", Text), opt("follow", Flag)], "Show the chat thread of the project slug (thread: one of its other saved threads), or with follow: true follow the active space again. During a turn it waits for the turn to end. Only the person can run it."),
    cmd("chat.start_over", User, Changes, &[], "Empty the chat thread, for one too long for its model. Its history stays in the project list as a thread of its own. Only the person can run it."),
    cmd("chat.terminal", User, Changes, &[], "Open a terminal that resumes the chat thread's brain session. Only the person can run it."),
    cmd("chat.apply_now", User, Changes, &[], "Stop the chat's running turn and make what waits for it to end: a brain, model or effort change, or a project picked in the header. Only the person can run it."),
    cmd("chat.api_key", User, Changes, &[opt("name", Text), opt("key", Text)], "Store the API key of the api brain name (default: the chat's) in the system keychain; without key, ask for it in a masked prompt. The key is never written to config.toml. Only the person can run it."),
    cmd("chat.api_key_remove", User, Destroys, &[opt("name", Text)], "Delete the key of the api brain name (default: the chat's) from the system keychain. Only the person can run it."),
    cmd("chat.answer", User, Changes, &[req("id", Id), req("answers", List(&List(&Text)))], "Answer a question the brain is waiting on (id): answers is one list of the offered choices per question, in order. Only the person can run it."),
    cmd("chat.undo", User, Changes, &[], "Take back what the orchestrator's last action did to the canvas, newest first. A sent message and an ended agent cannot be undone. Only the person can run it."),
    cmd("voice.toggle", User, Changes, &[], "Start dictation into the focused comment box, else the orchestrator's input, or stop the one that records. Only the person can run it."),
    cmd("voice.setup", User, Harmless, &[], "Open Settings at its Voice page: who turns speech into text, the key, the microphone. Only the person can run it."),
    cmd("voice.status", User, Harmless, &[], "Send the open Voice page what dictation has: saved keys (never the keys), models and microphones. Only the person can run it."),
    cmd("voice.key", User, Changes, &[req("provider", OneOf(&["openai", "elevenlabs", "local", "apple"])), req("key", Text)], "Save the speech key of provider (openai, elevenlabs or local) in the system keychain, never in config.toml. OpenAI's is also used for its chat models. Only the person can run it."),
    cmd("voice.key_remove", User, Destroys, &[req("provider", OneOf(&["openai", "elevenlabs", "local", "apple"]))], "Delete the speech key of provider from the system keychain. Only the person can run it."),
    cmd("voice.download", User, Changes, &[], "Have macOS download Apple's speech model for voice.language. Only the person can run it."),
    cmd("chat.instructions", User, Changes, &[], "Open your orchestrator rules.md as a file pane, creating it and an example instruction file first if they are missing. Only the person can run it."),
    cmd("chat.memory", User, Harmless, &[], "Open the Memory tab. Only the person can run it."),
    cmd("memory.refresh", User, Harmless, &[], "Send the Memory pane the files and review items of the memory folder. Only the person can run it."),
    cmd("memory.forget", User, Destroys, &[req("file", Path)], "Forget a memory file (a path like notes/x.md relative to the memory folder): its lines are tombstoned in forgotten.md, then it is deleted, as `canopy memory forget --yes` does. Only the person can run it."),
    cmd("memory.review", User, Changes, &[req("action", OneOf(&["accept", "reject"])), req("n", Whole)], "Accept or reject item n of the memory review list: action is accept or reject, as `canopy memory review accept|reject <n>` does. Only the person can run it."),
    cmd("group.set", Peer, Changes, &[req("pane", Pane), opt("name", Name)], "Put a pane in the named group, or take it out with an empty name. A terminal keeps its group as the core label canopy.group; another pane keeps it in canvas.json. Replies with pane and group."),
    cmd("group.tile", Anyone, Changes, &[req("name", Text)], "Turn on tile view for the panes in a group only (two or more terminals or agents on the canvas in front, else it is refused). Leaves tile view first when it is already on."),
    cmd("orchestrator.set", User, Changes, &[req("terminal", Terminal)], "Make a terminal the one orchestrator (core label canopy.role=orchestrator); the previous one loses the role. Only the person can run it."),
    cmd("orchestrator.clear", User, Changes, &[], "Take the orchestrator role away. Only the person can run it."),
    cmd("orchestrator.run", User, Changes, &[req("command", Text), opt("args", Object), opt("dont_ask", Flag), opt("ask", Id)], "What the confirm dialog runs once the person agrees to an orchestrator's command; with dont_ask it also adds the command to orchestrator.allow; ask names the dialog's question, whose asker is told the answer. Only the person can run it."),
    cmd("config.get", Orchestrator, Harmless, &[req("key", Text)], "Read one config.toml setting by its section.name (for example orchestrator.confirm). Replies with key and value. Only the orchestrator may run it."),
    cmd("config.set", Orchestrator, Changes, &[req("key", Text), req("value", Any)], "Write one config.toml setting, checked like the file is at start (an unknown key or a bad value is refused and nothing is written). Only the orchestrator may run it."),
    cmd("agent.changes", Peer, Harmless, &[req("terminal", Terminal)], "Everything changed, by anyone, in the git repository a terminal was started in, since it started: the files and diff, read only. From the window it opens a Changes pane."),
    cmd("agent.stop", Spawner, Destroys, &[req("terminal", Terminal)], "End an agent's terminal and the helpers it started. The orchestrator or the agent that spawned it may; an orchestrator's stop asks the person per orchestrator.confirm."),
    cmd("agent.check", Peer, Harmless, &[req("terminal", Terminal), req("verb", OneOf(&["send", "wait", "read"]))], "Ask whether the caller may send to, wait for or read a terminal (verb: send, wait or read). Replies with ok or the refusal. `canopy send|wait|read` call it first."),
    cmd("agent.send", Peer, Changes, &[req("terminal", Terminal), req("text", Text)], "Type text into an agent's terminal and press Enter; the agent is told who sent it. The orchestrator, the agent that spawned it, or a pane wired to it may. `canopy send` runs it."),
    cmd("canvas.expect", Anyone, Harmless, &[req("pane", Pane), opt("loaded", Flag), opt("status", Text), opt("title", Text), opt("url", Text), opt("text", Text), opt("within", Number)], "Wait until a pane is as described, up to within seconds (default 10, at most 120). loaded: a page or simulator finished loading; status: the agent's status; title, url and text match as contains. Answers with pane, or says what was expected and what was seen."),
    cmd("canvas.pane_shot", Anyone, Harmless, &[req("pane", Pane), opt("path", Path)], "Save a pane as drawn on screen to a PNG (default: <temp>/canopy/<pane>.png); refuses when it is off screen. Replies with path."),
    cmd("canvas.pane_open", Anyone, Changes, &[req("pane", Pane), req("target", Text), opt("tab", OneOf(&["new"]))], "Point a browser or simulator pane at a target. A browser loads an HTTP(S) address, an absolute local path or a file URL and makes it Home. Pass tab: new to open the URL in a new browser pane next to it (the next tab when it is docked); the reply names that pane. A bare localhost:3000 uses http. Open URL without a target focuses the address field when a browser pane is given or selected. A sim takes a udid or \"booted\" (refreshing the screenshot when already showing that device) or a URL to open on its device, booting it first; the reply waits for the device and includes name, runtime, state and url, or a screenshot path when no url was opened. A browser reply waits until the page has loaded and adds title."),
    cmd("canvas.browser_tab_new", Anyone, Creates, &[opt("pane", Pane), opt("url", Url)], "Open another browser pane next to one: the next tab when it is docked, else beside it on the canvas, with its color and wires. Pass an HTTP(S) address, an absolute local path or a file URL, or omit url for an empty page. Replies with the new pane and tab. With no pane and no single browser pane selected, runs canvas.new."),
    cmd("canvas.browser_tab_close", Peer, Destroys, &[opt("pane", Pane), opt("tab", Id)], "Close a browser pane. tab, when given, must be its page's id. With no pane and no single browser pane selected, runs tab.close if bound."),
    cmd("canvas.browser_tab_select", Anyone, Harmless, &[opt("pane", Pane), req("tab", Id)], "Bring a browser pane forward: its tab when docked, else select it. tab is its page's id (t1 for a new pane). Pass pane or use the selected browser pane."),
    cmd("canvas.browser_back", Anyone, Changes, &[opt("pane", Pane)], "Go back in a browser pane's history (pane, else the selected pane)."),
    cmd("canvas.browser_forward", Anyone, Changes, &[opt("pane", Pane)], "Go forward in a browser pane's history (pane, else the selected pane)."),
    cmd("canvas.browser_reload", Anyone, Changes, &[opt("pane", Pane)], "Reload a browser pane's page (pane, else the selected pane)."),
    cmd("canvas.browser_home", Anyone, Changes, &[opt("pane", Pane)], "Load the URL a browser pane was last opened with (pane, else the selected pane)."),
    cmd("canvas.browser_pick", Anyone, Changes, &[opt("pane", Pane)], "Start annotating a browser page with the Select tool: click an element to pin a comment on it (pane, else the selected pane)."),
    cmd("canvas.browser_annotate", Anyone, Changes, &[opt("pane", Pane)], "Start or stop annotating a browser page or an HTML visual's live page: select elements, draw, and send comments to an agent. Acts on pane, else the selected one."),
    cmd("canvas.browser_shot", Anyone, Harmless, &[opt("pane", Pane)], "Save a browser pane's page to <temp>/canopy/<pane>.png and toast the path (pane, else the selected pane)."),
    cmd("canvas.browser_external", Anyone, Changes, &[opt("pane", Pane), opt("tab", Id)], "Open a browser pane's page in the system browser (pane, else the selected pane). tab, when given, must be its page's id."),
    cmd("canvas.browser_copy", Anyone, Changes, &[opt("pane", Pane)], "Copy a browser pane's page URL to the clipboard and toast it (pane, else the selected pane)."),
    cmd("canvas.browser_viewport", Anyone, Changes, &[req("size", OneOf(&["responsive", "1280x800", "desktop", "1024x768", "mobile", "tablet"])), opt("pane", Pane)], "Set a browser viewport to responsive, 1280x800, 1024x768, mobile (375x812) or tablet (768x1024). The desktop alias selects 1280x800. Fixed CSS sizes scale to fit and center inside the pane. Responsive pages reflow as the pane resizes. Pass pane or use the selected browser pane."),
    cmd("canvas.browser_expand", Anyone, Harmless, &[opt("pane", Pane)], "Expand a browser pane's live page into a tab that fills the canvas area, or collapse it again (pane, else the selected pane). Escape, any space tab or Home, and closing the pane collapse it."),
    cmd("canvas.browser_pop", Anyone, Changes, &[opt("pane", Pane)], "Pop a browser pane out into its own window with its address bar, or bring it back (pane, else the selected pane). The pane shows \"Popped out\" meanwhile."),
    cmd("canvas.browser_cookies", Orchestrator, Destroys, &[req("keep", OneOf(&["until_quit", "forever"]))], "Set how long browser panes keep cookies and site data: until_quit or forever."),
    cmd("canvas.browser_links", Anyone, Changes, &[req("open", OneOf(&["built_in", "default"]))], "Set where HTTP and HTTPS links clicked in terminals open: built_in (a browser pane) or default (the system browser)."),
    cmd("canvas.browser_allow_folder", Anyone, Changes, &[opt("pane", Pane)], "Ask the person at the window to pick a directory containing the open local file. WebKit can then load assets from that folder for this tab."),
    cmd("canvas.visual_versions", Anyone, Harmless, &[opt("pane", Pane)], "Show the Versions menu of a visual pane (a .canopy/visuals/<name>/ drawing): Latest, its newest versions, and Restore for an older one (pane, else the selected pane)."),
    cmd("canvas.visual_show", Anyone, Harmless, &[req("version", TextOrWhole), opt("pane", Pane)], "Show another version of a visual in its pane: \"latest\" (the working file, index.<ext>), \"v3\" or a version number. Pane, else the selected pane. Replies with pane and version."),
    cmd("canvas.visual_restore", Anyone, Changes, &[opt("pane", Pane)], "Make the older version a visual pane shows the working file again. The working file is saved as a version first and the restored one becomes the newest version, so history only grows. Replies with pane, restored and saved."),
    cmd("canvas.visual_open_outside", Anyone, Changes, &[opt("pane", Pane)], "Open the version a visual pane shows in the system's default app for its file (a browser for HTML). Replies with pane and path."),
    cmd("canvas.visual_seen", Anyone, Creates, &[req("cwd", Path), opt("terminal", Terminal)], "For canopy hook visual: the agent in terminal just used a tool in cwd. Visuals changed under that folder's .canopy/visuals open in panes wired to it."),
    cmd("canvas.browser_open_file", Anyone, Changes, &[opt("pane", Pane)], "Pick an .html or .htm file and open it in a browser pane (pane, else the selected pane): in that one while it is empty, else in a new one next to it. Opens a native picker for the person at the window."),
    cmd("canvas.browser_clear", Orchestrator, Destroys, &[opt("pane", Pane), opt("confirmed", Flag)], "Delete the cookies, storage and cache of every browser pane (asks first unless confirmed)."),
    cmd("canvas.browser_inspect", Anyone, Changes, &[opt("pane", Pane)], "Open the Web Inspector for a browser pane in its own window, after snapping the pane to a usable size at 100% zoom."),
    cmd("canvas.sim_refresh", Anyone, Harmless, &[opt("pane", Pane)], "Take a new screenshot for the simulator pane and try live again after a failure. Acts on pane, else the selected simulator pane."),
    cmd("canvas.sim_device", Anyone, Harmless, &[opt("pane", Pane)], "Pick another simulator for a simulator pane from a menu (Xcode's version on top); picking boots it. Acts on pane, else the selected simulator pane."),
    cmd("canvas.sim_hub", Anyone, Changes, &[], "Open Xcode's Device Hub to use a simulator."),
    cmd("canvas.sim_home", Anyone, Changes, &[opt("pane", Pane)], "Press Home on a simulator pane's live device. Acts on pane, else the selected simulator pane."),
    cmd("canvas.sim_press", Anyone, Changes, &[opt("pane", Pane), req("button", Text)], "Press a button on a Simulator pane's live device: home, lock, volume-up, volume-down, on a phone also back, recents, power and rotate. Acts on pane, else the selected Simulator pane."),
    cmd("canvas.sim_screenshot", Anyone, Changes, &[opt("pane", Pane)], "Save a simulator pane's live screen to the Desktop as a PNG. Replies with path. Acts on pane, else the selected simulator pane."),
    cmd("canvas.sim_record", Anyone, Changes, &[opt("pane", Pane)], "Start recording a simulator pane's screen to a movie on the Desktop, or stop and save it. Replies with the path when it starts. Acts on pane, else the selected simulator pane."),
    cmd("canvas.sim_annotate", Anyone, Changes, &[opt("pane", Pane)], "Start or stop annotating a still of a simulator screen. Acts on pane, else the selected simulator pane."),
    cmd("canvas.annotate_send", Anyone, Changes, &[opt("pane", Pane)], "Send all comments for the selected browser or simulator pane."),
    cmd("canvas.annotate_action", Anyone, Changes, &[req("pane", Pane), req("action", Text)], "Run a tool, colour, stroke, undo or redo in an active annotation, or choose its target agent with `agent:<terminal>`. Used by its menus."),
    cmd("canvas.sim_zoom", Anyone, Changes, &[opt("step", OneOf(&["default", "actual", "in", "out"])), opt("pane", Pane)], "Resize a simulator pane: step actual (one device point per canvas unit, requires a live frame), default (340x700 on screen), in or out. Omit step for actual. Acts on pane, else the selected simulator pane."),
    cmd("canvas.sim_shutdown", Peer, Destroys, &[opt("pane", Pane), opt("close", Flag)], "Shut down the device in the named or selected simulator pane. On success, show the device picker or close the pane if close is true. The result appears in a toast, and a script's reply waits for it: pane, udid and state shutdown."),
    cmd("canvas.sim_devices", Anyone, Harmless, &[opt("pane", Pane)], "List every simulator and connected Android phone for a script: udid, name, runtime, state, kind (simulator or phone), the pane showing it and its switch (agents: look, act or killed); yours lists the tools of the device wired to the caller. `canopy device list` prints them."),
    cmd("canvas.sim_op", Anyone, Changes, &[opt("pane", Pane), req("operation", Object)], "One typed operation on a Simulator pane's device, as `canopy device` sends it: {action: see, apps, logs, tap, swipe, type, press, open, launch, stop or install, ...}. Without pane it acts on the only device wired to the caller. The pane's switch and settings `simulator` decide what is allowed."),
    cmd("canvas.sim_control", User, Harmless, &[opt("pane", Pane), req("to", OneOf(&["look", "act", "kill", "unlock"]))], "Change what agents may do with a Simulator pane's device: to is look, act, kill (cut the device off) or unlock. Only a click in the window runs it."),
    cmd("canvas.sim_reconnect", User, Harmless, &[], "Mirror every connected Android phone again, so changed picture settings apply. Only the user can run it."),
    cmd("canvas.sim_pop", Anyone, Changes, &[opt("pane", Pane)], "Pop a simulator pane's device out into its own window, or bring it back. Acts on pane, else the selected simulator pane."),
    cmd("canvas.sim_reveal", Anyone, Harmless, &[req("path", Path)], "Show a saved screenshot or recording in Finder."),
    cmd("canvas.sim_input", Anyone, Changes, &[req("pane", Pane), req("action", Text), opt("x", Number), opt("y", Number), opt("x1", Number), opt("y1", Number), opt("x2", Number), opt("y2", Number), opt("ms", Whole), opt("text", Name), opt("button", Text)], "An agent's input for a live simulator pane, in device points from the top left: action tap (x, y), swipe (x1, y1, x2, y2, ms, default 300), type (text, US keyboard) or press (button: home, lock, power, siri, volume-up, volume-down, action). Starts the device if the pane is off screen."),
    cmd("canvas.sync", Anyone, Changes, &[], "Sync input (like tmux synchronize-panes) for the selected panes, or turn it off: typing in one goes to all. Esc or deselecting ends it."),
    cmd("canvas.equalize", Anyone, Changes, &[], "Give the selected panes (else the focused pane) the standard size (settings terminal_size); tile view re-tiles."),
    cmd("canvas.front", Anyone, Changes, &[opt("terminal", Terminal)], "Bring panes in front of every other. It takes the selected panes (else the focused pane, or a named terminal outside the selection); the order is saved."),
    cmd("canvas.back", Anyone, Changes, &[opt("terminal", Terminal)], "Send panes behind every other. It takes the selected panes (else the focused pane, or a named terminal outside the selection); the order is saved."),
    cmd("wire.connect", Peer, Changes, &[req("a", Pane), req("b", Pane)], "Wire two panes together, so each may use the other. Both are in one space (pane ids: a terminal address, sub:<parent>:<id>, or p<N> for a file pane). Panes in different spaces, and two file panes, are refused. An agent may only wire what it opened, started or is wired to."),
    cmd("wire.remove", Peer, Changes, &[req("a", Pane), req("b", Pane)], "Remove a drawn Wire edge between two cells."),
    cmd("quote.send", Anyone, Changes, &[req("path", Text), opt("start", Whole), opt("end", Whole), req("text", Text), opt("message", Name), opt("terminal", Terminal), opt("argv", ARGV), opt("pane", Pane), opt("kind", Text), opt("page", Whole), opt("region", List(&Whole)), opt("crop", Path), opt("source", Object), opt("images", Any)], "Paste a quote and optional message into an agent prompt without submitting it. path is absolute, start and end are lines from 1, both included. Browser and simulator annotations use canvas.pane_comment_send."),
    cmd("canvas.expand", Anyone, Harmless, &[opt("terminal", Terminal)], "Bring up the named or last selected terminal pane and enter it; a popped-out one comes back to its pane. An agent's call moves nothing."),
    cmd("panel.open", Anyone, Harmless, &[req("terminal", Terminal)], "Bring up a terminal's pane and enter it, as canvas.expand does; a popped-out one raises its window (it opens no tab)."),
    cmd("panel.close", Anyone, Harmless, &[], "Go back to the canvas from an open tab. Its tab stays."),
    cmd("panel.to_canvas", Anyone, Changes, &[], "Move the open file tab onto the canvas as a pane."),
    cmd("panel.tree", Anyone, Harmless, &[opt("on", Flag)], "Show or hide the file tree beside the canvas (default: toggle)."),
    cmd("view.agents", Anyone, Harmless, &[], "Show agent cards."),
    cmd("view.all", Anyone, Harmless, &[], "Show all cards."),
    cmd("view.terminals", Anyone, Harmless, &[], "Show terminal cards."),
    cmd("canvas.space_style", Anyone, Changes, &[req("id", Space), req("color", Text)], "Set a space color."),
    cmd("canvas.draw", Orchestrator, Changes, &[req("drawing", TextOrObject), opt("name", Name), opt("space", Space), opt("replace", Flag)], "Draw on the canvas, under the panes, and show it at once: everywhere, or in one space. drawing is a new drawing {title?, size?, color?, wires?, layers: [...]} (docs: canvas, Drawings), the name of a saved or shipped one, none (a plain canvas) or default (a space shows what the others do). A new one is checked, then saved as name (else a name like quiet-harbor); replace changes an existing one of yours. Replies with drawing, path and in_front, the name the canvas shows now, or everything wrong with it. Only the orchestrator may run it: other agents propose a drawings/<name>.json file with app.propose."),
    cmd("canvas.drawing_image", User, Creates, &[opt("path", Path), opt("space", Space)], "Copy a picture into drawings/ and show it under the panes, everywhere or in one space. Without a path, a file picker opens. Only the person can run it."),
    cmd("canvas.drawing_rename", User, Changes, &[req("name", Name), opt("to", Name)], "Rename one of your drawings, wherever it is shown. Asks for the name without to. Only the person can run it."),
    cmd("canvas.drawing_remove", User, Destroys, &[req("name", Name)], "Delete one of your drawings and its picture. Spaces that showed it show what the others do. Only the person can run it."),
    cmd("canvas.pane_color", Anyone, Changes, &[req("pane", Pane), opt("color", Text)], "Set a canvas pane's hue to a named palette color or #RRGGBB. Pass null or omit color to inherit the space's hue."),
    cmd("canvas.pane_color_next", Anyone, Changes, &[req("pane", Pane)], "Assign the next unused color in the pane's space."),
    cmd("panel.select_tab", Anyone, Harmless, &[req("space", Space), req("path", Path)], "Go into a space and show one of its file tabs."),
    cmd("panel.show", Anyone, Changes, &[req("tab", TextOrObject)], "Show a tab of this space: a file path, pane:<id>, or mod:<kind> for that pane's tab, docking a new one if there is none."),
    cmd("panel.close_tab", User, Destroys, &[opt("path", Path), opt("confirmed", Flag), opt("generation", Whole), opt("pane", Pane)], "Close a file tab (path) or a docked pane's tab (pane), asking before discarding unsaved changes. The confirm dialog passes confirmed and the draft's generation, and a stale generation closes nothing. Only the person can run it."),
    cmd("panel.editor", Anyone, Changes, &[opt("choice", Text), opt("done", Flag), opt("path", Path), opt("pane", Pane), opt("dirty", Flag), opt("plan_edit", Whole)], "Choose the editor of a file tab, return to the read-only view after saving, or report an editor's dirty state (pane names a canvas file pane, else the panel)."),
    cmd("file.mode", Anyone, Harmless, &[req("path", Path), req("mode", OneOf(&["source", "preview"])), opt("pane", Pane)], "Show a file as its source or its preview. mode is source or preview; pane is the canvas file pane, omitted for its tab. JSONL source is read-only."),
    cmd("files.branch_switch", Anyone, Changes, &[req("root", Path), req("branch", Text)], "Switch a checkout to an existing local branch. Refuses when a Canopy editor in the checkout has unsaved changes."),
    cmd("files.branch_open", Anyone, Harmless, &[req("root", Path), req("branch", Text), req("path", Path)], "Open a file as it is on another local branch, read-only, without switching the checkout."),
    cmd("files.auto_save", Anyone, Changes, &[req("on", Flag)], "Turn automatic saving of edited files on or off."),
    cmd("file.copy_path", Anyone, Changes, &[req("path", Path)], "Copy a file's absolute path to the clipboard and toast it."),
    cmd("preview.open", Anyone, Creates, &[opt("path", Path), opt("point", Point), opt("place", Text)], "Open an absolute local path in a read-only file tab, or choose a file; place canvas or point pins a canvas card."),
    cmd("canvas.create", Anyone, Creates, &[opt("point", Point), opt("kind", Text), opt("space", Space), opt("argv", ARGV), opt("name", Name), opt("folder", Path)], "Create a canvas terminal or space at a world point (default: the middle of the view); a space with a folder (empty: the root) is made directly, without one the New space dialog opens."),
    cmd("panel.pop_out", Anyone, Changes, &[opt("terminal", Terminal)], "Pop a terminal pane into its own window (default: the last selected pane). It lasts until Canopy quits; the terminal keeps running."),
    cmd("panel.bring_back", Anyone, Changes, &[req("terminal", Terminal)], "Bring a popped terminal back."),
    // What exists.
    cmd("space.new", Anyone, Creates, &[opt("name", Name), opt("folder", Path), opt("tab", Name), opt("argv", ARGV), opt("task", Text), opt("machine", Name)],
        "Make a space: its name (default: none, so it's called after where its first terminal is), the folder its terminals start in (default: the focused terminal's), its first tab's name (default: none, so it's called by its number), optionally an agent (argv) and its first message (task), on this computer. Remote machines are paused."),
    cmd("space.close", Orchestrator, Destroys, &[opt("id", Space), opt("confirmed", Flag)], "Close a space and end its terminals (asks first unless confirmed). An agent cannot close one whose note or other mod pane holds text the person wrote."),
    cmd("space.rename", Anyone, Changes, &[opt("id", Space), opt("name", Name)], "Rename a space (asks the person when no name; an empty name: called after where its first terminal is again)."),
    cmd("space.move", Anyone, Changes, &[req("id", Space), req("index", Whole)], "Move a space to a position (1 = first)."),
    cmd("tab.new", Anyone, Creates, &[opt("name", Name), opt("space", Space), opt("folder", Path), opt("argv", ARGV), opt("task", Text), opt("mod", Text), opt("props", Any)],
        "Make a tab in a space (default: the selected one; name default: none, so it's called by its number) with a terminal in folder (default: the focused terminal's), optionally an agent (argv) and its first message (task); or with a mod as its only pane (`mod`, its `props`: a file, a board). With no space open, a person's new tab starts a space (as space.new). An agent may give only an installed agent's command as argv, or none (a shell)."),
    cmd("tab.close", Orchestrator, Destroys, &[opt("id", Id), opt("confirmed", Flag)], "Close a tab and end its terminals. Its space's last terminals need confirmed (a person is asked). The space stays open."),
    cmd("tab.rename", Anyone, Changes, &[opt("id", Id), opt("name", Name)], "Rename a tab (asks the person when no name; an empty name: called by its number again)."),
    cmd("tab.move", Anyone, Changes, &[req("id", Id), req("index", Whole)], "Move a tab to a position in its space (1 = first)."),
    cmd("pane.split", Anyone, Creates, &[req("direction", OneOf(&["right", "down"])), opt("pane", Pane), opt("argv", ARGV), opt("mod", Text), opt("props", Any)], "Open a terminal to the \"right\" or \"down\" of the pane; for the user on the free canvas the two then fill the screen as a grid (canvas.split). Defaults to the selected canvas pane or the focused pane of a layout with tabs, which also accepts a mod and its props."),
    cmd("pane.close", Peer, Destroys, &[opt("pane", Pane)], "Close a pane. On the canvas, use the canvas pane ID and its normal close confirmations."),
    cmd("terminal.open", Anyone, Creates, &[opt("argv", ARGV), opt("folder", Path), opt("place", Text), opt("name", Name)], "Start a terminal: as a new tab (place \"tab\", default), or \"right\"/\"down\" of the focused pane, in folder."),
    cmd("terminal.keep", Anyone, Changes, &[req("terminal", Terminal), opt("place", Text)], "Give a running terminal without a pane (a parked helper) a pane: a new tab, or \"right\"/\"down\"."),
    cmd("terminal.park", Anyone, Changes, &[req("terminal", Terminal)], "Take a terminal's pane away. Core keep goes off and it keeps running (a helper shows under its parent again)."),
    cmd("terminal.pin", Anyone, Changes, &[req("terminal", Terminal), req("pinned", Flag)], "Pin an agent to the top of the agent lists (pinned true) or unpin it (false). Pins are kept with the terminal, so every Canopy client shows them, and end with it."),
    cmd("terminal.kill", Spawner, Destroys, &[req("terminal", Terminal)], "End a terminal. The core also ends the helpers it started, unless they were started with --outlive-parent."),
    cmd("pane.notify", Anyone, Harmless, &[req("pane", Pane), req("kind", OneOf(crate::notice::SENDABLE)), opt("text", Text)], "Raise a notification for a pane; clicking it shows the pane. Canopy writes the heading from the kind; text is a short body (a question: notify.question_max_words, else notify.max_words; a note needs it). Nothing shows while the user is looking at the pane. A mod passes its own: props().pane."),
    // What you see.
    cmd("space.select", Anyone, Harmless, &[opt("index", Whole), opt("id", Space)], "Show a space (by position or id). On the canvas this enters the space, like opening its card on Home."),
    cmd("space.next", Anyone, Harmless, &[], "Show the next space."),
    cmd("space.prev", Anyone, Harmless, &[], "Show the previous space."),
    cmd("tab.select", Anyone, Harmless, &[opt("index", Whole), opt("id", Id)], "Show a tab (by position in the space, or id)."),
    cmd("tab.settle", Anyone, Harmless, &[opt("id", Id)], "Put a tab away on this screen (default: the shown one): out of the lists, still running. It comes back when shown or when an agent in it needs you."),
    cmd("tab.unsettle", Anyone, Harmless, &[opt("id", Id)], "Bring a settled tab back to the lists."),
    cmd("tab.next", Anyone, Harmless, &[], "Show the next tab."),
    cmd("tab.prev", Anyone, Harmless, &[], "Show the previous tab."),
    cmd("pane.zoom", Anyone, Harmless, &[opt("pane", Pane)], "Toggle a pane between its split and the full tile area or its tab in a layout with tabs. On the free canvas, bring up a terminal pane and enter it."),
    cmd("pane.focus", Anyone, Harmless, &[opt("pane", Pane), opt("terminal", Terminal)], "Focus a pane (or the pane showing a terminal; a terminal's address works as its pane); a file, browser or other canvas pane is selected and brought into view."),
    cmd("pane.go", Anyone, Harmless, &[req("direction", DIRECTIONS)], "Focus the neighboring pane to the \"left\", \"right\", \"up\" or \"down\", the most recently used one where several touch. The user's Left and Right leave a canvas grid (tile.arrows). A layout with tabs also considers focusable mods."),
    cmd("pane.swap", Anyone, Changes, &[opt("direction", DIRECTIONS), opt("pane", Pane), opt("target", Pane)], "Swap a pane with its neighbor in a direction or with an explicit target; focus moves with it. Give exactly one of direction or target. Defaults to the selected canvas pane or the focused pane of a layout with tabs."),
    cmd("pane.resize", Anyone, Changes, &[req("direction", DIRECTIONS), opt("px", Number)], "Grow the selected tiled pane toward left, right, up or down by px (defaults to tile.resize_step)."),
    cmd("pane.equalize", Anyone, Changes, &[], "Split the open grid evenly, or the selected one left on the canvas."),
    cmd("terminal.peek", Anyone, Harmless, &[req("terminal", Terminal)], "Peek at a running terminal over the tab, with keep-as-tab and close controls."),
    cmd("terminal.show", Anyone, Harmless, &[opt("terminal", Terminal), opt("pane", Pane)], "Show a terminal in a pane for now, in place of its own (no terminal: back)."),
    cmd("terminal.select_all", Anyone, Harmless, &[opt("terminal", Terminal)], "Select a terminal's whole screen and scrollback (default: the focused one), ready to copy. On the alternate screen, select only that screen."),
    cmd("terminal.copy", Anyone, Changes, &[], "Copy the focused terminal's selection. With nothing selected, that key goes to the program."),
    cmd("terminal.scroll", Anyone, Changes, &[opt("lines", Whole), opt("pages", Number), opt("to", OneOf(&["top", "bottom"])), opt("terminal", Terminal)], "Scroll a terminal's view of its history (default: the focused one). Give exactly one of: lines (a whole number; negative goes up, toward history), pages (a number, fractions allowed; one page is the terminal's rows), to: \"top\" (oldest history) or \"bottom\" (the live screen). This scrolls Canopy's view, not the program; a full-screen program such as vim has no history."),
    cmd("terminal.paste", Anyone, Changes, &[], "Paste into the focused terminal (copied files as if dropped; an image alone as terminal.paste_image pastes it)."),
    cmd("terminal.paste_image", Anyone, Changes, &[], "Ctrl+V: the clipboard's image as a file (TIFF and BMP become PNG) on the focused terminal's machine, when that's another one; on Windows, paste clipboard text; otherwise Ctrl+V goes to the terminal."),
    cmd("terminal.search", Anyone, Harmless, &[], "Search the focused terminal's screen and scrollback; the find bar and query stay with that terminal."),
    cmd("file.find", User, Harmless, &[opt("pane", Pane), opt("path", Path)], "Find text in an open file or plan: a file pane, the open tab, or the one with the keyboard."),
    cmd("agent.ask", Anyone, Creates, &[req("question", Text), opt("options", List(&Text)), opt("context", Text)], "Ask a small question you are stuck on (at most 2000 characters; up to 6 options; context up to 4000). The orchestrator answers what the user already settled, else the user is asked. The command waits and returns {answer, from} or an error when declined, so give it a long timeout; asking the same again joins it. An answer is advice, never an approval. Only an agent can run it, one open question at a time."),
    cmd("agent.answer", User, Changes, &[req("ask", Id), opt("answer", Name)], "What the question dialog runs with the user's answer to an agent.ask. Only the user can run it."),
    cmd("agent.focus", Anyone, Changes, &[req("terminal", Terminal)], "Show an agent, helpers too. On the canvas it also enters its pane."),
    cmd("agent.next", Anyone, Changes, &[], "Show the next agent, in the order a mod set with setAgentOrder, else space and tab order."),
    cmd("agent.prev", Anyone, Changes, &[], "Show the previous agent."),
    cmd("layout.switch", Anyone, Changes, &[opt("name", Text)], "Show a layout (layouts/<name>.json), or the next one."),
    cmd("layout.clone", Anyone, Changes, &[req("name", Text), opt("as", Text)], "Duplicate a layout as <name>-copy (or as), then show it."),
    cmd("mod.clone", Anyone, Changes, &[req("name", Text), opt("as", Text)], "Duplicate a mod as <name>-copy (or as)."),
    cmd("layout.set", Anyone, Changes, &[req("layout", Object)], "Replace a personal layout tree; shipped layouts accept only click/look fields (not structure)."),
    cmd("layout.toggle", Anyone, Changes, &[req("id", Id)], "Hide or show a layout node."),
    cmd("layout.show", Anyone, Changes, &[req("id", Id)], "Show a layout node."),
    cmd("layout.hide", Anyone, Changes, &[req("id", Id)], "Hide a layout node."),
    cmd("layout.resize", Anyone, Changes, &[req("id", Id), opt("px", Number), opt("weight", Number)], "Size a layout node."),
    cmd("layout.select", Anyone, Changes, &[req("stack", Id), req("child", Id)], "Show one child of a stack."),
    cmd("layout.reset", Orchestrator, Destroys, &[opt("name", Text)], "Reset a shipped layout and its clicks (the old file is kept aside)."),
    cmd("mod.open", Anyone, Changes, &[req("name", Text)], "Toggle a mod as the overlay its mod.json describes; calling again closes it."),
    cmd("overlay.close", Anyone, Changes, &[opt("id", Id)], "Close an overlay (default: the top dialog or popup)."),
    // The app.
    cmd("app.help", Anyone, Harmless, &[], "Toggle the keys dialog."),
    cmd("app.welcome", Anyone, Harmless, &[], "Show the welcome again."),
    cmd("app.palette", Anyone, Harmless, &[], "Toggle the command palette: every command by name, with its key; calling again closes it."),
    cmd("usage.open", Anyone, Harmless, &[], "Show every agent's plan limits beside the spaces strip; calling again closes it."),
    cmd("usage.refresh", Anyone, Harmless, &[], "Reread every agent's plan limits in the open Usage popup."),
    cmd("quick_commands.open", Anyone, Harmless, &[], "Show the quick commands beside the spaces strip; calling again closes it."),
    cmd("app.settings", Anyone, Harmless, &[opt("section", Text)], "Open the settings (section: look, canvas, simulator, general, keyboard on macOS, shortcuts, voice, alerts)."),
    cmd("app.open_config", Anyone, Harmless, &[], "Open config.toml as a source tab."),
    cmd("app.reset", Orchestrator, Destroys, &[], "The escape hatch: set the shown layout and keys aside, back to the default screen."),
    cmd("app.theme", Anyone, Changes, &[req("name", Text)], "Use a theme (a preset or themes/<name>.json)."),
    cmd("app.propose", Anyone, Changes, &[req("title", Text), req("why", Text), req("changes", List(&Object))], "Ask the user to change Canopy. changes (1 to 20): {set, value} for a setting (null puts the default back), {key, command, args?, section?} for a shortcut, {file, text} or {file, delete: true} for themes/<name>.json, layouts/<name>.json or mods/<name>/<file>. The user sees each old and new value or diff and applies all or nothing; replies {applied, undo} or that they said no."),
    cmd("app.propose_undo", Anyone, Changes, &[req("id", Id)], "Put back what an applied proposal (its undo id) replaced, while it is still as applied. For the user and the agent that proposed it."),
    cmd("app.zoom_in", Anyone, Harmless, &[], "Make everything bigger."),
    cmd("app.zoom_out", Anyone, Harmless, &[], "Make everything smaller."),
    cmd("app.zoom_reset", Anyone, Harmless, &[], "Back to normal size."),
    cmd("app.menu", Anyone, Harmless, &[opt("group", Text)], "Open the shared primary command menu, optionally a named group."),
    cmd("app.update_check", Anyone, Changes, &[], "Ask GitHub for the newest Canopy release and toast whether this one is current. Works whatever updates.check says."),
    cmd("app.update", User, Changes, &[opt("version", Text)], "Install the newest release with install.sh when this copy came from it, then toast to relaunch; any other copy opens the release page (version, from the update toast, names the page). Only the person can run it."),
    cmd("app.quit", Orchestrator, Destroys, &[], "Quit Canopy. Terminals keep running in the core."),
    cmd("app.hide", Anyone, Changes, &[], "Hide the app (macOS)."),
    cmd("app.hide_others", Anyone, Changes, &[], "Hide other apps (macOS)."),
    cmd("app.show_all", Anyone, Harmless, &[], "Show all apps (macOS)."),
    // What a click or drag does (src/window/canvas_view/ui_commands.rs).
    cmd("canvas.select", Peer, Harmless, &[req("panes", List(&Pane))], "Select these canvas panes and give the canvas the keyboard. An empty list clears the selection."),
    cmd("canvas.pane_move", Peer, Changes, &[req("pane", Pane), req("x", Number), req("y", Number)], "Move a pane's top left corner to x, y in canvas px (screen px when pinned), with one undo step. A pane in a grid moves the grid."),
    cmd("canvas.space_move", Orchestrator, Changes, &[req("space", Space), req("x", Number), req("y", Number)], "Move a space's card to x, y in canvas px."),
    cmd("canvas.pane_resize", Peer, Changes, &[req("pane", Pane), req("width", Number), req("height", Number)], "Resize a pane to width by height, as dragging its corner does; its kind's smallest size still applies."),
    cmd("canvas.pane_go", Anyone, Harmless, &[req("pane", Pane)], "Bring a pane up wherever it is, as picking it in the pane list does: its tab, its grid cell, or fitted on the canvas."),
    cmd("canvas.visual_live", Peer, Harmless, &[req("pane", Pane)], "Open a visual pane's drawing live, as double-clicking it does (visuals.open_live says where)."),
    cmd("canvas.browser_wake", Peer, Harmless, &[req("pane", Pane)], "Load a resting browser pane's page again. For the user the page is also entered."),
    cmd("canvas.sim_point", Peer, Changes, &[req("pane", Pane), req("udid", Id)], "Choose the device a sim pane shows: a simulator's udid or \"booted\"."),
    cmd("canvas.annotate_delete", User, Changes, &[req("pane", Pane), req("index", Whole)], "Delete one comment of the annotation open on a pane; undo brings it back. Only the user can run it."),
    cmd("canvas.comments_send_all", User, Changes, &[opt("to", Terminal)], "Send every waiting comment of the shown space to an agent (to, else the one they all go to). Only the user can run it."),
    cmd("canvas.pane_comment_edit", User, Changes, &[req("target", Object), req("id", Id), req("text", Text)], "Save one comment's text. Only the user can run it."),
    cmd("canvas.pane_comment_delete", User, Destroys, &[req("target", Object), req("id", Id)], "Delete one comment. Only the user can run it."),
    cmd("changes.reveal", Anyone, Harmless, &[req("path", Path)], "Show a changed file in the Changes tab and scroll to it. path is as the Changes segment lists it."),
    cmd("chat.draft", User, Harmless, &[req("text", Text)], "Put text in the orchestrator's prompt box, after what is there, without sending it. Only the user can run it."),
    cmd("pane.move", Anyone, Changes, &[req("pane", Pane), req("target", Pane), opt("edge", OneOf(&["left", "right", "top", "bottom"]))], "In a layout with tabs, move a pane to one side of another pane (edge), or without edge swap them."),
    cmd("panel.move_tab", User, Harmless, &[req("from", Whole), req("to", Whole)], "Move a tab of the tab row to another place; numbers are as in canvas.tab. Only the user can run it."),
    cmd("panel.resize", Anyone, Changes, &[req("side", OneOf(&["files", "chat"])), req("px", Number)], "Set the width of the files column or the orchestrator."),
    cmd("panel.spaces", Anyone, Changes, &[opt("open", Flag)], "Expand or collapse the spaces strip (default: toggle)."),
    cmd("panel.segment", Anyone, Changes, &[req("name", OneOf(&["files", "changes", "comments"]))], "Show Files, Changes or Comments in the file column."),
    cmd("window.fullscreen", User, Harmless, &[opt("on", Flag)], "Enter or leave full screen (default: toggle). Only the user can run it."),
    cmd("window.close", Orchestrator, Destroys, &[], "Close the window (on Linux, quits)."),
    cmd("window.shot", Anyone, Changes, &[req("path", Path)], "Save a picture of the whole window to a PNG, as `canopy shot` does. canvas.pane_shot saves one pane."),
    cmd("window.minimize", Anyone, Changes, &[], "Minimize the window."),
    cmd("window.maximize", Anyone, Changes, &[], "Maximize the window, or back."),
    cmd("canvas.pane_quote", Anyone, Changes, &[], "Send the selected PDF text to its wired agent, or add a comment to the selected image."),
    cmd("canvas.pdf_find", Anyone, Harmless, &[], "Toggle text search in the last selected PDF pane."),
    cmd("canvas.pdf_highlight", Anyone, Changes, &[], "Highlight selected PDF text, or toggle highlight mode."),
    cmd("canvas.pdf_copy_selection", Anyone, Changes, &[], "Copy the selected text in the PDF preview."),
    cmd("canvas.pdf_prev", Anyone, Harmless, &[], "Go to the previous page in the last selected PDF pane."),
    cmd("canvas.pdf_next", Anyone, Harmless, &[], "Go to the next page in the last selected PDF pane."),
    cmd("file.rename", Anyone, Changes, &[req("from", Path), req("to", Path)], "Rename a local file or folder."),
    cmd("file.copy", Anyone, Changes, &[req("from", Path), opt("to", Path), opt("into", Path)], "Copy a local file or folder to a path, or into a folder with an available name."),
    cmd("file.move", Anyone, Changes, &[req("from", Path), opt("to", Path), opt("into", Path)], "Move a local file or folder to a path, or into a folder with an available name."),
    cmd("file.mkdir", Anyone, Changes, &[req("path", Path)], "Create a local folder."),
    cmd("file.new", Anyone, Changes, &[req("path", Path)], "Create an empty local file."),
    cmd("file.trash", Orchestrator, Destroys, &[req("path", Path)], "Move a local file or folder to the system trash."),
    cmd("file.open", Anyone, Changes, &[req("path", Path)], "Open a local file in the system default app for its type."),
    cmd("file.reveal", Anyone, Harmless, &[req("path", Path)], "Show a local file or folder in the system file browser."),
    cmd("preview.external", Anyone, Changes, &[req("path", Path)], "Open a local image or PDF in macOS Preview."),
    cmd("canvas.pdf_zoom_out", Anyone, Harmless, &[], "Zoom out in the last selected PDF pane."),
    cmd("canvas.pdf_zoom_reset", Anyone, Harmless, &[], "Reset zoom in the last selected PDF pane: the page fits the pane's width again."),
    cmd("canvas.pdf_zoom_in", Anyone, Harmless, &[], "Zoom in in the last selected PDF pane."),
    cmd("canvas.pdf_clear", Orchestrator, Destroys, &[opt("pane", Pane)], "Clear all highlights in the named or last selected PDF pane."),
];

pub fn find(name: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.name == name)
}

/// A key's `name:value` shorthand: the value fills the first argument (a
/// number fills `index` when there is one; `true` and `false` fill a flag).
pub fn shorthand(c: &Command, value: &str) -> Value {
    let index = value.parse::<u64>().ok().filter(|_| c.args.iter().any(|a| a.name == "index"));
    match (index, c.args.first()) {
        (Some(i), _) => json!({ "index": i }),
        (None, Some(Arg { name, ty: Type::Flag, .. })) if value == "true" || value == "false" => json!({ (*name): value == "true" }),
        (None, Some(a)) => json!({ a.name: value }),
        (None, None) => Value::Null,
    }
}

/// A request as it will run: a 0.1.0 name renamed, `name:value` moved into the arguments, and a
/// number or bool given for plain text made text (released keys and mods may pass one).
/// Resolve before anything checks a request, so no check sees less than the run does.
pub fn resolve(name: &str, args: Value) -> Result<(String, Value), String> {
    let (name, mut args) = expand(name, args)?;
    if let (Some(c), Some(map)) = (find(&name), args.as_object_mut()) {
        for a in c.args.iter().filter(|a| matches!(a.ty, Type::Text | Type::Name)) {
            if let Some(v) = map.get_mut(a.name).filter(|v| v.is_number() || v.is_boolean()) { *v = Value::String(v.to_string()); }
        }
    }
    Ok((name, args))
}

fn expand(name: &str, args: Value) -> Result<(String, Value), String> {
    let name = crate::keys::current(name);
    let Some((n, v)) = name.split_once(':') else { return Ok((name, args)) };
    let Some(c) = find(n) else { return Ok((name, args)) };
    validate_args(c, &args)?;
    if c.args.is_empty() {
        return Err(format!("{n}: unexpected shorthand argument; valid arguments: none"));
    }
    let mut short = shorthand(c, v);
    if let (Some(short), Some(extra)) = (short.as_object_mut(), args.as_object()) {
        short.extend(extra.clone());
    }
    Ok((n.to_owned(), short))
}

/// Reject misspelled or mistyped arguments before a command can use its current-target default.
/// Null is the argument-free form used by keys and mods.
pub fn validate_args(c: &Command, args: &Value) -> Result<(), String> {
    let valid = if c.args.is_empty() { "none".into() } else { c.args.iter().map(|a| a.name).collect::<Vec<_>>().join(", ") };
    match args {
        Value::Null => Ok(()),
        Value::Object(args) => {
            let unknown: Vec<_> = args.keys().filter(|key| !c.args.iter().any(|a| a.name == key.as_str())).map(String::as_str).collect();
            if !unknown.is_empty() {
                return Err(format!("{}: unknown argument(s): {}; valid arguments: {valid}", c.name, unknown.join(", ")));
            }
            for a in c.args {
                // `resolve` turns a number or bool given for plain text into text.
                let as_text = |v: &Value| matches!(a.ty, Type::Text | Type::Name) && (v.is_number() || v.is_boolean());
                if args.get(a.name).is_some_and(|v| !v.is_null() && !a.ty.accepts(v) && !as_text(v)) {
                    return Err(format!("{}: argument {} must be {} (or null to omit it)", c.name, a.name, a.ty.expected()));
                }
            }
            Ok(())
        }
        _ => Err(format!("{}: arguments must be an object; valid arguments: {valid}", c.name)),
    }
}

/// The first missing required argument. Blank text is missing unless the argument is a [`Type::Name`].
pub fn missing(c: &Command, args: &Value) -> Option<&'static str> {
    c.args.iter().filter(|a| a.required).find(|a| match args.get(a.name) {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.trim().is_empty() && !matches!(a.ty, Type::Name),
        _ => false,
    }).map(|a| a.name)
}

/// The list as data, for `canopy commands` and mods.
pub fn listing() -> Value {
    Value::Array(
        COMMANDS
            .iter()
            .map(|c| {
                let args: Vec<Value> = c.args.iter().map(|a| json!({ "name": a.name, "required": a.required, "type": a.ty.label() })).collect();
                json!({ "name": c.name, "args": args, "about": c.about, "who": c.authority.who(), "effect": c.effect })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A value of `ty`.
    fn sample(ty: Type) -> Value {
        match ty {
            Type::Text | Type::Name | Type::Pane | Type::Terminal | Type::Space | Type::Id | Type::Path | Type::Url => json!("target"),
            Type::Whole | Type::TextOrWhole => json!(1),
            Type::Number => json!(1.5),
            Type::Flag => json!(true),
            Type::List(of) => json!([sample(*of)]),
            Type::Point => json!([1, 2.5]),
            Type::OneOf(words) => json!(words[0]),
            Type::Object | Type::TextOrObject => json!({}),
            Type::Any => json!(null),
        }
    }

    #[test]
    fn a_wrong_type_is_refused_for_every_type() {
        for (ty, bad) in [
            (Type::Text, json!(1)), (Type::Name, json!(false)), (Type::Pane, json!([])), (Type::Terminal, json!(3)),
            (Type::Space, json!({})), (Type::Id, json!(1)), (Type::Path, json!(true)), (Type::Url, json!(1)),
            (Type::Whole, json!(1.5)), (Type::Number, json!("1")), (Type::Flag, json!("true")),
            (Type::List(&Type::Text), json!(["a", 1])), (Type::Point, json!([1])), (Type::OneOf(&["a"]), json!("b")),
            (Type::Object, json!("{}")), (Type::TextOrWhole, json!(1.5)), (Type::TextOrObject, json!(1)),
        ] {
            assert!(!ty.accepts(&bad), "{ty:?} took {bad}");
            assert!(ty.accepts(&sample(ty)), "{ty:?}");
        }
        assert_eq!(validate_args(find("canvas.tab").unwrap(), &json!({"index": "2"})),
            Err("canvas.tab: argument index must be a whole number (or null to omit it)".into()));
        assert_eq!(shorthand(find("canvas.new").unwrap(), "true"), json!({"like": true}));
        // A number or bool where plain text is declared still runs, as text.
        assert_eq!(resolve("tab.rename", json!({"name": 2024})).unwrap().1, json!({"name": "2024"}));
        assert_eq!(resolve("canvas.space:1", Value::Null).unwrap().1, json!({"direction": "1"}));
    }

    /// The literal `run(...)` calls of the shipped mods and frame, with a value in place of each
    /// variable. The shipped keys are checked in src/mods/render_tests.rs.
    #[test]
    fn the_shipped_mods_calls_pass_the_types() {
        for (name, args) in [
            ("canvas.pane_set", json!({"pane": "p1", "props": {"text": "x"}})),
            ("canvas.create", json!({"point": [1.5, 2], "kind": "space", "folder": ""})),
            ("pane.focus", json!({"pane": "p1"})),
            ("memory.refresh", json!({})),
            ("canvas.pane_new", json!({"kind": "file", "path": "/a"})),
            ("canvas.pane_new", json!({"kind": "browser", "url": "/a"})),
            ("memory.review", json!({"action": "reject", "n": 1})),
            ("memory.review", json!({"action": "accept", "n": 1})),
            ("canvas.space", json!({"direction": "sp1"})),
            ("canvas.expand", json!({"terminal": "t1"})),
            ("preview.open", json!({"path": "/a"})),
            ("agent.focus", json!({"terminal": "t1"})),
            ("tab.select", json!({"id": "tb1"})),
            ("tab.close", json!({"id": "tb1"})),
            ("canvas.hand", json!({"on": true})),
            ("canvas.connect", json!({})),
            ("canvas.tile", json!({})),
            ("pane.equalize", json!({})),
            ("canvas.fit_all", json!({})),
            ("space.new", json!({"folder": "/a", "machine": "", "tab": "x", "argv": ["sh"]})),
            ("space.select", json!({"id": "sp1"})),
            ("space.close", json!({"id": "sp1", "confirmed": true})),
            ("terminal.peek", json!({"terminal": "t1"})),
            ("terminal.keep", json!({"terminal": "t1"})),
            ("terminal.kill", json!({"terminal": "t1"})),
            ("canvas.pane_color", json!({"pane": "p1", "color": "#3a78e8"})),
            ("layout.switch", json!({"name": "docked"})),
            ("layout.clone", json!({"name": "docked"})),
            ("app.theme", json!({"name": "x"})),
            ("file.open", json!({"path": "/a"})),
            ("file.reveal", json!({"path": "/a"})),
            ("file.trash", json!({"path": "/a"})),
            ("file.rename", json!({"from": "/a", "to": "/b"})),
            ("file.copy", json!({"from": "/a", "into": "/b"})),
            ("file.move", json!({"from": "/a", "into": "/b"})),
            ("file.new", json!({"path": "/a"})),
            ("file.mkdir", json!({"path": "/a"})),
            ("voice.key", json!({"provider": "openai", "key": "k"})),
            ("voice.key_remove", json!({"provider": "elevenlabs"})),
            ("panel.editor", json!({"path": "/a", "pane": null, "dirty": true})),
            ("panel.editor", json!({"path": "/a", "done": true, "plan_edit": 1})),
            ("files.branch_open", json!({"root": "/a", "branch": "b", "path": "c"})),
            ("terminal.open", json!({"folder": "/a"})),
            ("preview.external", json!({"path": "/a"})),
        ] {
            let c = find(name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(validate_args(c, &args), Ok(()), "{name} {args}");
        }
    }

    #[test]
    fn unknown_arguments_are_rejected_for_every_command() {
        for c in COMMANDS {
            let error = validate_args(c, &json!({ "typo": "target" })).unwrap_err();
            assert!(error.contains(c.name), "{error}");
            assert!(error.contains("unknown argument(s): typo"), "{error}");
            assert!(error.contains("valid arguments:"), "{error}");
            assert!(validate_args(c, &Value::Null).is_ok());
            assert!(validate_args(c, &json!({})).is_ok());
            assert!(validate_args(c, &json!(["target"])).is_err());
            let args: serde_json::Map<String, Value> = c.args.iter().map(|a| (a.name.into(), sample(a.ty))).collect();
            assert!(validate_args(c, &Value::Object(args)).is_ok(), "{}", c.name);
        }
        let close = find("space.close").unwrap();
        assert_eq!(validate_args(close, &json!({"space": "X", "confirmed": true})),
            Err("space.close: unknown argument(s): space; valid arguments: id, confirmed".into()));
        assert!(validate_args(close, &json!({"id": "X", "confirmed": true})).is_ok());
        assert!(validate_args(find("panel.editor").unwrap(), &json!({"path":"/tmp/file.rs", "dirty":true})).is_ok());
        // The space dialog's call; a missing `folder` once made every Create a silent no-op.
        let create = find("canvas.create").unwrap();
        assert!(validate_args(create, &json!({"kind": "space", "point": [1, 2], "name": "", "folder": "/tmp"})).is_ok());
    }

    #[test]
    fn pane_comments_accept_structured_targets_and_empty_drafts() {
        let target = json!({"kind":"plan","value":"/tmp/plan.md"});
        let add = find("canvas.pane_comment_add").unwrap();
        let mut args = json!({"target":target,"anchor":{"kind":"text","start":0,"end":4,"quote":"Plan"},"text":""});
        assert!(validate_args(add, &args).is_ok());
        assert_eq!(missing(add, &args), None);
        args["text"] = Value::Null;
        assert_eq!(missing(add, &args), Some("text"));
        assert!(validate_args(find("canvas.pane_comment_send").unwrap(), &json!({"target":target})).is_ok());
        assert!(validate_args(find("canvas.pane_open").unwrap(), &json!({"target":target})).is_err());
    }

    #[test]
    fn malformed_targets_cannot_fall_back_to_the_current_work() {
        for (name, arg) in [("tab.close", "id"), ("pane.close", "pane"), ("space.close", "id"), ("tab.new", "space"), ("terminal.show", "terminal"), ("pane.swap", "pane"), ("pane.swap", "target")] {
            let c = find(name).unwrap();
            for value in [json!(123), json!(false), json!([]), json!({"id": "target"})] {
                let error = validate_args(c, &json!({arg: value})).unwrap_err();
                assert!(error.contains(name) && error.contains(arg), "{error}");
            }
            // Null keeps its existing omitted-argument meaning for optional targets.
            for value in [Value::Null, json!("target")] {
                assert!(validate_args(c, &json!({arg: value})).is_ok());
            }
        }
    }

    #[test]
    fn file_commands_validate_path_arguments() {
        let copy = find("file.copy").unwrap();
        assert!(validate_args(copy, &json!({"from": "/a", "into": "/folder"})).is_ok());
        assert!(validate_args(copy, &json!({"from": "/a", "into": true})).is_err());
        assert!(validate_args(copy, &json!({"from": "/a", "destination": "/b"})).is_err());
        let rename = find("file.rename").unwrap();
        assert_eq!(missing(rename, &json!({"from": "/a"})), Some("to"));
    }

    #[test]
    fn names_are_unique_and_shorthand_fills_the_first_argument() {
        let mut names: Vec<&str> = COMMANDS.iter().map(|c| c.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), COMMANDS.len());
        assert_eq!(shorthand(find("tab.select").unwrap(), "3"), json!({ "index": 3 }));
        assert_eq!(shorthand(find("pane.split").unwrap(), "right"), json!({ "direction": "right" }));
        let move_ = find("space.move").unwrap();
        assert_eq!(missing(move_, &json!({ "id": " ", "index": 1 })), Some("id"));
        assert_eq!(missing(move_, &json!({ "id": "sp1", "index": 1 })), None);
        // Names are optional: none is Canopy's automatic one.
        assert_eq!(missing(find("space.new").unwrap(), &json!({})), None);
    }
}
