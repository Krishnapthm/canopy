//! Expanded terminal pane title, agent status and controls. See docs/site/content/panes.md.
use super::*;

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

    /// In tile view the grip that swaps panes.
    pub(super) fn tile_grip(&self, id: &str, cx: &mut Context<Self>) -> Option<gpui::Stateful<Div>> {
        if !self.person.pane_header_show_grip || !self.canvas_state.tile.as_ref().is_some_and(|tile| tile.contains(id)) { return None; }
        let id = id.to_owned();
        let label = "Drag to swap panes";
        Some(pane_action(SharedString::from(format!("terminal-grip-{id}")), format!("terminal-grip-{id}"), "icons/grip-vertical.svg", label, false, cx)
            .debug_selector(|| "pane-grip".into())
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
                    // The header handles selection.
                }),
            ))
    }
}

// macOS only: its text system can be made off the main thread (see `docs_pictures`).
#[cfg(all(test, target_os = "macos"))]
mod tests {
    use gpui::{Context, HeadlessAppContext, IntoElement, Render, StyledText, TextLayout, Window, div, prelude::*, px, size};
    use std::{cell::RefCell, rc::Rc};

    /// A pane header's name is a one-line clamp: with room to spare it is never cut, whatever
    /// the zoom. Real fonts, since a fake text system measures and truncates alike.
    #[test]
    fn a_name_with_room_is_never_cut() {
        const NAMES: [&str; 5] = ["Codex", "Claude Code", "zsh", "OpenCode", "AVATAR.md"];
        struct Names { size: f32, drawn: Rc<RefCell<Vec<TextLayout>>> }
        impl Render for Names {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                self.drawn.borrow_mut().clear();
                div().size_full().flex().flex_col().text_size(px(self.size)).children(NAMES.map(|name| {
                    let text = StyledText::new(name);
                    self.drawn.borrow_mut().push(text.layout().clone());
                    div().flex().w_full().child(div().min_w_0().line_clamp(1).text_ellipsis().child(text)).child(div().flex_1())
                }))
            }
        }
        let mut cx = HeadlessAppContext::with_platform(
            std::sync::Arc::new(gpui_macos::MacTextSystem::new()),
            std::sync::Arc::new(()),
            gpui_platform::current_headless_renderer,
        );
        for zoom in [0.5, 0.75, 1., 1.1, 1.244, 1.33, 1.5, 2.] {
            let drawn = Rc::default();
            let layouts = Rc::clone(&drawn);
            let handle = cx.open_window(size(px(600.), px(300.)), |_, cx| cx.new(|_| Names { size: 13. * zoom, drawn })).unwrap();
            cx.update_window(handle.into(), |_, window, cx| { let _ = window.draw(cx); }).unwrap();
            for (layout, name) in layouts.borrow().iter().zip(NAMES) {
                assert_eq!(layout.text(), name, "at zoom {zoom}");
            }
        }
    }
}
