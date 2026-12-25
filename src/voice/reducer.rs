//! Turns what a speech provider heard into edits of a text field that stays editable.
//!
//! Each segment the provider reports owns a range of the field while its words may still change.
//! [`Reducer::observe`] is told every text the field has, so the user's edits move those ranges;
//! an edit inside one makes those words the user's, and later corrections add only the words
//! after them. [`Reducer::patches`] gives the edits the field still needs. It also keeps which
//! parts of the field are dictated, which outlives a dictation and decides `Chat::spoken`.
//!
//! All ranges are byte offsets on character boundaries.

use std::ops::Range;

use super::Words;

/// Replace `range` of the field with `text`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Patch {
    pub range: Range<usize>,
    pub text: String,
}

impl Patch {
    /// Where the caret or selection end at `at` is after this edit: one at the live insertion
    /// point follows the words, one before stays.
    pub fn moved(&self, at: usize) -> usize {
        let Range { start, end } = self.range;
        if at < start || (at == start && start < end) { at } else if at >= end { at - (end - start) + self.text.len() } else { start + self.text.len() }
    }
}

struct Segment {
    id: String,
    range: Range<usize>,
    heard: String,
    /// Words of `heard` that are the user's now: they edited them.
    skip: usize,
    /// The provider's last word on it came.
    done: bool,
    dirty: bool,
}

#[derive(Default)]
pub struct Reducer {
    /// The field's text as last seen.
    text: String,
    /// Where the next new segment starts.
    at: usize,
    segments: Vec<Segment>,
    dictated: Vec<Range<usize>>,
}

/// The one replacement that turns `old` into `new`. `caret`, in `new`, settles which of equal
/// characters was typed: an edit ends at the caret.
fn diff(old: &str, new: &str, caret: Option<usize>) -> Option<Patch> {
    if old == new { return None; }
    let most = new.len() - caret.unwrap_or(0).min(new.len());
    let most = if caret.is_some() { most } else { usize::MAX };
    let mut suffix = old.bytes().rev().zip(new.bytes().rev()).take_while(|(a, b)| a == b).count().min(most);
    while !old.is_char_boundary(old.len() - suffix) || !new.is_char_boundary(new.len() - suffix) { suffix -= 1; }
    let mut prefix = old.bytes().zip(new.bytes()).take_while(|(a, b)| a == b).count()
        .min(old.len() - suffix).min(new.len() - suffix);
    while !old.is_char_boundary(prefix) || !new.is_char_boundary(prefix) { prefix -= 1; }
    Some(Patch { range: prefix..old.len() - suffix, text: new[prefix..new.len() - suffix].to_owned() })
}

/// What is left of the dictated spans once `range` is replaced by `len` bytes of other text.
fn cut(spans: &mut Vec<Range<usize>>, range: &Range<usize>, len: usize) {
    let after = |p: usize| p - range.end + range.start + len;
    *spans = spans.iter().flat_map(|s| {
        let left = s.start..s.end.min(range.start);
        let right = if s.end > range.end { after(s.start.max(range.end))..after(s.end) } else { 0..0 };
        [left, right]
    }).filter(|s| s.start < s.end).collect();
}

/// `heard` without its first `skip` words.
// shortcut: words are split at spaces, so in a language written without them an edit drops the rest
// of that phrase; split by the script's own word breaks when such a user asks.
fn after_words(heard: &str, skip: usize) -> &str {
    let mut rest = heard.trim_start();
    for _ in 0..skip {
        rest = rest.find(char::is_whitespace).map_or("", |i| rest[i..].trim_start());
    }
    rest.trim_end()
}

impl Reducer {
    /// Starts a dictation into a field that holds `text`, with the words going in at `at`.
    pub fn begin(&mut self, text: &str, at: usize) {
        self.observe(text, None);
        self.segments.clear();
        self.at = if self.text.is_char_boundary(at) { at } else { self.text.len() };
    }

    /// The field now holds `text`. `caret` is where its caret is.
    pub fn observe(&mut self, text: &str, caret: Option<usize>) {
        let Some(edit) = diff(&self.text, text, caret) else { return };
        let (Range { start: a, end: b }, n) = (edit.range.clone(), edit.text.len());
        let after = |p: usize| p - b + a + n;
        for s in &mut self.segments {
            if b <= s.range.start {
                s.range = after(s.range.start)..after(s.range.end);
            } else if a < s.range.end {
                // Inside words that could still change: they are the user's now.
                let end = if b <= s.range.end { after(s.range.end) } else { a + n };
                s.skip = s.heard.split_whitespace().count();
                s.range = end..end;
                s.dirty = false;
            }
        }
        if b <= self.at { self.at = after(self.at); } else if a < self.at { self.at = a + n; }
        cut(&mut self.dictated, &edit.range, n);
        self.text = text.to_owned();
    }

    /// The provider said `words` about segment `id`.
    pub fn hear(&mut self, id: &str, words: Words) {
        let i = self.segments.iter().position(|s| s.id == id).unwrap_or_else(|| {
            self.segments.push(Segment { id: id.to_owned(), range: self.at..self.at, heard: String::new(), skip: 0, done: false, dirty: false });
            self.segments.len() - 1
        });
        let s = &mut self.segments[i];
        if s.done { return; }
        match words {
            Words::Append(more) => s.heard.push_str(&more),
            Words::Replace(whole) => s.heard = whole,
            Words::Final(whole) => { s.heard = whole; s.done = true; }
        }
        s.dirty = true;
    }

    /// The edits that bring the field up to date, to be made in order. They count as seen.
    pub fn patches(&mut self) -> Vec<Patch> {
        (0..self.segments.len()).filter_map(|i| self.patch(i)).collect()
    }

    fn patch(&mut self, i: usize) -> Option<Patch> {
        if !std::mem::take(&mut self.segments[i].dirty) { return None; }
        let s = &self.segments[i];
        let Range { start, end } = s.range.clone();
        // The segment's words are untrusted: no control characters reach the field.
        let body: String = after_words(&s.heard, s.skip).chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        let body = body.as_str();
        let mut shown = String::new();
        if !body.is_empty() {
            let lead = self.text[..start].chars().next_back().is_some_and(|c| !c.is_whitespace())
                && !body.starts_with(['.', ',', '!', '?', ';', ':']);
            if lead { shown.push(' '); }
            shown.push_str(body);
            if self.text[end..].chars().next().is_some_and(char::is_alphanumeric) { shown.push(' '); }
        }
        // Only what differs is replaced, so a caret inside the unchanged part stays put.
        let inner = diff(&self.text[start..end], &shown, None)?;
        let patch = Patch { range: start + inner.range.start..start + inner.range.end, text: inner.text };
        self.text.replace_range(patch.range.clone(), &patch.text);
        let new_end = start + shown.len();
        let moved = |p: usize| p - end + new_end;
        self.segments[i].range = start..new_end;
        for (j, other) in self.segments.iter_mut().enumerate() {
            if j != i && other.range.start >= end && (j > i || other.range.start > start) { other.range = moved(other.range.start)..moved(other.range.end); }
        }
        if self.at >= end { self.at = moved(self.at); }
        cut(&mut self.dictated, &(start..end), shown.len());
        if !shown.is_empty() { self.dictated.push(start..new_end); }
        Some(patch)
    }

    /// Whether any dictated word is still in the field.
    pub fn dictated(&self) -> bool {
        self.dictated.iter().any(|r| self.text[r.clone()].chars().any(char::is_alphanumeric))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A field and its reducer, as the glue drives them.
    #[derive(Default)]
    struct Field { text: String, caret: usize, reducer: Reducer }

    impl Field {
        fn new(text: &str) -> Self {
            let mut f = Field { text: text.into(), caret: text.len(), reducer: Reducer::default() };
            f.reducer.begin(text, text.len());
            f
        }

        fn hear(&mut self, id: &str, words: Words) -> &mut Self {
            self.reducer.hear(id, words);
            for p in self.reducer.patches() {
                self.caret = p.moved(self.caret);
                self.text.replace_range(p.range, &p.text);
            }
            self
        }

        /// The user replaces `old` with `new`, the caret ending after it.
        fn edit(&mut self, old: &str, new: &str) -> &mut Self {
            let at = self.text.find(old).unwrap();
            self.text.replace_range(at..at + old.len(), new);
            self.caret = at + new.len();
            self.reducer.observe(&self.text, Some(self.caret));
            self
        }
    }

    fn append(t: &str) -> Words { Words::Append(t.into()) }
    fn replace(t: &str) -> Words { Words::Replace(t.into()) }
    fn last(t: &str) -> Words { Words::Final(t.into()) }

    #[test]
    fn words_grow_are_corrected_and_the_caret_follows() {
        let mut f = Field::new("Please");
        f.hear("a", append("close")).hear("a", append(" the dock"));
        assert_eq!((f.text.as_str(), f.caret), ("Please close the dock", 21));
        f.hear("a", last("close the dog."));
        assert_eq!(f.text, "Please close the dog.");
        f.hear("a", append(" late"));
        assert_eq!(f.text, "Please close the dog.", "nothing follows the final words");
        f.hear("b", replace("then")).hear("b", replace("and then stop"));
        assert_eq!(f.text, "Please close the dog. and then stop");
    }

    #[test]
    fn an_edit_inside_live_words_makes_them_the_users() {
        let mut f = Field::new("");
        f.hear("a", replace("open the logs"));
        f.edit("logs", "tests");
        f.hear("a", replace("open the logs of Atlas"));
        assert_eq!(f.text, "open the tests of Atlas");
        f.hear("a", last("Open the logs of Atlas."));
        assert_eq!(f.text, "open the tests of Atlas.", "later corrections skip their words");
    }

    #[test]
    fn edits_elsewhere_move_the_live_words_and_new_typing_stays() {
        let mut f = Field::new("note: ");
        f.hear("a", replace("ship it"));
        f.edit("note", "important note");
        f.hear("a", replace("ship it today"));
        assert_eq!(f.text, "important note: ship it today");
        // Typed after the live words: the phrase still grows in place, the next one follows the typing.
        f.edit("today", "today (v2)");
        f.hear("a", last("ship it today.")).hear("b", last("Thanks"));
        assert_eq!(f.text, "important note: ship it today. (v2) Thanks");
    }

    #[test]
    fn words_go_in_at_the_caret_between_other_text() {
        let mut f = Field { text: "say world".into(), caret: 3, reducer: Reducer::default() };
        f.reducer.begin(&f.text, 3);
        f.hear("a", append("hello")).hear("b", append("there")).hear("a", append(" big"));
        assert_eq!(f.text, "say hello big there world");
    }

    #[test]
    fn multibyte_text_stays_whole() {
        let mut f = Field::new("café ☕ ");
        f.hear("a", replace("naïve résumé"));
        f.edit("é ☕", "è ☕");
        f.hear("a", replace("naïve résumé 🎉"));
        assert_eq!(f.text, "cafè ☕ naïve résumé 🎉");
        f.edit("naïve", "nave");
        f.hear("a", last("naïve résumé 🎉 déjà"));
        assert_eq!(f.text, "cafè ☕ nave résumé 🎉 déjà");
    }

    #[test]
    fn dictated_words_are_remembered_until_the_user_removes_them() {
        let mut f = Field::new("typed ");
        assert!(!f.reducer.dictated());
        f.hear("a", last("stop everything"));
        assert!(f.reducer.dictated());
        f.edit("stop ", "");
        assert!(f.reducer.dictated(), "a part of it is still there");
        f.edit("everything", "");
        assert!(!f.reducer.dictated());
        f.edit("typed ", "typed stop everything");
        assert!(!f.reducer.dictated(), "retyped is typed");
        // Cleared by the host after a send, then typed again.
        let mut g = Field::new("");
        g.hear("a", last("close it"));
        g.reducer.observe("", None);
        g.reducer.observe("close it", None);
        assert!(!g.reducer.dictated());
    }

    #[test]
    fn an_edit_of_a_repeated_letter_is_placed_by_the_caret() {
        assert_eq!(diff("aa", "aaa", Some(1)), Some(Patch { range: 0..0, text: "a".into() }));
        assert_eq!(diff("aa", "aaa", Some(3)), Some(Patch { range: 2..2, text: "a".into() }));
        assert_eq!(diff("né", "nè", None), Some(Patch { range: 1..3, text: "è".into() }));
    }
}
