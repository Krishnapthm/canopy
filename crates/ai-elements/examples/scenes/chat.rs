//! The orchestrator chat's quiet parts: traces, one-line activity, questions, the approval, the
//! composer and the empty thread, at a narrow and a wide panel.

use super::*;
use ai_elements::*;
use ai_elements::{Confirmation, ContextUsage, Menu, MenuItem, Role};

fn pad(e: impl IntoElement) -> Div { div().p(u(16.)).flex().flex_col().gap(u(12.)).child(e) }

fn steps(running: bool) -> Vec<TraceStep> {
    vec![
        TraceStep { text: "Open a terminal".into(), state: StepState::Done },
        TraceStep { text: "Read pane t2".into(), state: if running { StepState::Running } else { StepState::Done } },
    ]
}

fn failed() -> Vec<TraceStep> { vec![TraceStep { text: "WebSearch no network".into(), state: StepState::Failed }] }

fn traces() -> impl IntoElement {
    let thought = || vec![SharedString::from("The row has a fixed width. A helper can fix it and take a screenshot at 320 px.")];
    div().flex().flex_col().gap(u(24.))
        .child(Trace::new("running", "Read pane t2").running(true).reasoning(thought(), false).steps(steps(true)))
        .child(Trace::new("closed", "Thought for 4 s, 2 steps").reasoning(thought(), false).steps(steps(false)))
        .child(Trace::new("open", "Thought for 4 s, 2 steps").open(true).reasoning(thought(), false).steps(steps(false)))
        .child(Trace::new("failed", "Thought for 2 s, 2 steps").steps(failed()))
}

fn lines() -> impl IntoElement {
    div().flex().flex_col().gap(u(8.))
        .child(Activity::new("act", "check-lucide", "Opened terminal, started Codex on fix-settings").action("Undo", |_, _| {}))
        .child(Activity::new("report", "bot", "fix-settings finished, check passed"))
        .child(Activity::new("long", "bot", format!("helper {} finished", "a".repeat(140))))
}

fn questions() -> impl IntoElement {
    let options = vec![("Wrap the row".into(), "Keeps every control visible".into()), ("Scroll sideways".into(), "".into())];
    div().flex().flex_col().gap(u(12.))
        .child(Questions::new("one", vec![Question { text: "How should the row fit a small phone?".into(), multi: false, options: options.clone(), picked: vec![] }]))
        .child(Questions::new("many", vec![Question { text: "Which should I check?".into(), multi: true, options: options.clone(), picked: vec!["Wrap the row".into()] }])
            .on_send(|_, _| {}))
        .child(Questions::new("done", vec![Question { text: "Which color?".into(), multi: false, options, picked: vec![] }]).done(vec!["Blue".into()]))
}

fn approval() -> impl IntoElement {
    Confirmation::new("approval").title(Sentence::new().text("Allow the orchestrator to do this?"))
        .child(div().p(u(12.)).rounded(u(8.)).border_1().text_size(u(13.)).line_height(u(20.)).child(div().child("Close pane t2 (a running shell)")))
        .action("always", "Always allow", Variant::Ghost).action(REJECT, "Deny", Variant::Outline).action(APPROVE, "Allow", Variant::Default)
}

const EXAMPLES: [&str; 3] = ["What is every agent doing?", "Start a reviewer for the diff", "Open a terminal and tile the canvas"];

fn empty(_: &mut Window, cx: &mut App) -> AnyView {
    still(cx, |_, cx| {
        let state = cx.new(ConversationState::new);
        div().size_full().flex().flex_col()
            .child(Conversation::new("thread", &state, |_, _, _, _| div().into_any_element())
                .empty(ConversationEmptyState::new().title("What should happen on the canvas?").description("It reads every pane and starts helpers you can watch.")))
            .child(div().flex_none().px(u(8.)).pb(u(8.)).child(Suggestions::new("s").wrap().children(EXAMPLES.map(|e| Suggestion::new(e, e)))))
    })
}

const REPLY: &str = "The row in `src/chat.rs` has a fixed width. Run `cargo test` after `--locked`.";

fn reply(_: &mut Window, cx: &mut App) -> AnyView {
    let text = markdown(REPLY, cx);
    still(cx, move |_, _| pad(Message::new("m", Role::Assistant).child(MessageContent::new(Role::Assistant)
        .child(MessageResponse::new(&text).files(|t| t.contains('/').then(|| t.to_owned().into()))))))
}

fn hard(_: &mut Window, cx: &mut App) -> AnyView {
    let long = "a".repeat(90);
    let text = markdown(&format!("See `{long}`.\n\n```sh\ncargo test --locked --workspace -- --nocapture --test-threads=1 one_very_long_filter\n```\n\n| Agent | Task | State |\n| --- | --- | --- |\n| Opus | Fix the layout of the settings page | Done |\n\n{long}"), cx);
    still(cx, move |_, _| pad(Message::new("m", Role::Assistant).child(MessageContent::new(Role::Assistant).child(MessageResponse::new(&text)))))
}

struct Composer(Entity<PromptInput>);
impl Render for Composer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement { pad(self.0.clone()) }
}

fn composer(running: bool, window: &mut Window, cx: &mut App) -> AnyView {
    let input = cx.new(|cx| {
        let mut input = PromptInput::new(window, cx);
        input.set_placeholder("Ask the orchestrator", window, cx);
        input.tools(|_, _, _| vec![ContextUsage::new("ctx").size(ButtonSize::Sm).usage(Usage { used: 62_000, max: Some(200_000), ..Default::default() }).into_any_element(),
            div().flex().min_w_0().child(Button::new("model").variant(Variant::Ghost).size(ButtonSize::Sm).shrink()
                .child(div().min_w_0().truncate().child("Opus 5.6")).child("Medium")).into_any_element()], cx);
        if running { input.set_status(PromptStatus::Streaming, cx); }
        input
    });
    cx.new(|_| Composer(input)).into()
}

fn menu(_: &mut Window, cx: &mut App) -> AnyView {
    let row = |label: &'static str, on: bool| MenuItem::new(label, label).source("via Codex").selected(on);
    let items = vec![row("GPT-6", false), row("GPT-6 mini", false), MenuItem::separator(), row("Opus 5.6", true), row("Sonnet 5.6", false), MenuItem::separator(),
        row("qwen3-coder:30b", false), MenuItem::separator().pinned(), MenuItem::new("effort", "Effort").value("Medium").submenu(vec![row("Low", false)]).pinned()];
    let view = cx.new(|cx| Menu::new(items, false, cx).width(280.));
    cx.new(|_| Panel(view)).into()
}

struct Panel(Entity<Menu>);
impl Render for Panel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement { pad(div().flex().child(self.0.clone())) }
}

pub fn scenes() -> Vec<Scene> {
    vec![
        Scene { name: "chat-traces-320", size: (320., 470.), act: None, build: |_, cx| still(cx, |_, _| pad(traces())) },
        Scene { name: "chat-traces-900", size: (900., 400.), act: None, build: |_, cx| still(cx, |_, _| pad(traces())) },
        Scene { name: "chat-lines-320", size: (320., 140.), act: None, build: |_, cx| still(cx, |_, _| pad(lines())) },
        Scene { name: "chat-questions-320", size: (320., 560.), act: None, build: |_, cx| still(cx, |_, _| pad(questions())) },
        Scene { name: "chat-approval-320", size: (320., 190.), act: None, build: |_, cx| still(cx, |_, _| pad(approval())) },
        Scene { name: "chat-empty-320", size: (320., 560.), act: None, build: empty },
        Scene { name: "chat-empty-900", size: (900., 500.), act: None, build: empty },
        Scene { name: "chat-reply-420", size: (420., 110.), act: None, build: reply },
        Scene { name: "chat-composer-320", size: (320., 164.), act: None, build: |w, cx| composer(false, w, cx) },
        Scene { name: "chat-composer-900-running", size: (700., 164.), act: None, build: |w, cx| composer(true, w, cx) },
        Scene { name: "chat-hard-320", size: (320., 520.), act: None, build: hard },
        Scene { name: "chat-menu", size: (320., 300.), act: None, build: menu },
    ]
}
