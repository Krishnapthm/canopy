//! Expanded terminal pane title, agent status and controls. See docs/site/content/panes.md.
use super::*;
use crate::settings::{HeaderButton, HeaderButtons};

impl AppWindow {
    pub(super) fn terminal_header_text<'a>(
        &'a self,
        id: &str,
        name: &str,
        program: &Value,
        cx: &App,
    ) -> (String, String, &'a str) {
        let rec = self.live.get(id).unwrap_or(&Value::Null);
        let program_name = program["name"].as_str().unwrap_or_default();
        let title = self
            .terms
            .get(&cell_slot(id))
            .map(|term| term.view.read(cx).title.as_str())
            .filter(|title| *title != id && !title.is_empty())
            .or_else(|| rec["title"].as_str())
            .unwrap_or_default();
        let cwd = self
            .cwds
            .get(id)
            .map(String::as_str)
            .or_else(|| rec["cwd"].as_str())
            .unwrap_or_default();
        let home = super::super::home();
        let cwd = match cwd.strip_prefix(home.trim_end_matches(['/', '\\'])) {
            Some(rest) if home.len() > 1 && (rest.is_empty() || rest.starts_with(['/', '\\'])) => {
                format!("~{rest}")
            }
            _ => cwd.to_owned(),
        };
        let branch = self
            .model
            .folder_info
            .get(id)
            .and_then(|f| f.branch.as_deref())
            .unwrap_or_default();
        let agent = if crate::programs::agent_program(program) {
            program_name
        } else {
            ""
        };
        let status = self
            .model
            .status(id)
            .or_else(|| rec["status"].as_str())
            .unwrap_or_default();
        let values = [name, program_name, title, &cwd, branch, agent, status];
        let display = |format: &str| {
            settings::format_pane_title(format, values)
                .unwrap_or_default()
                .replace(['\r', '\n'], " ")
        };
        (
            display(&self.person.pane_title_format),
            display(&self.person.pane_title_detail),
            status,
        )
    }

    /// Hover reveals controls and can focus a tile once the current selection or drag is over.
    pub(super) fn terminal_hover(
        &mut self,
        id: &str,
        hovered: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.person.pane_header_buttons == HeaderButtons::Hover {
            let was_hovered = self.canvas_state.terminal_hovered.as_deref() == Some(id);
            if hovered != was_hovered {
                self.canvas_state.terminal_hovered = hovered.then(|| id.to_owned());
                cx.notify();
            }
        }
        let state = &self.canvas_state;
        if hovered
            && self.person.tile_focus_follows_mouse
            && state.selected.last().is_none_or(|selected| selected != id)
            && state.tile.as_ref().is_some_and(|tile| {
                tile.contains(id) && tile.divider_drag.is_none() && tile.swap_drag.is_none()
            })
            && !self.overlays.iter().any(|o| o.kind.modal_keys())
            && !self
                .focused_cell()
                .is_some_and(|term| term.view.read(cx).is_selecting())
        {
            self.focus_canvas_pane(id.to_owned(), window, cx);
        }
    }

    pub(super) fn terminal_header_controls(
        &self,
        header: Stateful<Div>,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let state = &self.canvas_state;
        let visible = match self.person.pane_header_buttons {
            HeaderButtons::Hover => {
                state.terminal_hovered.as_deref() == Some(id)
                    || state.selected.iter().any(|pane| pane == id)
            }
            HeaderButtons::Always => true,
            HeaderButtons::Never => false,
        };
        if !visible {
            return header;
        }
        let tiled = state.tile.as_ref().is_some_and(|tile| tile.contains(id));
        let zoomed = state
            .tile
            .as_ref()
            .map_or(true, |tile| tile.zoomed.as_deref() == Some(id));
        let control = || {
            div()
                .size(wpx(20.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(wpx(4.))
                .text_color(c("muted-foreground"))
                .hover(|d| d.bg(c("hover")).text_color(c("foreground")))
        };
        let mut controls = div().flex().flex_none().items_center();
        if self.person.pane_header_show_grip {
            let label = if tiled {
                "Drag to swap panes"
            } else {
                "Drag to move"
            };
            let id = id.to_owned();
            controls = controls.child(
                control()
                    .id("terminal-grip")
                    .group("terminal-grip")
                    .cursor(CursorStyle::OpenHand)
                    .aria_label(label)
                    .tooltip(strip_tooltip(label.into(), None))
                    .child(svg().path("icons/grip-vertical.svg").size(wpx(14.)).text_color(c("muted-foreground")).group_hover("terminal-grip", |s| s.text_color(c("foreground"))))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, _| {
                            if let Some(tile) = &mut this.canvas_state.tile
                                && tile.contains(&id)
                            {
                                tile.swap_drag = Some(id.clone());
                            }
                            // The header handles selection and free-canvas movement.
                        }),
                    ),
            );
        }
        controls = controls.child(self.header_buttons(id, cx));
        for (index, button) in self.person.pane_header_button_list.iter().enumerate() {
            let (icon, label, command, binding, args) = match button {
                HeaderButton::SplitRight => (
                    "mods/pane/split-right.svg",
                    "Split right",
                    "pane.split",
                    "pane.split:right",
                    json!({"pane":id,"direction":"right"}),
                ),
                HeaderButton::SplitDown => (
                    "mods/pane/split-down.svg",
                    "Split down",
                    "pane.split",
                    "pane.split:down",
                    json!({"pane":id,"direction":"down"}),
                ),
                HeaderButton::Zoom if zoomed => (
                    "mods/pane/unzoom.svg",
                    "Unzoom",
                    "pane.zoom",
                    "pane.zoom",
                    json!({"pane":id}),
                ),
                HeaderButton::Zoom => (
                    "mods/pane/zoom.svg",
                    "Zoom",
                    "pane.zoom",
                    "pane.zoom",
                    json!({"pane":id}),
                ),
                HeaderButton::Close => (
                    "mods/pane/close.svg",
                    "Close",
                    "pane.close",
                    "pane.close",
                    json!({"pane":id}),
                ),
            };
            let group = SharedString::from(format!("terminal-header-button-{index}"));
            controls = controls.child(
                control()
                    .id(("terminal-header-button", index))
                    .group(group.clone())
                    .cursor_pointer()
                    .role(gpui::Role::Button)
                    .aria_label(label)
                    .tooltip(strip_tooltip(label.into(), Some(binding)))
                    .child(svg().path(icon).size(wpx(14.)).text_color(c("muted-foreground")).group_hover(group, |s| s.text_color(c("foreground"))))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.run(command, args.clone(), window, cx)
                    })),
            );
        }
        header.child(controls)
    }
}
