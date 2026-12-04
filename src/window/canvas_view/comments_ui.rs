//! Shared inline comment card/editor and per-pane target/send-all strip.
//!
//! Surfaces pass their comment, ranked agents, and action callbacks to these builders, then keep
//! their own anchors, persistence, and action handling. The card and target controls stay alike.
use super::*;

#[derive(Clone, Debug)]
pub(super) struct Agent {
    pub address: String,
    pub name: String,
    pub wired: bool,
}

/// The small amount of per-target state needed by the shared target strip.
#[derive(Clone, Default)]
pub(super) struct State {
    pub target: Option<String>,
    pub picker_open: bool,
}

impl State {
    /// Uses the pane's originating agent as its initial comment target.
    pub(super) fn for_origin(origin: Option<String>) -> Self {
        Self {
            target: origin,
            picker_open: false,
        }
    }
}

pub(super) fn input(
    window: &mut Window,
    cx: &mut Context<AppWindow>,
) -> Entity<gpui_base::input::TextareaState> {
    cx.new(|cx| {
        gpui_base::input::TextareaState::new(window, cx)
            .auto_grow(1, 4)
            .submit_on_enter(true)
            .placeholder("Add a comment")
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

/// The shared dark card shown beside an anchored selection.
pub(super) fn card(
    comment: &crate::comments::Comment,
    input: &Entity<gpui_base::input::TextareaState>,
    delete: impl Fn(&mut AppWindow, &mut Window, &mut Context<AppWindow>) + 'static,
    send: impl Fn(&mut AppWindow, &mut Window, &mut Context<AppWindow>) + 'static,
    cx: &mut Context<AppWindow>,
) -> AnyElement {
    let id = format!("{:?}", comment.id);
    div()
        .id(SharedString::from(format!("comment-card-{id}")))
        .flex()
        .items_center()
        .gap(px(8.))
        .p(px(8.))
        .bg(c("popover"))
        .border_1()
        .border_color(c("border"))
        .rounded(px(ui::RADIUS))
        .shadow_lg()
        // Over an unentered pane's body, the card's controls still take the press.
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .min_w(px(120.))
                .flex_1()
                .text_size(px(13.))
                .text_color(c("foreground"))
                .child(gpui_base::Textarea::new(input)),
        )
        .child(icon_button(
            SharedString::from(format!("comment-delete-{id}")),
            "Delete comment",
            "icons/trash-2.svg",
            cx.listener(move |this, _, window, cx| delete(this, window, cx)),
        ))
        .child(icon_button(
            SharedString::from(format!("comment-send-{id}")),
            "Send comment",
            "icons/message-square-plus.svg",
            cx.listener(move |this, _, window, cx| send(this, window, cx)),
        ))
        .into_any_element()
}

/// A shared target picker and batch-send control. Pass agents in `ranked_agents` order so wired
/// agents come first and the remaining agents retain their space and name ranking.
/// Sizes are world px (`wpx`), so inside a pane the strip scales with it.
pub(super) fn header(
    key: &str,
    state: &State,
    agents: &[Agent],
    count: usize,
    toggle_picker: impl Fn(&mut AppWindow, &mut Window, &mut Context<AppWindow>) + 'static,
    choose: impl Fn(String, &mut AppWindow, &mut Window, &mut Context<AppWindow>) + 'static,
    send_all: impl Fn(&mut AppWindow, &mut Window, &mut Context<AppWindow>) + 'static,
    cx: &mut Context<AppWindow>,
) -> AnyElement {
    let choose = Rc::new(choose);
    let selected = agents
        .iter()
        .find(|agent| state.target.as_deref() == Some(&agent.address));
    let label = selected.map_or_else(|| "Choose agent".to_owned(), |agent| agent.name.clone());
    let target_button = div()
        .id(SharedString::from(format!("comment-target-{key}")))
        .role(gpui::Role::Button)
        .aria_label(format!("Comment target: {label}"))
        .flex()
        .items_center()
        .gap(wpx(4.))
        .px(wpx(7.))
        .py(wpx(4.))
        .rounded(wpx(ui::RADIUS_SM))
        .text_size(wpx(12.))
        .text_color(c("foreground"))
        .hover(|d| d.bg(c("hover")))
        .cursor_pointer()
        .child(label)
        .when(agents.len() > 1, |d| {
            d.child(
                svg()
                    .path("icons/chevron-down.svg")
                    .size(wpx(12.))
                    .text_color(c("muted-foreground")),
            )
        })
        .when(agents.len() > 1, |d| {
            d.on_click(cx.listener(move |this, _, window, cx| toggle_picker(this, window, cx)))
        });
    let picker = (state.picker_open && agents.len() > 1).then(|| {
        div()
            .id(SharedString::from(format!("comment-target-menu-{key}")))
            .absolute()
            .top(wpx(28.))
            .left_0()
            .min_w(wpx(160.))
            .p(wpx(4.))
            .flex()
            .flex_col()
            .gap(wpx(2.))
            .bg(c("popover"))
            .border_1()
            .border_color(c("border"))
            .rounded(wpx(ui::RADIUS_SM))
            .shadow_lg()
            .children(agents.iter().map(|agent| {
                let address = agent.address.clone();
                let selected = state.target.as_deref() == Some(&agent.address);
                let wired = if agent.wired { " (wired)" } else { "" };
                div()
                    .id(SharedString::from(format!(
                        "comment-target-{}",
                        agent.address
                    )))
                    .role(gpui::Role::Button)
                    .aria_label(format!(
                        "{}{}{}",
                        agent.name,
                        wired,
                        if selected { ", selected" } else { "" }
                    ))
                    .px(wpx(8.))
                    .py(wpx(5.))
                    .rounded(wpx(ui::RADIUS_SM))
                    .text_size(wpx(12.))
                    .text_color(c("foreground"))
                    .hover(|d| d.bg(c("hover")))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(wpx(9.))
                    .child(format!("{}{wired}", agent.name))
                    .when(selected, |d| d.child(svg().path("icons/check.svg").size(wpx(14.)).flex_none().text_color(c("accent"))))
                    .on_click(cx.listener({
                        let choose = choose.clone();
                        move |this, _, window, cx| choose(address.clone(), this, window, cx)
                    }))
            }))
    });
    let send_label = format!("Send all ({count})");
    div()
        .id(SharedString::from(format!("comments-header-{key}")))
        .relative()
        // Over an unentered pane's body, Choose agent and Send all still take the press.
        .occlude()
        .flex()
        .items_center()
        .justify_between()
        .child(target_button)
        .child(
            div()
                .id(SharedString::from(format!("comments-send-all-{key}")))
                .role(gpui::Role::Button)
                .aria_label(send_label.clone())
                .flex()
                .items_center()
                .gap(wpx(5.))
                .px(wpx(8.))
                .py(wpx(4.))
                .rounded(wpx(ui::RADIUS_SM))
                .text_size(wpx(12.))
                .text_color(c("foreground"))
                .hover(|d| d.bg(c("hover")))
                .cursor_pointer()
                .child(
                    svg()
                        .path("icons/send.svg")
                        .size(wpx(13.))
                        .text_color(c("foreground")),
                )
                .child(send_label)
                .on_click(cx.listener(move |this, _, window, cx| send_all(this, window, cx))),
        )
        .children(picker)
        .into_any_element()
}

fn icon_button(
    id: SharedString,
    label: &'static str,
    icon: &'static str,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(gpui::Role::Button)
        .aria_label(label)
        .flex()
        .items_center()
        .justify_center()
        .size(px(28.))
        .rounded(px(ui::RADIUS_SM))
        .text_color(c("muted-foreground"))
        .hover(|d| d.bg(c("hover")).text_color(c("foreground")))
        .cursor_pointer()
        .tooltip(strip_tooltip(label.into(), None))
        .child(
            svg()
                .path(icon)
                .size(px(15.))
                .text_color(c("muted-foreground")),
        )
        .on_click(on_click)
}
