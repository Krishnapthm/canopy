use std::{ops::Range, rc::Rc};

use super::*;
use ai_elements::*;
use ai_elements::Role;
use gpui_base::TextSelectionLayer;

pub const MD: &str = "## Plan for the release

I checked the workspace. The build is **green**, two tests are *flaky*, and the fix lives in `src/canophy`. Notes are in the [project wiki](https://example.com/wiki).

1. Reproduce the flaky resize test
2. Pin the layout seed
3. Run the suite twice

- One agent writes the fix
- One agent reviews it

| Agent | Task | State |
| --- | --- | --- |
| Opus | Fix layout | Done |
| GPT-5.5 | Review | Running |

```rust
/// Returns the zoom clamped to the canvas limits.
pub fn clamp_zoom(zoom: f32) -> f32 {
    zoom.clamp(0.1, 4.0)
}
```

> Nothing is pushed until you say so.";

/// Shiki's github themes for the words of the sample, standing in for a host's highlighter.
fn highlight(dark: bool) -> Highlighter {
    Rc::new(move |code, _| {
        let [comment, keyword, function, constant] = if dark { [0x6a737d, 0xf97583, 0xb392f0, 0x79b8ff] }
            else { [0x6a737d, 0xd73a49, 0x6f42c1, 0x005cc5] };
        let mut spans: Vec<(Range<usize>, HighlightStyle)> = vec![];
        let mut add = |needle: &str, color: u32| for (at, found) in code.match_indices(needle) {
            spans.push((at..at + found.len(), HighlightStyle::color(rgb(color).into())));
        };
        add("/// Returns the zoom clamped to the canvas limits.", comment);
        for word in ["pub", "fn ", "f32", "->"] { add(word, keyword); }
        add(": ", keyword);
        add(".c", keyword);
        for word in ["clamp_zoom", "clamp("] { add(word, function); }
        for word in ["0.1", "4.0"] { add(word, constant); }
        // `.c` and `clamp(` overlap: split them the way the reference colors them.
        for span in &mut spans { if matches!(&code[span.0.clone()], ".c" | "clamp(") { span.0.end -= 1; } }
        spans.sort_by_key(|s| s.0.start);
        spans
    })
}

struct Thread { state: Entity<ConversationState>, texts: Vec<(Role, Entity<gpui_base::TextViewState>)> }

impl Render for Thread {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = Tokens::of(cx).dark;
        let texts = self.texts.clone();
        div().size_full().flex().flex_col().child(TextSelectionLayer).child(Conversation::new("thread", &self.state, move |ix, _, _, _| {
            let (role, text) = texts[ix].clone();
            let response = MessageResponse::new(&text).highlight(highlight(dark)).on_download(|_, _, _, _| {}).on_expand_table(|_, _, _| {});
            Message::new(("message", ix), role).child(MessageContent::new(role).child(response)).into_any_element()
        }))
    }
}

fn thread(_: &mut Window, cx: &mut App) -> AnyView { open(false, cx) }

fn open(long: bool, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let mut texts = vec![];
        if long {
            texts.push((Role::User, markdown("What changed since yesterday?", cx)));
            texts.push((Role::Assistant, markdown("Three commits landed on the branch. None of them touch the layout code.", cx)));
        }
        texts.push((Role::User, markdown("Can you get the release ready and tell me what is left?", cx)));
        texts.push((Role::Assistant, markdown(MD, cx)));
        let state = cx.new(ConversationState::new);
        state.update(cx, |s, cx| s.reset(texts.len(), cx));
        Thread { state, texts }
    }).into()
}

/// Four notches up, like the reference.
fn scroll_up(window: &mut Window, cx: &mut App) {
    for _ in 0..4 {
        window.dispatch_event(PlatformInput::ScrollWheel(ScrollWheelEvent {
            position: point(px(280.), px(350.)), delta: ScrollDelta::Pixels(point(px(0.), px(120.))), ..Default::default() }), cx);
        { let arena = window.draw(cx); arena.clear(cx) };
    }
}

pub fn scenes() -> Vec<Scene> {
    vec![
        Scene { name: "conversation", size: (560., 700.), act: None, build: thread },
        Scene { name: "conversation-narrow", size: (320., 700.), act: None, build: thread },
        Scene { name: "conversation-tiny", size: (280., 700.), act: None, build: thread },
        Scene { name: "conversation-wide", size: (900., 900.), act: None, build: thread },
        Scene { name: "conversation-scrolled", size: (560., 700.), act: Some(scroll_up), build: |_, cx| open(true, cx) },
        Scene { name: "conversation-empty", size: (560., 700.), act: None, build: |_, cx| still(cx, |_, cx| {
            let state = cx.new(ConversationState::new);
            div().size_full().flex().flex_col().child(Conversation::new("thread", &state, |_, _, _, _| div().into_any_element())
                .empty(ConversationEmptyState::new().icon("message-square").title("One chat that runs Canopy")
                    .description("Ask for anything and it starts the right agents for you.")))
        }) },
        Scene { name: "message-actions", size: (560., 112.), act: None, build: |_, cx| {
            let text = markdown("The resize test now passes twice in a row. I left the change uncommitted so you can read it first.", cx);
            still(cx, move |_, _| div().p(u(16.)).child(Message::new("m", Role::Assistant)
                .child(MessageContent::new(Role::Assistant).child(MessageResponse::new(&text)))
                .child(MessageActions::new()
                    .child(MessageAction::new("copy-lucide", "copy-lucide").label("Copy").tooltip("Copy"))
                    .child(MessageAction::new("retry", "refresh-ccw").label("Retry").tooltip("Retry")))))
        } },
        Scene { name: "shimmer", size: (200., 56.), act: None, build: |_, cx| still(cx, |_, _| div().p(u(16.)).child(Shimmer::new("Thinking…"))) },
    ]
}
