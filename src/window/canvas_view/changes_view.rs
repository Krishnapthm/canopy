//! The Changes tab and the file column's Changes list, both drawn by the app from one Git read
//! ([`crate::changes`]). The tab builds only the rows on screen (a variable-height virtual
//! list), and reads, compares and colors files off the window thread. Neither does anything
//! unless it is drawn: a change on disk only marks the read stale. docs/site/content/files.md
//! explains it; the parts are crates/ai-elements/src/diff.rs.
use super::*;
use crate::changes::{self, Answer, Change, Snapshot, Source, State};
use crate::comments::{CommentId, LineSide, Target};
use crate::settings::DiffView;
use ai_elements::{Button as IconButton, DiffColors, DiffHeader, DiffRow, DiffSide, FileDiff, LineKind, Segments,
    Tokens, diff_body, diff_end, diff_gap, diff_line, diff_pair, diff_rows, edge_fades, u};
use gpui::{ListAlignment, ListState, UniformListScrollHandle, WeakEntity, list, uniform_list};
use std::collections::HashSet;
use std::sync::Arc;

/// The files the list and the tab show; the totals count every file.
const SHOWN: usize = 1000;
/// Files past this start folded, so a huge change does not read them all at once.
const EAGER: usize = 300;
/// The most lines kept of one file.
const LINES: usize = 50_000;
/// Text past this is not colored.
const COLORED: usize = 400_000;

/// One repository being looked at. The list and every tab on the same folder share one.
pub(in crate::window) struct Repo {
    source: Source,
    read: Option<Answer>,
    stale: bool,
    loading: bool,
    _watch: Vec<Task<()>>,
}

impl Repo {
    fn new(source: Source) -> Self {
        let read = changes::latest(&source);
        Self { source, read, stale: true, loading: false, _watch: vec![] }
    }

    /// Called while drawn: takes what another reader found since, and reads again if stale.
    fn want(&mut self, cx: &mut Context<Self>) {
        if let Some(latest) = changes::latest(&self.source)
            && !self.read.as_ref().is_some_and(|read| same_read(read, &latest))
        {
            self.read = Some(latest);
            cx.notify();
        }
        if !self.stale || self.loading { return; }
        (self.stale, self.loading) = (false, true);
        let source = self.source.clone();
        let work = cx.background_executor().spawn(async move { changes::snapshot(&source) });
        cx.spawn(async move |this, cx| {
            let read = work.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                this.watch(&read, cx);
                this.read = Some(read);
                cx.notify();
            });
        }).detach();
    }

    /// Marks the read stale on every change under the repository, through the one folder watch.
    fn watch(&mut self, read: &Answer, cx: &mut Context<Self>) {
        // A test cannot be woken by the watcher's thread; the watch itself is tested in files.rs.
        if cfg!(test) || self.source.on.is_some() || !self._watch.is_empty() { return; }
        let paths = match read {
            Ok(read) if !read.gitdir.starts_with(&format!("{}/", read.root)) => vec![read.root.clone(), read.gitdir.clone()],
            Ok(read) => vec![read.root.clone()],
            Err(_) => vec![self.source.folder.clone()],
        };
        self._watch = paths.into_iter().map(|path| cx.spawn(async move |this, cx| {
            while crate::files::next_change(path.clone()).await.is_ok() {
                if this.update(cx, |this, cx| { this.stale = true; cx.notify(); }).is_err() { break; }
            }
        })).collect();
    }
}

fn same_read(a: &Answer, b: &Answer) -> bool {
    match (a, b) { (Ok(a), Ok(b)) => Arc::ptr_eq(a, b), (Err(a), Err(b)) => a == b, _ => false }
}

/// The column's repository, its list's scroll and the file last opened from it.
#[derive(Default)]
pub(in crate::window) struct Column {
    repo: std::cell::RefCell<Option<(Source, Entity<Repo>, Subscription)>>,
    repos: std::cell::RefCell<HashMap<Source, WeakEntity<Repo>>>,
    scroll: UniformListScrollHandle,
    selected: Option<String>,
}

/// One file's diff, read and colored.
struct Loaded {
    raw: u64,
    diff: FileDiff,
    note: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq)]
enum Row {
    Header(Arc<str>),
    Body(Arc<str>, DiffRow),
    Comment(Arc<str>, CommentId),
    Note(Arc<str>, &'static str),
    End(Arc<str>, bool),
    /// A line of its own under the last block.
    Footer(&'static str),
}

/// The colors a diff is drawn and highlighted with, from the theme.
#[derive(Clone, Copy, PartialEq)]
struct Paint {
    colors: [Hsla; 4],
    syntax: [Hsla; 4],
}

impl Paint {
    fn now() -> Self {
        Self {
            colors: [c("added"), c("removed"), c("diff-added"), c("diff-removed")],
            syntax: ["syntax-keyword", "syntax-string", "syntax-type", "syntax-comment"].map(c),
        }
    }
    fn diff(&self) -> DiffColors {
        let [added, removed, added_line, removed_line] = self.colors;
        DiffColors { added, removed, added_line, removed_line }
    }
}

/// The body of one Changes pane.
pub(in crate::window) struct ChangesView {
    app: WeakEntity<AppWindow>,
    props: Value,
    repo: Option<(Source, Entity<Repo>, Subscription)>,
    /// The read the loaded diffs belong to.
    shown: Option<Arc<Snapshot>>,
    paint: Paint,
    /// `changes.view`, as the rows were last built.
    view: DiffView,
    diffs: HashMap<Arc<str>, Arc<Loaded>>,
    /// Files read since `shown` arrived; the others still show the read before.
    fresh: HashSet<Arc<str>>,
    folded: HashSet<Arc<str>>,
    open: HashMap<Arc<str>, HashSet<usize>>,
    rows: Vec<Row>,
    comments: Vec<(PathBuf, LineSide, u32, CommentId)>,
    list: ListState,
    dirty: bool,
    loading: Option<Task<()>>,
    /// The file to bring to the top, once it has rows.
    reveal: Option<Arc<str>>,
    summary: Value,
    /// Rows built for the last frame, for the test that only visible rows are.
    #[cfg(test)]
    built: usize,
}

impl ChangesView {
    fn new(app: WeakEntity<AppWindow>, props: Value) -> Self {
        Self { app, props, repo: None, shown: None, paint: Paint::now(), view: DiffView::default(), diffs: HashMap::new(), fresh: HashSet::new(),
            folded: HashSet::new(), open: HashMap::new(), rows: vec![], comments: vec![], list: ListState::new(0, ListAlignment::Top, px(600.)),
            dirty: true, loading: None, reveal: None, summary: Value::Null, #[cfg(test)] built: 0 }
    }

    /// Follows the folder the pane reads and what changed in it.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(app) = self.app.upgrade() else { return };
        let view = app.read(cx).person.changes_view;
        if view != self.view { (self.view, self.dirty) = (view, true); }
        let source = app.read(cx).changes_source(&self.props);
        if self.repo.as_ref().map(|r| &r.0) != source.as_ref() {
            self.repo = source.map(|source| {
                let repo = app.update(cx, |app, cx| app.changes_column.get(&source, cx));
                let sub = cx.observe(&repo, |_, _, cx| cx.notify());
                (source, repo, sub)
            });
            (self.shown, self.loading, self.dirty) = (None, None, true);
            self.diffs.clear();
            self.fresh.clear();
            self.folded.clear();
            self.open.clear();
        }
        let Some((_, repo, _)) = &self.repo else { return };
        let read = repo.update(cx, |repo, cx| { repo.want(cx); repo.read.clone() });
        let paint = Paint::now();
        if paint != self.paint {
            self.paint = paint;
            self.diffs.clear();
            self.fresh.clear();
            self.dirty = true;
            self.load(window, cx);
        }
        match read {
            Some(Ok(read)) if !self.shown.as_ref().is_some_and(|shown| Arc::ptr_eq(shown, &read)) => {
                let first = self.shown.is_none();
                self.fresh.clear();
                self.dirty = true;
                if first { self.folded = read.files.iter().take(SHOWN).skip(EAGER).map(|f| f.path.as_str().into()).collect(); }
                let paths: HashSet<&str> = read.files.iter().map(|f| f.path.as_str()).collect();
                self.diffs.retain(|path, _| paths.contains(&**path));
                self.shown = Some(read);
                self.load(window, cx);
                self.load_comments(window, cx);
            }
            Some(Err(_)) if self.shown.take().is_some() => {
                self.diffs.clear();
                self.dirty = true;
            }
            _ => {}
        }
        self.publish_summary(window, cx);
        if let Some(path) = app.read(cx).changes_reveal.clone().filter(|_| self.props["folder"].is_null()) {
            let path: Arc<str> = path.into();
            self.folded.remove(&path);
            self.reveal = Some(path);
            self.dirty = true;
            let app = app.downgrade();
            window.defer(cx, move |_, cx| { let _ = app.update(cx, |app, cx| { app.changes_reveal = None; cx.notify(); }); });
            self.load(window, cx);
        }
        let comments = app.read(cx).diff_comments();
        if comments != self.comments {
            self.comments = comments;
            self.dirty = true;
        }
        if self.dirty { self.build(); }
    }

    /// The pane's header on the canvas shows these totals.
    fn publish_summary(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pane) = self.props["pane"].as_str().map(str::to_owned) else { return };
        let summary = self.shown.as_ref().map_or(Value::Null, |s| json!({"files": s.total, "add": s.add, "del": s.del}));
        if summary == self.summary { return; }
        self.summary = summary.clone();
        let app = self.app.clone();
        window.defer(cx, move |window, cx| {
            let _ = app.update(cx, |app, cx| app.run_key("canvas.pane_set", json!({"pane": pane, "props": {"changes_summary": summary}}), window, cx));
        });
    }

    /// Stored comments of the listed files, so they show on their lines.
    fn load_comments(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(read) = self.shown.clone() else { return };
        if self.repo.as_ref().is_some_and(|r| r.0.on.is_some()) { return; }
        let app = self.app.clone();
        window.defer(cx, move |window, cx| {
            let _ = app.update(cx, |app, cx| {
                let store = crate::comments::Store::app_home();
                for file in read.files.iter().take(SHOWN) {
                    let target = Target::File(Path::new(&read.root).join(&file.path));
                    if store.has(&target) && let Err(error) = app.load_comment_set(target, window, cx) {
                        app.command_error("Load comments", &error, window, cx);
                    }
                }
                cx.notify();
            });
        });
    }

    /// Reads every unfolded file that is not fresh, off the window thread, showing each as it comes.
    fn load(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let (Some(read), Some((source, ..))) = (self.shown.clone(), &self.repo) else { return };
        let wanted: Vec<(Change, Option<u64>)> = read.files.iter().take(SHOWN)
            .filter(|f| !self.folded.contains(f.path.as_str()) && !self.fresh.contains(f.path.as_str()))
            .map(|f| (f.clone(), self.diffs.get(f.path.as_str()).map(|d| d.raw))).collect();
        if wanted.is_empty() { return; }
        let (source, paint) = (source.clone(), self.paint);
        let (tx, rx) = async_channel::unbounded();
        cx.background_executor().spawn(async move {
            for (file, old) in wanted {
                let loaded = read_file(&source, &read, &file, old, paint);
                if tx.send((Arc::<str>::from(file.path), loaded)).await.is_err() { break; }
            }
        }).detach();
        self.loading = Some(cx.spawn(async move |this, cx| {
            while let Ok(first) = rx.recv().await {
                let mut batch = vec![first];
                while let Ok(next) = rx.try_recv() { batch.push(next); }
                let done = this.update(cx, |this, cx| {
                    for (path, loaded) in batch {
                        this.fresh.insert(path.clone());
                        if let Some(loaded) = loaded { this.diffs.insert(path, Arc::new(loaded)); this.dirty = true; }
                    }
                    cx.notify();
                });
                if done.is_err() { return; }
            }
            let _ = this.update(cx, |_, cx| gpui_shell::release_syntax(cx));
        }));
    }

    /// The flat list of rows, and the list told which of them are new.
    fn build(&mut self) {
        self.dirty = false;
        let mut rows = vec![];
        let split = self.view == DiffView::Split;
        if let Some(read) = &self.shown {
            for file in read.files.iter().take(SHOWN) {
                let path: Arc<str> = file.path.as_str().into();
                let folded = self.folded.contains(&path);
                rows.push(Row::Header(path.clone()));
                if !folded {
                    let absolute = Path::new(&read.root).join(&file.path);
                    let comments: Vec<_> = self.comments.iter().filter(|c| c.0 == absolute).collect();
                    match self.diffs.get(&path) {
                        None => rows.push(Row::Note(path.clone(), "Loading diff…")),
                        Some(loaded) => {
                            let lines = &loaded.diff.lines;
                            if lines.is_empty() {
                                rows.push(Row::Note(path.clone(), loaded.note.unwrap_or(if loaded.diff.binary { "Binary file · no text diff" } else { "No text diff" })));
                            }
                            let at = |side: LineSide, line: u32| {
                                let side = match side { LineSide::Old => DiffSide::Old, LineSide::New => DiffSide::New };
                                lines.iter().position(|l| l.place() == (side, line)).or_else(|| lines.iter().position(|l| l.number(side) == Some(line)))
                            };
                            let placed: Vec<_> = comments.iter().map(|c| (at(c.1, c.2), c.3.clone())).collect();
                            let keep = placed.iter().filter_map(|c| c.0).collect();
                            let none = HashSet::new();
                            for row in diff_rows(lines, split, self.open.get(&path).unwrap_or(&none), &keep) {
                                rows.push(Row::Body(path.clone(), row));
                                let shows = |i: usize| match row {
                                    DiffRow::Line(a) => a == i,
                                    DiffRow::Pair(a, b) => a == Some(i) || b == Some(i),
                                    DiffRow::Gap { .. } => false,
                                };
                                rows.extend(placed.iter().filter(|c| c.0.is_some_and(&shows)).map(|c| Row::Comment(path.clone(), c.1.clone())));
                            }
                            // A comment whose line is no longer in the diff stays under its file.
                            rows.extend(placed.iter().filter(|c| c.0.is_none()).map(|c| Row::Comment(path.clone(), c.1.clone())));
                            if !lines.is_empty() && let Some(note) = loaded.note { rows.push(Row::Note(path.clone(), note)); }
                        }
                    }
                }
                rows.push(Row::End(path, folded));
            }
            if read.total > SHOWN { rows.push(Row::Footer("Showing the first 1,000 changed files")); }
        }
        let head = self.rows.iter().zip(&rows).take_while(|(a, b)| a == b).count();
        let tail = self.rows[head..].iter().rev().zip(rows[head..].iter().rev()).take_while(|(a, b)| a == b).count();
        let (old, new) = (self.rows.len(), rows.len());
        if head != old || old != new { self.list.splice(head..old - tail, new - tail - head); }
        self.rows = rows;
        if let Some(path) = &self.reveal
            && let Some(at) = self.rows.iter().position(|r| matches!(r, Row::Header(p) if p == path))
        {
            self.list.scroll_to(gpui::ListOffset { item_ix: at, offset_in_item: px(0.) });
            // Rows above are still arriving: stay on the file until it has its own.
            if self.diffs.contains_key(path) { self.reveal = None; }
        }
    }

    fn toggle(&mut self, path: Arc<str>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.folded.remove(&path) { self.folded.insert(path); }
        self.dirty = true;
        self.load(window, cx);
        cx.notify();
    }

    fn toggle_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(read) = &self.shown else { return };
        if self.folded.is_empty() {
            self.folded = read.files.iter().take(SHOWN).map(|f| f.path.as_str().into()).collect();
        } else {
            self.folded.clear();
        }
        self.dirty = true;
        self.load(window, cx);
        cx.notify();
    }

    fn header(&self, ix: usize, path: &Arc<str>, cx: &mut Context<Self>) -> Option<DiffHeader> {
        let read = self.shown.as_ref()?;
        let file = read.files.iter().find(|f| f.path == **path)?;
        let local = self.repo.as_ref().is_some_and(|r| r.0.on.is_none());
        let absolute = format!("{}/{}", read.root, file.path);
        let mut header = DiffHeader::new(("changes-file", ix), &file.path, file_icon(&file.path), self.paint.diff())
            .folded(self.folded.contains(path)).counts(file.add, file.del)
            .on_toggle(cx.listener({
                let path = path.clone();
                move |this, _, window, cx| this.toggle(path.clone(), window, cx)
            }));
        let (app, open, gone, relative) = (self.app.clone(), absolute.clone(), file.state == State::Deleted, file.path.clone());
        if local && !gone {
            let (app, path) = (app.clone(), open.clone());
            header = header.on_open(move |_, window, cx| {
                let _ = app.update(cx, |app, cx| app.open_preview(json!({"path": path}), true, window, cx));
            });
        }
        Some(header.on_menu(move |_, window, cx| {
            let _ = app.update(cx, |app, cx| {
                let items = app.file_items(&open, &relative, local && !gone);
                app.open_list_menu(items, None, window, cx);
            });
        }))
    }

    fn row(&mut self, ix: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self.rows.get(ix).cloned() else { return div().into_any_element() };
        #[cfg(test)]
        { self.built += 1; }
        let pad = div().w_full().px(u(12.));
        let t = Tokens::of(cx);
        let note = |text: &'static str| div().px(u(16.)).py(u(6.)).text_size(u(12.)).line_height(u(18.)).text_color(t.faint).child(text);
        match row {
            Row::Header(path) => pad.children(self.header(ix, &path, cx)).into_any_element(),
            Row::End(_, folded) => pad.child(diff_end(folded, cx)).into_any_element(),
            Row::Footer(text) => pad.child(note(text)).into_any_element(),
            Row::Note(_, text) => pad.child(diff_body(cx).child(note(text))).into_any_element(),
            Row::Comment(path, id) => {
                let card = self.shown.as_ref().and_then(|read| {
                    let absolute = Path::new(&read.root).join(&*path);
                    self.app.update(cx, |app, cx| app.diff_comment_card(&absolute, &id, cx)).ok().flatten()
                });
                let (left, narrow) = if self.view == DiffView::Split { (28., 56.) } else { (68., 84.) };
                pad.child(diff_body(cx).children(card.map(|card| div().w_full().pt(u(6.)).pb(u(10.)).pl(u(left)).pr(u(narrow - left)).child(card))))
                    .into_any_element()
            }
            Row::Body(path, row) => {
                let Some(loaded) = self.diffs.get(&path).cloned() else { return pad.into_any_element() };
                let lines = &loaded.diff.lines;
                let body = match row {
                    DiffRow::Gap { start, len } => diff_body(cx).child(diff_gap(("changes-gap", ix), len, {
                        let (view, path) = (cx.weak_entity(), path.clone());
                        move |_, cx| { let _ = view.update(cx, |this, cx| {
                            this.open.entry(path.clone()).or_default().insert(start);
                            this.dirty = true;
                            cx.notify();
                        }); }
                    }, cx)),
                    DiffRow::Line(i) => diff_body(cx).children(lines.get(i).map(|line| diff_line(("changes-line", ix), line, self.paint.diff(), self.on_comment(path.clone(), loaded.clone()), cx))),
                    DiffRow::Pair(a, b) => diff_body(cx).child(diff_pair(("changes-pair", ix), a.and_then(|i| lines.get(i)), b.and_then(|i| lines.get(i)),
                        self.paint.diff(), self.on_comment(path.clone(), loaded.clone()), cx)),
                };
                // The body starts 6 px under the header's line.
                let first = ix > 0 && matches!(self.rows.get(ix - 1), Some(Row::Header(_)));
                pad.child(body.when(first, |d| d.pt(u(6.)))).into_any_element()
            }
        }
    }

    fn on_comment(&self, path: Arc<str>, loaded: Arc<Loaded>) -> ai_elements::OnComment {
        let (app, root) = (self.app.clone(), self.shown.as_ref().map(|s| s.root.clone()).unwrap_or_default());
        let local = self.repo.as_ref().is_some_and(|r| r.0.on.is_none());
        std::rc::Rc::new(move |side, line, at, window, cx| {
            let quote = loaded.diff.lines.iter().find(|l| l.place() == (side, line)).map(|l| l.text.to_string()).unwrap_or_default();
            let file = Path::new(&root).join(&*path);
            let side = match side { DiffSide::Old => LineSide::Old, DiffSide::New => LineSide::New };
            let _ = app.update(cx, |app, cx| {
                if local { app.comment_on_line(file, side, line, quote, at, window, cx) }
                else { app.command_error("Comment", "Comments work on this machine's files only", window, cx) }
            });
        })
    }

    /// The row above the files: what changed, since when, and how it is shown.
    fn crumbs(&self, cx: &mut Context<Self>) -> Div {
        let t = Tokens::of(cx);
        let read = self.shown.as_ref();
        let since = match self.props["since"].as_str() {
            Some(since) if self.props["base"].is_string() => format!("since {since} started, by anyone, with what was uncommitted before"),
            _ if read.is_some_and(|r| r.against.is_none()) => "not committed yet".into(),
            _ => "since the last commit".into(),
        };
        let app = self.app.clone();
        let segments = Segments::new("changes-view", usize::from(self.view == DiffView::Split)).item("Unified").item("Split").on_pick(move |ix, window, cx| {
            let view = if ix == 1 { DiffView::Split } else { DiffView::Unified };
            let _ = app.update(cx, |app, cx| app.set_diff_view(view, window, cx));
        });
        let root = read.map(|r| r.root.clone()).or_else(|| self.repo.as_ref().map(|r| r.0.folder.clone())).unwrap_or_default();
        let local = self.repo.as_ref().is_some_and(|r| r.0.on.is_none());
        let pane = self.props["pane"].as_str().map(str::to_owned);
        let app = self.app.clone();
        div().flex().flex_none().items_center().gap(u(6.)).h(u(38.)).pl(u(18.)).pr(u(10.)).overflow_hidden()
            .font_family(t.font_sans.clone()).text_size(u(13.)).line_height(u(18.85)).whitespace_nowrap()
            .when_some(read, |d, r| d
                .child(div().flex_none().child(format!("{} file{} changed", r.total, if r.total == 1 { "" } else { "s" })))
                .child(div().flex_none().text_color(self.paint.colors[0]).child(format!("+{}", r.add)))
                .child(div().flex_none().text_color(self.paint.colors[1]).child(format!("-{}", r.del))))
            .child(div().min_w_0().truncate().text_color(t.faint).child(if read.is_some() { since } else { String::new() }))
            .child(div().flex_1())
            .child(segments.flex_none())
            .child(IconButton::icon("changes-collapse", "icons/chevrons-down-up.svg", "Collapse or expand all files")
                .tooltip("Collapse or expand all files").on_click(cx.listener(|this, _, window, cx| this.toggle_all(window, cx))))
            .child(IconButton::icon("changes-more", "icons/ellipsis.svg", "More").tooltip("More").on_click(move |_, window, cx| {
                let _ = app.update(cx, |app, cx| {
                    let mut items = vec![];
                    if !root.is_empty() {
                        items.push(Item::new("Copy path", "file.copy_path", json!({"path": root})).icon("icons/copy.svg", true));
                        if local { items.push(Item::new("Reveal in Finder", "file.reveal", json!({"path": root}))); }
                    }
                    if let Some(pane) = &pane { items.extend(app.pane_items(pane)); }
                    app.open_list_menu(items, None, window, cx);
                });
            }))
    }

    /// The top file's header, held in view and pushed up by the next one.
    fn sticky(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let top = self.list.logical_scroll_top();
        let path = match self.rows.get(top.item_ix)? {
            Row::Header(path) => {
                if top.offset_in_item <= px(0.) { return None; }
                path
            }
            Row::Body(path, _) | Row::Comment(path, _) | Row::Note(path, _) => path,
            Row::End(..) | Row::Footer(_) => return None,
        };
        let at = self.rows.iter().position(|r| matches!(r, Row::Header(p) if p == path))?;
        let viewport = self.list.viewport_bounds();
        let push = self.rows[top.item_ix + 1..].iter().position(|r| matches!(r, Row::End(..)))
            .and_then(|n| self.list.bounds_for_item(top.item_ix + 1 + n))
            .map(|end| (end.origin.y - viewport.origin.y - u(41.).to_pixels(px(16.))).min(px(0.)))
            .unwrap_or(px(0.));
        let header = self.header(at, path, cx)?;
        Some(div().absolute().left_0().right_0().top(push).px(u(12.)).occlude().child(header).into_any_element())
    }
}

impl Render for ChangesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        { self.built = 0; }
        self.sync(window, cx);
        let t = Tokens::of(cx);
        let read = self.repo.as_ref().and_then(|r| r.1.read(cx).read.clone());
        let none = match &read {
            None if self.repo.is_none() => Some("No folder".to_owned()),
            None => Some("Loading changes…".to_owned()),
            Some(Err(error)) => Some(error.clone()),
            Some(Ok(read)) if read.total == 0 => Some(match self.props["since"].as_str() {
                Some(since) if self.props["base"].is_string() => format!("Nothing changed in this repository since {since} started"),
                _ => "No uncommitted changes".to_owned(),
            }),
            Some(Ok(_)) => None,
        };
        let root = div().size_full().flex().flex_col().overflow_hidden().text_color(t.foreground).child(self.crumbs(cx));
        if let Some(none) = none {
            return root.child(div().px(u(18.)).py(u(8.)).font_family(t.font_sans.clone()).text_size(u(13.)).text_color(t.muted_foreground).child(none));
        }
        let rows = list(self.list.clone(), cx.processor(Self::row)).size_full().pt(u(4.)).pb(u(40.));
        root.child(div().relative().flex_1().min_h_0().overflow_hidden().child(rows).children(self.sticky(cx)))
    }
}

/// Reads and colors one file. None when it reads as before (`old`).
fn read_file(source: &Source, read: &Snapshot, file: &Change, old: Option<u64>, paint: Paint) -> Option<Loaded> {
    let loaded = |raw, diff, note| Some(Loaded { raw, diff, note });
    let (mut text, mut cut) = match changes::patch(source, read, file, true) {
        Ok(patch) => patch,
        Err(_) => return loaded(0, FileDiff::default(), Some("Cannot preview this diff (too large or unreadable)")),
    };
    // With the whole file as context a huge file is cut before its changes: ask for them alone.
    if cut && let Ok(patch) = changes::patch(source, read, file, false) { (text, cut) = patch; }
    let raw = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut hasher);
        hasher.finish()
    };
    if old == Some(raw) { return None; }
    let mut diff = FileDiff::parse(&text, LINES);
    color(&file.path, &mut diff, paint);
    let note = (cut || diff.cut).then_some("Showing part of a very large diff");
    loaded(raw, diff, note)
}

/// Syntax colors, from the whole old and new text so a string or comment over lines holds.
fn color(path: &str, diff: &mut FileDiff, paint: Paint) {
    let name = path.rsplit('/').next().unwrap_or(path);
    let ext = name.rsplit('.').next().unwrap_or(name).to_ascii_lowercase();
    let language = match ext.as_str() {
        "md" | "mdx" => "markdown",
        "ts" | "tsx" | "mts" | "cts" | "jsx" | "mjs" | "cjs" => "js",
        "toml" => "yaml",
        "jsonc" => "json",
        "svelte" | "vue" => "html",
        ext => ext,
    };
    let [keyword, string, kind, comment] = paint.syntax;
    for new in [true, false] {
        let side = |l: &ai_elements::DiffLine| if new { l.kind != LineKind::Removed } else { l.kind != LineKind::Added };
        let mut text = String::new();
        let lines: Vec<(usize, usize)> = diff.lines.iter().enumerate().filter(|(_, l)| side(l)).map(|(i, l)| {
            let start = text.len();
            text.push_str(&l.text);
            text.push('\n');
            (i, start)
        }).collect();
        if text.len() > COLORED { continue; }
        let names = gpui_shell::highlight_names(language, &text);
        let mut from = 0;
        for (i, start) in lines {
            // Context shows once; the new side colors it.
            if !new && diff.lines[i].kind == LineKind::Context { continue; }
            let end = start + diff.lines[i].text.len();
            while names.get(from).is_some_and(|n| n.0.end <= start) { from += 1; }
            diff.lines[i].spans = names[from..].iter().take_while(|n| n.0.start < end).filter_map(|(range, name)| {
                let color = match *name {
                    "keyword" | "boolean" => keyword,
                    "string" | "string.escape" | "number" => string,
                    "type" => kind,
                    "comment" => comment,
                    _ => return None,
                };
                let range = range.start.max(start) - start..range.end.min(end) - start;
                (!range.is_empty()).then(|| (range, gpui::HighlightStyle { color: Some(color), ..Default::default() }))
            }).collect();
        }
    }
}

/// The file column's icon for a path, as the files mod picks them.
fn file_icon(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    let icon = match name.rsplit_once('.').map_or("", |n| n.1) {
        _ if matches!(name.as_str(), "package-lock.json" | "pnpm-lock.yaml" | "go.sum") => "lock",
        "rs" => "rs",
        "ts" | "tsx" | "mts" | "cts" => "ts",
        "js" | "jsx" | "mjs" | "cjs" => "js",
        "json" | "jsonc" | "json5" => "json",
        "md" | "mdx" => "md",
        "css" | "scss" | "sass" | "less" => "css",
        "sh" | "bash" | "zsh" | "fish" | "ps1" => "sh",
        "toml" | "yaml" | "yml" | "ini" | "cfg" | "conf" | "env" => "toml",
        "html" | "htm" | "xml" | "vue" | "svelte" | "astro" | "c" | "cc" | "cpp" | "cs" | "go" | "h" | "hpp" | "java" | "kt" | "lua" | "php" | "py" | "rb" | "sql" | "swift" | "zig" => "html",
        "lock" | "lockb" => "lock",
        "gitignore" | "gitattributes" | "gitmodules" | "gitkeep" => "git",
        "svg" => "svg",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "icns" | "tif" | "tiff" | "avif" => "img",
        "pdf" => "pdf",
        _ => "file",
    };
    format!("mods/files/{icon}.svg")
}

impl Column {
    /// The one reader of `source`, shared while anything holds it.
    fn get<T>(&self, source: &Source, cx: &mut Context<T>) -> Entity<Repo> {
        let mut repos = self.repos.borrow_mut();
        repos.retain(|_, repo| repo.upgrade().is_some());
        if let Some(repo) = repos.get(source).and_then(WeakEntity::upgrade) { return repo; }
        let repo = cx.new(|_| Repo::new(source.clone()));
        repos.insert(source.clone(), repo.downgrade());
        repo
    }

}

impl AppWindow {
    /// The body of the Changes pane in `slot`, made on first sight.
    pub(in crate::window) fn new_changes_view(&self, props: Value, cx: &mut Context<Self>) -> Entity<ChangesView> {
        let app = cx.weak_entity();
        cx.new(|_| ChangesView::new(app, props))
    }

    /// The folder a Changes pane reads: its own (a helper's, since it started), else the one the
    /// file column follows: the focused pane's, the terminal's or the space's (the files mod's
    /// `location`).
    fn changes_source(&self, props: &Value) -> Option<Source> {
        if let Some(folder) = props["folder"].as_str() {
            return Some(Source { folder: folder.to_owned(), on: None, base: props["base"].as_str().map(str::to_owned) });
        }
        let space = if self.has_canvas() { self.canvas_state.active_dock_space() } else { self.model.active.as_deref() };
        let space = space.and_then(|id| self.model.space(id));
        let block = overlay_terminal_block(&self.overlays, self.window_terminal.as_deref())
            .or_else(|| terminal_block(&self.chrome, self.focused_pane.as_deref()));
        let (address, on) = match block.and_then(|b| b.terminal()) {
            Some(address) => (Some(address.to_owned()), address.split_once('/').map(|a| a.0.to_owned())),
            None => {
                let pane = self.model.focused_pane();
                let own = pane.as_deref().and_then(|p| self.model.address_of(p));
                let shown = own.filter(|a| self.cwds.contains_key(a)).or_else(|| if self.shows_agent() { self.shown_agent() } else { None });
                (shown, space.and_then(|s| s.machine.clone()))
            }
        };
        let folder = address.and_then(|a| self.cwds.get(&a).cloned()).or_else(|| space.map(|s| s.folder.clone())).filter(|f| !f.is_empty())?;
        Some(Source { folder, on, base: None })
    }

    /// Writes `changes.view`, so the choice outlives a restart.
    fn set_diff_view(&mut self, view: DiffView, window: &mut Window, cx: &mut Context<Self>) {
        match crate::settings::set_setting("changes.view", &json!(view)) {
            Ok(()) => self.person.changes_view = view,
            Err(e) => self.toast(Toast { title: "The diff view was not saved".into(), body: Some(e), level: Level::Error, action: None }, window, cx),
        }
        window.refresh();
    }

    /// The column's read, asked for as it is drawn.
    pub(super) fn column_changes(&self, cx: &mut Context<Self>) -> Option<Answer> {
        let source = self.changes_source(&Value::Null);
        let mut held = self.changes_column.repo.borrow_mut();
        if held.as_ref().map(|h| &h.0) != source.as_ref() {
            *held = source.map(|source| {
                let repo = self.changes_column.get(&source, cx);
                let sub = cx.observe(&repo, |_, _, cx| cx.notify());
                (source, repo, sub)
            });
        }
        held.as_ref()?.1.update(cx, |repo, cx| { repo.want(cx); repo.read.clone() })
    }

    /// The column's Changes segment: one row a file.
    pub(super) fn changes_list(&self, read: Option<Answer>, cx: &mut Context<Self>) -> Div {
        let t = Tokens::of(cx);
        let note = |text: &str| div().px(u(16.)).py(u(8.)).text_size(u(13.)).line_height(u(18.)).text_color(t.muted_foreground).child(text.to_owned());
        let viewing = mods::shared("files.viewing").is_some_and(|v| v == json!(true));
        let read = match read {
            _ if viewing => return div().child(note("No uncommitted changes")),
            None if self.changes_column.repo.borrow().is_none() => return div().child(note("No folder")),
            None => return div().child(note("Loading changes…")),
            Some(Err(error)) => return div().child(note(&error)),
            Some(Ok(read)) if read.total == 0 => return div().child(note("No uncommitted changes")),
            Some(Ok(read)) => read,
        };
        let shown = read.files.len().min(SHOWN);
        let rows = shown + usize::from(read.total > SHOWN);
        let background = t.surfaces.panel.background;
        let scroll = self.changes_column.scroll.clone();
        let list = uniform_list("canvas-changes", rows, cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
            range.map(|ix| this.change_row(&read, ix, cx)).collect()
        })).track_scroll(&self.changes_column.scroll).size_full().px(u(8.));
        div().relative().child(list).child(edge_fades(background, move |_| {
            let base = scroll.0.borrow().base_handle.clone();
            (-base.offset().y, base.max_offset().y)
        }))
    }

    fn change_row(&self, read: &Arc<Snapshot>, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let t = Tokens::of(cx);
        let Some(file) = read.files.get(ix).filter(|_| ix < SHOWN) else {
            return div().h(u(31.)).px(u(8.)).text_size(u(12.)).text_color(t.faint).child("Showing the first 1,000 changed files").into_any_element();
        };
        let absolute = format!("{}/{}", read.root, file.path);
        let on = self.changes_column.selected.as_ref() == Some(&absolute);
        let local = self.changes_column.repo.borrow().as_ref().is_some_and(|h| h.0.on.is_none());
        let (open, path, relative, gone) = (absolute.clone(), file.path.clone(), file.path.clone(), file.state == State::Deleted);
        let row = ai_elements::change_row(("change", ix), &file.path, file_icon(&file.path), file.add, file.del, file.state.mark(),
            Paint::now().diff(), on, cx)
            .debug_selector(move || format!("change-{ix}"))
            .on_click(cx.listener(move |this, _, window, cx| this.open_change(path.clone(), open.clone(), window, cx)))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                let items = this.file_items(&absolute, &relative, local && !gone);
                this.open_list_menu(items, None, window, cx);
            }));
        div().h(u(31.)).child(row).into_any_element()
    }

    /// What a right click on a changed file offers; `present` when it is a file on this machine.
    fn file_items(&self, absolute: &str, relative: &str, present: bool) -> Vec<Item> {
        let mut items = vec![];
        if present {
            items.push(Item::new("Open file", "preview.open", json!({"path": absolute})).icon("icons/file-text.svg", true));
        }
        items.push(Item::new("Copy path", "file.copy_path", json!({"path": absolute})).icon("icons/copy.svg", true));
        items.push(Item::new("Copy relative path", "file.copy_path", json!({"path": relative})).icon("icons/copy.svg", true));
        if present {
            items.push(Item::new("Reveal in Finder", "file.reveal", json!({"path": absolute})));
            items.extend(self.panel_editors().into_iter().map(|e| {
                Item::new(format!("Open in {}", e.name), "panel.editor", json!({"choice": e.key, "path": absolute})).icon(e.icon, e.tint)
            }));
        }
        items
    }

    /// The Changes tab at `path`: the open one that reads the column's folder, else a new one.
    fn open_change(&mut self, path: String, absolute: String, window: &mut Window, cx: &mut Context<Self>) {
        self.changes_column.selected = Some(absolute);
        self.changes_reveal = Some(path);
        let state = &self.canvas_state;
        let open = state.panel_tabs().find(|t| t.pane_id().is_some_and(|id| state.doc.panes.iter().any(|p| {
            &p.id == id && p.kind_name() == "mod:changes" && matches!(&p.kind, canvas::Kind::Mod { props, .. } if props.get("folder").is_none_or(Value::is_null))
        }))).cloned();
        match open {
            Some(tab) => self.select_panel_tab(tab, window, cx),
            None => self.run_key("canvas.pane_new", json!({"kind": "mod:changes"}), window, cx),
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{Row, file_icon};
    use super::super::super::tests::{in_own_process, open_window, running_alone};
    use gpui::{Entity, TestAppContext, VisualTestContext, point, px};
    use serde_json::json;

    /// The one rule the diff and the file editor color names by.
    #[test]
    fn capitalized_words_are_types_and_self_is_a_keyword() {
        let text = "let p: Point = Self::at(f32::MAX); // Rect\n\"Text\"\n";
        let names = gpui_shell::highlight_names("rs", text);
        let of = |word: &str| names.iter().find(|(range, _)| &text[range.clone()] == word).map(|(_, name)| *name);
        assert_eq!((of("Point"), of("f32"), of("Self")), (Some("type"), Some("type"), Some("keyword")));
        assert_eq!((of("Rect"), of("Text")), (None, Some("string")), "not inside a comment or a string");
        assert!(gpui_shell::highlight_names("md", "Words in Prose").iter().all(|(_, name)| *name != "type"));
    }

    const HEAD: &str = "window::canvas_view::changes_view::tests::long_diff_headless";

    #[test]
    fn a_five_thousand_line_diff_builds_only_the_rows_on_screen() { in_own_process(HEAD); }

    #[gpui::test]
    fn long_diff_headless(cx: &mut TestAppContext) {
        if !running_alone(HEAD) { return; }
        let repo = std::env::temp_dir().join(format!("canopy-long-diff-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir_all(&repo).unwrap();
        let git = |args: &[&str]| assert!(std::process::Command::new("git").arg("-C").arg(&repo)
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"]).args(args)
            .output().unwrap().status.success(), "{args:?}");
        let lines = |word: &str| (0..5000).map(|i| format!("let {word}_{i} = {i};\n")).collect::<String>();
        git(&["init", "-q"]);
        std::fs::write(repo.join("long.rs"), lines("old")).unwrap();
        std::fs::write(repo.join("short.rs"), "a\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "-qm", "one"]);
        std::fs::write(repo.join("long.rs"), lines("new")).unwrap();
        std::fs::write(repo.join("short.rs"), "b\n").unwrap();

        let (app, cx) = open_window(cx, "long-diff", "", json!({"id":"root","type":"canvas"}));
        app.update_in(cx, |this, window, cx| {
            let document = this.documents.entry("".into()).or_default();
            (document.read_attempted, document.available) = (true, true);
            this.model.add_space("sp1", "api", repo.to_str().unwrap(), crate::model::Tab::new("tab1", "", "pane1", "t1"));
            this.go_room(Some("sp1".into()), window, cx);
        });
        cx.run_until_parked();
        app.update_in(cx, |this, window, cx| this.run("panel.show", json!({"tab":"mod:changes"}), window, cx));
        let draw = |cx: &mut VisualTestContext| {
            for _ in 0..4 {
                cx.run_until_parked();
                cx.update(|window, _| window.refresh());
            }
            cx.run_until_parked();
        };
        draw(cx);
        let view: Entity<super::ChangesView> = app.update(cx, |this, _| this.copies.values().find_map(|c| c.changes.clone()).expect("the changes pane"));
        let (rows, built, snapshot) = view.update(cx, |view, _| (view.rows.len(), view.built, view.shown.clone().unwrap()));
        assert_eq!((snapshot.total, snapshot.add, snapshot.del), (2, 5001, 5001));
        assert!(rows > 10_000, "{rows} rows");
        // The window's height and the list's overdraw, never the diff.
        assert!(built > 0 && built < 200, "{built} rows built for one frame");

        // Scrolled into the long file, its header stays and the frame still builds a screenful.
        view.update(cx, |view, cx| { view.list.scroll_to(gpui::ListOffset { item_ix: 4000, offset_in_item: px(0.) }); cx.notify(); });
        draw(cx);
        view.update(cx, |view, cx| {
            assert!(view.built < 200, "{}", view.built);
            assert!(view.sticky(cx).is_some());
        });

        // Folding drops a file's rows, and a press on the column's row brings the file to the top.
        view.update_in(cx, |view, window, cx| view.toggle("long.rs".into(), window, cx));
        draw(cx);
        assert!(view.update(cx, |view, _| view.rows.len()) < 10);
        app.update_in(cx, |this, window, cx| {
            let absolute = format!("{}/short.rs", snapshot.root);
            this.open_change("short.rs".into(), absolute, window, cx);
        });
        draw(cx);
        view.update(cx, |view, _| {
            let top = view.list.logical_scroll_top().item_ix;
            let header = view.rows.iter().position(|r| matches!(r, Row::Header(p) if &**p == "short.rs")).unwrap();
            // A list this short cannot scroll, so the file is at or below the top.
            assert!(top <= header);
        });
        let tabs = app.update(cx, |this, _| this.canvas_state.doc.panes.iter().filter(|p| p.kind_name() == "mod:changes").count());
        assert_eq!(tabs, 1, "the open tab is used again");

        // Split is written to config.toml, and the open tab follows the setting.
        app.update_in(cx, |this, window, cx| this.set_diff_view(crate::settings::DiffView::Split, window, cx));
        draw(cx);
        assert_eq!(crate::settings::get_setting("changes.view").unwrap(), json!("split"));
        assert!(view.update(cx, |view, _| view.rows.iter().any(|r| matches!(r, Row::Body(_, ai_elements::DiffRow::Pair(..))))));

        // And it follows an edit of config.toml.
        for (config, split) in [("unified", false), ("split", true)] {
            let layout = std::fs::read_to_string(crate::settings::path()).unwrap().split("[changes]").next().unwrap().to_owned();
            std::fs::write(crate::settings::path(), format!("{layout}[changes]\nview = \"{config}\"\n")).unwrap();
            app.update_in(cx, |this, window, cx| { this.watched.settings = Some(std::time::UNIX_EPOCH); this.reload_config(window, cx); });
            draw(cx);
            assert_eq!(view.update(cx, |view, _| view.rows.iter().any(|r| matches!(r, Row::Body(_, ai_elements::DiffRow::Pair(..))))), split, "{config}");
        }

        // A comment on a line is kept under its side and shows as a row.
        app.update_in(cx, |this, window, cx| {
            let path = std::path::Path::new(&snapshot.root).join("short.rs");
            this.comment_on_line(path, crate::comments::LineSide::Old, 1, "a".into(), point(px(10.), px(10.)), window, cx);
        });
        draw(cx);
        assert!(view.update(cx, |view, _| view.rows.iter().any(|r| matches!(r, Row::Comment(p, _) if &**p == "short.rs"))));
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn icons_follow_the_files_mod() {
        assert_eq!(["a/b.rs", "Cargo.lock", "package-lock.json", "README", "x.constructor"].map(file_icon),
            ["rs", "lock", "lock", "file", "file"].map(|i| format!("mods/files/{i}.svg")));
    }
}
