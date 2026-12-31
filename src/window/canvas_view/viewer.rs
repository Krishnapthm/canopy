//! Find in the file viewer, and what happens when an agent revises an open plan.
use super::*;
use crate::settings::PlanRevision;
use gpui::{Focusable as _, Subscription};
use gpui_base::input::{EditorState, InputEvent, InputState};

/// How long a plan must be quiet before its revision is shown, so a burst of writes is one.
const REVISION_QUIET: std::time::Duration = std::time::Duration::from_millis(600);

/// The open find bar: one file, in one of the places that show it.
pub(super) struct FileFind {
    host: FileHost,
    pub(super) path: String,
    input: Entity<InputState>,
    current: usize,
    total: usize,
    /// Scroll to the current match on the next paint: set by typing and stepping, not by
    /// a reload, which must not move the view.
    reveal: bool,
    /// Where the keyboard was before the bar took it.
    back: Option<gpui::FocusHandle>,
    editor: Option<(Entity<EditorState>, Subscription)>,
    _input: Subscription,
}

/// Where a revised plan's changes stand with the user.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum PlanChanges {
    /// Nothing to show, or the user has looked.
    #[default]
    Idle,
    /// Revised: the header offers Changes until the user takes it.
    Updated,
    /// Pulsing because the user pressed Changes.
    Showing,
}

/// One open plan's text, and what of it the user has not seen.
#[derive(Default)]
pub(super) struct PlanText {
    changes: PlanChanges,
    /// How far the marks' opening pulse is above their resting color (0..1), and its running task.
    glow: f32,
    pulse: Option<Task<()>>,
    pub(super) current: String,
    /// The text before the latest revision, while its changes are marked.
    base: Option<String>,
    /// The changes have been on screen: the next revision is marked against what they show.
    seen: bool,
    scroll: bool,
    /// The pending announcement, replaced by each further write.
    announce: Option<Task<()>>,
}

impl PlanText {
    /// A plan as first opened: nothing unseen.
    pub(super) fn new(current: String) -> Self {
        Self { current, ..Self::default() }
    }
}

fn searchable(path: &str, mode: FileMode) -> bool {
    match (mode, file_kind(Path::new(path))) {
        (_, FileKind::Image | FileKind::Pdf) => false,
        (FileMode::Source, _) => true,
        (FileMode::Preview, FileKind::Markdown | FileKind::Jsonl | FileKind::Word | FileKind::Text) => true,
        (FileMode::Preview, FileKind::Html | FileKind::Svg) => false,
    }
}

impl AppWindow {
    /// The code editor of a mod slot's view, if it shows one.
    pub(super) fn slot_editor(&self, slot: &str, cx: &App) -> Option<Entity<EditorState>> {
        let root = self.copies.get(slot)?.root.as_ref()?;
        self.runtime.as_ref()?.view_editor(root.read(cx).content().entity_id())
    }

    fn preview_view(&self, host: &FileHost, path: &str) -> Option<&Entity<gpui_base::TextViewState>> {
        self.canvas_state.previews.get(path)?.views.get(host)
    }

    /// Every place a file is on screen or could be: the panel's tab, then the drawn cards.
    pub(super) fn file_hosts(&self) -> Vec<(FileHost, String)> {
        let state = &self.canvas_state;
        state.file_path().map(|path| (FileHost::Panel, path.clone())).into_iter()
            .chain(state.doc.panes.iter().filter(|pane| state.doc.shown(pane))
                .filter_map(|pane| Some((FileHost::Card { pane: pane.id.clone() }, pane.file()?.to_owned()))))
            .collect()
    }

    /// Whether Cmd+F has a file to search, for the key that would otherwise pass through.
    pub(in crate::window) fn has_find_target(&self, window: &Window, cx: &App) -> bool {
        self.find_target(window, cx).is_some()
    }

    /// What Cmd+F searches: the viewer holding the keyboard, else, from the canvas itself,
    /// the selected file pane, else the panel's file.
    fn find_target(&self, window: &Window, cx: &App) -> Option<(FileHost, String)> {
        let state = &self.canvas_state;
        if let Some(find) = &state.find && find.input.focus_handle(cx).is_focused(window) {
            return Some((find.host.clone(), find.path.clone()));
        }
        let hosts = self.file_hosts();
        let focused = hosts.iter().find(|(host, path)| {
            self.preview_view(host, path).is_some_and(|view| view.read(cx).focus_handle().is_focused(window))
                || self.slot_editor(&host.slot(path), cx).is_some_and(|editor| editor.focus_handle(cx).is_focused(window))
        });
        if let Some(found) = focused { return Some(found.clone()); }
        if !self.focus.is_focused(window) { return None; }
        let selected = state.selected.last().and_then(|id| hosts.iter().find(|(host, _)| matches!(host, FileHost::Card { pane } if pane == id)));
        selected.or_else(|| hosts.iter().find(|(host, _)| *host == FileHost::Panel)).cloned()
    }

    /// `file.find {pane?, path?}`: a file pane, the panel's file, or `find_target`.
    pub(in crate::window) fn find_command(&mut self, args: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let target = match (args["pane"].as_str(), args["path"].as_str()) {
            (Some(id), _) => self.canvas_state.doc.panes.iter().find(|pane| pane.id == id)
                .and_then(|pane| Some((FileHost::Card { pane: pane.id.clone() }, pane.file()?.to_owned()))),
            (None, Some(path)) => self.canvas_state.file_path().filter(|open| *open == path).map(|open| (FileHost::Panel, open.clone())),
            (None, None) => self.find_target(window, cx),
        };
        let Some((host, path)) = target else { return self.fail("no open text file to search") };
        if let Err(error) = self.open_find(host, path, window, cx) {
            self.command_error("file.find", &error, window, cx);
        }
    }

    fn open_find(&mut self, host: FileHost, path: String, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let mode = self.canvas_state.shown_mode(&host, &path);
        let editor = match mode {
            FileMode::Preview => None,
            FileMode::Source => self.slot_editor(&host.slot(&path), cx),
        };
        // Reused only over the same editor: a reloaded file view makes a new one.
        if let Some(find) = &mut self.canvas_state.find && find.host == host && find.path == path
            && find.editor.as_ref().map(|(own, _)| own.entity_id()) == editor.as_ref().map(Entity::entity_id)
        {
            find.reveal = true;
            let input = find.input.clone();
            input.update(cx, |state, cx| { state.focus(window, cx); state.select_all(window, cx); });
            self.paint_find(cx);
            return Ok(());
        }
        if !searchable(&path, mode) { return Err("This preview cannot be searched: open its Source first".into()); }
        if mode == FileMode::Source && editor.is_none() { return Err("The file is still loading".into()); }
        self.close_find(window, cx);
        let back = window.focused(cx);
        let query = self.canvas_state.find_query.clone();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Find in file"));
        input.update(cx, |state, cx| {
            state.set_editor_style(crate::find::input_style());
            state.set_value(query, window, cx);
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        let subscription = cx.subscribe(&input, |this: &mut Self, input, event: &InputEvent, cx| match event {
            InputEvent::Change => {
                // Enter reports a change too, with the same text: that must not reset the match.
                let query = input.read(cx).value().to_string();
                if query == this.canvas_state.find_query { return; }
                this.canvas_state.find_query = query;
                if let Some(find) = &mut this.canvas_state.find { (find.current, find.reveal) = (0, true); }
                this.paint_find(cx);
            }
            InputEvent::PressEnter { shift, .. } => this.step_find(*shift, cx),
            _ => {}
        });
        // A reload or a keystroke in the editor drops its matches: search the new text.
        let editor = editor.map(|editor| {
            let mut text = editor.read(cx).text().clone();
            let observe = cx.observe(&editor, move |this: &mut Self, editor, cx| {
                let now = editor.read(cx).text();
                if *now != text {
                    text = now.clone();
                    this.paint_find(cx);
                }
            });
            (editor, observe)
        });
        self.canvas_state.find = Some(FileFind { host, path, input, current: 0, total: 0, reveal: true, back, editor, _input: subscription });
        self.paint_find(cx);
        Ok(())
    }

    /// Searches the bar's file again and highlights what it finds.
    fn paint_find(&mut self, cx: &mut Context<Self>) {
        let query = self.canvas_state.find_query.clone();
        let Some(find) = &mut self.canvas_state.find else { return };
        if let Some((editor, _)) = &find.editor {
            let editor = editor.clone();
            let ranges = crate::find::matches(&editor.read(cx).text().to_string(), &query);
            (find.total, find.current) = (ranges.len(), find.current.min(ranges.len().saturating_sub(1)));
            let (current, reveal) = (find.current, std::mem::take(&mut find.reveal));
            editor.update(cx, |editor, cx| editor.show_search_matches(ranges, current, reveal, cx));
        } else {
            let path = find.path.clone();
            self.repaint_previews(&path, cx);
        }
        cx.notify();
    }

    fn step_find(&mut self, previous: bool, cx: &mut Context<Self>) {
        let Some(find) = &mut self.canvas_state.find else { return };
        if find.total == 0 { return; }
        find.current = (find.current + if previous { find.total - 1 } else { 1 }) % find.total;
        find.reveal = true;
        self.paint_find(cx);
    }

    pub(super) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(find) = self.canvas_state.find.take() else { return };
        if let Some((editor, _)) = &find.editor {
            editor.update(cx, |editor, cx| editor.close_search(cx));
        }
        self.repaint_previews(&find.path, cx);
        if find.input.focus_handle(cx).is_focused(window) {
            find.back.as_ref().unwrap_or(&self.focus).focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn find_bar(&self, host: &FileHost, path: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let find = self.canvas_state.find.as_ref().filter(|find| find.host == *host && find.path == path)?;
        let label = crate::find::label(&self.canvas_state.find_query, find.current, find.total);
        let bar = crate::find::bar(&host.slot(path), &find.input, label,
            cx.listener(|this, _, _, cx| this.step_find(true, cx)),
            cx.listener(|this, _, _, cx| this.step_find(false, cx)),
            cx.listener(|this, _, window, cx| this.close_find(window, cx)));
        Some(bar.capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                this.close_find(window, cx);
                cx.stop_propagation();
            }
        })).into_any_element())
    }

    /// Every highlight of one rendered preview, later ones over earlier: comments, the
    /// plan's latest changes, then find matches. A `TextViewState` holds one set, so this
    /// is the only place that sets it (besides the passing quote mark).
    pub(super) fn paint_preview(&mut self, target: &crate::comments::Target, view: &Entity<gpui_base::TextViewState>, cx: &mut Context<Self>) {
        let (crate::comments::Target::Plan(file) | crate::comments::Target::File(file)) = target else { return };
        let path = file.to_string_lossy();
        let comments = self.comment_highlights(target, view, cx);
        let state = &self.canvas_state;
        let plan = state.plan_texts.get(path.as_ref()).and_then(|plan| Some((plan.base.as_ref()?, &plan.current, plan.glow)));
        let finding = state.find.as_ref().filter(|find| find.editor.is_none()
            && self.preview_view(&find.host, &find.path).is_some_and(|own| own.entity_id() == view.entity_id()))
            .map(|find| (find.current, find.reveal));
        let rendered = view.read(cx).rendered_text();
        let mut highlights = comments;
        if let Some((base, current, glow)) = plan && rendered.source() == current
            && let Some((_, marks)) = crate::plan_review::changed_lines(base, current)
        {
            let fill = c("plan-underline").opacity(0.4 + 0.35 * glow);
            highlights.extend(marks.into_iter().filter_map(|mark| rendered.range_for_source(mark))
                .map(|range| gpui_base::RangeHighlight::new(range, fill)));
        }
        let mut reveal = None;
        let mut total = 0;
        if let Some((current, wants_reveal)) = finding {
            let matches = crate::find::matches(rendered.as_str(), &state.find_query);
            total = matches.len();
            let current = current.min(total.saturating_sub(1));
            reveal = matches.get(current).cloned().filter(|_| wants_reveal);
            highlights.extend(matches.into_iter().enumerate().map(|(at, range)| {
                let highlight = gpui_base::RangeHighlight::new(range, c("accent").opacity(if at == current { 0.55 } else { 0.28 }));
                if at == current { highlight.with_underline(c("accent")) } else { highlight }
            }));
        }
        view.update(cx, |view, cx| {
            // HTML previews have no highlights.
            let _ = view.set_range_highlights(highlights, cx);
            if let Some(range) = reveal.clone() { let _ = view.reveal_range(range, cx); }
        });
        if finding.is_some() && let Some(find) = &mut self.canvas_state.find {
            (find.total, find.current) = (total, find.current.min(total.saturating_sub(1)));
            if reveal.is_some() { find.reveal = false; }
        }
    }

    pub(super) fn repaint_previews(&mut self, path: &str, cx: &mut Context<Self>) {
        let file = Path::new(path).to_owned();
        let target = if self.canvas_state.plan_texts.contains_key(path) {
            crate::comments::Target::Plan(file)
        } else {
            crate::comments::Target::File(file)
        };
        let views: Vec<_> = self.canvas_state.previews.get(path).into_iter().flat_map(|p| p.views.values().cloned()).collect();
        for view in views {
            self.paint_preview(&target, &view, cx);
        }
    }

    /// An open plan's file now reads `text`. The user's own saves are only taken in; an
    /// agent's revision is marked and, once the writes settle, announced.
    pub(super) fn plan_reloaded(&mut self, path: &str, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let setting = self.person.agents_plan_revision;
        let Some(plan) = self.canvas_state.plan_texts.get_mut(path) else { return };
        if plan.current == text { return; }
        let own = crate::mod_files::take_own_write(Path::new(path), text);
        let before = std::mem::replace(&mut plan.current, text.to_owned());
        if own || setting == PlanRevision::Off {
            (plan.base, plan.announce, plan.pulse, plan.glow, plan.changes) = (None, None, None, 0., PlanChanges::Idle);
        } else {
            plan.changes = PlanChanges::Updated;
            if plan.base.is_none() || plan.seen { plan.base = Some(before); }
            (plan.seen, plan.scroll, plan.pulse, plan.glow) = (false, false, None, if self.person.plan_pulse_seconds == 0 { 0. } else { 1. });
            let path = path.to_owned();
            plan.announce = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(REVISION_QUIET).await;
                let _ = this.update_in(cx, |this, window, cx| this.announce_revision(&path, window, cx));
            }));
        }
        self.repaint_previews(path, cx);
    }

    /// A plan review brought `path` forward itself, with its own toast: keep the marks and
    /// the jump to the first change, drop the revision's announcement.
    pub(super) fn plan_revision_shown(&mut self, path: &str, content: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.plan_reloaded(path, content, window, cx);
        if let Some(plan) = self.canvas_state.plan_texts.get_mut(path) {
            plan.announce = None;
            plan.scroll = plan.base.is_some();
        }
        cx.notify();
    }

    fn announce_revision(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plan) = self.canvas_state.plan_texts.get_mut(path) else { return };
        plan.announce = None;
        let Some(base) = &plan.base else { return };
        if crate::plan_review::changed_lines(base, &plan.current).is_none() {
            (plan.base, plan.changes) = (None, PlanChanges::Idle);
            return self.repaint_previews(path, cx);
        }
        plan.scroll = true;
        cx.notify();
        let state = &self.canvas_state;
        let tab = state.doc.panel.tabs.iter().find(|tab| matches!(tab,
            canvas::PanelTab::File { path: open, role: canvas::FileRole::Plan, .. } if open == path)).cloned();
        let show = self.person.agents_plan_revision == PlanRevision::Show;
        let on_screen = self.plan_on_screen(path).is_some();
        let jump = match tab {
            Some(tab) if !state.panel_tabs().any(|here| *here == tab) => {
                // Another space: never switch. Its panel opens on the plan when the user goes.
                let owner = state.panel_tab_space(&tab).or_else(|| state.doc.panel.file_spaces.get(path)?.first()?.clone());
                if show { self.canvas_state.show_dock_tab(tab, owner.clone()); }
                owner.map(|space| ("space.select".to_owned(), json!({"id":space.0})))
            }
            _ if on_screen => None,
            Some(tab) => {
                if show && !self.typing_in_panel(window, cx) {
                    self.bring_tab_forward(tab, window, cx);
                    None
                } else {
                    Some(("preview.open".to_owned(), json!({"path":path})))
                }
            }
            None => state.doc.panes.iter().find(|pane| pane.file() == Some(path))
                .map(|pane| ("pane.focus".to_owned(), json!({"pane":pane.id}))),
        };
        let Some(action) = jump else { return };
        let body = Path::new(path).file_name().map(|name| name.to_string_lossy().into_owned());
        self.toast(Toast { title: "Plan revised".into(), body, level: Level::Info, action: Some(action) }, window, cx);
    }

    /// Shows a tab of the current space's panel without moving the keyboard, which
    /// `select_panel_tab` would.
    pub(super) fn bring_tab_forward(&mut self, tab: canvas::PanelTab, window: &mut Window, cx: &mut Context<Self>) {
        self.canvas_state.file = Some(tab);
        self.load_previews(None, window, cx);
        self.sync(window, cx);
        cx.notify();
    }

    /// Whether switching the panel's tab could take the keyboard from what the user types in.
    fn typing_in_panel(&self, window: &Window, cx: &App) -> bool {
        let state = &self.canvas_state;
        if state.file.is_none() { return false; }
        state.file_path().is_some_and(|path| state.dirty.contains_key(path))
            || state.text_comment_editor.is_some()
            || window.focused(cx).is_some() && !self.focus.is_focused(window)
                && !self.terms.values().any(|term| term.view.read(cx).owns_keyboard_focus(window, cx))
    }

    /// The preview showing `path` right now: the panel's tab, else a card in view.
    fn plan_on_screen(&self, path: &str) -> Option<Entity<gpui_base::TextViewState>> {
        let state = &self.canvas_state;
        let size = state.viewport.size;
        self.file_hosts().into_iter().filter(|(host, open)| open == path && state.shown_mode(host, open) == FileMode::Preview)
            .filter(|(host, _)| match host {
                FileHost::Panel => true,
                FileHost::Card { pane } => state.doc.panes.iter().any(|p| p.id == *pane && canophy::visible(state.doc.camera, p.rect, size)),
            })
            .find_map(|(host, path)| self.preview_view(&host, &path).cloned())
    }

    /// Once per frame: scrolls a revised plan to its first change when it comes on screen,
    /// and pulses the marks the first time the user sees them. They stay until the next revision,
    /// the user's own save or the plan closing.
    pub(super) fn sync_plan_marks(&mut self, cx: &mut Context<Self>) {
        let pending: Vec<String> = self.canvas_state.plan_texts.iter()
            .filter(|(_, plan)| plan.base.is_some() && plan.announce.is_none())
            .map(|(path, _)| path.clone()).collect();
        for path in pending {
            let Some(view) = self.plan_on_screen(&path) else { continue };
            let Some(plan) = self.canvas_state.plan_texts.get_mut(&path) else { continue };
            if plan.scroll {
                // The new text may still be parsing; its arrival draws another frame.
                if view.read(cx).rendered_text().source() != plan.current { continue; }
                let first = plan.base.as_ref().and_then(|base| crate::plan_review::changed_lines(base, &plan.current));
                if let Some((first, _)) = first {
                    view.update(cx, |view, cx| view.scroll_to_source_offset(first, cx));
                }
                plan.scroll = false;
            }
            // Not while the window is in the background: nobody is looking.
            if self.window_active && !plan.seen {
                plan.seen = true;
                let seconds = self.person.plan_pulse_seconds;
                if seconds > 0 { plan.pulse = Some(Self::pulse_marks(path, seconds, cx)); }
            }
        }
    }

    /// Blinks a plan's changed lines for `seconds` from full brightness, then leaves them in their
    /// resting color. With reduced motion they stand bright and still for as long.
    fn pulse_marks(path: String, seconds: u32, cx: &mut Context<Self>) -> Task<()> {
        const STEP_MS: u32 = 35;
        let still = cx.reduce_motion();
        let step_ms = if still { seconds * 1000 } else { STEP_MS };
        let steps = (seconds * 1000).div_ceil(step_ms);
        cx.spawn(async move |this, cx| {
            for step in 1..=steps {
                cx.background_executor().timer(Duration::from_millis(step_ms.into())).await;
                let alive = this.update(cx, |this, cx| {
                    let Some(plan) = this.canvas_state.plan_texts.get_mut(&path) else { return };
                    // About one blink every 0.85 s.
                    let phase = std::f32::consts::PI * 1.2 * (step * step_ms) as f32 / 1000.;
                    plan.glow = if step == steps { 0. } else if still { 1. } else { phase.cos().powi(2) };
                    if step == steps && plan.changes == PlanChanges::Showing { plan.changes = PlanChanges::Idle; }
                    this.repaint_previews(&path, cx);
                });
                if alive.is_err() { return; }
            }
        })
    }

    /// `plan.changes`: the header's Changes button.
    pub(in crate::window) fn plan_changes(&mut self, args: &Value, person: bool, cx: &mut Context<Self>) {
        if !person { return self.fail("only the user can look at a plan's changes"); }
        let path = args["path"].as_str().unwrap_or_default().to_owned();
        let seconds = self.person.plan_pulse_seconds;
        let Some(plan) = self.canvas_state.plan_texts.get_mut(&path).filter(|p| p.changes == PlanChanges::Updated) else {
            return self.fail("this plan has no changes to show");
        };
        plan.scroll = true;
        plan.changes = if seconds == 0 { PlanChanges::Idle } else { PlanChanges::Showing };
        if seconds > 0 {
            plan.glow = 1.;
            plan.pulse = Some(Self::pulse_marks(path.clone(), seconds, cx));
        }
        self.repaint_previews(&path, cx);
        cx.notify();
    }

    /// The Changes button of the plan at `path`, while its latest revision waits to be looked at.
    /// A plan's tab and its pane both draw it.
    pub(super) fn plan_changes_button(&self, path: &str, cx: &mut Context<Self>) -> Option<gpui::Stateful<Div>> {
        self.canvas_state.plan_texts.get(path)
            .filter(|p| p.changes == PlanChanges::Updated && p.base.is_some() && p.announce.is_none())?;
        let args = json!({"path":path});
        Some(div().id("plan-changes").debug_selector(|| "plan-changes".into()).flex().flex_none().items_center()
            .h(wpx(24.)).px(wpx(8.)).rounded(wpx(ui::RADIUS_SM)).bg(c("hover")).cursor_pointer().hover(|s| s.bg(c("border")))
            .role(gpui::Role::Button).aria_label("Changes").text_size(wpx(12.)).text_color(c("foreground"))
            .tooltip(strip_tooltip("Show what the latest revision changed".into(), None))
            // A press here is not the start of a pane drag.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, window, cx| this.run("plan.changes", args.clone(), window, cx)))
            .child("Changes"))
    }
}

#[cfg(test)]
mod tests {
    use super::{PlanChanges, FileHost, FileMode, FileReload, Path, REVISION_QUIET, json};
    use crate::window::canvas_view::input_tests::panes;
    use crate::window::tests::{in_own_process, running_alone};
    use gpui::{TestAppContext, VisualTestContext};

    const FLOW: &str = "window::canvas_view::viewer::tests::plan_viewer_flow";

    #[test]
    fn find_revisions_one_tab_and_shot_in_the_viewer() { in_own_process(FLOW); }

    fn settle(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.executor().advance_clock(REVISION_QUIET * 2);
        cx.run_until_parked();
        // A frame after the parse, for the per-frame scroll and marks.
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }

    #[gpui::test]
    fn plan_viewer_flow(cx: &mut TestAppContext) {
        if !running_alone(FLOW) { return; }
        // A stand-in for the files mod: just the Source editor, made as it makes one.
        let files = crate::mods::app_dir().join("mods/files");
        std::fs::create_dir_all(&files).unwrap();
        std::fs::write(files.join("mod.json"), r#"{ "place": "none" }"#).unwrap();
        std::fs::write(files.join("main.js"), r#"
            import { View, div } from "gpui-kit";
            import { Editor, EditorState } from "gpui-base";
            import { props, readTextFile } from "canopy";
            export default class Files extends View {
              init(_props, cx) {
                cx.spawn(async cx => {
                  const text = await readTextFile(`${props().root}/${props().file}`);
                  this.code = EditorState.new({ language: "md", value: text });
                  cx.notify();
                });
              }
              render() { return this.code ? div().size_full().child(Editor.new(this.code).size_full()) : div(); }
            }
        "#).unwrap();
        let (view, cx) = panes(cx);
        let dir = Path::new(&crate::window::home()).to_owned();
        std::fs::create_dir_all(&dir).unwrap();
        let plan = dir.join("plan.md");
        let other = dir.join("other.md");
        std::fs::write(&plan, "# Plan\n\nRead the plan.\n").unwrap();
        std::fs::write(&other, "other\n").unwrap();
        let plan = plan.canonicalize().unwrap().to_string_lossy().into_owned();
        let other = other.canonicalize().unwrap().to_string_lossy().into_owned();
        let open = |cx: &mut VisualTestContext| view.update_in(cx, |this, window, cx| {
            this.open_plan_tab(&plan, None, None, window, cx).unwrap()["pane"].as_str().unwrap().to_owned()
        });

        // One plan, one tab.
        let pane = open(cx);
        settle(cx);
        let reading = view.read_with(cx, |this, cx| this.canvas_state.previews[&plan].views[&FileHost::Panel].read(cx).focus_handle().clone());
        cx.update(|window, cx| reading.focus(window, cx));
        assert_eq!(open(cx), pane);
        settle(cx);
        view.update_in(cx, |this, window, cx| {
            assert!(reading.is_focused(window), "reopening a plan leaves the keyboard alone");
            let doc = &this.canvas_state.doc;
            assert_eq!(doc.panes.iter().filter(|p| p.file() == Some(&plan)).count(), 1);
            assert_eq!(doc.panel.tabs.iter().filter(|t| t.file() == Some(&plan)).count(), 1);
            assert!(this.docked_bounds(&pane).is_some(), "a plan tab on screen can be shot");
            this.open_preview(json!({"path":other}), true, window, cx);
        });
        settle(cx);
        view.update(cx, |this, _| assert!(this.docked_bounds(&pane).is_none(), "a background tab cannot"));

        // Find, rendered: every match, stepping, a reload, Esc.
        view.update_in(cx, |this, window, cx| {
            this.open_preview(json!({"path":plan,"role":"plan"}), true, window, cx);
            this.focus.focus(window, cx);
        });
        settle(cx);
        // A click into the preview gives it the keyboard, so Cmd+F searches it.
        let target = crate::comments::Target::Plan(Path::new(&plan).to_owned());
        let body = view.read_with(cx, |this, _| this.bounds.borrow()[&format!("file-comments:{target:?}")]);
        view.update_in(cx, |this, window, cx| this.panel_paste_focus.focus(window, cx));
        cx.simulate_click(body.origin + gpui::point(gpui::px(40.), gpui::px(120.)), gpui::Modifiers::default());
        view.update_in(cx, |this, window, cx| {
            assert!(!this.panel_paste_focus.is_focused(window) && !this.focus.is_focused(window));
            assert!(this.has_find_target(window, cx));
        });
        view.update_in(cx, |this, window, cx| this.focus.focus(window, cx));
        cx.simulate_keystrokes("secondary-f");
        cx.simulate_keystrokes("p l a n");
        settle(cx);
        let found = |cx: &mut VisualTestContext| view.read_with(cx, |this, _| {
            let find = this.canvas_state.find.as_ref().expect("the find bar is open");
            (find.current, find.total)
        });
        assert_eq!(found(cx), (0, 2));
        assert!(cx.debug_bounds("find-bar").is_some());
        cx.simulate_keystrokes("enter");
        assert_eq!(found(cx), (1, 2));
        cx.simulate_keystrokes("shift-enter shift-enter");
        assert_eq!(found(cx), (1, 2), "stepping wraps");
        view.update_in(cx, |this, window, cx| {
            this.apply_file_reload(&plan, FileReload::Text("plan plan plan\n".into()), window, cx);
        });
        settle(cx);
        assert_eq!(found(cx), (1, 3), "a reload searches the new text");
        cx.simulate_keystrokes("escape");
        view.update_in(cx, |this, window, _| {
            assert!(this.canvas_state.find.is_none());
            assert!(this.focus.is_focused(window), "Esc returns the keyboard");
        });

        // Find, Source: the same bar over the mod's editor.
        view.update_in(cx, |this, window, cx| {
            this.set_file_mode(&plan, FileMode::Source, None, window, cx).unwrap();
        });
        settle(cx);
        view.update_in(cx, |this, window, cx| this.run("file.find", json!({"path":plan}), window, cx));
        settle(cx);
        assert_eq!(found(cx).1, 2, "the query is kept and searches the file on disk");
        let editor = view.read_with(cx, |this, _| this.canvas_state.find.as_ref().unwrap().editor.as_ref().unwrap().0.clone());
        assert_eq!(editor.read_with(cx, |editor, _| editor.search_session().matcher.len()), 2);
        cx.update(|window, app| editor.update(app, |editor, cx| editor.set_value("plan", window, cx)));
        settle(cx);
        assert_eq!(found(cx).1, 1, "an edit searches again");
        view.update_in(cx, |this, window, cx| {
            this.close_find(window, cx);
            this.set_file_mode(&plan, FileMode::Preview, None, window, cx).unwrap();
            this.open_preview(json!({"path":other}), true, window, cx);
            this.focus.focus(window, cx);
        });
        settle(cx);

        // An agent's revision brings the tab forward, marked, without taking the keyboard.
        let unseen = |cx: &mut VisualTestContext| view.read_with(cx, |this, _| this.canvas_state.plan_texts[&plan].base.clone());
        let first = view.read_with(cx, |this, _| this.canvas_state.plan_texts[&plan].current.clone());
        let revise = |cx: &mut VisualTestContext, text: &str| view.update_in(cx, |this, window, cx| {
            this.apply_file_reload(&plan, FileReload::Text(text.into()), window, cx);
            this.plan_reloaded(&plan, text, window, cx);
        });
        view.update(cx, |this, _| this.window_active = true);
        revise(cx, "one\n");
        revise(cx, "one\ntwo\n");
        settle(cx);
        assert_eq!(unseen(cx).as_deref(), Some(first.as_str()), "a burst is marked against what was last seen");
        view.update_in(cx, |this, window, _| {
            assert_eq!(this.canvas_state.file_path(), Some(&plan));
            assert!(this.focus.is_focused(window));
        });
        view.update_in(cx, |this, window, cx| this.open_preview(json!({"path":other}), true, window, cx));
        settle(cx);
        assert_eq!(unseen(cx).as_deref(), Some(first.as_str()), "the marks stay after the user leaves");
        cx.executor().advance_clock(std::time::Duration::from_secs(5));
        cx.run_until_parked();
        view.read_with(cx, |this, _| assert_eq!(this.canvas_state.plan_texts[&plan].glow, 0., "the pulse ends"));
        // Changes waits until the user takes it, pulses again, and is done.
        let changes = |cx: &mut VisualTestContext| view.read_with(cx, |this, _| (this.canvas_state.plan_texts[&plan].changes, this.canvas_state.plan_texts[&plan].glow));
        assert_eq!(changes(cx), (PlanChanges::Updated, 0.));
        view.update_in(cx, |this, _, cx| this.plan_changes(&json!({"path":plan}), true, cx));
        assert_eq!(changes(cx), (PlanChanges::Showing, 1.));
        cx.executor().advance_clock(std::time::Duration::from_secs(5));
        cx.run_until_parked();
        assert_eq!(changes(cx), (PlanChanges::Idle, 0.));

        // The user's own save is not a revision.
        std::fs::write(&plan, "one\ntwo\n").unwrap();
        crate::mod_files::write(Path::new(&plan), "mine\n", Some("one\ntwo\n")).unwrap();
        revise(cx, "mine\n");
        settle(cx);
        assert_eq!(unseen(cx), None);
        view.update(cx, |this, _| assert_eq!(this.canvas_state.file_path(), Some(&other)));

        // Under review or not, a card on the canvas is not copied into a second pane.
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.undock(&pane, [0., 0.]);
            this.sync(window, cx);
        });
        settle(cx);
        assert_eq!(open(cx), pane);
        view.update(cx, |this, _| {
            assert_eq!(this.canvas_state.doc.panes.iter().filter(|p| p.file() == Some(&plan)).count(), 1);
        });
    }
}
