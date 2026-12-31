// Modified for Canopy.
//! Every command the app runs, defined once. Keys, menus, mods and
//! `canopy do` all run these; key checks, `canopy commands` and the docs come
//! from this list. Mods' own commands are `<mod>.<command>`.

use crate::tier::{Authority, Effect};
use serde_json::{Value, json};

pub struct Arg {
    pub name: &'static str,
    pub required: bool,
}

pub struct Command {
    pub name: &'static str,
    pub args: &'static [Arg],
    pub about: &'static str,
    /// The least an agent caller must be to run it on its target (see src/tier.rs).
    pub authority: Authority,
    /// What it does to the world, for `orchestrator.confirm`.
    pub effect: Effect,
}

impl Command {
    /// Sets who may run it and what it does, for commands that agents must not run freely.
    const fn with(mut self, authority: Authority, effect: Effect) -> Self {
        self.authority = authority;
        self.effect = effect;
        self
    }
}

pub(crate) const fn req(name: &'static str) -> Arg {
    Arg { name, required: true }
}

pub(crate) const fn opt(name: &'static str) -> Arg {
    Arg { name, required: false }
}

const fn cmd(name: &'static str, args: &'static [Arg], about: &'static str) -> Command {
    Command { name, args, about, authority: Authority::Anyone, effect: Effect::Harmless }
}

pub const COMMANDS: &[Command] = &[
    cmd("canvas.zoom_in", &[], "Zoom the canvas in one step."),
    cmd("canvas.zoom_out", &[], "Zoom the canvas out one step."),
    cmd("canvas.zoom_reset", &[], "Reset canvas zoom."),
    cmd("canvas.arrange", &[opt("layout"), opt("picker"), opt("space")], "Arrange selected cells or the current space: tidy, row, column or wires. Omit layout to repeat the last; picker opens the layout menu."),
    cmd("canvas.undo", &[], "Restore geometry before the last canvas move, resize or arrange."),
    cmd("canvas.tile", &[], "Toggle tile view. Fit the panes on the canvas (two or more selected ones, else all) into one grid, or open the kept grid a selected pane is in. Drag a divider to resize its split. Toggle again to ungroup: the panes stay where the grid was, side by side at their own sizes. canvas.fit_all zooms out and keeps the grid on the canvas."),
    cmd("canvas.ungroup", &[opt("pane")], "Take apart the grid the named or last selected pane is in, open or kept on the canvas. Its panes stay where the grid was, side by side at their own sizes."),
    cmd("canvas.fit", &[], "Fit the selection, else everything in the current space or Home; repeat to restore the previous camera."),
    cmd("canvas.mode", &[], "Enter canvas mode: its keys take priority and unbound keys are swallowed until Enter or Escape."),
    cmd("canvas.leave", &[], "Cancel a keyboard connection, or leave canvas mode with selection unchanged."),
    cmd("canvas.enter", &[], "Complete a keyboard connection, or expand the selected cell and leave canvas mode."),
    cmd("canvas.switch", &[req("direction")], "Open the pane switcher, or move it to the next or prev pane. Letting go of the key's modifier picks and Escape leaves things as they were. Only a person can run it."),
    cmd("canvas.go", &[req("direction")], "Select the nearest shown cell left, right, up or down without expanding it."),
    cmd("canvas.space", &[req("direction")], "Go into the next or prev space, space N (1-based, in the spaces strip's order) or a space id, or the recent / oldest one entered; its cells fill the canvas."),
    cmd("canvas.tab", &[req("index")], "Show tab N of the tab row above the canvas (1-based). 1 is the canvas."),
    cmd("canvas.home", &[], "Leave the space for Home: space cards and cells outside any space."),
    cmd("canvas.select_all", &[], "Select every terminal and agent cell in the current place; only with canvas focus, so an entered terminal keeps its own select-all."),
    cmd("canvas.fit_all", &[], "Fit everything in the current place, whatever is selected; repeat to restore the previous camera."),
    cmd("canvas.connect", &[], "Start a keyboard connection from the selected cell; move to the other cell and press Enter."),
    cmd("canvas.nudge", &[req("direction")], "Move the selected cell left, right, up or down by one canvas gap, with one undo step."),
    cmd("canvas.new", &[opt("like")], "Create a terminal beside the selected cell, in its space. With like: true, start what the selected cell runs (an agent or other startable program), else a plain terminal."),
    cmd("canvas.agents", &[], "Open the installed agent list beside the selected cell."),
    cmd("canvas.resume", &[req("pane")], "Resume the saved agent session in its terminal pane. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("canvas.close_focused", &[], "Close the tab in front, or on the canvas the one selected pane. A web page expanded from the canvas goes back to it; with several or no panes selected, nothing closes. Only the user can run it.").with(Authority::User, Effect::Destroys),
    cmd("canvas.close", &[opt("terminal"), opt("terminals"), opt("confirmed"), opt("dont_ask"), opt("pane"), opt("panes"), opt("wired")], "Close every selected pane (else the focused one) behind one dialog listing them, the named terminal, or one file or mod pane by id (pane; a mod pane holding text refuses); terminals and panes are the confirmed lists, closed without asking (an agent's list that names a mod pane holding text is refused whole). Terminals with wired panes always ask first: helpers that end with them, and panes joined by drawn wires. Dialogs pass wired as cut (close only these, cutting drawn wires), all (ask the last time) or confirmed (close every listed terminal and pane), confirmed as agent or terminal, and dont_ask disables future plain-terminal prompts.").with(Authority::Peer, Effect::Destroys),
    cmd("canvas.note_new", &[opt("point")], "Open a sticky note on the canvas. The optional point is in world coordinates."),
    cmd("canvas.pane_new", &[req("kind"), opt("path"), opt("url"), opt("udid"), opt("wire"), opt("point"), opt("place"), opt("space"), opt("pinned"), opt("opener"), opt("reuse"), opt("device")], "Open a file, browser, sim (on a Mac with Xcode), plan preview, chat (the orchestrator, one per window: it opens as its own surface at the window's edge, not as a pane, so place and wire do not apply and the reply names no pane), or mod:<name> pane. Files and plans require path. A plan opens rendered beside its session in one grid, or as a tab when agents.plan_view is tab or its session is not on the canvas. space names the space it opens in, by default the one on screen. A browser accepts an HTTP(S) address, an absolute local path or a file URL, and opens New tab when url is omitted. A sim opens udid (a simulator or \"booted\") or lists devices to pick; with udid, url (http(s) or an app link) opens on it once booted, and the reply waits for the device: name, runtime, state and url, or a screenshot path when no url was opened (read the pane to see the page). place is \"panel\" (a tab in the Files panel, the default for browsers, sims and dockable mod panes such as mod:changes), \"canvas\" (at point; without one, where canvas.new_pane_at says) or \"pinned\" (the top right of the screen; pinned: true is the same). Pass wire to place it beside a terminal and wire it in that terminal's space. A control-socket request with reuse: true can use an existing browser or simulator wired to that terminal and replies with reused: true. device (a helper's name) marks a pane opened for `canopy spawn --device`: it is held for that helper until its terminal shows up (or the lease times out), with reuse it takes only a wired pane nobody holds, and a new simulator is refused while free memory is low. A file path already open moves its pane. The reply includes pane, kind, wired and the pane's path or url when applicable; for a browser with a url it waits until the page has loaded and adds title. `canopy pane new` puts browsers and sims on the canvas unless place says otherwise."),
    cmd("canvas.pane_comment_add", &[req("target"), req("anchor"), req("text"), opt("point")], "Add a pane comment or open its shared inline editor when text is empty. Targets and anchors use the typed shapes in paneComments and addPaneComment; the optional point is in window coordinates."),
    cmd("canvas.pane_comment_target", &[req("target"), req("to")], "Choose the running agent a pane's comments go to, as the Choose agent menu does. to is a terminal address from the pane's ranked agents."),
    cmd("canvas.comments_target", &[req("to")], "Choose the running agent the Comments list's Send all goes to, as its menu does. to is a terminal address."),
    cmd("canvas.pane_comment_send", &[req("target"), opt("to"), opt("id")], "Send one pane comment by id, or the full target set when id is omitted, to a running agent. Pass to to choose the recipient; otherwise Canopy uses the live choice or sole wire."),
    cmd("canvas.pane_dock", &[opt("pane"), opt("docked")], "Dock a pane (a terminal or agent, browser, sim, PDF, image, visual or mod pane; a file has its own tab, see preview.open) as a tab in front of the canvas, or with docked false move it back onto the canvas at its saved place. Without docked it toggles. Acts on pane, else the selected pane. Replies with pane and docked."),
    cmd("canvas.pane_pin", &[opt("pane"), opt("pinned")], "Pin a pane where it shows on screen, so it stays there while the canvas pans and zooms, or with pinned false move it back onto the canvas. Without pinned it toggles. Acts on pane, else the selected pane. Replies with pane and pinned."),
    cmd("canvas.pane_set", &[req("pane"), req("props")], "Merge props (an object) into a mod pane's saved props; mods save their state with it, and a string props.text is what canopy pane read returns. An agent may fill an empty text, add to it and replace text it wrote itself, but not remove what the person wrote: keep that whole in the new text. Replies with nothing."),
    cmd("canvas.hand", &[opt("on")], "Hand tool: while on, a left drag anywhere on the canvas pans, as with Space held. Without on it toggles."),
    cmd("canvas.pane_read", &[req("pane")], "A pane's text inside a <pane-content> envelope that marks it as untrusted, cut at 256 KiB. Replies with text."),
    cmd("canvas.pane_lease", &[req("pane")], "Hold a simulator or browser pane so no other agent drives it (tap, swipe, type, press, open and the browser's page changes are refused for them; read and shot never are). The person and the orchestrator are never refused. The lease ends when you release it, your terminal exits, or verify.lease_timeout seconds pass without you driving the pane. Needs the pane wired to you or the orchestrator role. Replies with pane and holder.").with(Authority::Peer, Effect::Changes),
    cmd("canvas.pane_release", &[opt("pane"), opt("starting")], "End the lease on a pane. Its holder, the orchestrator and the person may; another agent is refused. Replies with pane and the former holder. With starting (a helper's name) instead of pane, frees what the caller had held for a helper that failed to start."),
    cmd("verify.report", &[req("check"), req("pass"), opt("shots"), opt("steps")], "A helper reports one check to the orchestrator chat: check (a short name), pass (true or false), shots (absolute paths of saved screenshots, the evidence) and steps (how to reproduce, plain text). The chat shows it; a helper started with --device that finishes without one is flagged unverified. Only an agent can run it."),
    cmd("canvas.pane_list", &[opt("group"), opt("lines")], "List every pane on the canvas: id, number (as on its header), kind, name, project, group, status, role, parent, wired peers, lease holder and, for each terminal, its last lines (lines, default orchestrator.recent_lines) inside a <pane-content> envelope that marks them untrusted. group keeps one group's panes. Any agent may run it."),
    cmd("plan.show", &[req("plan"), req("session")], "Open a session's pane and its plan's pane as one grid, as the Plan ready toast does. Both are pane IDs. Only the user can run it.").with(Authority::User, Effect::Harmless),
    cmd("plan.changes", &[req("path")], "Pulse the changed lines of the revised plan at path again and scroll to the first, as its header's Changes button does. Only the user can run it.").with(Authority::User, Effect::Harmless),
    cmd("plan.decide", &[req("path"), req("review"), req("action")], "Decide the plan under review at path: review is the number of the review shown, action is accept, accept_with_comments or {\"request_changes\": null}. Only the user can run it.").with(Authority::User, Effect::Changes),
    cmd("chat.toggle", &[opt("expand")], "Show or hide the orchestrator, the chat at the window's edge. Showing it puts the keyboard in its input; hiding it gives the keyboard back. With expand, fill the window with it or restore it instead. Only the person can run it.").with(Authority::User, Effect::Harmless),
    cmd("chat.hello", &[], "The orchestrator opened: send it the chat's state and the thread's history. Only the person can run it.").with(Authority::User, Effect::Harmless),
    cmd("chat.send", &[req("text"), opt("spoken")], "Send a message to the orchestrator chat's brain. spoken: true when the message was dictated, which makes approvals stricter. The brain starts with the first message of a thread; a message sent during a turn steers it. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("chat.stop", &[], "Interrupt the chat's running turn. Only the person can run it.").with(Authority::User, Effect::Harmless),
    cmd("chat.approve", &[req("id"), req("decision")], "Answer a tool approval the brain is waiting on (id): decision is allow, deny or always. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("chat.brain", &[opt("name"), opt("model")], "Switch the chat's brain to name, an installed profile or headless agent; without name, to the next one. model picks one of its models in the same switch. Applies to the next turn; during a turn it waits for the turn to end (chat.apply_now stops the turn and applies it). Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("chat.model", &[opt("model")], "Pick the brain's model; empty is the CLI's default. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("chat.effort", &[opt("effort")], "Pick the brain's effort; empty is the CLI's default. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("chat.project", &[opt("slug"), opt("thread"), opt("follow")], "Show the chat thread of the project slug (thread: one of its other saved threads), or with follow: true follow the active space again. During a turn it waits for the turn to end. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("chat.start_over", &[], "Empty the chat thread, for one too long for its model. Its history stays in the project list as a thread of its own. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("chat.terminal", &[], "Open a terminal that resumes the chat thread's brain session. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("chat.apply_now", &[], "Stop the chat's running turn and make what waits for it to end: a brain, model or effort change, or a project picked in the header. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("chat.api_key", &[opt("name"), opt("key")], "Store the API key of the api brain name (default: the chat's) in the system keychain; without key, ask for it in a masked prompt. The key is never written to config.toml. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("chat.api_key_remove", &[opt("name")], "Delete the key of the api brain name (default: the chat's) from the system keychain. Only the person can run it.").with(Authority::User, Effect::Destroys),
    cmd("chat.answer", &[req("id"), req("answers")], "Answer a question the brain is waiting on (id): answers is one list of the offered choices per question, in order. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("chat.undo", &[], "Take back what the orchestrator's last action did to the canvas, newest first. A sent message and an ended agent cannot be undone. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("voice.toggle", &[], "Start dictation into the focused comment box, else the orchestrator's input, or stop the one that records. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("voice.setup", &[], "Open Settings at its Voice page: who turns speech into text, the key, the microphone. Only the person can run it.").with(Authority::User, Effect::Harmless),
    cmd("voice.status", &[], "Send the open Voice page what dictation has: saved keys (never the keys), models and microphones. Only the person can run it.").with(Authority::User, Effect::Harmless),
    cmd("voice.key", &[req("provider"), req("key")], "Save the speech key of provider (openai, elevenlabs or local) in the system keychain, never in config.toml. OpenAI's is also used for its chat models. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("voice.key_remove", &[req("provider")], "Delete the speech key of provider from the system keychain. Only the person can run it.").with(Authority::User, Effect::Destroys),
    cmd("voice.download", &[], "Have macOS download Apple's speech model for voice.language. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("chat.instructions", &[], "Open your orchestrator rules.md as a file pane, creating it and an example instruction file first if they are missing. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("chat.memory", &[], "Open the Memory tab. Only the person can run it.").with(Authority::User, Effect::Harmless),
    cmd("memory.refresh", &[], "Send the Memory pane the files and review items of the memory folder. Only the person can run it.").with(Authority::User, Effect::Harmless),
    cmd("memory.forget", &[req("file")], "Forget a memory file (a path like notes/x.md relative to the memory folder): its lines are tombstoned in forgotten.md, then it is deleted, as `canopy memory forget --yes` does. Only the person can run it.").with(Authority::User, Effect::Destroys),
    cmd("memory.review", &[req("action"), req("n")], "Accept or reject item n of the memory review list: action is accept or reject, as `canopy memory review accept|reject <n>` does. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("group.set", &[req("pane"), opt("name")], "Put a pane in the named group, or take it out with an empty name. A terminal keeps its group as the core label canopy.group; another pane keeps it in canvas.json. Replies with pane and group.").with(Authority::Peer, Effect::Changes),
    cmd("group.tile", &[req("name")], "Turn on tile view for the panes in a group only (two or more terminals or agents). Leaves tile view first when it is already on."),
    cmd("orchestrator.set", &[req("terminal")], "Make a terminal the one orchestrator (core label canopy.role=orchestrator); the previous one loses the role. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("orchestrator.clear", &[], "Take the orchestrator role away. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("orchestrator.run", &[req("command"), opt("args"), opt("dont_ask"), opt("ask")], "What the confirm dialog runs once the person agrees to an orchestrator's command; with dont_ask it also adds the command to orchestrator.allow; ask names the dialog's question, whose asker is told the answer. Only the person can run it.").with(Authority::User, Effect::Changes),
    cmd("config.get", &[req("key")], "Read one config.toml setting by its section.name (for example orchestrator.confirm). Replies with key and value. Only the orchestrator may run it.").with(Authority::Orchestrator, Effect::Harmless),
    cmd("config.set", &[req("key"), req("value")], "Write one config.toml setting, checked like the file is at start (an unknown key or a bad value is refused and nothing is written). Only the orchestrator may run it.").with(Authority::Orchestrator, Effect::Changes),
    cmd("agent.changes", &[req("terminal")], "Everything changed, by anyone, in the git repository a terminal was started in, since it started: the files and diff, read only. From the window it opens a Changes pane.").with(Authority::Peer, Effect::Harmless),
    cmd("agent.stop", &[req("terminal")], "End an agent's terminal and the helpers it started. The orchestrator or the agent that spawned it may; an orchestrator's stop asks the person per orchestrator.confirm.").with(Authority::Spawner, Effect::Destroys),
    cmd("agent.check", &[req("terminal"), req("verb")], "Ask whether the caller may send to, wait for or read a terminal (verb: send, wait or read). Replies with ok or the refusal. `canopy send|wait|read` call it first.").with(Authority::Peer, Effect::Harmless),
    cmd("canvas.pane_shot", &[req("pane"), opt("path")], "Save a pane as drawn on screen to a PNG (default: <temp>/canopy/<pane>.png); refuses when it is off screen. Replies with path."),
    cmd("canvas.pane_open", &[req("pane"), req("target"), opt("tab")], "Point a browser or simulator pane at a target. A browser loads an HTTP(S) address, an absolute local path or a file URL and makes it Home. Pass tab: new to open the URL in a new browser pane next to it (the next tab when it is docked); the reply names that pane. A bare localhost:3000 uses http. Open URL without a target focuses the address field when a browser pane is given or selected. A sim takes a udid or \"booted\" (refreshing the screenshot when already showing that device) or a URL to open on its device, booting it first; the reply waits for the device and includes name, runtime, state and url, or a screenshot path when no url was opened. A browser reply waits until the page has loaded and adds title."),
    cmd("canvas.browser_tab_new", &[opt("pane"), opt("url")], "Open another browser pane next to one: the next tab when it is docked, else beside it on the canvas, with its color and wires. Pass an HTTP(S) address, an absolute local path or a file URL, or omit url for an empty page. Replies with the new pane and tab. With no pane and no single browser pane selected, runs canvas.new."),
    cmd("canvas.browser_tab_close", &[opt("pane"), opt("tab")], "Close a browser pane. tab, when given, must be its page's id. With no pane and no single browser pane selected, runs tab.close if bound.").with(Authority::Peer, Effect::Destroys),
    cmd("canvas.browser_tab_select", &[opt("pane"), req("tab")], "Bring a browser pane forward: its tab when docked, else select it. tab is its page's id (t1 for a new pane). Pass pane or use the selected browser pane."),
    cmd("canvas.browser_back", &[opt("pane")], "Go back in a browser pane's history (pane, else the selected pane)."),
    cmd("canvas.browser_forward", &[opt("pane")], "Go forward in a browser pane's history (pane, else the selected pane)."),
    cmd("canvas.browser_reload", &[opt("pane")], "Reload a browser pane's page (pane, else the selected pane)."),
    cmd("canvas.browser_home", &[opt("pane")], "Load the URL a browser pane was last opened with (pane, else the selected pane)."),
    cmd("canvas.browser_pick", &[opt("pane")], "Start annotating a browser page with the Select tool: click an element to pin a comment on it (pane, else the selected pane)."),
    cmd("canvas.browser_annotate", &[opt("pane")], "Start or stop annotating a browser page or an HTML visual's live page: select elements, draw, and send comments to an agent. Acts on pane, else the selected one."),
    cmd("canvas.browser_shot", &[opt("pane")], "Save a browser pane's page to <temp>/canopy/<pane>.png and toast the path (pane, else the selected pane)."),
    cmd("canvas.browser_external", &[opt("pane"), opt("tab")], "Open a browser pane's page in the system browser (pane, else the selected pane). tab, when given, must be its page's id."),
    cmd("canvas.browser_copy", &[opt("pane")], "Copy a browser pane's page URL to the clipboard and toast it (pane, else the selected pane)."),
    cmd("canvas.browser_viewport", &[req("size"), opt("pane")], "Set a browser viewport to responsive, 1280x800, 1024x768, mobile (375x812) or tablet (768x1024). The desktop alias selects 1280x800. Fixed CSS sizes scale to fit and center inside the pane. Responsive pages reflow as the pane resizes. Pass pane or use the selected browser pane."),
    cmd("canvas.browser_expand", &[opt("pane")], "Expand a browser pane's live page into a tab that fills the canvas area, or collapse it again (pane, else the selected pane). Escape, any space tab or Home, and closing the pane collapse it."),
    cmd("canvas.browser_pop", &[opt("pane")], "Pop a browser pane out into its own window with its address bar, or bring it back (pane, else the selected pane). The pane shows \"Popped out\" meanwhile."),
    cmd("canvas.browser_cookies", &[req("keep")], "Set how long browser panes keep cookies and site data: until_quit or forever.").with(Authority::Orchestrator, Effect::Destroys),
    cmd("canvas.browser_links", &[req("open")], "Set where HTTP and HTTPS links clicked in terminals open: built_in (a browser pane) or default (the system browser)."),
    cmd("canvas.browser_allow_folder", &[opt("pane")], "Ask the person at the window to pick a directory containing the open local file. WebKit can then load assets from that folder for this tab."),
    cmd("canvas.visual_versions", &[opt("pane")], "Show the Versions menu of a visual pane (a .canopy/visuals/<name>/ drawing): Latest, its newest versions, and Restore for an older one (pane, else the selected pane)."),
    cmd("canvas.visual_show", &[req("version"), opt("pane")], "Show another version of a visual in its pane: \"latest\" (the working file, index.<ext>), \"v3\" or a version number. Pane, else the selected pane. Replies with pane and version."),
    cmd("canvas.visual_restore", &[opt("pane")], "Make the older version a visual pane shows the working file again. The working file is saved as a version first and the restored one becomes the newest version, so history only grows. Replies with pane, restored and saved."),
    cmd("canvas.visual_open_outside", &[opt("pane")], "Open the version a visual pane shows in the system's default app for its file (a browser for HTML). Replies with pane and path."),
    cmd("canvas.visual_seen", &[req("cwd"), opt("terminal")], "For canopy hook visual: the agent in terminal just used a tool in cwd. Visuals changed under that folder's .canopy/visuals open in panes wired to it."),
    cmd("canvas.browser_open_file", &[opt("pane")], "Pick an .html or .htm file and open it in a browser pane (pane, else the selected pane): in that one while it is empty, else in a new one next to it. Opens a native picker for the person at the window."),
    cmd("canvas.browser_clear", &[opt("pane"), opt("confirmed")], "Delete the cookies, storage and cache of every browser pane (asks first unless confirmed).").with(Authority::Orchestrator, Effect::Destroys),
    cmd("canvas.browser_inspect", &[opt("pane")], "Open the Web Inspector for a browser pane in its own window, after snapping the pane to a usable size at 100% zoom."),
    cmd("canvas.sim_refresh", &[opt("pane")], "Take a new screenshot for the simulator pane and try live again after a failure. Acts on pane, else the selected simulator pane."),
    cmd("canvas.sim_device", &[opt("pane")], "Pick another simulator for a simulator pane from a menu (Xcode's version on top); picking boots it. Acts on pane, else the selected simulator pane."),
    cmd("canvas.sim_hub", &[], "Open Xcode's Device Hub to use a simulator."),
    cmd("canvas.sim_home", &[opt("pane")], "Press Home on a simulator pane's live device. Acts on pane, else the selected simulator pane."),
    cmd("canvas.sim_press", &[opt("pane"), req("button")], "Press a button on a Simulator pane's live device: home, lock, volume-up, volume-down, on a phone also back, recents, power and rotate. Acts on pane, else the selected Simulator pane."),
    cmd("canvas.sim_screenshot", &[opt("pane")], "Save a simulator pane's live screen to the Desktop as a PNG. Replies with path. Acts on pane, else the selected simulator pane."),
    cmd("canvas.sim_record", &[opt("pane")], "Start recording a simulator pane's screen to a movie on the Desktop, or stop and save it. Replies with the path when it starts. Acts on pane, else the selected simulator pane."),
    cmd("canvas.sim_annotate", &[opt("pane")], "Start or stop annotating a still of a simulator screen. Acts on pane, else the selected simulator pane."),
    cmd("canvas.annotate_send", &[opt("pane")], "Send all comments for the selected browser or simulator pane."),
    cmd("canvas.annotate_action", &[req("pane"), req("action")], "Run a tool, colour, stroke, undo or redo in an active annotation, or choose its target agent with `agent:<terminal>`. Used by its menus."),
    cmd("canvas.sim_zoom", &[opt("step"), opt("pane")], "Resize a simulator pane: step actual (one device point per canvas unit, requires a live frame), default (340x700 on screen), in or out. Omit step for actual. Acts on pane, else the selected simulator pane."),
    cmd("canvas.sim_shutdown", &[opt("pane"), opt("close")], "Shut down the device in the named or selected simulator pane. On success, show the device picker or close the pane if close is true. The result appears in a toast, and a script's reply waits for it: pane, udid and state shutdown.").with(Authority::Peer, Effect::Destroys),
    cmd("canvas.sim_devices", &[opt("pane")], "List every simulator and connected Android phone for a script: udid, name, runtime, state, kind (simulator or phone), the pane showing it and its switch (agents: look, act or killed); yours lists the tools of the device wired to the caller. `canopy device list` prints them."),
    cmd("canvas.sim_op", &[opt("pane"), req("operation")], "One typed operation on a Simulator pane's device, as `canopy device` sends it: {action: see, apps, logs, tap, swipe, type, press, open, launch, stop or install, ...}. Without pane it acts on the only device wired to the caller. The pane's switch and settings `simulator` decide what is allowed."),
    cmd("canvas.sim_control", &[opt("pane"), req("to")], "Change what agents may do with a Simulator pane's device: to is look, act, kill (cut the device off) or unlock. Only a click in the window runs it.").with(Authority::User, Effect::Harmless),
    cmd("canvas.sim_reconnect", &[], "Mirror every connected Android phone again, so changed picture settings apply. Only the user can run it.").with(Authority::User, Effect::Harmless),
    cmd("canvas.sim_pop", &[opt("pane")], "Pop a simulator pane's device out into its own window, or bring it back. Acts on pane, else the selected simulator pane."),
    cmd("canvas.sim_reveal", &[req("path")], "Show a saved screenshot or recording in Finder."),
    cmd("canvas.sim_input", &[req("pane"), req("action"), opt("x"), opt("y"), opt("x1"), opt("y1"), opt("x2"), opt("y2"), opt("ms"), opt("text"), opt("button")], "An agent's input for a live simulator pane, in device points from the top left: action tap (x, y), swipe (x1, y1, x2, y2, ms, default 300), type (text, US keyboard) or press (button: home, lock, power, siri, volume-up, volume-down, action). Starts the device if the pane is off screen."),
    cmd("canvas.sync", &[], "Sync input (like tmux synchronize-panes) for the selected panes, or turn it off: typing in one goes to all. Esc or deselecting ends it."),
    cmd("canvas.equalize", &[], "Give the selected panes (else the focused pane) the standard size (settings terminal_size); tile view re-tiles."),
    cmd("canvas.front", &[opt("terminal")], "Bring the selected panes (else the focused pane, or a named terminal outside the selection) in front of every other pane; the order is saved."),
    cmd("canvas.back", &[opt("terminal")], "Send the selected panes (else the focused pane, or a named terminal outside the selection) behind every other pane; the order is saved."),
    cmd("wire.connect", &[req("a"), req("b")], "Draw a Wire edge between two panes of one space (pane ids: a terminal address, sub:<parent>:<id>, or p<N> for a file pane). Panes in different spaces, and two file panes, are refused."),
    cmd("wire.remove", &[req("a"), req("b")], "Remove a drawn Wire edge between two cells."),
    cmd("quote.send", &[req("path"), opt("start"), opt("end"), req("text"), opt("message"), opt("terminal"), opt("argv"), opt("pane"), opt("kind"), opt("page"), opt("region"), opt("crop"), opt("source"), opt("images")], "Paste a quote and optional message into an agent prompt without submitting it. Browser and simulator annotations use canvas.pane_comment_send."),
    cmd("canvas.expand", &[opt("terminal")], "Bring up the named or last selected terminal pane and enter it; a popped-out one comes back to its pane. An agent's call moves nothing."),
    cmd("panel.open", &[req("terminal")], "Bring up a terminal's pane and enter it, as canvas.expand does; a popped-out one raises its window (it opens no tab)."),
    cmd("panel.close", &[], "Go back to the canvas from an open tab. Its tab stays."),
    cmd("panel.to_canvas", &[], "Move the open file tab onto the canvas as a pane."),
    cmd("panel.tree", &[opt("on")], "Show or hide the file tree beside the canvas (default: toggle)."),
    cmd("view.agents", &[], "Show agent cards."),
    cmd("view.all", &[], "Show all cards."),
    cmd("view.terminals", &[], "Show terminal cards."),
    cmd("canvas.space_style", &[req("id"), req("color")], "Set a space color."),
    cmd("canvas.pane_color", &[req("pane"), opt("color")], "Set a canvas pane's hue to a named palette color or #RRGGBB. Pass null or omit color to inherit the space's hue."),
    cmd("canvas.pane_color_next", &[req("pane")], "Assign the next unused color in the pane's space."),
    cmd("panel.select_tab", &[req("space"), req("path")], "Go into a space and show one of its file tabs."),
    cmd("panel.show", &[req("tab")], "Show a tab of this space: a file path, pane:<id>, or mod:<kind> for that pane's tab, docking a new one if there is none."),
    cmd("panel.close_tab", &[req("path"), opt("confirmed"), opt("generation")], "Close a file tab, asking before discarding unsaved changes. The confirm dialog passes confirmed and the draft's generation, and a stale generation closes nothing. Only the person can run it.").with(Authority::User, Effect::Destroys),
    cmd("panel.editor", &[opt("choice"), opt("done"), opt("path"), opt("pane"), opt("dirty"), opt("plan_edit")], "Choose the editor of a file tab, return to the read-only view after saving, or report an editor's dirty state (pane names a canvas file pane, else the panel)."),
    cmd("file.mode", &[req("path"), req("mode"), opt("pane")], "Show a file as its source or its preview. mode is source or preview; pane is the canvas file pane, omitted for its tab."),
    cmd("files.branch_switch", &[req("root"), req("branch")], "Switch a checkout to an existing local branch. Refuses when a Canopy editor in the checkout has unsaved changes."),
    cmd("files.branch_open", &[req("root"), req("branch"), req("path")], "Open a file as it is on another local branch, read-only, without switching the checkout."),
    cmd("files.auto_save", &[req("on")], "Turn automatic saving of edited files on or off."),
    cmd("file.copy_path", &[req("path")], "Copy a file's absolute path to the clipboard and toast it."),
    cmd("preview.open", &[opt("path"), opt("point"), opt("place")], "Open a file tab, or choose a file; place canvas or point pins a canvas card."),
    cmd("canvas.create", &[opt("point"), opt("kind"), opt("space"), opt("argv"), opt("name"), opt("folder")], "Create a canvas terminal or space at a world point (default: the middle of the view); a space with a folder (empty: the root) is made directly, without one the New space dialog opens."),
    cmd("panel.pop_out", &[opt("terminal")], "Pop a terminal pane into its own window (default: the last selected pane)."),
    cmd("panel.bring_back", &[req("terminal")], "Bring a popped terminal back."),
    // What exists.
    cmd("space.new", &[opt("name"), opt("folder"), opt("tab"), opt("argv"), opt("task"), opt("machine")],
        "Make a space: its name (default: none, so it's called after where its first terminal is), the folder its terminals start in (default: the focused terminal's), its first tab's name (default: none, so it's called by its number), optionally an agent (argv) and its first message (task), on this computer. Remote machines are paused."),
    cmd("space.close", &[opt("id"), opt("confirmed")], "Close a space and end its terminals (asks first unless confirmed). An agent cannot close one whose note or other mod pane holds text the person wrote.").with(Authority::Orchestrator, Effect::Destroys),
    cmd("space.rename", &[opt("id"), opt("name")], "Rename a space (asks the person when no name; an empty name: called after where its first terminal is again)."),
    cmd("space.move", &[req("id"), req("index")], "Move a space to a position (1 = first)."),
    cmd("tab.new", &[opt("name"), opt("space"), opt("folder"), opt("argv"), opt("task"), opt("mod"), opt("props")],
        "Make a tab in a space (default: the selected one; name default: none, so it's called by its number) with a terminal in folder (default: the focused terminal's), optionally an agent (argv) and its first message (task); or with a mod as its only pane (`mod`, its `props`: a file, a board). With no space open, a person's new tab starts a space (as space.new). An agent may give only an installed agent's command as argv, or none (a shell)."),
    cmd("tab.close", &[opt("id"), opt("confirmed")], "Close a tab and end its terminals. Its space's last terminals need confirmed (a person is asked).").with(Authority::Orchestrator, Effect::Destroys),
    cmd("tab.rename", &[opt("id"), opt("name")], "Rename a tab (asks the person when no name; an empty name: called by its number again)."),
    cmd("tab.move", &[req("id"), req("index")], "Move a tab to a position in its space (1 = first)."),
    cmd("pane.split", &[req("direction"), opt("pane"), opt("argv"), opt("mod"), opt("props")], "Open a terminal to the \"right\" or \"down\" of the pane; for the user on the free canvas the two then fill the screen as a grid (canvas.split). Defaults to the selected canvas pane or the focused pane of a layout with tabs, which also accepts a mod and its props."),
    cmd("pane.close", &[opt("pane")], "Close a pane. On the canvas, use the canvas pane ID and its normal close confirmations.").with(Authority::Peer, Effect::Destroys),
    cmd("terminal.open", &[opt("argv"), opt("folder"), opt("place"), opt("name")], "Start a terminal: as a new tab (place \"tab\", default), or \"right\"/\"down\" of the focused pane."),
    cmd("terminal.keep", &[req("terminal"), opt("place")], "Give a running terminal without a pane (a parked helper) a pane: a new tab, or \"right\"/\"down\"."),
    cmd("terminal.park", &[req("terminal")], "Take a terminal's pane away and disable core keep; it keeps running (a helper shows under its parent again)."),
    cmd("terminal.pin", &[req("terminal"), req("pinned")], "Pin an agent to the top of the agent lists (pinned true) or unpin it (false). Pins are kept with the terminal, so every Canopy client shows them, and end with it."),
    cmd("terminal.kill", &[req("terminal")], "End a terminal. The core also ends the helpers it started, unless they were started with --outlive-parent.").with(Authority::Spawner, Effect::Destroys),
    // What you see.
    cmd("space.select", &[opt("index"), opt("id")], "Show a space (by position or id). On the canvas this enters the space, like opening its card on Home."),
    cmd("space.next", &[], "Show the next space."),
    cmd("space.prev", &[], "Show the previous space."),
    cmd("tab.select", &[opt("index"), opt("id")], "Show a tab (by position in the space, or id)."),
    cmd("tab.settle", &[opt("id")], "Put a tab away on this screen (default: the shown one): out of the lists, still running. It comes back when shown or when an agent in it needs you."),
    cmd("tab.unsettle", &[opt("id")], "Bring a settled tab back to the lists."),
    cmd("tab.next", &[], "Show the next tab."),
    cmd("tab.prev", &[], "Show the previous tab."),
    cmd("pane.zoom", &[opt("pane")], "Toggle a pane between its split and the full tile area or its tab in a layout with tabs. On the free canvas, bring up a terminal pane and enter it."),
    cmd("pane.focus", &[opt("pane"), opt("terminal")], "Focus a pane (or the pane showing a terminal; a terminal's address works as its pane); a file, browser or other canvas pane is selected and brought into view."),
    cmd("pane.go", &[req("direction")], "Focus the neighboring pane to the \"left\", \"right\", \"up\" or \"down\". The user's Left and Right leave a canvas grid (tile.arrows). A layout with tabs also considers focusable mods."),
    cmd("pane.swap", &[opt("direction"), opt("pane"), opt("target")], "Swap a pane with its neighbor in a direction or with an explicit target. Give exactly one of direction or target. Defaults to the selected canvas pane or the focused pane of a layout with tabs."),
    cmd("pane.resize", &[req("direction"), opt("px")], "Grow the selected tiled pane toward left, right, up or down by px (defaults to tile.resize_step)."),
    cmd("pane.equalize", &[], "Split the open grid evenly, or the selected one left on the canvas."),
    cmd("terminal.peek", &[req("terminal")], "Peek at a running terminal over the tab, with keep-as-tab and close controls."),
    cmd("terminal.show", &[opt("terminal"), opt("pane")], "Show a terminal in a pane for now, in place of its own (no terminal: back)."),
    cmd("terminal.select_all", &[opt("terminal")], "Select a terminal's whole screen and scrollback (default: the focused one), ready to copy. On the alternate screen, select only that screen."),
    cmd("terminal.copy", &[], "Copy the focused terminal's selection. With nothing selected, that key goes to the program."),
    cmd("terminal.scroll", &[opt("lines"), opt("pages"), opt("to"), opt("terminal")], "Scroll a terminal's view of its history (default: the focused one). Give exactly one of: lines (a whole number; negative goes up, toward history), pages (a number, fractions allowed; one page is the terminal's rows), to: \"top\" (oldest history) or \"bottom\" (the live screen). This scrolls Canopy's view, not the program."),
    cmd("terminal.paste", &[], "Paste into the focused terminal (copied files as if dropped; an image alone as terminal.paste_image pastes it)."),
    cmd("terminal.paste_image", &[], "Ctrl+V: the clipboard's image as a file on the focused terminal's machine, when that's another one; on Windows, paste clipboard text; otherwise Ctrl+V goes to the terminal."),
    cmd("terminal.search", &[], "Search the focused terminal's screen and scrollback; the find bar and query stay with that terminal."),
    cmd("file.find", &[opt("pane"), opt("path")], "Find text in an open file or plan: a file pane, the open tab, or the one with the keyboard."),
    cmd("agent.focus", &[req("terminal")], "Show an agent, helpers too. On the canvas it also enters its pane."),
    cmd("agent.next", &[], "Show the next agent, in the order a mod set with setAgentOrder, else space and tab order."),
    cmd("agent.prev", &[], "Show the previous agent."),
    cmd("layout.switch", &[opt("name")], "Show a layout (layouts/<name>.json), or the next one."),
    cmd("layout.clone", &[req("name"), opt("as")], "Duplicate a layout as <name>-copy (or as), then show it."),
    cmd("mod.clone", &[req("name"), opt("as")], "Duplicate a mod as <name>-copy (or as)."),
    cmd("layout.set", &[req("layout")], "Replace a personal layout tree; shipped layouts accept only click/look fields (not structure)."),
    cmd("layout.toggle", &[req("id")], "Hide or show a layout node."),
    cmd("layout.show", &[req("id")], "Show a layout node."),
    cmd("layout.hide", &[req("id")], "Hide a layout node."),
    cmd("layout.resize", &[req("id"), opt("px"), opt("weight")], "Size a layout node."),
    cmd("layout.select", &[req("stack"), req("child")], "Show one child of a stack."),
    cmd("layout.reset", &[opt("name")], "Reset a shipped layout and its clicks (the old file is kept aside).").with(Authority::Orchestrator, Effect::Destroys),
    cmd("mod.open", &[req("name")], "Toggle a mod as the overlay its mod.json describes; calling again closes it."),
    cmd("overlay.close", &[opt("id")], "Close an overlay (default: the top dialog or popup)."),
    // The app.
    cmd("app.help", &[], "Toggle the keys dialog."),
    cmd("app.welcome", &[], "Show the welcome again."),
    cmd("app.palette", &[], "Toggle the command palette: every command by name, with its key; calling again closes it."),
    cmd("usage.open", &[], "Show every agent's plan limits beside the spaces strip; calling again closes it."),
    cmd("usage.refresh", &[], "Reread every agent's plan limits in the open Usage popup."),
    cmd("quick_commands.open", &[], "Show the quick commands beside the spaces strip; calling again closes it."),
    cmd("app.settings", &[opt("section")], "Open the settings (section: look, keyboard, shortcuts, voice, alerts)."),
    cmd("app.open_config", &[], "Open config.toml as a source tab."),
    cmd("app.reset", &[], "The escape hatch: set the shown layout and keys aside, back to the default screen.").with(Authority::Orchestrator, Effect::Destroys),
    cmd("app.theme", &[req("name")], "Use a theme (a preset or themes/<name>.json)."),
    cmd("app.zoom_in", &[], "Make everything bigger."),
    cmd("app.zoom_out", &[], "Make everything smaller."),
    cmd("app.zoom_reset", &[], "Back to normal size."),
    cmd("app.menu", &[opt("group")], "Open the shared primary command menu, optionally a named group."),
    cmd("app.update_check", &[], "Ask GitHub for the newest Canopy release and toast whether this one is current. Works whatever updates.check says."),
    cmd("app.update", &[opt("version")], "Install the newest release with install.sh when this copy came from it, then toast to relaunch; any other copy opens the release page (version, from the update toast, names the page). Only the person can run it."),
    cmd("app.quit", &[], "Quit Canopy. Terminals keep running in the core.").with(Authority::Orchestrator, Effect::Destroys),
    cmd("app.hide", &[], "Hide the app (macOS)."),
    cmd("app.hide_others", &[], "Hide other apps (macOS)."),
    cmd("app.show_all", &[], "Show all apps (macOS)."),
    cmd("window.close", &[], "Close the window (on Linux, quits).").with(Authority::Orchestrator, Effect::Destroys),
    cmd("window.minimize", &[], "Minimize the window."),
    cmd("window.maximize", &[], "Maximize the window, or back."),
    cmd("canvas.pane_quote", &[], "Send the selected PDF text to its wired agent, or add a comment to the selected image."),
    cmd("canvas.pdf_find", &[], "Toggle text search in the last selected PDF pane."),
    cmd("canvas.pdf_highlight", &[], "Highlight selected PDF text, or toggle highlight mode."),
    cmd("canvas.pdf_copy_selection", &[], "Copy the selected text in the PDF preview."),
    cmd("canvas.pdf_prev", &[], "Go to the previous page in the last selected PDF pane."),
    cmd("canvas.pdf_next", &[], "Go to the next page in the last selected PDF pane."),
    cmd("file.rename", &[req("from"), req("to")], "Rename a local file or folder."),
    cmd("file.copy", &[req("from"), opt("to"), opt("into")], "Copy a local file or folder to a path, or into a folder with an available name."),
    cmd("file.move", &[req("from"), opt("to"), opt("into")], "Move a local file or folder to a path, or into a folder with an available name."),
    cmd("file.mkdir", &[req("path")], "Create a local folder."),
    cmd("file.new", &[req("path")], "Create an empty local file."),
    cmd("file.trash", &[req("path")], "Move a local file or folder to the system trash.").with(Authority::Orchestrator, Effect::Destroys),
    cmd("file.open", &[req("path")], "Open a local file in the system default app for its type."),
    cmd("file.reveal", &[req("path")], "Show a local file or folder in the system file browser."),
    cmd("preview.external", &[req("path")], "Open a local image or PDF in macOS Preview."),
    cmd("canvas.pdf_zoom_out", &[], "Zoom out in the last selected PDF pane."),
    cmd("canvas.pdf_zoom_reset", &[], "Reset zoom in the last selected PDF pane: the page fits the pane's width again."),
    cmd("canvas.pdf_zoom_in", &[], "Zoom in in the last selected PDF pane."),
    cmd("canvas.pdf_clear", &[opt("pane")], "Clear all highlights in the named or last selected PDF pane.").with(Authority::Orchestrator, Effect::Destroys),
];

pub fn find(name: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.name == name)
}

/// A key's `name:value` shorthand: the value fills the first argument (a
/// number fills `index` when there is one).
pub fn shorthand(c: &Command, value: &str) -> Value {
    let index = value.parse::<u64>().ok().filter(|_| c.args.iter().any(|a| a.name == "index"));
    match (index, c.args.first()) {
        (Some(i), _) => json!({ "index": i }),
        (None, Some(a)) => json!({ a.name: value }),
        (None, None) => Value::Null,
    }
}

/// A request as it will run: a 0.1.0 name renamed and `name:value` moved into the arguments.
/// Resolve before anything checks a request, so no check sees less than the run does.
pub fn resolve(name: &str, args: Value) -> Result<(String, Value), String> {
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

/// Reject misspelled arguments before a command can use its current-target default.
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
            for (key, value) in args {
                let typed_comment_target = key == "target"
                    && matches!(c.name, "canvas.pane_comment_add" | "canvas.pane_comment_send" | "canvas.pane_comment_target" | "canvas.comments_target");
                if (matches!(key.as_str(), "id" | "pane" | "space" | "terminal")
                    || (key == "target" && !typed_comment_target)
                    || (c.name.starts_with("file.") && matches!(key.as_str(), "from" | "to" | "into" | "path"))) && !value.is_string() && !value.is_null() {
                    return Err(format!("{}: argument {key} must be a string (or null to omit it)", c.name));
                }
            }
            Ok(())
        }
        _ => Err(format!("{}: arguments must be an object; valid arguments: {valid}", c.name)),
    }
}

/// The first missing required argument. Empty text opens the pane comment editor.
pub fn missing(c: &Command, args: &Value) -> Option<&'static str> {
    c.args.iter().filter(|a| a.required).map(|a| a.name).find(|k| match args.get(k) {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.trim().is_empty() && !(c.name == "canvas.pane_comment_add" && *k == "text"),
        _ => false,
    })
}

/// The list as data, for `canopy commands` and mods.
pub fn listing() -> Value {
    Value::Array(
        COMMANDS
            .iter()
            .map(|c| {
                let args: Vec<Value> = c.args.iter().map(|a| json!({ "name": a.name, "required": a.required })).collect();
                json!({ "name": c.name, "args": args, "about": c.about })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The guide agents read (written to the home folder) names every command.
    #[test]
    fn the_guide_names_every_command() {
        let guide = include_str!("../defaults/AGENTS.md");
        let missing: Vec<&str> = COMMANDS.iter().map(|c| c.name).filter(|n| !guide.contains(&format!("`{n}"))).collect();
        assert!(missing.is_empty(), "defaults/AGENTS.md (## Commands) doesn't name: {missing:?}");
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
            let args: serde_json::Map<String, Value> = c.args.iter().map(|a| (a.name.into(), json!("target"))).collect();
            assert!(validate_args(c, &Value::Object(args)).is_ok());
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
