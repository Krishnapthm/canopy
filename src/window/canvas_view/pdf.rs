//! PDF pane rendering, highlights and page text. See docs/site/content/images-and-pdfs.md.
use super::*;
use crate::comments::{Anchor, Target};
use gpui_pdf::{FitMode, Highlight, NormRect, PdfEvent, PdfStyle, PdfView};
use std::{
    io::Read,
    path::{Path, PathBuf},
    rc::Rc,
};

/// Checks the signature without opening the PDF for writing.
pub(in crate::window) fn has_pdf_header(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let mut header = [0; 5];
    std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut header))
        .is_ok()
        && &header == b"%PDF-"
}

pub(super) type ParsedPdf = (Arc<Vec<u8>>, Arc<gpui_pdf::Document>);

pub(super) fn parse_pdf(path: &str) -> Result<ParsedPdf, String> {
    if !Path::new(path).is_file() {
        return Err(format!("cannot read {path}: not a file"));
    }
    // shortcut: opening a PDF parses it on the canvas thread (the pane needs its page size to be placed); `canvas.pane_read` runs this off-thread. Place it at a default size and fit later if large PDFs stall the open.
    let bytes = Arc::new(std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?);
    let doc = gpui_pdf::parse(bytes.clone()).map_err(|e| match e {
        gpui_pdf::LoadError::Locked => format!("cannot read {path}: the PDF is password protected"),
        gpui_pdf::LoadError::Other(e) => format!("cannot read {path}: {e}"),
    })?;
    Ok((bytes, doc))
}

/// The first page's size at the viewer's base width, with fit-width chrome.
pub(super) fn natural_size(doc: &gpui_pdf::Document) -> Option<canophy::Natural> {
    let &(w, h) = gpui_pdf::page_dims(doc).first()?;
    let width = gpui_pdf::PAGE_WIDTH;
    let height = width * (h / w);
    if !(w.is_finite() && w > 0. && height.is_finite() && height > 0.) {
        return None;
    }
    let (chrome_w, chrome_h) = gpui_pdf::FIT_CHROME;
    Some(canophy::Natural {
        content: canophy::WorldSize::new(width, height),
        chrome: canophy::WorldSize::new(chrome_w, chrome_h),
    })
}

/// Returns the PDF's page text in a pane read envelope.
pub(super) fn read_pdf(id: &str, path: &str) -> Result<String, String> {
    let (_, doc) = parse_pdf(path)?;
    let pages = doc.pages().len();
    let mut text = String::new();
    for page in 0..pages {
        if page > 0 {
            text.push_str("\n\n");
        }
        let page_text =
            gpui_pdf::extract_page_text(&doc, page).map_or_else(String::new, |p| p.text());
        text.push_str(&format!("[page {}]\n{page_text}", page + 1));
        if text.len() > canvas::READ_LIMIT {
            break;
        }
    }
    Ok(canvas::envelope(
        id,
        "pdf",
        &[("path", path), ("pages", &pages.to_string())],
        &text,
    ))
}

fn view_marks(comments: &[crate::comments::Comment], legacy: &[canvas::PdfMark]) -> Vec<Highlight> {
    let mut marks = Vec::new();
    for comment in comments {
        let (page, quote, occurrence, region) = match &comment.anchor {
            Anchor::PageQuote {
                page,
                quote,
                occurrence,
            } => (
                usize::try_from(*page)
                    .ok()
                    .and_then(|page| page.checked_sub(1)),
                quote.clone(),
                *occurrence,
                None,
            ),
            Anchor::Page { page, rect } => (
                usize::try_from(*page)
                    .ok()
                    .and_then(|page| page.checked_sub(1)),
                String::new(),
                0,
                Some(NormRect {
                    x: rect[0],
                    y: rect[1],
                    w: rect[2],
                    h: rect[3],
                }),
            ),
            Anchor::Text { .. } | Anchor::Region { .. } | Anchor::Element { .. } => continue,
        };
        let Some(page) = page else { continue };
        marks.push(Highlight {
            id: marks.len() as u64,
            page,
            quote,
            occurrence,
            color: hsla(50. / 360., 0.95, 0.55, 1.),
            region,
        });
    }
    for mark in legacy {
        if comments.iter().any(|comment| {
            matches!(
                &comment.anchor,
                Anchor::PageQuote { page, quote, occurrence }
                    if usize::try_from(*page).ok() == Some(mark.page)
                        && quote == &mark.quote
                        && *occurrence == mark.occurrence
            )
        }) {
            continue;
        }
        if let Some(page) = mark.page.checked_sub(1) {
            marks.push(Highlight {
                id: marks.len() as u64,
                page,
                quote: mark.quote.clone(),
                occurrence: mark.occurrence,
                color: hsla(50. / 360., 0.95, 0.55, 1.),
                region: None,
            });
        }
    }
    marks
}

impl AppWindow {
    /// Evicts page images when their pane leaves the drawn canvas, keeping its viewer state.
    pub(in crate::window) fn sync_pdf_visibility(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = &self.canvas_state;
        let doc = state.shown.as_ref().unwrap_or(&state.doc);
        let viewport = self.canvas_bounds().map(|b| [f32::from(b.size.width), f32::from(b.size.height)]).unwrap_or([1200., 800.]);
        for (id, view) in &state.pdfs {
            let docked = state.active_panel_pane() == Some(id);
            let visible = state.browser_tab.is_none() && (docked || doc.panes.iter().any(|p|
                p.id == *id && doc.shown(p) && canophy::visible(state.doc.camera, p.rect, viewport)));
            view.update(cx, |view, cx| view.set_hidden(!visible, window, cx));
        }
    }

    /// Keeps one viewer per saved PDF pane.
    pub(super) fn sync_pdf_views(
        &mut self,
        mut parsed: Option<(&str, ParsedPdf)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prune_pdf_views();
        let pending: Vec<_> = self
            .canvas_state
            .doc
            .panes
            .iter()
            .filter_map(|pane| {
                if self.canvas_state.pdfs.contains_key(&pane.id) {
                    return None;
                }
                let canvas::Kind::Pdf { path, highlights } = &pane.kind else {
                    return None;
                };
                Some((pane.id.clone(), path.clone(), highlights.clone()))
            })
            .collect();
        for (id, path, legacy) in pending {
            let target = Target::Pdf(PathBuf::from(&path));
            if let Err(error) = self.load_comment_set(target.clone(), window, cx) {
                self.pdf_comment_error(&id, error, window, cx);
                continue;
            }
            let mut migrated = true;
            for mark in &legacy {
                let Some(page) = u32::try_from(mark.page).ok() else {
                    self.pdf_comment_error(
                        &id,
                        "The PDF page number is out of range".into(),
                        window,
                        cx,
                    );
                    migrated = false;
                    break;
                };
                if let Err(error) = self.persist_pdf_highlight(
                    target.clone(),
                    Anchor::PageQuote {
                        page,
                        quote: mark.quote.clone(),
                        occurrence: mark.occurrence,
                    },
                    window,
                    cx,
                ) {
                    self.pdf_comment_error(&id, error, window, cx);
                    migrated = false;
                    break;
                }
            }
            if migrated && !legacy.is_empty() {
                let cleared = if let Some(pane) = self
                    .canvas_state
                    .doc
                    .panes
                    .iter_mut()
                    .find(|pane| pane.id == id)
                    && let canvas::Kind::Pdf { highlights, .. } = &mut pane.kind
                {
                    highlights.clear();
                    true
                } else {
                    false
                };
                if cleared {
                    self.canvas_changed(cx);
                }
            }
        }
        for pane in &self.canvas_state.doc.panes {
            let canvas::Kind::Pdf { path, highlights } = &pane.kind else {
                continue;
            };
            if self.canvas_state.pdfs.contains_key(&pane.id) {
                continue;
            }

            let style = Rc::new(|| PdfStyle {
                bg: c("surface"),
                border: c("border"),
                placeholder_bg: c("hover"),
                placeholder_fg: c("muted-foreground"),
                header_fg: c("foreground"),
                header_muted: c("muted-foreground"),
            });
            let parsed = if parsed.as_ref().is_some_and(|(id, _)| *id == pane.id) {
                parsed.take().map(|(_, pdf)| pdf)
            } else {
                None
            };
            let path = std::path::PathBuf::from(path);
            let target = Target::Pdf(path.clone());
            let comments = self
                .canvas_state
                .comment_sets
                .get(&target)
                .map_or_else(Vec::new, |set| set.comments.clone());
            let initial_marks = view_marks(&comments, highlights);
            let view = cx.new(|cx| {
                PdfView::with_parsed_document(path.clone(), style, Rc::new(|| 1.), parsed, cx)
            });
            let weak = cx.weak_entity();
            let id = pane.id.clone();
            view.update(cx, |view, cx| {
                view.set_show_header(false, cx);
                // Panes rest fit to width: the helper bar's reset zoom and Cmd+0 come back to it.
                view.set_home_fit(FitMode::Width, cx);
                view.set_highlights(initial_marks, cx);
                let owner = weak.clone();
                let target = target.clone();
                let id = id.clone();
                view.set_on_create_highlight(Rc::new(
                    move |page, quote, occurrence, _, window, app| {
                        let (owner, at) = (owner.clone(), window.mouse_position());
                        let target = target.clone();
                        let id = id.clone();
                        // The callback runs while PdfView is borrowed, so defer through its window.
                        window.defer(app, move |_, app| {
                            let _ = owner.update_in(app, |this, window, cx| {
                                let Some(page) = page
                                    .checked_add(1)
                                    .and_then(|page| u32::try_from(page).ok())
                                else {
                                    return;
                                };
                                if let Err(error) = this.add_comment_draft(
                                    target.clone(),
                                    Anchor::PageQuote {
                                        page,
                                        quote,
                                        occurrence,
                                    },
                                    String::new(),
                                    [f32::from(at.x), f32::from(at.y)],
                                    window,
                                    cx,
                                ) {
                                    this.pdf_comment_error(&id, error, window, cx);
                                    return;
                                }
                                this.refresh_pdf_comment_highlights(&target, cx);
                            });
                        });
                    },
                ));
                view.set_on_open_external(Rc::new(move |_, _| {
                    crate::links::open(&crate::links::Target::File(path.clone()));
                }));
            });
            let jump = id.clone();
            cx.subscribe_in(&view, window, move |this, view, event: &PdfEvent, window, cx| {
                if matches!(event, PdfEvent::SelectionChanged) {
                    cx.notify();
                    return;
                }
                let view = view.read(cx);
                let error = match event {
                    PdfEvent::LoadFailed => view.load_error().map(|e| e.to_string()),
                    PdfEvent::LockChanged if view.is_locked() => {
                        Some("The PDF is password protected".into())
                    }
                    _ => None,
                };
                if let Some(title) = error {
                    this.toast(Toast { title, body: None, level: Level::Error,
                        action: Some(("pane.focus".into(), json!({"pane":jump}))),
                    }, window, cx);
                }
            })
            .detach();
            self.canvas_state.pdfs.insert(pane.id.clone(), view);
        }
    }

    /// Queues removed viewers to release their page textures on the window.
    pub(super) fn prune_pdf_views(&mut self) {
        let state = &mut self.canvas_state;
        state.pdfs.retain(|id, view| {
            if state
                .doc
                .panes
                .iter()
                .any(|p| p.id == *id && matches!(p.kind, canvas::Kind::Pdf { .. }))
            {
                return true;
            }
            state.pdf_drops.push(view.clone());
            false
        });
    }

    /// Releases PDFs removed since the previous frame.
    pub(in crate::window) fn release_pdf_drops(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for view in self.canvas_state.pdf_drops.drain(..) {
            view.update(cx, |view, cx| view.release(window, cx));
        }
    }

    /// Releases every page texture before the window goes away.
    pub(in crate::window) fn release_pdfs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.canvas_state
            .pdf_drops
            .extend(self.canvas_state.pdfs.drain().map(|(_, view)| view));
        self.release_pdf_drops(window, cx);
    }

    /// Draws the PDF viewer inside its saved pane frame.
    pub(super) fn pdf_card(
        &self,
        card: &canvas::Pane,
        path: &str,
        camera: canophy::Camera,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let body = self.pdf_body(&card.id, path, cx)?;
        let path = Path::new(path);
        let title = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let detail = path.parent().unwrap_or(path).to_string_lossy().into_owned();
        let target = Target::Pdf(path.to_path_buf());
        let header = self.comment_header(&target, cx).map(|comments| {
            div()
                .h_full().px(wpx(12.))
                .flex()
                .items_center()
                .gap(wpx(8.))
                .child(
                    svg()
                        .path("icons/file-text.svg")
                        .size(wpx(16.))
                        .text_color(c("foreground")),
                )
                .child(div().min_w_0().truncate().child(title.clone()))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(c("muted-foreground"))
                        .child(detail.clone()),
                )
                .child(comments)
                .child(self.pane_color_swatch(&card.id, cx))
                .into_any_element()
        });
        Some(self.pane_card(
            card,
            "icons/file-text.svg".into(),
            title,
            detail,
            header,
            body.into_any_element(),
            camera,
            cx,
        ))
    }

    pub(super) fn pdf_body(&self, id: &str, path: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = self.canvas_state.pdfs.get(id)?;
        let target = Target::Pdf(PathBuf::from(path));
        Some(div().relative().size_full().child(view.clone())
            .children(self.comment_cards(&target, cx)).into_any_element())
    }

    /// Rebuilds a PDF viewer's visible marks after its typed comments change.
    pub(super) fn refresh_pdf_comment_highlights(
        &mut self,
        target: &Target,
        cx: &mut Context<Self>,
    ) {
        let Target::Pdf(path) = target else { return };
        let comments = self
            .canvas_state
            .comment_sets
            .get(target)
            .map_or_else(Vec::new, |set| set.comments.clone());
        let viewers: Vec<_> = self
            .canvas_state
            .doc
            .panes
            .iter()
            .filter_map(|pane| {
                let canvas::Kind::Pdf {
                    path: pane_path,
                    highlights,
                } = &pane.kind
                else {
                    return None;
                };
                (Path::new(pane_path) == path.as_path())
                    .then(|| (pane.id.clone(), highlights.clone()))
            })
            .filter_map(|(id, legacy)| {
                self.canvas_state
                    .pdfs
                    .get(&id)
                    .cloned()
                    .map(|view| (view, legacy))
            })
            .collect();
        for (view, legacy) in viewers {
            let marks = view_marks(&comments, &legacy);
            view.update(cx, |view, cx| view.set_highlights(marks, cx));
        }
    }

    fn pdf_comment_error(
        &mut self,
        id: &str,
        error: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toast(
            Toast {
                title: "PDF comments could not be saved".into(),
                body: Some(error),
                level: Level::Error,
                action: Some(("pane.focus".into(), json!({"pane": id}))),
            },
            window,
            cx,
        );
    }

    /// The selection bar follows the selected text's end in either surface.
    pub(in crate::window) fn pdf_selection_bar(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = &self.canvas_state;
        let id = state.selected.last()?;
        let pane = state.doc.panes.iter().find(|pane| pane.id == *id)?;
        if state.browser_tab.is_some() || !state.shows_pane(pane) || self.bars_hidden() { return None; }
        let at = state.pdfs.get(id)?.read(cx).selection_end()?;
        let actions = [
            ("icons/highlighter.svg", "Highlight", "canvas.pdf_highlight"),
            ("icons/quote.svg", "Quote to agent", "canvas.pane_quote"),
            ("icons/copy.svg", "Copy", "canvas.pdf_copy_selection"),
        ].into_iter().map(|(icon, label, command)| helper_bar::BarAction {
            icon: icon.into(), label: label.into(), command: command.into(), args: json!({}),
        }).collect();
        let left = (at.x + px(6.)).min((window.viewport_size().width - px(140.)).max(px(0.)));
        let top = if at.y + px(38.) > window.viewport_size().height { at.y - px(48.) } else { at.y + px(6.) };
        Some(self.bar(id, actions, 1., false, cx).id("pdf-selection-bar").debug_selector(|| "pdf-selection-bar".into())
            .absolute().left(left).top(top).occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .into_any_element())
    }

    pub(in crate::window) fn pdf_selection_key(&mut self, key: &gpui::Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.canvas_state.selected.last().and_then(|id| self.canvas_state.pdfs.get(id))
            .is_some_and(|view| view.read(cx).is_focused(window) && view.read(cx).selected_text().is_some())
        {
            return false;
        }
        let Some(action) = crate::keys::canvas_action(key, cx) else { return false };
        let Some(action) = action.as_any().downcast_ref::<ShellAction>() else { return false };
        match action.id() {
            "canvas.pdf_highlight" => self.pdf_command(action.id(), None, window, cx),
            "canvas.pane_quote" => { self.quote_pdf_selection(window, cx); }
            _ => return false,
        }
        true
    }

    pub(in crate::window) fn copy_pdf_selection(&self, window: &Window, cx: &mut Context<Self>) -> bool {
        let Some(view) = self.canvas_state.selected.last().and_then(|id| self.canvas_state.pdfs.get(id)) else { return false };
        let view = view.read(cx);
        if !view.is_focused(window) { return false; }
        let Some((_, text, _)) = view.selected_text() else { return false };
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        true
    }

    pub(in crate::window) fn quote_pdf_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.canvas_state.selected.last().cloned() else { return false };
        let Some((page, text, _)) = self.canvas_state.pdfs.get(&id).and_then(|view| view.read(cx).selected_text()) else { return false };
        let Some(path) = self.canvas_state.doc.panes.iter().find(|pane| pane.id == id && self.canvas_state.shows_pane(pane)).and_then(|pane| pane.path()) else { return false };
        let Some(agent) = self.wired_agent(&id) else {
            self.toast(Toast {
                title: "Connect this PDF to an agent first".into(), body: None, level: Level::Error,
                action: Some(("pane.focus".into(), json!({"pane":id}))),
            }, window, cx);
            return true;
        };
        let args = json!({"kind":"pdf","path":path,"page":page + 1,"text":text,"terminal":agent,"pane":id});
        self.deliver_quote(&args, &agent, true, window, cx);
        true
    }

    /// Runs a PDF helper action on `pane`, else the last selected pane.
    pub(in crate::window) fn pdf_command(
        &mut self,
        name: &str,
        pane: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = pane.map(str::to_owned).or_else(|| self.canvas_state.selected.last().cloned()) else {
            return self.fail("Select a PDF pane first");
        };
        let Some(path) = self.canvas_state.doc.panes.iter().find_map(|pane| {
            if pane.id != id {
                return None;
            }
            let canvas::Kind::Pdf { path, .. } = &pane.kind else {
                return None;
            };
            Some(path.clone())
        }) else {
            return self.fail("Select a PDF pane first");
        };
        let target = Target::Pdf(PathBuf::from(&path));
        if name == "canvas.pdf_clear" {
            if let Err(error) = self.load_comment_set(target.clone(), window, cx) {
                return self.pdf_comment_error(&id, error, window, cx);
            }
            if let Err(error) = self.clear_comment_set(&target, window, cx) {
                return self.pdf_comment_error(&id, error, window, cx);
            }
            let mut cleared = false;
            for pane in &mut self.canvas_state.doc.panes {
                let canvas::Kind::Pdf {
                    path: pane_path,
                    highlights,
                } = &mut pane.kind
                else {
                    continue;
                };
                if Path::new(pane_path) == Path::new(&path) {
                    highlights.clear();
                    cleared = true;
                }
            }
            if cleared {
                self.canvas_changed(cx);
                self.refresh_pdf_comment_highlights(&target, cx);
            }
            self.toast(
                Toast {
                    title: "PDF comments and highlights cleared".into(),
                    body: None,
                    level: Level::Success,
                    action: Some(("pane.focus".into(), json!({"pane": id}))),
                },
                window,
                cx,
            );
            return;
        }
        let view = self.canvas_state.pdfs.get(&id).cloned();
        if let Some(view) = view {
            if name == "canvas.pdf_highlight"
                && let Some((page, text, occurrence)) = view.read(cx).selected_text()
                && let Ok(page) = u32::try_from(page + 1)
            {
                let anchor = Anchor::PageQuote { page, quote: text.split_whitespace().collect::<Vec<_>>().join(" "), occurrence };
                if let Err(error) = self.persist_pdf_highlight(target.clone(), anchor, window, cx) {
                    return self.pdf_comment_error(&id, error, window, cx);
                }
                self.refresh_pdf_comment_highlights(&target, cx);
                view.update(cx, |view, cx| view.clear_text_selection(cx));
                return;
            }
            view.update(cx, |view, cx| match name {
                "canvas.pdf_find" => view.toggle_search(cx),
                "canvas.pdf_highlight" => view.toggle_select_mode(cx),
                "canvas.pdf_copy_selection" => {
                    if let Some((_, text, _)) = view.selected_text() {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                    }
                }
                "canvas.pdf_prev" => view.prev_page(cx),
                "canvas.pdf_next" => view.next_page(cx),
                "canvas.pdf_zoom_out" => view.zoom_out(cx),
                "canvas.pdf_zoom_reset" => view.reset_zoom(cx),
                "canvas.pdf_zoom_in" => view.zoom_in(cx),
                _ => unreachable!(),
            });
        } else {
            self.fail("The PDF pane is still loading");
        }
    }
}
