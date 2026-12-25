//! The find bar terminals and the file viewer share, and the text matching behind the
//! viewer's (a terminal searches through its own VT).
use gpui::{App, ClickEvent, IntoElement, MouseButton, SharedString, Window, div, prelude::*, px};
use gpui_base::input::{Input, InputEditorStyle, InputState};
use std::ops::Range;

/// Byte ranges of every non-overlapping, case-insensitive match of `query` in `text`.
pub(crate) fn matches(text: &str, query: &str) -> Vec<Range<usize>> {
    let needle: String = query.chars().flat_map(char::to_lowercase).collect();
    if needle.is_empty() {
        return Vec::new();
    }
    // Lowercasing changes some characters' length, so every folded byte keeps the
    // offset of the original character it came from.
    let (mut folded, mut from) = (String::with_capacity(text.len()), Vec::with_capacity(text.len()));
    for (at, c) in text.char_indices() {
        for low in c.to_lowercase() {
            folded.push(low);
            from.resize(folded.len(), at);
        }
    }
    folded.match_indices(&needle).map(|(start, found)| {
        let last = from[start + found.len() - 1];
        from[start]..last + text[last..].chars().next().map_or(0, char::len_utf8)
    }).collect()
}

/// `3 / 12`, `No matches`, or nothing while the field is empty.
pub(crate) fn label(query: &str, current: usize, total: usize) -> String {
    if query.is_empty() {
        String::new()
    } else if total == 0 {
        "No matches".into()
    } else {
        format!("{} / {total}", current.min(total - 1) + 1)
    }
}

/// The field's editor colors, following the theme at open time.
pub(crate) fn input_style() -> InputEditorStyle {
    InputEditorStyle {
        foreground: crate::settings::color("foreground"),
        muted_foreground: crate::settings::color("muted"),
        background: crate::settings::color("input"),
        border: crate::settings::color("border"),
        selection: crate::settings::color("selection"),
        caret: crate::settings::color("foreground"),
        ..InputEditorStyle::default()
    }
}

type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The bar at the top right of what it searches. `id` keeps two open bars apart.
pub(crate) fn bar(
    id: &str,
    input: &gpui::Entity<InputState>,
    label: String,
    up: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    down: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let button = |name: &str, glyph: &'static str, selector: &'static str, on_click: Click| {
        div()
            .id(SharedString::from(format!("find-{name}-{id}")))
            .debug_selector(move || selector.to_owned())
            .w(px(26.0))
            .h(px(26.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded_sm()
            .hover(|d| d.bg(crate::settings::color("hover")))
            .cursor_pointer()
            .on_click(on_click)
            .child(glyph)
    };
    div()
        .flex()
        .id(SharedString::from(format!("find-bar-{id}")))
        .debug_selector(|| "find-bar".to_owned())
        .absolute()
        .top_2()
        .right_2()
        .w_full()
        .max_w(px(460.0))
        .h(px(38.0))
        .gap_1()
        .items_center()
        .px_1()
        .rounded_md()
        .border_1()
        .border_color(crate::settings::color("border"))
        .bg(crate::settings::color("popover"))
        .shadow_md()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(div().flex_1().min_w(px(48.0)).h_full().child(Input::new(input)))
        .child(div().w(px(58.0)).text_xs().text_color(crate::settings::color("muted")).child(label))
        .child(button("next", "↑", "find-up", Box::new(up)).into_any_element())
        .child(button("prev", "↓", "find-down", Box::new(down)).into_any_element())
        .child(button("close", "×", "find-close", Box::new(close)).into_any_element())
}

#[cfg(test)]
mod tests {
    use super::{label, matches};

    #[test]
    fn matching_ignores_case_and_keeps_original_offsets() {
        assert_eq!(matches("Plan plan PLAN", "plan"), [0..4, 5..9, 10..14]);
        assert_eq!(matches("aaaaa", "aa"), [0..2, 2..4], "matches do not overlap");
        assert!(matches("anything", "").is_empty());
        assert!(matches("", "a").is_empty());
        let text = "Ünïcode ünïCODE";
        assert_eq!(matches(text, "ÜNÏ").iter().map(|r| &text[r.clone()]).collect::<Vec<_>>(), ["Ünï", "ünï"]);
        // `İ` lowercases to two characters and three bytes; the range stays on the original.
        let text = "İstanbul x";
        assert_eq!(matches(text, "stan").iter().map(|r| &text[r.clone()]).collect::<Vec<_>>(), ["stan"]);
        assert_eq!(matches(text, "i̇s").iter().map(|r| &text[r.clone()]).collect::<Vec<_>>(), ["İs"]);
    }

    #[test]
    fn labels() {
        assert_eq!(label("", 0, 0), "");
        assert_eq!(label("a", 0, 0), "No matches");
        assert_eq!(label("a", 2, 5), "3 / 5");
    }
}
