//! Expanded terminal pane title, agent status and controls. See docs/site/content/panes.md.
use super::*;
use crate::settings::HeaderButton;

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

    /// With `tile.focus_follows_mouse`, hover focuses a tile once the current selection or drag is
    /// over.
    pub(super) fn terminal_hover(
        &mut self,
        id: &str,
        hovered: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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

    /// The buttons an expanded terminal's header shows: color, grip, the pane's actions, then
    /// `pane.header.button_list`.
    pub(super) fn terminal_header_controls(&self, id: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let state = &self.canvas_state;
        let tiled = state.tile.as_ref().is_some_and(|tile| tile.contains(id));
        let zoomed = state
            .tile
            .as_ref()
            .map_or(true, |tile| tile.zoomed.as_deref() == Some(id));
        let mut controls = vec![self.pane_color_swatch(id, cx).into_any_element()];
        if self.person.pane_header_show_grip {
            let label = if tiled {
                "Drag to swap panes"
            } else {
                "Drag to move"
            };
            let id = id.to_owned();
            controls.push(
                pane_action("terminal-grip", "terminal-grip", "icons/grip-vertical.svg", label, false, cx)
                    .cursor(CursorStyle::OpenHand)
                    .tooltip(strip_tooltip(label.into(), None))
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
                    ).into_any_element(),
            );
        }
        controls.extend(self.header_buttons(id, cx).into_iter().map(IntoElement::into_any_element));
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
            controls.push(
                pane_action(("terminal-header-button", index), format!("terminal-header-button-{index}"), icon, label, false, cx)
                    .tooltip(strip_tooltip(label.into(), Some(binding)))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.run(command, args.clone(), window, cx)
                    })).into_any_element(),
            );
        }
        controls
    }
}
