use std::ops::Range;

use gpui::{InteractiveElement, IntoElement, ParentElement, Styled, div};
use gpui_base::TextView;

/// The source draft behind an editable rendered Markdown plan.
///
/// GPUI TextView owns Markdown parsing and hit-testing; this small model owns
/// source edits so save and review always see the exact Markdown bytes.
#[derive(Clone, Debug)]
pub(super) struct Draft {
    original: String,
    text: String,
    edits: Vec<Edit>,
    cursor: usize,
}

#[derive(Clone, Debug)]
struct Edit {
    range: Range<usize>,
    removed: String,
    inserted: String,
}

impl Draft {
    pub(super) fn new(original: impl Into<String>) -> Self {
        let original = original.into();
        Self {
            text: original.clone(),
            original,
            edits: Vec::new(),
            cursor: 0,
        }
    }

    pub(super) fn text(&self) -> &str {
        &self.text
    }
    pub(super) fn original(&self) -> &str {
        &self.original
    }
    pub(super) fn dirty(&self) -> bool {
        self.text != self.original
    }

    /// Replace a UTF-8 source range and record one undoable transaction.
    pub(super) fn replace(&mut self, range: Range<usize>, inserted: &str) -> Range<usize> {
        assert!(range.start <= range.end && range.end <= self.text.len());
        assert!(self.text.is_char_boundary(range.start) && self.text.is_char_boundary(range.end));
        let removed = self.text[range.clone()].to_owned();
        self.text.replace_range(range.clone(), inserted);
        let inserted_range = range.start..range.start + inserted.len();
        self.edits.truncate(self.cursor);
        self.edits.push(Edit {
            range,
            removed,
            inserted: inserted.to_owned(),
        });
        self.cursor += 1;
        inserted_range
    }

    pub(super) fn undo(&mut self) -> bool {
        let Some(edit) = self
            .cursor
            .checked_sub(1)
            .and_then(|index| self.edits.get(index))
        else {
            return false;
        };
        self.text.replace_range(
            edit.range.start..edit.range.start + edit.inserted.len(),
            &edit.removed,
        );
        self.cursor -= 1;
        true
    }

    pub(super) fn redo(&mut self) -> bool {
        let Some(edit) = self.edits.get(self.cursor) else {
            return false;
        };
        let start = edit.range.start;
        let end = edit.range.end;
        self.text.replace_range(start..end, &edit.inserted);
        self.cursor += 1;
        true
    }

    /// Map a source anchor through edits. An anchor touched by a replacement is
    /// discarded; edits wholly before it shift it by their byte-length delta.
    pub(super) fn map_anchor(&self, mut range: Range<usize>) -> Option<Range<usize>> {
        for edit in self.edits.iter().take(self.cursor) {
            let removed = edit.range.end - edit.range.start;
            if edit.range.start < range.end && edit.range.end > range.start {
                return None;
            }
            if edit.range.end <= range.start {
                let shift = edit.inserted.len() as isize - removed as isize;
                range.start = range.start.checked_add_signed(shift)?;
                range.end = range.end.checked_add_signed(shift)?;
            }
        }
        Some(range)
    }
}

/// Wrap a Markdown preview with source edits restricted to its current plain
/// inline run. Structural Markdown remains available through Source mode.
pub(super) fn render(
    preview: TextView,
    view: gpui::Entity<gpui_base::TextViewState>,
    draft: gpui::Entity<Draft>,
    app: gpui::WeakEntity<super::super::AppWindow>,
) -> impl IntoElement {
    div()
        .size_full()
        // shortcut: preview accepts committed keystrokes, add native text input for IME composition.
        .on_key_down(move |event, window, cx| {
            let modifiers = event.keystroke.modifiers;
            let key = event.keystroke.key.as_str();
            // Redo is cmd-shift-z on macOS; elsewhere ctrl-y, since keys.json binds ctrl-shift-z to pane.zoom.
            let redo_y = !cfg!(target_os = "macos") && modifiers.secondary() && key.eq_ignore_ascii_case("y");
            if (modifiers.secondary() && key.eq_ignore_ascii_case("z")) || redo_y {
                let redo = modifiers.shift || redo_y;
                let changed = draft.update(cx, |draft, cx| {
                    let changed = if redo { draft.redo() } else { draft.undo() };
                    if changed {
                        cx.notify();
                    }
                    changed
                });
                if changed {
                    let text = draft.read(cx).text().to_owned();
                    view.update(cx, |view, cx| {
                        view.set_text(&text, cx);
                        view.set_edit_caret(None, None, None, None, cx);
                    });
                    cx.stop_propagation();
                }
                return;
            }
            let selected = view
                .read(cx)
                .selected_source_range()
                .or_else(|| view.read(cx).edit_selection());
            let Some((caret, editable_run)) = view.read(cx).edit_target() else {
                return;
            };
            let Some((rendered_caret, rendered_run)) = view.read(cx).edit_render_target() else {
                return;
            };
            if range_move(key, modifiers) {
                let text = draft.read(cx).text().to_owned();
                let anchor = if modifiers.shift {
                    view.read(cx).edit_anchor().unwrap_or(caret)
                } else {
                    caret
                };
                let rendered_anchor = if modifiers.shift {
                    view.read(cx).edit_render_anchor().unwrap_or(rendered_caret)
                } else {
                    rendered_caret
                };
                let next = if key == "left" && !modifiers.shift {
                    if let Some(selected) = selected {
                        selected.start
                    } else {
                        text[editable_run.start..caret]
                            .char_indices()
                            .next_back()
                            .map_or(editable_run.start, |(offset, _)| {
                                editable_run.start + offset
                            })
                    }
                } else if key == "right" && !modifiers.shift {
                    if let Some(selected) = selected {
                        selected.end
                    } else {
                        text[caret..editable_run.end]
                            .char_indices()
                            .nth(1)
                            .map_or(editable_run.end, |(offset, _)| caret + offset)
                    }
                } else if key == "left" {
                    text[editable_run.start..caret]
                        .char_indices()
                        .next_back()
                        .map_or(editable_run.start, |(offset, _)| {
                            editable_run.start + offset
                        })
                } else {
                    text[caret..editable_run.end]
                        .char_indices()
                        .nth(1)
                        .map_or(editable_run.end, |(offset, _)| caret + offset)
                };
                let selection = (modifiers.shift && next != anchor)
                    .then_some(anchor.min(next)..anchor.max(next));
                let rendered_next =
                    rendered_caret.checked_add_signed(next as isize - caret as isize);
                let Some(rendered_next) = rendered_next else {
                    return;
                };
                let rendered_selection = (modifiers.shift && next != anchor).then_some(
                    rendered_anchor.min(rendered_next)..rendered_anchor.max(rendered_next),
                );
                view.update(cx, |view, cx| {
                    if let (Some(source), Some(rendered)) = (selection, rendered_selection) {
                        view.set_edit_selection(
                            source,
                            rendered,
                            next,
                            rendered_next,
                            anchor,
                            rendered_anchor,
                            cx,
                        );
                    } else {
                        view.set_edit_caret(
                            Some(next),
                            Some(editable_run),
                            Some(rendered_next),
                            Some(rendered_run),
                            cx,
                        );
                    }
                });
                cx.stop_propagation();
                return;
            }
            let range = selected.unwrap_or(caret..caret);
            if range.start < editable_run.start || range.end > editable_run.end {
                return;
            }

            let inserted = if key == "enter" {
                Some("\n".to_owned())
            } else if modifiers.secondary() && key.eq_ignore_ascii_case("v") {
                cx.read_from_clipboard().and_then(|item| item.text())
            } else if !modifiers.control && !modifiers.platform && !modifiers.alt {
                event.keystroke.key_char.clone()
            } else {
                None
            };
            let mut range = range;
            let inserted = match (key, inserted) {
                ("backspace" | "delete", _) if !range.is_empty() => Some(String::new()),
                ("backspace", _) if range.is_empty() && caret > editable_run.start => {
                    let text = draft.read(cx).text().to_owned();
                    let start = text[..caret]
                        .char_indices()
                        .next_back()
                        .map_or(caret, |(i, _)| i);
                    range = start..caret;
                    Some(String::new())
                }
                ("delete", _) if range.is_empty() && caret < editable_run.end => {
                    let text = draft.read(cx).text().to_owned();
                    let end = text[caret..]
                        .char_indices()
                        .nth(1)
                        .map_or(text.len(), |(i, _)| caret + i);
                    range = caret..end;
                    Some(String::new())
                }
                (_, inserted) => inserted,
            };
            let source = draft.read(cx).text().to_owned();
            let Some(inserted) = inserted else { return };
            if !safe_inline_text(&inserted, &source, range.start) {
                let _ = app.update(cx, |app, cx| app.toast(super::super::Toast {
                    title: "Use Source mode for Markdown structure".into(), body: None,
                    level: super::super::Level::Info, action: None,
                }, window, cx));
                cx.stop_propagation();
                return;
            }
            let old_caret = caret;
            draft.update(cx, |draft, cx| {
                draft.replace(range.clone(), &inserted);
                cx.notify();
            });
            let text = draft.read(cx).text().to_owned();
            let caret = range.start + inserted.len();
            let rendered_start = rendered_caret
                .checked_add_signed(range.start as isize - old_caret as isize)
                .unwrap_or(rendered_caret);
            let rendered_caret = rendered_start + inserted.len();
            let edit_end = editable_run.end as isize + inserted.len() as isize
                - (range.end - range.start) as isize;
            let edit_end = edit_end.max(editable_run.start as isize) as usize;
            let rendered_end = rendered_run.end as isize + inserted.len() as isize
                - (range.end - range.start) as isize;
            let rendered_end = rendered_end.max(rendered_run.start as isize) as usize;
            view.update(cx, |view, cx| {
                view.set_text(&text, cx);
                view.set_edit_caret(
                    Some(caret),
                    Some(editable_run.start..edit_end),
                    Some(rendered_caret),
                    Some(rendered_run.start..rendered_end),
                    cx,
                );
            });
            cx.stop_propagation();
        })
        .child(preview.editable(true))
}

fn range_move(key: &str, modifiers: gpui::Modifiers) -> bool {
    matches!(key, "left" | "right") && !modifiers.control && !modifiers.platform && !modifiers.alt
}

fn safe_inline_text(text: &str, source: &str, at: usize) -> bool {
    if text
        .chars()
        .any(|character| character.is_control() || "*_`[]!<>~\\#".contains(character))
    {
        return false;
    }
    if text.starts_with('-') || text.starts_with('+') {
        let line_start = source[..at].rfind('\n').map_or(0, |offset| offset + 1);
        if source[line_start..at].trim().is_empty() {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::Draft;

    #[test]
    fn replacement_undo_redo_and_anchor_mapping() {
        let mut draft = Draft::new("before target after");
        let target = 7..13;
        draft.replace(0..6, "earlier");
        assert_eq!(draft.map_anchor(target.clone()), Some(8..14));
        draft.replace(8..14, "replacement");
        assert_eq!(draft.map_anchor(target), None);
        assert!(draft.undo());
        assert_eq!(draft.text(), "earlier target after");
        assert!(draft.redo());
        assert_eq!(draft.text(), "earlier replacement after");
    }

    #[test]
    fn undo_then_edit_discards_redo_branch() {
        let mut draft = Draft::new("abc");
        draft.replace(1..2, "x");
        assert!(draft.undo());
        draft.replace(1..2, "y");
        assert!(!draft.redo());
        assert_eq!(draft.text(), "ayc");
    }
}
