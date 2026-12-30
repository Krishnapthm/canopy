//! The file column and the space name that heads it: the name as a field, the Files, Changes and
//! Comments segments, and what each shows. The tree and the branch row are the files mod's; the
//! changed files are the app's (changes_view.rs) and comments are the ones the window holds.
//! docs/site/content/files.md explains it.
use super::*;
use ai_elements::{Button as IconButton, NameField, Renamed, Segments, Tokens, u};
use gpui_base::input::{InputEvent, InputState};

/// What the file column shows. Kept in the shared value `files.segment`, which the files mod reads
/// too: the branch row's totals open Changes by writing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Segment { Files, Changes, Comments }

impl Segment {
    const ALL: [Self; 3] = [Self::Files, Self::Changes, Self::Comments];
    const KEY: &str = "files.segment";
    pub(super) fn parse(value: Option<&Value>) -> Self {
        match value.and_then(Value::as_str) { Some("changes") => Self::Changes, Some("comments") => Self::Comments, _ => Self::Files }
    }
    pub(super) fn name(self) -> &'static str { match self { Self::Files => "files", Self::Changes => "changes", Self::Comments => "comments" } }
    fn label(self) -> &'static str { match self { Self::Files => "Files", Self::Changes => "Changes", Self::Comments => "Comments" } }
    fn current() -> Self { Self::parse(mods::shared(Self::KEY).as_ref()) }
    pub(super) fn show(self) { mods::set_shared(Self::KEY.into(), json!(self.name())); }
}

/// The fields of the strip and the column head, which live as long as what they edit.
#[derive(Default)]
pub(in crate::window) struct Fields {
    /// The shown space's name, made anew for another space so an edit never renames the wrong one.
    pub(super) name: Option<(String, Entity<NameField>, Subscription)>,
    /// Search spaces, once the open strip has had a list too long for it.
    pub(super) search: Option<(Entity<InputState>, Subscription)>,
    /// The window's height, which says whether the open strip's list fits.
    pub(super) window_height: f32,
    /// The strip row under the pointer: its name slides.
    pub(super) hover: Option<SharedString>,
    pub(super) tools: super::shell::ToolHover,
}

impl AppWindow {
    /// Before a frame: the name field follows the shown space, and the search field exists while
    /// the strip is open.
    pub(in crate::window) fn sync_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fields.window_height = window.viewport_size().height.into();
        self.read_stored_comments();
        self.sync_editor_comments(window, cx);
        let shown = self.panel_space().map(|s| (s.id.clone(), self.model.space_name(s, &home())));
        match shown {
            None => self.fields.name = None,
            Some((id, name)) => match &self.fields.name {
                Some((of, field, _)) if *of == id => field.update(cx, |field, cx| field.set(name, cx)),
                _ => {
                    let field = cx.new(|_| NameField::new(name, "Space name"));
                    let space = id.clone();
                    let sub = cx.subscribe_in(&field, window, move |this, _, Renamed(name), window, cx| {
                        this.run_key("space.rename", json!({"id": space, "name": name.as_ref()}), window, cx);
                    });
                    self.fields.name = Some((id, field, sub));
                }
            },
        }
        if !self.canvas_state.doc.panel.strip_open {
            self.fields.search = None;
        } else if self.fields.search.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search spaces"));
            let sub = cx.subscribe(&input, |_, _, event, cx| if matches!(event, InputEvent::Change) { cx.notify(); });
            self.fields.search = Some((input, sub));
        }
    }

    /// The row above the files: the space's name, searching the files and hiding this side.
    pub(super) fn space_head(&self, cx: &mut Context<Self>) -> Div {
        let muted = Tokens::of(cx).muted_foreground;
        let name = match &self.fields.name {
            Some((_, field, _)) => div().min_w_0().ml(u(-2.)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(field.clone()),
            None => div().min_w_0().px(u(6.)).truncate().font_weight(FontWeight::MEDIUM).text_size(u(13.)).text_color(muted).child("Home"),
        };
        let button = |el: IconButton| div().flex_none().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(el);
        let search = self.act(cx, |this, (): (), _, cx| this.search_files(cx));
        let hide = self.act(cx, |this, (): (), window, cx| this.run("panel.tree", json!({}), window, cx));
        self.window_drag(div().flex().flex_none().items_center().gap(u(2.)), cx)
            .child(name).child(div().flex_1())
            .child(button(IconButton::icon("files-search", "icons/search.svg", "Search files").tooltip("Search files")
                .on_click(move |_, window, cx| search((), window, cx))))
            .child(button(IconButton::icon("files-hide", "mods/workspace-chrome/panel-left.svg", "Hide files").tooltip("Hide files")
                .on_click(move |_, window, cx| hide((), window, cx))))
    }

    /// Shows or hides the files mod's filter, with the file tree in front.
    fn search_files(&mut self, cx: &mut Context<Self>) {
        Segment::Files.show();
        if let Some(copy) = self.copies.get("canvas-tree") { mods::send_command_to(copy.id, "search"); }
        cx.notify();
    }

    /// The segments, then the files mod's tree with the branch row at its foot. The changes and
    /// the comments stand above that row, which the mod then draws alone.
    pub(super) fn file_column(&self, cx: &mut Context<Self>) -> Div {
        let shown = Segment::current();
        let read = self.column_changes(cx);
        let viewing = mods::shared("files.viewing").is_some_and(|v| v == json!(true));
        let changed = read.as_ref().and_then(|r| r.as_ref().ok()).filter(|_| !viewing).map_or(0, |r| r.total);
        let comments = self.space_comments();
        let mut segments = Segments::new("files-segments", Segment::ALL.iter().position(|s| *s == shown).unwrap_or(0));
        for segment in Segment::ALL {
            let count = match segment { Segment::Files => 0, Segment::Changes => changed, Segment::Comments => comments.len() };
            segments = if count > 0 { segments.counted(segment.label(), count) } else { segments.item(segment.label()) };
        }
        let pick = self.act(cx, |this, ix: usize, window, cx| this.run("panel.segment", json!({"name": Segment::ALL[ix].name()}), window, cx));
        let segments = segments.on_pick(pick).flex_none().mx(u(10.)).mt(u(2.)).mb(u(8.));
        let body = div().child(self.render_slot("canvas-tree", cx));
        div().flex_1().min_h_0().flex().flex_col().child(segments).map(|d| match shown {
            Segment::Files => d.child(body.flex_1().min_h_0()),
            Segment::Changes => d.child(self.changes_list(read, cx).flex_1().min_h_0()).child(body.flex_none().h(u(32.))),
            Segment::Comments => d.child(self.comment_list(comments, cx)).child(body.flex_none().h(u(32.))),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Segment;
    use serde_json::json;

    #[test]
    fn an_unknown_segment_is_files() {
        for segment in Segment::ALL { assert_eq!(Segment::parse(Some(&json!(segment.name()))), segment); }
        assert_eq!([None, Some(&json!("x")), Some(&json!(2))].map(Segment::parse), [Segment::Files; 3]);
    }
}

#[cfg(test)]
mod window_tests {
    use super::super::super::tests::{in_own_process, open_window, running_alone};
    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    use serde_json::json;

    const HEAD: &str = "window::canvas_view::file_column::window_tests::name_and_search_headless";

    #[test]
    fn the_space_name_renames_and_a_full_strip_can_be_searched() { in_own_process(HEAD); }

    #[gpui::test]
    fn name_and_search_headless(cx: &mut TestAppContext) {
        if !running_alone(HEAD) { return; }
        let (view, cx) = open_window(cx, "space-head", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            let document = this.documents.entry("".into()).or_default();
            document.read_attempted = true;
            document.available = true;
            this.model.add_space("sp1", "api", "/tmp/herdr-api", crate::model::Tab::new("tab1", "", "pane1", "t1"));
            this.go_room(Some("sp1".into()), window, cx);
        });
        cx.run_until_parked();
        let name = |cx: &mut VisualTestContext| view.update(cx, |this, _| {
            let space = this.model.space("sp1").unwrap();
            (space.name.clone(), this.model.space_name(space, "/home/me"))
        });
        let click = |cx: &mut VisualTestContext, id: &'static str| {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            let at = cx.debug_bounds(id).unwrap().center();
            cx.simulate_click(at, Modifiers::default());
            cx.run_until_parked();
        };
        // While it is edited the field is as wide as its text, and never wider than its row.
        let width = |cx: &mut VisualTestContext| f32::from(cx.debug_bounds("name-field").unwrap().size.width);
        let resting = width(cx);
        click(cx, "name-field");
        assert!((width(cx) - resting).abs() < 4., "{} then {resting}", width(cx));
        cx.simulate_input("a much longer name");
        cx.run_until_parked();
        let long = width(cx);
        assert!(long > resting + 60., "{long} after {resting}");
        cx.simulate_input(&" and longer".repeat(9));
        cx.run_until_parked();
        assert!(width(cx) < 220., "{}", width(cx));
        cx.simulate_keystrokes("escape");
        for (typed, key, kept) in [("herdr", "enter", "herdr"), ("other", "escape", "herdr"), ("", "enter", "")] {
            click(cx, "name-field");
            if typed.is_empty() { cx.simulate_keystrokes("backspace"); } else { cx.simulate_input(typed); }
            cx.simulate_keystrokes(key);
            cx.run_until_parked();
            assert_eq!(name(cx).0, kept, "{typed:?} {key}");
        }
        assert_eq!(name(cx).1, "herdr-api", "an empty name is the folder's again");

        view.update(cx, |this, cx| { this.canvas_state.doc.panel.strip_open = true; cx.notify(); });
        cx.run_until_parked();
        assert!(cx.debug_bounds("canvas-spaces-search").is_none(), "the list fits");
        view.update(cx, |this, cx| {
            for i in 0..40 { this.model.add_space(&format!("x{i}"), "more", "/tmp/x", crate::model::Tab::new(&format!("xt{i}"), "", &format!("xp{i}"), &format!("x{i}t"))); }
            cx.notify();
        });
        cx.run_until_parked();
        click(cx, "canvas-spaces-search");
        cx.simulate_input("herdr-ap");
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert!(cx.debug_bounds("space-tab-sp1").is_some() && cx.debug_bounds("space-tab-x0").is_none());
    }
}
