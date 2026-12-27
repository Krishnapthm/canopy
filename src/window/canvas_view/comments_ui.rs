//! A comment's text field and the per-pane target/send-all strip. The card itself is in
//! file_comments.rs, on `ai_elements::CommentCard`.
use super::*;

#[derive(Clone, Debug)]
pub(super) struct Agent {
    pub address: String,
    pub name: String,
    /// The program's icon and whether it is a one-color glyph (`program_icon`).
    pub icon: String,
    pub tint: bool,
}

/// The per-target state the shared target strip needs: the agent picked from its menu.
#[derive(Clone, Default)]
pub(super) struct State {
    pub target: Option<String>,
}

impl State {
    /// Uses the pane's originating agent as its initial comment target.
    pub(super) fn for_origin(origin: Option<String>) -> Self {
        Self { target: origin }
    }
}

/// A comment's field: as tall as its text from two lines to six, then it scrolls.
pub(super) fn input(
    window: &mut Window,
    cx: &mut Context<AppWindow>,
) -> Entity<gpui_base::input::TextareaState> {
    cx.new(|cx| {
        gpui_base::input::TextareaState::new(window, cx)
            .auto_grow(2, 6)
            .submit_on_enter(true)
            .placeholder("Tell the agent what to change")
    })
}

/// Routes plain Enter to Add while Shift+Enter remains a newline in the textarea.
pub(super) fn on_enter(
    input: &Entity<gpui_base::input::TextareaState>,
    window: &mut Window,
    cx: &mut Context<AppWindow>,
    add: impl Fn(&mut AppWindow, &mut Window, &mut Context<AppWindow>) + 'static,
) -> Subscription {
    cx.subscribe_in(input, window, move |this, _, event, window, cx| {
        if matches!(
            event,
            gpui_base::input::InputEvent::PressEnter { shift: false, .. }
        ) {
            add(this, window, cx);
        }
    })
}

/// A shared target chip and batch-send control. The chip opens the shared list menu
/// (`open_picker`), so the choice draws over every pane like any other menu. Pass agents in
/// `ranked_agents` order. `count` is the number of comments Send all would send (None for a
/// send with no count, such as a simulator's marks); at zero, Send is shown but disabled.
/// Sizes are world px (`wpx`), so inside a pane the strip scales with it.
#[allow(clippy::too_many_arguments)]
pub(super) fn header(
    key: &str,
    state: &State,
    agents: &[Agent],
    send_label: &str,
    count: Option<usize>,
    open_picker: impl Fn(&mut AppWindow, &mut Window, &mut Context<AppWindow>) + 'static,
    send_all: impl Fn(&mut AppWindow, &mut Window, &mut Context<AppWindow>) + 'static,
    cx: &mut Context<AppWindow>,
) -> AnyElement {
    let selected = agents
        .iter()
        .find(|agent| state.target.as_deref() == Some(&agent.address));
    let label = match (selected, agents.is_empty()) {
        (Some(agent), _) => agent.name.clone(),
        (None, true) => "No agents running".to_owned(),
        (None, false) => "Choose agent".to_owned(),
    };
    let pickable = agents.len() > 1;
    // The agent's own icon leads its name, as on its pane; text-only until one is chosen.
    let target_button = div()
        .id(SharedString::from(format!("comment-target-{key}")))
        .role(gpui::Role::Button)
        .aria_label(format!("Comment target: {label}"))
        .flex()
        .flex_none()
        .items_center()
        .gap(wpx(6.))
        .h(wpx(24.))
        .px(wpx(8.))
        .max_w(wpx(180.))
        .rounded(wpx(ui::RADIUS_SM))
        .text_size(wpx(12.))
        .text_color(c(if selected.is_some() { "foreground" } else { "muted-foreground" }))
        .when_some(selected, |d, agent| d.child(icon_element(&agent.icon, agent.tint, wpx(14.), c("foreground"))))
        .child(div().min_w_0().truncate().child(label))
        .when(pickable, |d| {
            d.cursor_pointer()
                .hover(|d| d.bg(c("hover")))
                .tooltip(strip_tooltip("Send comments to".into(), None))
                .child(
                    svg()
                        .path("icons/chevron-down.svg")
                        .flex_none()
                        .size(wpx(12.))
                        .text_color(c("muted-foreground")),
                )
                .on_click(cx.listener(move |this, _, window, cx| open_picker(this, window, cx)))
        });
    let enabled = count != Some(0);
    let send = div()
        .id(SharedString::from(format!("comments-send-all-{key}")))
        .role(gpui::Role::Button)
        .aria_label(match count { Some(n) => format!("{send_label}, {n}"), None => send_label.to_owned() })
        .flex()
        .flex_none()
        .items_center()
        .gap(wpx(6.))
        .h(wpx(24.))
        .px(wpx(8.))
        .rounded(wpx(ui::RADIUS_SM))
        .text_size(wpx(12.))
        .text_color(c("foreground"))
        .child(send_label.to_owned())
        .when_some(count, |d, n| d.child(div().text_color(c("muted-foreground")).child(n.to_string())))
        .when(enabled, |d| d.cursor_pointer().hover(|d| d.bg(c("hover")))
            .on_click(cx.listener(move |this, _, window, cx| send_all(this, window, cx))))
        .when(!enabled, |d| d.opacity(0.5).tooltip(strip_tooltip("Select text or draw to add a comment".into(), None)));
    div()
        .id(SharedString::from(format!("comments-header-{key}")))
        // Over an unentered pane's body, Choose agent and Send all still take the press.
        .occlude()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(wpx(8.))
        .child(target_button)
        .child(send)
        .into_any_element()
}
