use super::*;
use ai_elements::*;
use std::{collections::HashSet, rc::Rc};

const TEXT: &str = "@@ -20,6 +20,6 @@\n impl Camera {\n     /// Moves the view.\n-    pub fn pan(&mut self, dx: f32, dy: f32) {\n-        self.x -= dx / self.zoom;\n+    pub fn pan(&mut self, d: Point) {\n+        self.x -= d[0] / self.zoom;\n+        self.y -= d[1] / self.zoom;\n     }\n }\n";

fn colors() -> DiffColors {
    let (added, removed) = (rgb(0x3fb950).into(), rgb(0xf85149).into());
    let tint = |c: Hsla| c.opacity(0.1);
    DiffColors { added, removed, added_line: tint(added), removed_line: tint(removed) }
}

/// One file's block, unified or split, and the list rows that lead to it.
fn file(split: bool, cx: &mut App) -> Div {
    let diff = FileDiff::parse(TEXT, 1000);
    let colors = colors();
    let comment: OnComment = Rc::new(|_, _, _, _, _| {});
    let rows = diff_rows(&diff.lines, split, &HashSet::new(), &HashSet::new());
    let body = rows.iter().enumerate().map(|(i, row)| match *row {
        DiffRow::Gap { len, .. } => diff_gap(i, len, |_, _| {}, cx).into_any_element(),
        DiffRow::Line(at) => diff_line(i, &diff.lines[at], colors, comment.clone(), cx).into_any_element(),
        DiffRow::Pair(old, new) => diff_pair(i, old.map(|at| &diff.lines[at]), new.map(|at| &diff.lines[at]), colors, comment.clone(), cx).into_any_element(),
    }).collect::<Vec<_>>();
    div().flex().flex_col().p(u(12.))
        .child(change_row("row", "src/canophy/camera.rs", "icons/file-text.svg", 3, 2, "M", colors, true, cx))
        .child(change_row("new", "docs/a-very-long-folder-name/that-runs-under-the-counts/notes.md", "icons/file-text.svg", 0, 0, "U", colors, false, cx))
        .child(div().h(u(12.)))
        .child(DiffHeader::new("head", "src/canophy/camera.rs", "icons/file-text.svg", colors).counts(3, 2).on_open(|_, _, _| {}))
        .child(diff_body(cx).children(body))
        .child(diff_end(false, cx))
}

pub fn scenes() -> Vec<Scene> {
    vec![
        Scene { name: "diff-unified", size: (560., 360.), act: None, build: |_, cx| still(cx, |_, cx| file(false, cx)) },
        Scene { name: "comments", size: (640., 300.), act: None, build: |_, cx| still(cx, |_, cx| comments(cx)) },
        Scene { name: "diff-split", size: (900., 320.), act: None, build: |_, cx| still(cx, |_, cx| file(true, cx)) },
    ]
}

/// A saved comment, one being written, and the bar highlighting text offers.
fn comments(cx: &mut App) -> Div {
    let t = Tokens::of(cx);
    let button = |id: &'static str, text: &'static str, variant: Variant| Button::new(id).child(text).size(ButtonSize::Sm).variant(variant);
    div().size_full().p(u(16.)).flex().flex_col().items_start().gap(u(10.)).bg(t.surfaces.panel.background)
        .child(CommentCard::new("saved", "Use the space between the two panels here, not a fixed number.").note("Waiting to send")
            .action(button("delete", "Delete", Variant::Ghost)).action(button("send", "Send to Claude Code", Variant::Default)))
        .child(CommentCard::new("draft", div().h(u(44.)).text_color(t.faint).child("Tell the agent what to change")).note("Lines 18 to 19")
            .action(button("cancel", "Cancel", Variant::Ghost)).action(button("add", "Add comment", Variant::Default)))
        .child(SelectionBar::new().child(button("comment", "Comment", Variant::Ghost).into_any_element()).child(button("ask", "Ask", Variant::Ghost).into_any_element()))
}
