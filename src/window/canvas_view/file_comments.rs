//! Comments on files: the card under a line, the lines a Source editor makes room for, what
//! highlighting text offers, and the one list of a space's unsent comments with where they go.
//! docs/site/content/files.md explains it; storing and sending are in annotate.rs.
use super::*;
use crate::comments::{Anchor, Comment, CommentId, CommentSet, LineSide, Store, Target};
use ai_elements::{Button as IconButton, ButtonSize, CommentCard, SelectionBar, Tokens, Variant, u};
use std::hash::{Hash, Hasher};

/// A finished highlight waiting for Comment or Ask.
pub(super) struct Offer {
    pub(super) target: Target,
    pub(super) anchor: Anchor,
    /// Where the pointer let go, in the window.
    at: Point<Pixels>,
    /// Whose selection it is, so the bar goes when the selection does.
    source: Highlighted,
}

#[derive(Clone)]
pub(super) enum Highlighted {
    Preview(Entity<gpui_base::TextViewState>),
    Source(Entity<gpui_base::input::EditorState>),
}

/// The 1-based first and last line `anchor` covers in `text`, or none for one that is not on lines.
pub(super) fn anchor_lines(anchor: &Anchor, text: &str) -> Option<(u32, u32)> {
    match anchor {
        Anchor::Line { side: LineSide::New, line, .. } => Some((*line, *line)),
        Anchor::Text { start, quote, .. } if !quote.is_empty() => {
            // The text moved under the comment as it was edited: the nearest copy of the quote.
            let at = if text.get(*start..).is_some_and(|rest| rest.starts_with(quote)) { *start }
                else { text.match_indices(quote.as_str()).map(|(at, _)| at).min_by_key(|at| at.abs_diff(*start))? };
            let first = text[..at].matches('\n').count() as u32 + 1;
            Some((first, first + quote.trim_end_matches('\n').matches('\n').count() as u32))
        }
        Anchor::Line { side: LineSide::Old, .. } | Anchor::Text { .. } | Anchor::Region { .. } | Anchor::Element { .. }
            | Anchor::Page { .. } | Anchor::PageQuote { .. } => None,
    }
}

/// What a comment's target is called: the file's name, the page's address or the device.
pub(super) fn comment_place(target: &Target) -> String {
    match target {
        Target::File(path) | Target::Plan(path) | Target::Pdf(path) | Target::Image(path) | Target::Visual(path) => {
            path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
        }
        Target::Browser(url) => url.clone(),
        Target::Sim(device) => device.clone(),
    }
}

/// Where a comment is within its target: its line or lines, its page, or nothing more.
fn comment_spot(anchor: &Anchor, lines: Option<(u32, u32)>) -> Option<String> {
    match anchor {
        Anchor::Page { page, .. } | Anchor::PageQuote { page, .. } => Some(format!("page {page}")),
        Anchor::Line { side: LineSide::Old, line, .. } => Some(format!("line {line} (old)")),
        Anchor::Line { side: LineSide::New, line, .. } => Some(format!("line {line}")),
        Anchor::Text { .. } => lines.map(|(a, b)| if a == b { format!("line {a}") } else { format!("lines {a} to {b}") }),
        Anchor::Region { .. } | Anchor::Element { .. } => None,
    }
}

fn comment_where(target: &Target, anchor: &Anchor, lines: Option<(u32, u32)>) -> String {
    let place = comment_place(target);
    match comment_spot(anchor, lines) { Some(spot) => format!("{place}, {spot}"), None => place }
}

fn capital(text: String) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

impl AppWindow {
    /// The stored comments of targets nothing has open, so the list shows every unsent one.
    /// Read once; after that a target moves between here and `comment_sets` as it opens and closes.
    pub(super) fn read_stored_comments(&mut self) {
        if self.canvas_state.comment_shelved.is_some() { return; }
        let stored: HashMap<_, _> = Store::app_home().all().into_iter()
            .filter(|set| !set.comments.is_empty() && !self.canvas_state.comment_sets.contains_key(&set.target))
            // A plan or picture that is gone has nothing left to show; a deleted file still has its diff.
            .filter(|set| match &set.target {
                Target::Plan(path) | Target::Pdf(path) | Target::Image(path) | Target::Visual(path) => path.exists(),
                Target::File(_) | Target::Browser(_) | Target::Sim(_) => true,
            })
            .map(|set| (set.target.clone(), set))
            .collect();
        for set in stored.values() { self.index_comment_lines(set); }
        self.canvas_state.comment_shelved = Some(stored);
    }

    /// Keeps the lines each of a file's comments covers, for its name in the list and on its card.
    pub(super) fn index_comment_lines(&mut self, set: &CommentSet) {
        let (Target::File(path) | Target::Plan(path)) = &set.target else { return };
        if set.comments.is_empty() { return; }
        let Ok(text) = std::fs::read_to_string(path) else { return };
        for comment in &set.comments {
            if let Some(lines) = anchor_lines(&comment.anchor, &text) { self.canvas_state.comment_lines.insert(comment.id.clone(), lines); }
        }
    }

    /// The unsent comments of the shown space (all of them on Home), oldest first under their file.
    /// The list and the count in its segment both come from here.
    pub(super) fn space_comments(&self) -> Vec<(&Target, &Comment)> {
        let space = self.panel_space();
        let mut rows: Vec<_> = self.canvas_state.comment_sets.values()
            .chain(self.canvas_state.comment_shelved.iter().flat_map(HashMap::values))
            .filter(|set| space.is_none_or(|space| self.comment_in(&set.target, space)))
            .flat_map(|set| set.comments.iter().map(move |comment| (&set.target, comment)))
            .collect();
        rows.sort_by_key(|(target, comment)| (comment_place(target), comment.created));
        rows
    }

    fn comment_in(&self, target: &Target, space: &crate::model::Space) -> bool {
        let in_folder = match target {
            Target::File(path) | Target::Plan(path) | Target::Pdf(path) | Target::Image(path) | Target::Visual(path) => {
                !space.folder.is_empty() && path.starts_with(&space.folder)
            }
            Target::Browser(_) | Target::Sim(_) => false,
        };
        in_folder || self.comment_pane(target).is_some_and(|pane| pane.space.as_ref() == Some(&space.id))
    }

    /// The pane that shows what a comment is on.
    fn comment_pane(&self, target: &Target) -> Option<&canvas::Pane> {
        self.canvas_state.doc.panes.iter().find(|pane| match target {
            Target::File(path) | Target::Plan(path) | Target::Pdf(path) | Target::Image(path) => pane.path().is_some_and(|open| Path::new(open) == path),
            Target::Browser(url) => pane.url() == Some(url.as_str()),
            Target::Sim(device) => pane.sim() == Some(device.as_str()),
            Target::Visual(dir) => visual_pane::shows(pane, dir),
        })
    }

    /// Goes to a comment: its pane or its file's tab, with its line in view.
    fn open_comment(&mut self, target: Target, id: CommentId, window: &mut Window, cx: &mut Context<Self>) {
        self.canvas_state.comment_jump = self.canvas_state.comment_lines.get(&id).map(|&(line, _)| (target.clone(), line));
        if let Some(pane) = self.comment_pane(&target).map(|pane| pane.id.clone()) {
            return self.run_key("pane.focus", json!({"pane": pane}), window, cx);
        }
        match target {
            Target::File(path) | Target::Plan(path) | Target::Pdf(path) | Target::Image(path) | Target::Visual(path) => {
                self.open_preview(json!({"path": path}), true, window, cx);
            }
            Target::Browser(_) | Target::Sim(_) => self.command_error("Comments", "The pane this comment is on is closed", window, cx),
        }
    }

    /// Where one Send all goes: the agent picked in the list, else the one every target would go
    /// to by itself. None when there is no agent, or more than one and no way to tell which.
    /// The agent Send all goes to when none is named: the one picked, else the one all agree on.
    pub(super) fn send_all_recipient(&self, targets: &[Target]) -> Option<String> {
        let home = self.panel_space().map(|s| s.id.clone());
        self.list_agent(targets, &self.ranked_agents(None, home.as_deref()))
    }

    fn list_agent(&self, targets: &[Target], agents: &[(String, bool, Value)]) -> Option<String> {
        if let Some(picked) = self.canvas_state.comment_list_agent.as_ref().filter(|a| agents.iter().any(|agent| &agent.0 == *a)) {
            return Some(picked.clone());
        }
        let mut each = targets.iter().map(|target| self.comment_recipient(target, None).ok());
        let first = each.next()??;
        each.all(|next| next.as_ref() == Some(&first)).then_some(first.0)
    }

    /// The Send all menu: the running agents, the one it goes to checked.
    fn open_list_agent_menu(&mut self, chosen: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let home = self.panel_space().map(|s| s.id.clone());
        let items = self.ranked_agents(None, home.as_deref()).into_iter().map(|(address, _, row)| {
            Item::new(row["name"].as_str().unwrap_or_default(), "canvas.comments_target", json!({"to": address}))
                .icon(row["icon"].as_str().unwrap_or("icons/agent.svg"), row["tint"].as_bool().unwrap_or(true))
                .checked(chosen.as_deref() == Some(address.as_str()))
        }).collect();
        self.open_list_menu(items, None, window, cx);
    }

    /// The file column's Comments segment: each with its place, then Send all.
    pub(super) fn comment_list(&self, comments: Vec<(&Target, &Comment)>, cx: &mut Context<Self>) -> ai_elements::ScrollFade {
        let (panel, hover, muted, faint) = { let t = Tokens::of(cx); (t.surfaces.panel.background, t.accent, t.muted_foreground, t.faint) };
        let mut list = ai_elements::ScrollFade::new("files-comments", panel).flex_1().min_h_0();
        let mut rows = div().flex().flex_col().px(u(8.)).pb(u(12.)).text_size(u(13.)).line_height(u(18.));
        if comments.is_empty() {
            rows = rows.child(div().p(u(8.)).text_color(muted).child("Highlight text in a file, or press + beside a line, to leave a comment."));
        }
        let mut targets: Vec<Target> = vec![];
        for (ix, (target, comment)) in comments.into_iter().enumerate() {
            if !targets.contains(target) { targets.push(target.clone()); }
            let text = match (&comment.anchor, comment.text.is_empty()) {
                (Anchor::Text { quote, .. } | Anchor::PageQuote { quote, .. }, true) => quote.clone(),
                _ => comment.text.clone(),
            };
            let place = comment_where(target, &comment.anchor, self.canvas_state.comment_lines.get(&comment.id).copied());
            let (open, id) = (target.clone(), comment.id.clone());
            rows = rows.child(div().id(("files-comment", ix)).debug_selector(move || format!("files-comment-{ix}"))
                .flex().flex_col().flex_none().gap(u(2.)).p(u(8.)).rounded(u(8.)).cursor_pointer().hover(|d| d.bg(hover))
                .child(div().truncate().text_color(faint).child(place))
                .child(div().line_clamp(3).child(text))
                .on_click(cx.listener(move |this, _, window, cx| this.open_comment(open.clone(), id.clone(), window, cx))));
        }
        if !targets.is_empty() {
            let home = self.panel_space().map(|s| s.id.clone());
            let agents = self.ranked_agents(None, home.as_deref());
            let to = self.list_agent(&targets, &agents);
            let name = |address: &str| agents.iter().find(|a| a.0 == address).and_then(|a| a.2["name"].as_str()).unwrap_or(address).to_owned();
            let (label, note) = match (&to, agents.len()) {
                (Some(to), _) => (format!("Send all to {}", name(to)), None),
                (None, 0) => ("Send all".to_owned(), Some("No agent is running to send these to")),
                (None, _) => ("Send all to\u{2026}".to_owned(), None),
            };
            let pick = to.is_some() && agents.len() > 1;
            let send = {
                let to = to.clone();
                self.act(cx, move |this, (): (), window, cx| match &to {
                    // With no agent at all, sending says so, and a visual can still resume its own.
                    None if this.ranked_agents(None, None).is_empty() => this.run("canvas.comments_send_all", json!({}), window, cx),
                    None => this.open_list_agent_menu(None, window, cx),
                    Some(to) => this.run("canvas.comments_send_all", json!({"to": to}), window, cx),
                })
            };
            let change = self.act(cx, move |this, (): (), window, cx| this.open_list_agent_menu(to.clone(), window, cx));
            rows = rows.child(div().debug_selector(|| "files-comments-send".into()).flex().flex_none().min_w_0().items_center().gap(u(2.)).mx(u(4.)).my(u(8.))
                .child(IconButton::new("files-comments-send").child(div().min_w_0().truncate().child(label)).shrink()
                    .size(ButtonSize::Sm).variant(Variant::Default).on_click(move |_, window, cx| send((), window, cx)))
                .when(pick, |row| row.child(IconButton::icon("files-comments-agent", "icons/chevron-down.svg", "Send to another agent")
                    .tooltip("Send to another agent").on_click(move |_, window, cx| change((), window, cx)))))
                .when_some(note, |rows, note| rows.child(div().px(u(8.)).text_color(muted).child(note)));
        }
        list.extend([rows.into_any_element()]);
        list
    }

    /// The card of one comment: written in while it is a draft or was pressed, else what it says
    /// with Delete and Send. None before it has an input.
    pub(super) fn comment_card(&self, target: &Target, comment: &Comment, cx: &mut Context<Self>) -> Option<AnyElement> {
        let input = self.canvas_state.comment_inputs.get(&comment.id)?;
        let id = comment.id.clone();
        let key = format!("{id:?}");
        let draft = self.canvas_state.comment_drafts.get(target).is_some_and(|(draft, _)| *draft == id);
        let editing = draft || self.canvas_state.text_comment_editor.as_ref().is_some_and(|(t, i)| t == target && *i == id);
        let button = |name: &str, label: String, variant: Variant| IconButton::new(SharedString::from(format!("comment-{name}-{key}")))
            .child(label).size(ButtonSize::Sm).variant(variant);
        let element_id = SharedString::from(format!("comment-card-{key}"));
        let t = Tokens::of(cx);
        let faint = t.faint;
        let card = if editing {
            let note = comment_spot(&comment.anchor, self.canvas_state.comment_lines.get(&id).copied())
                .map_or_else(|| comment_place(target), capital);
            let voice = self.canvas_state.comment_voice.as_ref().filter(|v| v.holds(&id)).map(|v| v.dictation.clone());
            let mic = super::dictate::mic(voice.as_ref().map(|v| v.read(cx)), cx);
            let on = mic.as_ref().is_some_and(|mic| matches!(mic.state, ai_elements::MicState::Connecting | ai_elements::MicState::Listening));
            let app = cx.weak_entity();
            let mic_id = id.clone();
            let mic = mic.map(|mic| ai_elements::mic_button(SharedString::from(format!("comment-mic-{key}")), &mic, ButtonSize::IconSm, move |window, cx| {
                let _ = app.update(cx, |this, cx| this.voice_press_comment(mic_id.clone(), window, cx));
            }));
            let (cancel_target, cancel_id, stored) = (target.clone(), id.clone(), comment.text.clone());
            let cancel = self.act(cx, move |this, (): (), window, cx| this.cancel_comment_edit(&cancel_target, &cancel_id, &stored, window, cx));
            let (add_target, add_id) = (target.clone(), id.clone());
            let typed = input.clone();
            let add = self.act(cx, move |this, (): (), window, cx| {
                let text = typed.read(cx).value().to_string();
                // An empty box says so itself.
                if text.trim().is_empty() { return this.save_comment_edit(&add_target, &add_id, window, cx); }
                this.run("canvas.pane_comment_edit", json!({"target": add_target, "id": add_id, "text": text}), window, cx);
            });
            let (scrolled, fade) = (input.clone(), t.surfaces.raised.background);
            let field = div().relative().debug_selector(|| "comment-field".into()).when(on, |d| d.capture_action(move |_: &gpui_base::input::Escape, _, cx| {
                // Escape while recording stops and keeps the text; otherwise it stays the box's.
                if let Some(voice) = &voice {
                    voice.update(cx, |d, cx| d.stop(false, cx));
                    cx.stop_propagation();
                }
            })).child(gpui_base::Textarea::new(input))
                .child(ai_elements::edge_fades(fade, move |cx| {
                    let input = scrolled.read(cx);
                    (-input.scroll_offset().y, input.max_scroll())
                }));
            let mut card = CommentCard::new(element_id, field).note(note);
            if let Some(mic) = mic { card = card.action(mic); }
            card.action(button("cancel", "Cancel".into(), Variant::Ghost).on_click(move |_, window, cx| cancel((), window, cx)))
                .action(button("add", if draft { "Add comment" } else { "Save" }.into(), Variant::Default).on_click(move |_, window, cx| add((), window, cx)))
        } else {
            let text = match (&comment.anchor, comment.text.is_empty()) {
                (Anchor::Text { quote, .. } | Anchor::PageQuote { quote, .. }, true) => quote.clone(),
                _ => comment.text.clone(),
            };
            let (edit_target, edit_id) = (target.clone(), id.clone());
            let body = div().id(SharedString::from(format!("comment-text-{key}"))).cursor_pointer().child(text)
                .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| this.open_text_comment(&edit_target, &edit_id, e.position(), window, cx)));
            let (delete_target, delete_id) = (target.clone(), id.clone());
            let delete = self.act(cx, move |this, (): (), window, cx| this.run("canvas.pane_comment_delete", json!({"target": delete_target, "id": delete_id}), window, cx));
            let mut card = CommentCard::new(element_id, body).note("Waiting to send")
                .action(button("delete", "Delete".into(), Variant::Ghost).on_click(move |_, window, cx| delete((), window, cx)));
            // A plan under review takes its comments back with the decision, from its own buttons.
            let reviewed = matches!(target, Target::Plan(path) if path.to_str().is_some_and(|p| self.plan_reviews.contains_key(p)));
            let (pane, home, _) = self.comment_context(target);
            let agents = self.ranked_agents(pane.as_deref(), home.as_deref());
            let to = self.comment_recipient(target, None).ok().and_then(|to| agents.iter().find(|a| a.0 == to.0).and_then(|a| a.2["name"].as_str()).map(str::to_owned));
            let label = match (&to, reviewed, agents.is_empty()) {
                (_, true, _) => "Request changes".to_owned(),
                (Some(name), ..) => format!("Send to {name}"),
                (None, _, true) => "Send".to_owned(),
                (None, ..) => "Send to\u{2026}".to_owned(),
            };
            let choose = to.is_none() && !reviewed && !agents.is_empty();
            let (send_target, send_id) = (target.clone(), id.clone());
            let send = self.act(cx, move |this, (): (), window, cx| {
                if choose { return this.open_comment_target_menu(&send_target, window, cx); }
                this.voice_end_comment(&send_id, cx);
                if let Err(error) = this.send_comments(&send_target, None, Some(send_id.clone()), window, cx) {
                    this.command_error("Send comment", &error, window, cx);
                }
            });
            card = card.action(button("send", label, Variant::Default).on_click(move |_, window, cx| send((), window, cx)));
            card
        };
        Some(div()
            .text_color(faint)
            // Over an unentered pane's body, or an editor, the card takes the press.
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            // A release on the card is no highlight in the file under it.
            .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(card)
            .into_any_element())
    }

    fn cancel_comment_edit(&mut self, target: &Target, id: &CommentId, stored: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.voice_end_comment(id, cx);
        if self.canvas_state.comment_drafts.get(target).is_some_and(|(draft, _)| draft == id) {
            self.cancel_comment_draft(target, cx);
            return;
        }
        if let Some(input) = self.canvas_state.comment_inputs.get(id).cloned() {
            input.update(cx, |state, cx| state.set_value(stored, window, cx));
        }
        self.canvas_state.text_comment_editor = None;
        cx.notify();
    }

    pub(super) fn save_comment_edit(&mut self, target: &Target, id: &CommentId, window: &mut Window, cx: &mut Context<Self>) {
        self.voice_end_comment(id, cx);
        if self.canvas_state.text_comment_editor.as_ref().is_some_and(|(t, i)| t == target && i == id) {
            self.finish_text_comment(target, id, window, cx);
        } else if let Err(error) = self.commit_comment(target, id, window, cx) {
            self.command_error("Save comment", &error, window, cx);
        }
    }

    /// A card as it stands under a line: with its margins, and saving what was written when a
    /// press lands elsewhere.
    fn line_card(&self, target: &Target, id: &CommentId, cx: &mut Context<Self>) -> Option<AnyElement> {
        let comment = self.canvas_state.comment_sets.get(target).and_then(|set| set.comments.iter().find(|c| &c.id == id)).cloned()
            .or_else(|| self.canvas_state.comment_drafts.get(target).filter(|(draft, _)| draft == id).map(|(id, anchor)| Comment {
                id: id.clone(), anchor: anchor.clone(), text: String::new(), created: 0, on: None,
            }))?;
        let card = self.comment_card(target, &comment, cx)?;
        let (target, id) = (target.clone(), id.clone());
        Some(div().w_full().pt(u(6.)).pb(u(10.)).pr(u(16.)).font_family(crate::settings::get().ui_font_family.clone())
            .child(card)
            .on_mouse_down_out(cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                if !this.finish_text_comment(&target, &id, window, cx) { cx.stop_propagation(); }
            }))
            .into_any_element())
    }

    /// The `+` beside a diff line or a card under it, drawn by the Changes tab.
    pub(in crate::window) fn diff_comment_card(&self, path: &Path, id: &CommentId, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.line_card(&Target::File(path.to_owned()), id, cx)
    }

    /// Before a frame: every Source editor on screen makes room under the lines its file's comments
    /// are about. Nothing is read or set while nothing changed.
    pub(super) fn sync_editor_comments(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (host, path) in self.file_hosts() {
            if self.canvas_state.shown_mode(&host, &path) != FileMode::Source { continue; }
            let slot = host.slot(&path);
            let Some(editor) = self.slot_editor(&slot, cx) else { continue };
            let file = PathBuf::from(&path);
            // A plan keeps its own comments; the + in its gutter adds ordinary file ones.
            let targets = [Target::Plan(file.clone()), Target::File(file)];
            let mut anchors: Vec<(Target, CommentId, Anchor)> = vec![];
            for target in &targets {
                if !self.canvas_state.comment_sets.contains_key(target) {
                    // Only a file with something stored is loaded, so an open file costs nothing more.
                    if !self.canvas_state.comment_shelved.as_ref().is_some_and(|shelved| shelved.contains_key(target)) { continue; }
                    if let Err(error) = self.load_comment_set(target.clone(), window, cx) { self.command_error("Comments", &error, window, cx); continue; }
                }
                let Some(set) = self.canvas_state.comment_sets.get(target) else { continue };
                anchors.extend(set.comments.iter().map(|c| (target.clone(), c.id.clone(), c.anchor.clone())));
                if let Some((id, anchor)) = self.canvas_state.comment_drafts.get(target) { anchors.push((target.clone(), id.clone(), anchor.clone())); }
            }
            let jump = self.canvas_state.comment_jump.take_if(|(on, _)| targets.contains(on)).map(|(_, line)| line);
            if let Some(line) = jump {
                editor.update(cx, |state, cx| state.set_cursor_position(gpui_base::input::Position::new(line.saturating_sub(1), 0), window, cx));
            }
            // shortcut: an edit that keeps the length leaves cards where they were until the next one.
            let mut hasher = std::hash::DefaultHasher::new();
            (editor.entity_id(), editor.read(cx).text().len()).hash(&mut hasher);
            for (_, id, _) in &anchors { id.hash(&mut hasher); }
            let signature = hasher.finish();
            if self.canvas_state.editor_comments.get(&slot) == Some(&signature) || (anchors.is_empty() && !self.canvas_state.editor_comments.contains_key(&slot)) { continue; }
            let text = editor.read(cx).text().to_string();
            let app = cx.weak_entity();
            let blocks = anchors.into_iter().filter_map(|(target, id, anchor)| {
                let (from, to) = anchor_lines(&anchor, &text)?;
                self.canvas_state.comment_lines.insert(id.clone(), (from, to));
                let app = app.clone();
                Some(gpui_base::input::LineBlock {
                    key: format!("{id:?}").into(),
                    from: from as usize - 1,
                    line: to as usize - 1,
                    build: Rc::new(move |_, cx| app.update(cx, |this, cx| this.line_card(&target, &id, cx)).ok().flatten()
                        .unwrap_or_else(|| div().into_any_element())),
                })
            }).collect();
            editor.update(cx, |state, cx| state.set_blocks(blocks, cx));
            self.canvas_state.editor_comments.insert(slot, signature);
        }
    }

    /// Keeps a finished highlight, for the bar that offers Comment and Ask.
    pub(super) fn offer_highlight(&mut self, target: Target, anchor: Anchor, at: Point<Pixels>, source: Highlighted, cx: &mut Context<Self>) {
        self.canvas_state.selection_offer = Some(Offer { target, anchor, at, source });
        cx.notify();
    }

    /// A finished selection in a Source editor.
    pub(super) fn offer_source_selection(&mut self, target: Target, slot: &str, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(editor) = self.slot_editor(slot, cx) else { return };
        let state = editor.read(cx);
        let range = state.selected_range();
        let quote = state.selected_value().to_string();
        if quote.trim().is_empty() { return; }
        let anchor = Anchor::Text { start: range.start, end: range.end, quote };
        self.offer_highlight(target, anchor, at, Highlighted::Source(editor), cx);
    }

    /// The bar over a highlight, absolutely placed in the window.
    pub(in crate::window) fn selection_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let offer = self.canvas_state.selection_offer.as_ref()?;
        let still = match &offer.source {
            Highlighted::Preview(view) => view.read(cx).selected_source_range().is_some(),
            Highlighted::Source(editor) => !editor.read(cx).selected_range().is_empty(),
        };
        if !still { return None; }
        let at = offer.at;
        let button = |id: &'static str, label: &'static str, icon: &'static str| IconButton::new(id).variant(Variant::Ghost).size(ButtonSize::Sm)
            .has_icon().child(ai_elements::Icon::new(icon)).child(label);
        let comment = self.act(cx, |this, (): (), window, cx| this.comment_highlight(window, cx));
        let ask = self.act(cx, |this, (): (), window, cx| this.ask_highlight(window, cx));
        let bounds = self.bounds.clone();
        Some(div().absolute().left(at.x - px(40.)).top(at.y + px(10.))
            .child(canvas(move |b, _, _| { bounds.borrow_mut().insert("selection-bar".into(), b); }, |_, _, _, _| {}).absolute().size_full())
            .child(SelectionBar::new()
                .child(button("selection-comment", "Comment", "icons/message-square-plus.svg").on_click(move |_, window, cx| comment((), window, cx)).into_any_element())
                .child(button("selection-ask", "Ask", "icons/quote.svg").on_click(move |_, window, cx| ask((), window, cx)).into_any_element()))
            .debug_selector(|| "selection-bar".into())
            .into_any_element())
    }

    /// A left press anywhere but on the bar drops it.
    pub(in crate::window) fn selection_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if self.canvas_state.selection_offer.is_some() && !self.bounds.borrow().get("selection-bar").is_some_and(|b| b.contains(&position)) {
            self.canvas_state.selection_offer = None;
            self.bounds.borrow_mut().remove("selection-bar");
            cx.notify();
        }
    }

    fn take_offer(&mut self, cx: &mut Context<Self>) -> Option<Offer> {
        let offer = self.canvas_state.selection_offer.take()?;
        self.bounds.borrow_mut().remove("selection-bar");
        if let Highlighted::Preview(view) = &offer.source { view.update(cx, |view, cx| view.clear_selection(cx)); }
        cx.notify();
        Some(offer)
    }

    fn comment_highlight(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Offer { target, anchor, at, .. }) = self.take_offer(cx) else { return };
        if let Err(error) = self.add_comment_draft(target, anchor, String::new(), [f32::from(at.x), f32::from(at.y)], window, cx) {
            self.command_error("Add comment", &error, window, cx);
        }
    }

    fn ask_highlight(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Offer { target, anchor, .. }) = self.take_offer(cx) else { return };
        let Anchor::Text { quote, .. } = &anchor else { return };
        let lines = match &target {
            Target::File(path) | Target::Plan(path) => std::fs::read_to_string(path).ok().and_then(|text| anchor_lines(&anchor, &text)),
            _ => None,
        };
        let path = match &target {
            Target::File(path) | Target::Plan(path) => path.display().to_string(),
            _ => comment_place(&target),
        };
        let spot = comment_spot(&anchor, lines).map_or_else(String::new, |spot| format!(" {spot}"));
        let quote = quote.lines().collect::<Vec<_>>().join("\n> ");
        self.run("chat.draft", json!({"text": format!("@{path}{spot}\n> {quote}\n\n")}), window, cx);
    }

    /// Puts `text` into the orchestrator's prompt box, after what is there, and shows it.
    pub(super) fn ask_orchestrator(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_orchestrator(true, window, cx);
        let Some(prompt) = self.chat_view.as_ref().map(|slot| slot.view.read(cx).prompt.clone()) else {
            return self.command_error("Ask", "The orchestrator is off. Turn it on in Settings to ask it.", window, cx);
        };
        prompt.update(cx, |prompt, cx| {
            let had = prompt.text(cx);
            let gap = if had.is_empty() || had.ends_with('\n') { "" } else { "\n\n" };
            prompt.set_text(format!("{had}{gap}{text}"), window, cx);
            prompt.focus(window, cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Anchor, LineSide, anchor_lines, comment_spot};

    #[test]
    fn a_comment_names_the_lines_it_is_on() {
        let text = "one\ntwo\nthree\ntwo\n";
        let quote = |start: usize, quote: &str| Anchor::Text { start, end: start + quote.len(), quote: quote.into() };
        assert_eq!(anchor_lines(&quote(4, "two"), text), Some((2, 2)));
        assert_eq!(anchor_lines(&quote(4, "two\nthree\n"), text), Some((2, 3)));
        // Stale offsets find the nearest copy.
        assert_eq!(anchor_lines(&quote(13, "two"), text), Some((4, 4)));
        assert_eq!(anchor_lines(&quote(0, "gone"), text), None);
        assert_eq!(anchor_lines(&Anchor::Line { side: LineSide::Old, line: 3, quote: "x".into() }, text), None);
        assert_eq!(comment_spot(&quote(4, "two\nthree"), Some((2, 3))).as_deref(), Some("lines 2 to 3"));
    }
}

#[cfg(test)]
mod large_file_tests {
    use gpui::{AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window, div, px};
    use gpui_base::input::{Editor, EditorState, LineBlock, Position};
    use std::{cell::Cell, rc::Rc};

    struct Harness(Entity<EditorState>);
    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement { div().w(px(600.)).h(px(400.)).flex().flex_col().child(Editor::new(&self.0)) }
    }

    /// A 50,000 line file lays out the lines on screen, and builds only the cards among them.
    #[gpui::test]
    fn only_what_shows_is_built_in_a_large_file(cx: &mut TestAppContext) {
        cx.update(gpui_base::init);
        let text = "line\n".repeat(50_000);
        let (view, cx) = cx.add_window_view(|window, cx| Harness(cx.new(|cx| EditorState::new(window, cx).default_value(text.as_str()))));
        let editor = view.read_with(cx, |view, _| view.0.clone());
        let built = Rc::new(Cell::new(0));
        let blocks = (0..50_000).step_by(100).map(|line| {
            let built = built.clone();
            LineBlock { key: line.to_string().into(), from: line, line, build: Rc::new(move |_, _| {
                built.set(built.get() + 1);
                div().h(px(40.)).into_any_element()
            }) }
        }).collect();
        let draw = |cx: &mut gpui::VisualTestContext| cx.update(|window, cx| { window.refresh(); window.draw(cx).clear(cx) });
        cx.update(|window, cx| editor.update(cx, |state, cx| {
            state.set_blocks(blocks, cx);
            state.set_cursor_position(Position::new(30_000, 0), window, cx);
        }));
        for _ in 0..2 { draw(cx); }
        built.set(0);
        draw(cx);
        let rows = editor.read_with(cx, |state, _| state.visible_row_range()).expect("the editor was drawn");
        assert!(rows.len() < 100 && rows.contains(&30_000), "{rows:?}");
        // A window of under 100 lines holds one card; the frame may be drawn more than once.
        assert!((1..=4).contains(&built.get()), "{} cards built", built.get());
    }
}

/// The comments as a user meets them: a window with the docked layout, its own app home.
#[cfg(test)]
mod window_tests {
    use super::super::super::tests::{in_own_process, open_window, running_alone};
    use super::{AppWindow, Target};
    use gpui::{Entity, Focusable as _, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};
    use serde_json::json;
    use std::path::PathBuf;

    const CLOSE: &str = "window::canvas_view::file_comments::window_tests::a_closed_file_keeps_its_half_written_comment_flow";
    const ASK: &str = "window::canvas_view::file_comments::window_tests::ask_fills_the_prompt_flow";
    const FAIL: &str = "window::canvas_view::file_comments::window_tests::a_failed_send_all_keeps_every_comment_flow";

    #[test]
    fn a_closed_file_keeps_its_half_written_comment() { in_own_process(CLOSE); }
    #[test]
    fn ask_fills_the_prompt_and_sends_nothing() { in_own_process(ASK); }
    #[test]
    fn a_failed_send_all_keeps_every_comment() { in_own_process(FAIL); }

    fn docked(cx: &mut TestAppContext) -> (Entity<AppWindow>, &mut VisualTestContext) {
        // The files mod reads files and runs git on threads of their own.
        cx.executor().allow_parking();
        let layout = serde_json::from_str(include_str!("../../../defaults/layouts/docked.json")).unwrap();
        let (view, cx) = open_window(cx, "comments", "", layout);
        cx.simulate_resize(size(px(1440.), px(900.)));
        cx.run_until_parked();
        (view, cx)
    }

    /// A file of 200 numbered lines in the test's own home.
    fn file(name: &str) -> PathBuf {
        let path = PathBuf::from(std::env::var("HOME").unwrap()).join(name);
        std::fs::write(&path, (1..=200).map(|n| format!("line {n}\n")).collect::<String>()).unwrap();
        path
    }

    fn open(view: &Entity<AppWindow>, cx: &mut VisualTestContext, path: &std::path::Path) {
        view.update_in(cx, |this, window, cx| this.open_preview(json!({"path":path}), true, window, cx));
        until_rows(view, cx, path, |_| true);
    }

    /// Frames until `path`'s editor is drawn with rows `want` accepts. The files mod reads on a
    /// thread of its own, which no executor waits for, so this waits for the editor itself.
    fn until_rows(view: &Entity<AppWindow>, cx: &mut VisualTestContext, path: &std::path::Path, want: impl Fn(std::ops::Range<usize>) -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let slot = super::FileHost::Panel.slot(path.to_str().unwrap());
        loop {
            frames(view, cx);
            let rows = view.read_with(cx, |this, cx| this.slot_editor(&slot, cx).and_then(|editor| editor.read(cx).visible_row_range()));
            if rows.clone().is_some_and(&want) { return; }
            assert!(std::time::Instant::now() < deadline, "the editor of {path:?} never showed them: {rows:?}");
            std::thread::yield_now();
        }
    }

    /// Mods build their views and the editor lays out over a few frames.
    fn frames(view: &Entity<AppWindow>, cx: &mut VisualTestContext) {
        for _ in 0..4 {
            cx.run_until_parked();
            view.update(cx, |_, cx| cx.notify());
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
    }

    fn click(cx: &mut VisualTestContext, at: gpui::Point<gpui::Pixels>) {
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    }

    #[gpui::test]
    fn a_closed_file_keeps_its_half_written_comment_flow(cx: &mut TestAppContext) {
        if !running_alone(CLOSE) { return; }
        let (view, cx) = docked(cx);
        let path = file("notes.rs");
        open(&view, cx, &path);
        let target = Target::File(path.clone());
        // The gutter's + on line 150, then half a sentence typed into the card.
        view.update_in(cx, |this, window, cx| {
            let text = std::fs::read_to_string(&path).unwrap();
            let start = text.find("line 150").unwrap();
            let reply = this.run_as("canvas.pane_comment_add", json!({"target":target,
                "anchor":{"kind":"text","start":start,"end":start + 8,"quote":"line 150"},"text":""}), true, window, cx);
            assert!(reply["error"].is_null(), "{reply}");
        });
        frames(&view, cx);
        view.update_in(cx, |this, window, cx| {
            let (id, _) = this.canvas_state.comment_drafts[&target].clone();
            let input = this.canvas_state.comment_inputs[&id].clone();
            input.update(cx, |input, cx| { input.focus(window, cx); input.set_value("half a tho", window, cx); });
            assert!(input.read(cx).focus_handle(cx).is_focused(window));
        });
        view.update(cx, |this, _| this.canvas_state.comment_jump = Some((target.clone(), 150)));
        until_rows(&view, cx, &path, |rows| rows.contains(&149));
        // The field grows with what is typed, then scrolls to keep the caret in view.
        let mut write = |text: &str| {
            view.update_in(cx, |this, window, cx| {
                let id = this.canvas_state.comment_drafts[&target].0.clone();
                this.canvas_state.comment_inputs[&id].clone().update(cx, |input, cx| {
                    input.set_value("", window, cx);
                    input.insert(text, window, cx);
                });
            });
            frames(&view, cx);
            let scrolled = view.read_with(cx, |this, cx| {
                let input = this.canvas_state.comment_inputs[&this.canvas_state.comment_drafts[&target].0].read(cx);
                (-input.scroll_offset().y, input.max_scroll())
            });
            (cx.debug_bounds("comment-field").unwrap().size.height, scrolled)
        };
        let (short, _) = write("one");
        let (four, (_, hidden)) = write("1\n2\n3\n4");
        assert!(four > short && hidden == px(0.), "{short:?} {four:?} {hidden:?}");
        let (full, (at, end)) = write("1\n2\n3\n4\n5\n6\n7\n8\n9");
        assert!(full > four && full < four * 2. && end > px(0.) && at == end, "{full:?} {at:?} {end:?}");
        write("half a tho");
        view.update_in(cx, |this, window, cx| {
            // What the close key runs.
            let reply = this.run_as("panel.close_tab", json!({"path":path}), true, window, cx);
            assert!(reply["error"].is_null(), "{reply}");
        });
        frames(&view, cx);
        let stored = crate::comments::Store::app_home().load(target.clone(), None).unwrap().set.comments;
        assert_eq!(stored.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["half a tho"]);

        // A diff comment on the same file joins it: one list, a count of two.
        view.update_in(cx, |this, window, cx| {
            this.comment_on_line(path.clone(), crate::comments::LineSide::New, 3, "line 3".into(), point(px(600.), px(300.)), window, cx);
            let (id, _) = this.canvas_state.comment_drafts[&target].clone();
            this.canvas_state.comment_inputs[&id].clone().update(cx, |input, cx| input.set_value("from the diff", window, cx));
            this.commit_comment(&target, &id, window, cx).unwrap();
            assert!(this.canvas_state.file.is_none(), "the file is closed");
            assert_eq!(this.space_comments().len(), 2, "the segment's count and its list");
        });
        super::super::file_column::Segment::Comments.show();
        frames(&view, cx);
        assert!(cx.debug_bounds("files-comment-1").is_some() && cx.debug_bounds("files-comment-2").is_none());

        // Pressing the row of line 150 opens the closed file there.
        let row = view.read_with(cx, |this, _| this.space_comments().iter().position(|(_, c)| c.text == "half a tho").unwrap());
        let at = cx.debug_bounds(if row == 0 { "files-comment-0" } else { "files-comment-1" }).unwrap().center();
        click(cx, at);
        // Open in its source, at the line.
        until_rows(&view, cx, &path, |rows| rows.contains(&149));
    }

    #[gpui::test]
    fn ask_fills_the_prompt_flow(cx: &mut TestAppContext) {
        if !running_alone(ASK) { return; }
        let (view, cx) = docked(cx);
        let path = file("ask.rs");
        open(&view, cx, &path);
        // Highlight the first lines of the editor.
        let page = view.read_with(cx, |this, _| this.bounds.borrow()["canvas-panel"]);
        let from = page.origin + point(px(75.), px(48.));
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(from + point(px(30.), px(22.)), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(from + point(px(30.), px(22.)), MouseButton::Left, Modifiers::default());
        frames(&view, cx);
        let bar = cx.debug_bounds("selection-bar").expect("highlighting offers Comment and Ask");
        click(cx, point(bar.right() - px(20.), bar.center().y));
        frames(&view, cx);
        view.update(cx, |this, cx| {
            let prompt = this.chat_view.as_ref().expect("the orchestrator is open").view.read(cx).prompt.clone();
            let text = prompt.read(cx).text(cx);
            assert!(text.contains("ask.rs line") && text.contains("> "), "{text:?}");
            assert!(this.canvas_state.comment_drafts.is_empty(), "asking is no comment");
        });
    }

    #[gpui::test]
    fn a_failed_send_all_keeps_every_comment_flow(cx: &mut TestAppContext) {
        if !running_alone(FAIL) { return; }
        let (view, cx) = docked(cx);
        let targets = ["a.rs", "b.rs"].map(|name| Target::File(file(name)));
        view.update_in(cx, |this, window, cx| {
            // An agent waiting for an approval takes no paste, so the delivery fails at once.
            this.listed_once = false;
            this.live.insert("t1".into(), json!({"state":"live","pid":1,"status":"blocked","app":"claude-code"}));
            for target in &targets {
                for line in [1, 2] {
                    let reply = this.run_as("canvas.pane_comment_add", json!({"target":target,
                        "anchor":{"kind":"line","side":"new","line":line,"quote":"line"},"text":"keep me"}), true, window, cx);
                    assert!(reply["error"].is_null(), "{reply}");
                }
            }
        });
        super::super::file_column::Segment::Comments.show();
        frames(&view, cx);
        let send = cx.debug_bounds("files-comments-send").expect("the list offers Send all");
        click(cx, send.origin + point(px(20.), send.size.height / 2.));
        frames(&view, cx);
        view.update(cx, |this, _| {
            assert!(this.canvas_state.comment_sending.is_empty(), "the delivery ended");
            assert_eq!(this.space_comments().len(), 4);
            assert!(this.overlays.iter().filter_map(|o| this.copies.get(&format!("overlay:{}", o.id))).any(|c| c.inst.props["title"] == "Comment was not sent"), "it says so");
        });
        for target in targets {
            assert_eq!(crate::comments::Store::app_home().load(target, None).unwrap().set.comments.len(), 2);
        }
    }
}
