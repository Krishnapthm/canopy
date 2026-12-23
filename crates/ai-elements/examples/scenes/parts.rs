use super::*;
use ai_elements::*;
use ai_elements::{ContextUsage, Task};
use gpui::prelude::FluentBuilder as _;

const W: f32 = 560.;

fn pad(e: impl IntoElement) -> Div { div().p(u(16.)).flex().flex_col().child(e) }

/// A stand-in for the code block built elsewhere: its box, so the sections around it line up.
fn code(cx: &App, text: &'static str) -> Div {
    let t = Tokens::of(cx);
    div().rounded(u(8.)).border_1().border_color(t.border).bg(t.background).p(u(16.)).font_family(t.font_mono).text_size(u(14.))
        .line_height(u(20.)).text_color(t.foreground).children(text.lines().map(|l| div().child(l)))
}

const INPUT: &str = "{\n  \"command\": \"cargo test --locked\",\n  \"cwd\": \"/tmp/demo\"\n}";

fn tool(cx: &App, state: ToolState, open: bool) -> Tool {
    let tool = Tool::new("t").title("bash").state(state).default_open(open).child(ToolSection::new("Parameters").child(code(cx, INPUT)));
    match state {
        ToolState::OutputAvailable => tool.child(ToolSection::new("Result").child(code(cx, "{\n  \"passed\": 128,\n  \"failed\": 0\n}"))),
        ToolState::OutputError => tool.child(ToolSection::new("Error").error("Command exited with status 101: 1 test failed")),
        _ => tool,
    }
}

fn confirm(state: ConfirmationState) -> Confirmation {
    Confirmation::new("c").state(state).title(Sentence::new().text("This tool wants to delete the file ").code("/tmp/example.txt")
        .text(". Do you approve this action?"))
}

fn usage() -> Usage {
    Usage { used: 62_000, max: Some(200_000), input: 32_000, output: 4_000, reasoning: 0, cached: 26_000, cost: Some(0.16),
        costs: Costs { input: Some(0.096), output: Some(0.06), reasoning: None, cached: Some(0.0078) } }
}

fn context(usage: Usage, open: bool) -> Div {
    pad(div().flex().justify_center().child(ContextUsage::new("ctx").usage(usage).when(open, |c| c.open(true))))
}

/// Tab, `n` times, with a redraw between as a person would see.
fn tab(window: &mut Window, cx: &mut App, n: usize) {
    for _ in 0..n {
        window.dispatch_keystroke(Keystroke::parse("f19").unwrap(), cx);
        window.focus_next(cx);
        window.refresh();
        { let arena = window.draw(cx); arena.clear(cx) };
    }
}

fn suggestions() -> Suggestions {
    Suggestions::new("s").children(["Run the tests", "Review my changes", "Start two agents"].map(|s| Suggestion::new(s, s)))
}

fn reasoning(open: bool) -> Reasoning {
    Reasoning::new("r").default_open(open).duration(4)
        .child(div().child("The user wants the release checked. I will run the tests first, then read the two failures."))
        .child(div().child("If they are flaky I pin the seed rather than retry."))
}

fn task() -> Task {
    Task::new("task").title("Found project files")
        .child(TaskItem::new().child("Searching the layout code"))
        .child(TaskItem::new().child("Read").child(TaskItemFile::new("layout.rs").icon("file-code")))
        .child(TaskItem::new().child("Scanned 52 files"))
}

macro_rules! scene {
    ($name:literal, $w:expr, $h:expr, $act:expr, |$cx:ident| $body:expr) => {
        Scene { name: $name, size: ($w, $h), act: $act, build: |_, cx| still(cx, |_, $cx| $body) }
    };
}

pub fn scenes() -> Vec<Scene> {
    use ToolState::*;
    vec![
        scene!("tool-input-streaming", W, 96., None, |cx| pad(tool(cx, InputStreaming, false))),
        scene!("tool-input-available", W, 96., None, |cx| pad(tool(cx, InputAvailable, false))),
        scene!("tool-approval-requested", W, 96., None, |cx| pad(tool(cx, ApprovalRequested, false))),
        scene!("tool-output-available", W, 96., None, |cx| pad(tool(cx, OutputAvailable, false))),
        scene!("tool-output-error", W, 96., None, |cx| pad(tool(cx, OutputError, false))),
        scene!("tool-output-denied", W, 96., None, |cx| pad(tool(cx, OutputDenied, false))),
        scene!("tool-output-available-open", W, 508., None, |cx| pad(tool(cx, OutputAvailable, true))),
        scene!("tool-output-error-open", W, 322., None, |cx| pad(tool(cx, OutputError, true))),
        scene!("confirmation-requested", W, 138., None, |_cx| pad(confirm(ConfirmationState::Requested))),
        scene!("confirmation-accepted", W, 94., None, |_cx| pad(confirm(ConfirmationState::Accepted))),
        scene!("confirmation-rejected", W, 94., None, |_cx| pad(confirm(ConfirmationState::Rejected))),
        scene!("context-trigger", 360., 68., None, |_cx| context(usage(), false)),
        scene!("context-open", 360., 280., None, |_cx| context(usage(), true)),
        scene!("suggestion", W, 64., None, |_cx| pad(suggestions())),
        scene!("checkpoint", W, 64., None, |_cx| pad(Checkpoint::new("cp").label("Restore checkpoint").on_click(|_, _| {}))),
        scene!("reasoning-closed", W, 68., None, |_cx| pad(reasoning(false))),
        scene!("reasoning-open", W, 160., None, |_cx| pad(reasoning(true))),
        scene!("task-open", W, 146., None, |_cx| pad(task())),
        // Narrow panes: nothing may clip or overlap at 280.
        scene!("narrow-d-tools", 280., 330., None, |cx| pad(div().flex().flex_col()
            .child(Tool::new("a").title("bash").state(ApprovalRequested).summary("cargo test --locked --workspace"))
            .child(Tool::new("b").title("mcp__linear__list_issues_for_team").state(ApprovalRequested))
            .child(Tool::new("c").title("Read").state(OutputAvailable).summary("src/canophy/layout.rs"))
            .child(tool(cx, OutputError, true)))),
        scene!("narrow-d-reasoning", 280., 240., None, |_cx| pad(reasoning(true))),
        // Keyboard focus: the third pill scrolls into view with its ring; a ringed header stays clear.
        scene!("narrow-d-focus-pill", 280., 64., Some(|w, cx| tab(w, cx, 3)), |_cx| pad(suggestions())),
        scene!("narrow-d-focus-tool", 280., 80., Some(|w, cx| tab(w, cx, 1)), |_cx| pad(Tool::new("t").title("bash").state(OutputAvailable))),
        scene!("narrow-d-rest", 280., 560., None, |_cx| pad(div().flex().flex_col().gap(u(12.))
            .child(confirm(ConfirmationState::Requested).action(REJECT, "Deny", Variant::Outline).action("always", "Always allow", Variant::Outline).action(APPROVE, "Allow", Variant::Default))
            .child(suggestions())
            .child(Suggestions::new("w").wrap().child(Suggestion::new("x", "Explain why the resize test is flaky on the second run of the suite")).child(Suggestion::new("y", "Run it")))
            .child(Checkpoint::new("n").icon("circle").label("A very long notice that a new thread was started here"))
            .child(Task::new("t2").title("Searched the whole workspace for every caller of the layout function")
                .child(TaskItem::new().child("Read").child(TaskItemFile::new("a_very_long_file_name_for_layout_tests.rs").icon("file-code")))))),
        scene!("narrow-d-context", 280., 260., None, |_cx| pad(div().flex().child(ContextUsage::new("ctx").usage(usage()).open(true)))),
        scene!("narrow-d-context-up", 280., 260., None, |_cx| pad(div().flex().flex_col().justify_end().h(u(228.)).items_end()
            .child(ContextUsage::new("ctx").usage(Usage { used: 62_000, max: None, input: 32_000, output: 4_000, ..Default::default() }).open(true)))),
    ]
}
