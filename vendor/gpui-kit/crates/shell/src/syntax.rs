// HERDR: built-in pure-Rust syntax highlighting for script editors, adapted from Base's showcase.
use std::{
    collections::HashMap,
    ops::Range,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use gpui::{Context, HighlightStyle, SharedString, Window};
use gpui_base::input::{
    EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter, Rope,
};
use syntect::{
    parsing::{ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet},
    util::LinesWithEndings,
};

/// HERDR: the syntax definitions, shared by every highlighter while files are being colored. Their
/// regexes compile as a language needs them and hold about 11 MB for one file, but a colored file
/// only needs its ranges, so `let_go_when_unused` drops the set.
static SYNTAX_SET: Mutex<Loaded> = Mutex::new(Loaded { set: None, until: None, waiting: false });

struct Loaded {
    set: Option<Arc<SyntaxSet>>,
    /// How long it is kept.
    until: Option<Instant>,
    /// A `let_go_when_unused` is waiting.
    waiting: bool,
}

/// Opening a file next to another one finds the regexes compiled.
const KEPT_AFTER_OPENING: Duration = Duration::from_secs(5);
/// Compiling again takes 25 to 50 ms, which someone typing should not meet at every pause.
const KEPT_AFTER_EDITING: Duration = Duration::from_secs(60);

/// Opening a file arrives as edits too: an empty one when the highlighter is made, and one that
/// sets the whole text.
fn kept_after(edit: Option<InputEdit>, text_len: usize) -> Duration {
    let typed = edit.is_some_and(|edit| {
        let changes = edit.old_end_byte > edit.start_byte || edit.new_end_byte > edit.start_byte;
        changes && !(edit.start_byte == 0 && edit.new_end_byte == text_len)
    });
    if typed { KEPT_AFTER_EDITING } else { KEPT_AFTER_OPENING }
}

fn syntax_set() -> Arc<SyntaxSet> {
    SYNTAX_SET.lock().unwrap().set.get_or_insert_with(|| Arc::new(SyntaxSet::load_defaults_newlines())).clone()
}

fn let_go_when_unused(kept: Duration, cx: &mut gpui::App) {
    {
        let mut loaded = SYNTAX_SET.lock().unwrap();
        loaded.until = loaded.until.max(Some(Instant::now() + kept));
        if std::mem::replace(&mut loaded.waiting, true) {
            return;
        }
    }
    cx.spawn(async move |cx| {
        let mut wait = kept;
        loop {
            cx.background_executor().timer(wait).await;
            let mut loaded = SYNTAX_SET.lock().unwrap();
            let left = loaded.until.map_or(Duration::ZERO, |until| until.saturating_duration_since(Instant::now()));
            if left.is_zero() {
                loaded.waiting = false;
                loaded.set = None;
                return;
            }
            wait = left;
        }
    })
    .detach();
}

/// A small, WASM-compatible example adapter for Base's parser-independent
/// highlighting API. Syntect identifies scopes; the application-owned resolver
/// supplies all colors and font styles.
pub(crate) struct SyntectHighlighter {
    language: SharedString,
    /// Non-overlapping highlights, ordered by start offset.
    highlights: Vec<(Range<usize>, &'static str)>,
    fold_ranges: Vec<FoldRange>,
    /// Scope ids are cheap to compare but expensive to stringify, so remember
    /// the semantic name each one maps to.
    semantic_names: HashMap<Scope, Option<&'static str>>,
}

impl SyntectHighlighter {
    pub(crate) fn new(language: &str) -> Option<Self> {
        find_syntax(&syntax_set(), language)?;

        Some(Self {
            language: language.to_owned().into(),
            highlights: Vec::new(),
            fold_ranges: Vec::new(),
            semantic_names: HashMap::new(),
        })
    }

    fn parse(&mut self, text: &str) {
        let set = syntax_set();
        let syntax = find_syntax(&set, self.language.as_ref())
            .unwrap_or_else(|| set.find_syntax_plain_text());
        let mut parser = ParseState::new(syntax);
        let mut scopes = ScopeStack::new();
        let mut offset = 0;
        self.highlights.clear();

        for line in LinesWithEndings::from(text) {
            if let Ok(operations) = parser.parse_line(line, &set) {
                let mut cursor = 0;
                for (index, operation) in operations {
                    self.push_highlight(offset + cursor..offset + index, &scopes);
                    let _ = scopes.apply(&operation);
                    cursor = index;
                }
                self.push_highlight(offset + cursor..offset + line.len(), &scopes);
            }
            offset += line.len();
        }
        if matches!(syntax.name.as_str(), "Rust" | "JavaScript" | "Go" | "Java" | "C" | "C++" | "C#" | "Objective-C" | "Python") {
            self.highlights = name_types(text, std::mem::take(&mut self.highlights));
        }
    }

    fn push_highlight(&mut self, range: Range<usize>, scopes: &ScopeStack) {
        if range.is_empty() {
            return;
        }

        let name = scopes.scopes.iter().rev().find_map(|scope| {
            *self
                .semantic_names
                .entry(*scope)
                .or_insert_with(|| semantic_name(*scope))
        });
        if let Some(name) = name {
            self.highlights.push((range, name));
        }
    }
}

/// HERDR: capitalized words and built-in number types are types and `self` is a keyword, as
/// Canopy's design colors them. Code only: in prose a capital is not a type. One merge pass.
fn name_types(text: &str, names: Vec<(Range<usize>, &'static str)>) -> Vec<(Range<usize>, &'static str)> {
    let mut out = Vec::with_capacity(names.len());
    let mut names = names.into_iter().peekable();
    let mut word = None;
    for (at, ch) in text.char_indices().chain([(text.len(), '\n')]) {
        if ch.is_alphanumeric() || ch == '_' {
            word.get_or_insert(at);
            continue;
        }
        let Some(start) = word.take() else { continue };
        let found = &text[start..at];
        let name = if matches!(found, "self" | "Self") {
            "keyword"
        } else if found.starts_with(|c: char| c.is_ascii_uppercase())
            || matches!(found, "f32" | "f64" | "u8" | "u16" | "u32" | "u64" | "usize" | "i32" | "i64" | "isize" | "bool" | "str" | "char")
        {
            "type"
        } else {
            continue;
        };
        while let Some(before) = names.next_if(|(range, _)| range.end <= start) {
            out.push(before);
        }
        match names.peek_mut() {
            // Already named: only the very word changes, never inside a comment or a string.
            Some((range, old)) if range.start < at => {
                if !matches!(*old, "comment" | "string") && *range == (start..at) {
                    *old = name;
                }
            }
            _ => out.push((start..at, name)),
        }
    }
    out.extend(names);
    out
}

fn find_syntax<'a>(set: &'a SyntaxSet, language: &str) -> Option<&'a SyntaxReference> {
    set.find_syntax_by_token(language).or_else(|| set.find_syntax_by_extension(language))
}

impl InputHighlighter for SyntectHighlighter {
    fn language(&self) -> SharedString {
        self.language.clone()
    }

    fn update(
        &mut self,
        edit: Option<InputEdit>,
        text: &Rope,
        folding: bool,
        _window: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        let_go_when_unused(kept_after(edit, text.len()), cx);
        // `syntect` has no incremental mode, so the whole document is reparsed.
        // Read the rope once and reuse that string for folding too.
        let text = text.to_string();
        self.parse(&text);

        self.fold_ranges = if folding {
            brace_fold_ranges(&text)
        } else {
            Vec::new()
        };
    }

    fn styles(
        &self,
        range: &Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        resolve_styles(&self.highlights, range, resolver)
    }

    fn fold_ranges(&self, _: &Rope) -> Vec<FoldRange> {
        self.fold_ranges.clone()
    }

    fn fold_ranges_for_edit(&self, _: Range<usize>, _: &Rope) -> Vec<FoldRange> {
        self.fold_ranges.clone()
    }
}

/// HERDR: the highlight names of `text` in `language` (a name or a file extension), sorted and
/// non-overlapping byte ranges, for hosts that color text outside an editor. Any thread. Empty for
/// an unknown language. Call [`release_syntax`] after, or the definitions stay loaded.
pub fn highlight_names(language: &str, text: &str) -> Vec<(Range<usize>, &'static str)> {
    let Some(mut highlighter) = SyntectHighlighter::new(language) else {
        // No definitions for these two, but their type names are still known.
        return if matches!(language, "swift" | "kt") { name_types(text, Vec::new()) } else { Vec::new() };
    };
    highlighter.parse(text);
    highlighter.highlights
}

/// HERDR: drops the syntax definitions once nothing has used them for a few seconds.
pub fn release_syntax(cx: &mut gpui::App) {
    let_go_when_unused(KEPT_AFTER_OPENING, cx);
}

/// Turn the highlights overlapping `range` into gap-free style runs.
///
/// `highlights` is ordered and non-overlapping, so the first candidate is found
/// by binary search instead of scanning the whole document on every frame.
fn resolve_styles(
    highlights: &[(Range<usize>, &'static str)],
    range: &Range<usize>,
    resolver: &dyn HighlightStyleResolver,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let first = highlights.partition_point(|(highlight, _)| highlight.end <= range.start);
    let mut runs = Vec::new();
    let mut cursor = range.start;

    for (highlight_range, name) in &highlights[first..] {
        if highlight_range.start >= range.end {
            break;
        }

        let start = highlight_range.start.max(range.start);
        let end = highlight_range.end.min(range.end);
        if start >= end || end <= cursor {
            continue;
        }
        if cursor < start {
            runs.push((cursor..start, HighlightStyle::default()));
        }
        runs.push((start..end, resolver.style(name).unwrap_or_default()));
        cursor = end;
    }

    if cursor < range.end {
        runs.push((cursor..range.end, HighlightStyle::default()));
    }
    runs
}

fn semantic_name(scope: Scope) -> Option<&'static str> {
    let scope = scope.build_string();
    let name = if scope.starts_with("comment") {
        "comment"
    } else if scope.starts_with("constant.character.escape") {
        "string.escape"
    } else if scope.starts_with("string") {
        "string"
    } else if scope.starts_with("constant.numeric") {
        "number"
    } else if scope.starts_with("constant.language.boolean") {
        "boolean"
    } else if scope.starts_with("keyword.operator") {
        "operator"
    } else if scope.starts_with("keyword") || scope.starts_with("storage") {
        "keyword"
    } else if scope.starts_with("entity.name.function") || scope.starts_with("support.function") {
        "function"
    } else if scope.starts_with("entity.name.type")
        || scope.starts_with("entity.name.class")
        || scope.starts_with("support.type")
    {
        "type"
    } else if scope.starts_with("variable") {
        "variable"
    } else if scope.starts_with("constant") {
        "constant"
    } else if scope.starts_with("punctuation") {
        "punctuation"
    } else {
        return None;
    };
    Some(name)
}

fn brace_fold_ranges(text: &str) -> Vec<FoldRange> {
    let mut starts = Vec::new();
    let mut ranges = Vec::new();

    for (line_number, line) in text.lines().enumerate() {
        let mut chars = line.chars().peekable();
        let mut quoted = false;
        let mut escaped = false;
        while let Some(character) = chars.next() {
            if !quoted && character == '/' && chars.peek() == Some(&'/') {
                break;
            }
            if character == '"' && !escaped {
                quoted = !quoted;
            } else if !quoted && character == '{' {
                starts.push(line_number);
            } else if !quoted && character == '}' {
                if let Some(start_line) = starts.pop() {
                    if start_line < line_number {
                        ranges.push(FoldRange::new(start_line, line_number));
                    }
                }
            }
            escaped = quoted && character == '\\' && !escaped;
            if character != '\\' {
                escaped = false;
            }
        }
    }
    ranges
}

/// HERDR: semantic overrides fall back to readable, dark-editor defaults.
#[derive(Default)]
pub(crate) struct SyntaxStyles(pub std::collections::HashMap<String, gpui::Hsla>);

impl HighlightStyleResolver for SyntaxStyles {
    fn style(&self, name: &str) -> Option<HighlightStyle> {
        let root = name.split('.').next()?;
        let color = self
            .0
            .get(name)
            .or_else(|| self.0.get(root))
            .copied()
            .or_else(|| {
                let rgb = match root {
                    "comment" => 0x7f848e,
                    "string" => 0x98c379,
                    "number" => 0xd19a66,
                    "keyword" => 0xc678dd,
                    "boolean" | "constant" => 0xe5c07b,
                    "function" => 0x61afef,
                    "type" => 0xe5c07b,
                    "operator" => 0x56b6c2,
                    // Unclassified identifiers and punctuation follow the theme foreground.
                    _ => return None,
                };
                Some(gpui::rgb(rgb).into())
            });
        color.map(|color| HighlightStyle {
            color: Some(color),
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolved_styles_cover_the_requested_range_without_gaps() {
        let runs = resolve_styles(
            &[(2..4, "keyword"), (6..8, "string")],
            &(0..10),
            &SyntaxStyles::default(),
        );
        let ranges: Vec<_> = runs.into_iter().map(|(range, _)| range).collect();
        assert_eq!(ranges, vec![0..2, 2..4, 4..6, 6..8, 8..10]);
    }

    #[test]
    fn only_typing_keeps_the_syntax_definitions_long() {
        let edit = |start, old_end, new_end| {
            let at = gpui_base::input::Point { row: 0, column: 0 };
            Some(InputEdit {
                start_byte: start,
                old_end_byte: old_end,
                new_end_byte: new_end,
                start_position: at,
                old_end_position: at,
                new_end_position: at,
            })
        };
        for opening in [None, edit(0, 0, 0), edit(0, 0, 100), edit(0, 80, 100)] {
            assert_eq!(kept_after(opening, 100), KEPT_AFTER_OPENING);
        }
        for typing in [edit(5, 5, 6), edit(5, 6, 5), edit(0, 0, 1), edit(99, 99, 100)] {
            assert_eq!(kept_after(typing, 100), KEPT_AFTER_EDITING);
        }
    }

    #[test]
    fn semantic_overrides_and_nested_names_resolve() {
        let color = gpui::rgb(0xc678dd).into();
        let styles = SyntaxStyles(HashMap::from([("string".into(), color)]));
        assert_eq!(styles.style("string.escape").unwrap().color, Some(color));
        assert!(styles.style("keyword").is_some());
        let set = syntax_set();
        assert!(find_syntax(&set, "rust").is_some());
        assert!(find_syntax(&set, "rs").is_some());
        assert!(find_syntax(&set, "unknown-language").is_none());
    }
}
