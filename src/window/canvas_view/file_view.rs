use super::*;
use helper_bar::BarAction;

/// What a file can show besides its source. Decided once from the extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Previewable {
    Markdown,
    Jsonl,
    Html,
    Svg,
}

pub(super) fn previewable(path: &Path) -> Option<Previewable> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "md" | "markdown" | "mdx" => Some(Previewable::Markdown),
        "jsonl" => Some(Previewable::Jsonl),
        "html" | "htm" => Some(Previewable::Html),
        "svg" => Some(Previewable::Svg),
        _ => None,
    }
}

/// Whether the file's rendered view is available on this platform.
pub(super) fn can_preview(path: &Path) -> bool {
    previewable(path).is_some_and(|kind| kind != Previewable::Html || browser::LOCAL_FILES_SUPPORTED)
}

/// How an open file is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum FileMode {
    Source,
    Preview,
}

impl FileMode {
    /// Files with a preview on this platform open as Preview, everything else as Source.
    pub(super) fn default_for(path: &Path) -> Self {
        if can_preview(path) {
            Self::Preview
        } else {
            Self::Source
        }
    }
}

/// One editor instance of a file: the Files panel, or a canvas file pane. Each keeps its own
/// mode and draft, so a panel tab and a card of the same file never change each other.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum FileHost {
    Panel,
    Card { pane: String },
}

impl FileHost {
    pub(super) fn slot(&self, path: &str) -> String {
        match self {
            Self::Panel => format!("canvas-file:path:{path}"),
            Self::Card { pane } => format!("canvas-file:{pane}"),
        }
    }
}

/// HTML has its live preview only after the file host has become a browser pane.
pub(super) fn file_host_mode(path: &str, mode: FileMode) -> FileMode {
    if previewable(Path::new(path)) == Some(Previewable::Html) {
        FileMode::Source
    } else {
        mode
    }
}

/// A card viewer gets its pane id, so its dirty reports name the editor they come from.
pub(super) fn viewer_slot(path: &str, host: FileHost) -> (String, Instance) {
    let slot = host.slot(path);
    let path = Path::new(path);
    let pane = match &host {
        FileHost::Panel => None,
        FileHost::Card { pane } => Some(pane.clone()),
    };
    (
        slot,
        Instance {
            name: "files".into(),
            props: json!({"canvas":"viewer","editing":previewable(path) != Some(Previewable::Jsonl),
            "root":path.parent(),"file":path.file_name().map(|name| name.to_string_lossy()),"pane":pane}),
        },
    )
}

pub(super) fn mode_action(path: &str, current: FileMode, pane: Option<&str>) -> BarAction {
    let (mode, icon, label) = match current {
        FileMode::Source => (FileMode::Preview, "icons/eye.svg", "Preview"),
        FileMode::Preview => (FileMode::Source, "icons/code.svg", "Source"),
    };
    let mut args = json!({"path":path,"mode":mode});
    if let Some(pane) = pane {
        args["pane"] = json!(pane);
    }
    BarAction {
        icon: icon.into(),
        label: label.into(),
        command: "file.mode".into(),
        args,
    }
}

#[derive(serde::Deserialize)]
struct ModeArgs {
    path: String,
    mode: FileMode,
    pane: Option<String>,
}

impl AppWindow {
    pub(in crate::window) fn file_mode_command(
        &mut self,
        args: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(ModeArgs { path, mode, pane }) = serde_json::from_value(args.clone()) else {
            return self.fail("file.mode requires a path and a mode of source or preview");
        };
        // A toast, not just an answer: the person clicked a button and must see why nothing changed.
        if let Err(error) = self.set_file_mode(&path, mode, pane.as_deref(), window, cx) {
            self.command_error("file.mode", &error, window, cx);
            return self.fail(error);
        }
        // Leaving a plan's Source editor without Done cancels the agent's waiting editor.
        if mode == FileMode::Preview && pane.is_none()
            && let Some(editor) = self.plan_editors.remove(&path)
        {
            let _ = editor.reply.send(json!({"edit":"cancel"}));
        }
    }

    pub(super) fn html_panel_tab(&self, path: &str) -> Option<canvas::PanelTab> {
        let doc = &self.canvas_state.doc;
        self.canvas_state.panel_tabs().find(|tab| tab.pane().is_some_and(|id| {
            doc.panes.iter().any(|pane| pane.id == *id
                && matches!(&pane.kind, canvas::Kind::Browser { source: Some(source), .. } if source == path))
        })).cloned()
    }

    pub(super) fn set_file_mode(
        &mut self,
        path: &str,
        mode: FileMode,
        pane: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if !Path::new(path).is_absolute() {
            return Err("File path must be absolute".into());
        }
        let kind = previewable(Path::new(path));
        if mode == FileMode::Preview && !can_preview(Path::new(path)) {
            return Err(format!("No preview available for {path}"));
        }
        let file_tab = self.canvas_state.doc.panel.tabs.iter().find(|tab| tab.file().is_some_and(|file| file == path))
            .cloned().unwrap_or_else(|| canvas::PanelTab::doc(path));
        let panel_browser = if pane.is_none() {
            self.html_panel_tab(path)
        } else {
            None
        };
        let doc = &self.canvas_state.doc;
        let target = pane.or(panel_browser
            .as_ref()
            .and_then(canvas::PanelTab::pane)
            .map(String::as_str));
        if let Some(id) = target {
            if !doc.panes.iter().any(|p| p.id == id && (p.file() == Some(path)
                || matches!(&p.kind, canvas::Kind::Browser { source: Some(source), .. } if source == path))) {
                return Err(format!("No file pane {id} for {path}"));
            }
        } else if !doc.panel.tabs.contains(&file_tab) {
            return Err(format!("No file tab for {path}"));
        }
        // A docked HTML preview is the panel's editor, not a card's.
        let host = match target {
            Some(id) if !doc.panel.tabs.contains(&canvas::PanelTab::Pane(id.into())) => FileHost::Card { pane: id.into() },
            _ => FileHost::Panel,
        };
        let drafted = match &host {
            FileHost::Panel => self.canvas_state.dirty.contains_key(path),
            FileHost::Card { pane } => self.canvas_state.card_drafts.contains(pane),
        };
        if mode == FileMode::Preview && drafted {
            return Err("Save or discard your changes before opening Preview".into());
        }

        if kind == Some(Previewable::Html) {
            match mode {
                FileMode::Preview => {
                    let url = browser::browser_target_url(path)?;
                    if let Some(id) = target {
                        let browser = Self::browser_kind(url, Some(path.into()));
                        let pane = self
                            .canvas_state
                            .doc
                            .panes
                            .iter_mut()
                            .find(|p| p.id == id)
                            .unwrap();
                        if pane.file().is_some() {
                            pane.kind = browser;
                        }
                    } else {
                        let point = self.view_center(window);
                        let space = self.canvas_state.active_dock_space().map(str::to_owned);
                        // Allocate a regular browser pane and keep the file's position in the tab strip.
                        let id = self.add_browser_pane(url, point, space, Some(path.into()), cx);
                        let state = &mut self.canvas_state;
                        let tab = canvas::PanelTab::Pane(id);
                        if state.remove_active_panel_file_owner(path) {
                            state.doc.panel.tabs.push(tab.clone());
                        } else if let Some(saved) = state.doc.panel.tabs.iter_mut().find(|tab| **tab == file_tab) {
                            *saved = tab.clone();
                        }
                        if state.file.as_ref() == Some(&file_tab) {
                            state.file = Some(tab);
                        }
                    }
                    self.canvas_changed(cx);
                }
                FileMode::Source => {
                    if let Some(id) = target {
                        if self.canvas_state.browser_tab.as_deref() == Some(id) {
                            self.collapse_browser(window, cx);
                        }
                        let tab = canvas::PanelTab::Pane(id.into());
                        let state = &mut self.canvas_state;
                        if let Some(index) =
                            state.doc.panel.tabs.iter().position(|slot| *slot == tab)
                        {
                            let owner = state.panel_tab_space(&tab);
                            state.add_panel_file_owner(path, owner);
                            if state.doc.panel.tabs.contains(&file_tab) {
                                state.doc.panel.tabs.remove(index);
                            } else {
                                state.doc.panel.tabs[index] = file_tab.clone();
                            }
                            if state.file.as_ref() == Some(&tab) {
                                state.file = Some(file_tab);
                            }
                            self.close_boxed_panes(&[id.into()], cx);
                        } else {
                            let pane = state.doc.panes.iter_mut().find(|p| p.id == id).unwrap();
                            let role = match &pane.kind { canvas::Kind::File { role, .. } => *role, _ => canvas::FileRole::Doc };
                            pane.kind = canvas::Kind::File { path: path.into(), role };
                        }
                        self.canvas_changed(cx);
                    }
                }
            }
        }
        self.canvas_state.modes.insert((host, path.into()), mode);
        self.load_previews(None, window, cx);
        self.sync(window, cx);
        cx.notify();
        Ok(())
    }

    /// The body of an open file, the same in the Files panel and on a canvas file card.
    pub(super) fn file_body(
        &self,
        path: &str,
        host: FileHost,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let panel = host == FileHost::Panel;
        let body = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .overflow_hidden();
        let kind = previewable(Path::new(path));
        if kind.is_none() || self.canvas_state.shown_mode(&host, path) == FileMode::Source {
            return body
                .child(self.render_slot(&host.slot(path), cx))
                .into_any_element();
        }
        let (x, y): (gpui::DefiniteLength, gpui::DefiniteLength) = if panel {
            (px(24.).into(), px(20.).into())
        } else {
            (wpx(canophy::traits::FILE_PAD_X).into(), wpx(12.).into())
        };
        if kind == Some(Previewable::Svg) {
            return body
                .px(x)
                .py(y)
                .child(
                    img(std::path::PathBuf::from(path))
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                )
                .into_any_element();
        }
        let Some((view, _)) = self.canvas_state.previews.get(path) else {
            return body
                .px(x)
                .py(y)
                .text_color(c("muted-foreground"))
                .child("Loading file")
                .into_any_element();
        };
        let is_plan = match &host {
            FileHost::Panel => self.canvas_state.file.as_ref().is_some_and(|tab| matches!(tab,
                canvas::PanelTab::File { path: open, role: canvas::FileRole::Plan, .. } if open == path)),
            FileHost::Card { pane } => self.canvas_state.doc.panes.iter().any(|card| card.id == *pane
                && matches!(&card.kind, canvas::Kind::File { path: open, role: canvas::FileRole::Plan } if open == path)),
        };
        let target = if is_plan {
            crate::comments::Target::Plan(Path::new(path).to_owned())
        } else {
            crate::comments::Target::File(Path::new(path).to_owned())
        };
        let app = cx.weak_entity();
        let copy_app = app.clone();
        let copied = self.canvas_state.copied_code.as_ref().map(|(code, _)| code.clone());
        let path = path.to_owned();
        let folder = Path::new(&path).parent().unwrap_or(Path::new("/")).to_owned();
        let link_path = path.clone();
        let quote_view = view.clone();
        let preview = gpui_base::TextView::new(view)
                .scrollable(true)
                .px(x)
                .py(y)
                .image_source(move |url| match image_ref(url, &folder) {
                    ImageRef::Local(path) => Some(path.into()),
                    // Canopy makes no network requests of its own: a placeholder shows alt and URL.
                    ImageRef::External => None,
                })
                .code_block_actions(move |block, _, _| code_actions(block, &copied, &copy_app))
                .on_link_click(move |url, _, window, cx| {
                    let _ = app.update(cx, |this, cx| {
                        if url.starts_with("https://") || url.starts_with("http://") {
                            this.run(
                                "canvas.pane_new",
                                json!({"kind":"browser","url":url.to_string()}),
                                window,
                                cx,
                            );
                            return;
                        }
                        let target = url.split('#').next().unwrap_or_default();
                        if target.is_empty() {
                            return;
                        }
                        let target = Path::new(&link_path)
                            .parent()
                            .unwrap_or(Path::new("/"))
                            .join(target);
                        if target.exists() {
                            this.run("preview.open", json!({"path":target}), window, cx);
                        } else {
                            this.command_error(
                                "preview.open",
                                &format!("File not found: {}", target.display()),
                                window,
                                cx,
                            );
                        }
                    });
                });
        let theme = gpui_base::Theme::global(cx);
        let style = gpui_base::TextViewStyle::from_theme(&theme)
            .with_code_block(gpui::StyleRefinement::default().rounded(theme.tokens.radius.md));
        let preview = preview.style(if is_plan { style.with_selection(plan_highlight_colors().0) } else { style });
        let selection_target = target.clone();
        let preview = div().size_full().child(preview).on_mouse_up(
            MouseButton::Left,
            cx.listener(move |this, e: &MouseUpEvent, window, cx| {
                this.quote_selection(selection_target.clone(), &quote_view, e.position, window, cx);
            }),
        );
        let key = format!("file-comments:{target:?}");
        let bounds = self.bounds.clone();
        let marker_key = key.clone();
        let marker = canvas(move |b, _, _| { bounds.borrow_mut().insert(marker_key, b); }, |_, _, _, _| {})
            .absolute().top_0().left_0().size_full();
        // A plan is short and reviewed top to bottom, so it gets no outline.
        let outline = (kind == Some(Previewable::Markdown) && !is_plan)
            .then(|| self.file_outline(&path, format!("outline:{}", host.slot(&path)), y, cx)).flatten();
        body.relative().flex().child(div().flex_none().children(outline))
            .child(div().relative().flex_1().min_w_0().h_full().child(preview).child(marker)
                .when_some(self.file_comment_layer(&target, &key, cx), |body, layer| body.child(layer)))
            .into_any_element()
    }

    /// Marks the code block text as copied, showing its check for a moment.
    fn code_copied(&mut self, code: SharedString, cx: &mut Context<Self>) {
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(1500)).await;
            let _ = this.update(cx, |this, cx| {
                this.canvas_state.copied_code = None;
                cx.notify();
            });
        });
        self.canvas_state.copied_code = Some((code, task));
        cx.notify();
    }

    fn file_comment_layer(&self, target: &crate::comments::Target, key: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let set = self.canvas_state.comment_sets.get(target)?;
        if set.comments.is_empty() && !self.canvas_state.comment_drafts.contains_key(target) { return None; }
        let header = self.comment_header(target, cx);
        let cards = self.comment_cards(target, cx);
        let bounds = self.bounds.borrow().get(key).copied();
        let point = self.canvas_state.comment_points.get(target).copied();
        let origin = bounds.map(|bounds| [f32::from(bounds.origin.x), f32::from(bounds.origin.y)]).unwrap_or([0., 0.]);
        let at = point.map(|point| [point[0] - origin[0], point[1] - origin[1]]).unwrap_or([12., 46.]);
        let width = bounds.map_or(316., |bounds| f32::from(bounds.size.width));
        let height = bounds.map_or(140., |bounds| f32::from(bounds.size.height));
        let card_width = (width - 16.).clamp(0., 300.);
        let left = at[0].clamp(8., (width - card_width - 8.).max(8.));
        let top = (at[1] + 8.).clamp(8., (height - 104.).max(8.));
        let active = self.canvas_state.text_comment_editor.as_ref().filter(|(open, _)| open == target).cloned();
        Some(div().absolute().top_0().left_0().size_full()
            .when_some(header, |layer, header| layer.child(div().absolute().top(px(6.)).right(px(8.)).child(header)))
            .when_some(active.zip(cards.into_iter().next()), |layer, ((target, id), card)| {
                layer.child(div().absolute().left(px(left)).top(px(top)).w(px(card_width)).child(card)
                    .debug_selector(|| "file-comment-editor".into())
                    .on_mouse_down_out(cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                        if !this.finish_text_comment(&target, &id, window, cx) {
                            cx.stop_propagation();
                        }
                    })))
            }).into_any_element())
    }

    /// The heading outline in a Markdown preview's left gutter, for documents with two or
    /// more headings. Its active bar follows the section at the top of the view.
    fn file_outline(&self, path: &str, id: String, top: gpui::DefiniteLength, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = &self.canvas_state.previews.get(path)?.0;
        let state = view.read(cx);
        let rendered = state.rendered_text();
        let mut outlines = self.canvas_state.outlines.borrow_mut();
        let cached = outlines.get(path).filter(|(id, revision, _)| *id == view.entity_id() && *revision == rendered.revision());
        let headings = match cached {
            Some((_, _, headings)) => headings.clone(),
            None => {
                let headings: Rc<[_]> = headings(rendered.source())
                    .into_iter()
                    .map(|(level, title, anchor)| gpui_base::OutlineHeading { level, title: title.into(), anchor })
                    .collect();
                outlines.insert(path.to_owned(), (view.entity_id(), rendered.revision(), headings.clone()));
                headings
            }
        };
        if headings.len() < 2 {
            return None;
        }
        let starts: Vec<_> = headings.iter().map(|heading| heading.anchor).collect();
        let active = active_heading(&starts, state.top_source_offset().unwrap_or(0));
        let view = view.clone();
        Some(div().pt(top).pl(px(8.)).child(
            gpui_base::HeadingOutline::new(ElementId::Name(id.into()), headings)
                .active(Some(active))
                .on_select(move |anchor, _, cx| view.update(cx, |view, cx| view.scroll_to_source_offset(anchor, cx))),
        ).into_any_element())
    }
}

/// Where a Markdown image is drawn from, resolved against the document's folder.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum ImageRef {
    Local(PathBuf),
    /// Remote (`https:`), embedded (`data:`), any other scheme, or a file that is not an
    /// image: never loaded.
    External,
}

pub(super) fn image_ref(url: &str, folder: &Path) -> ImageRef {
    let url = url.trim();
    if let Some(rest) = url.strip_prefix("file://") {
        let path = rest.strip_prefix("localhost").unwrap_or(rest);
        return if path.starts_with('/') { image_file(percent_decoded(path).into()) } else { ImageRef::External };
    }
    // A scheme is letters before a colon; one letter is a Windows drive.
    let scheme = url.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1 && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b))
    });
    if scheme || url.starts_with("//") || url.is_empty() {
        return ImageRef::External;
    }
    let path = PathBuf::from(percent_decoded(url.split(['?', '#']).next().unwrap_or_default()));
    image_file(folder.join(path))
}

/// Only image files load: gpui reads the whole file, so `![](/dev/zero)` in an agent's
/// Markdown must not reach it.
fn image_file(path: PathBuf) -> ImageRef {
    const IMAGES: [&str; 11] = ["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "ico", "tif", "tiff", "avif"];
    let ext = path.extension().and_then(|ext| ext.to_str()).map(str::to_ascii_lowercase);
    if ext.is_some_and(|ext| IMAGES.contains(&ext.as_str())) { ImageRef::Local(path) } else { ImageRef::External }
}

/// `%XX` escapes decoded, as Markdown links write spaces (`my%20shot.png`).
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(byte)) => { out.push(byte); i += 3; }
            (byte, _) => { out.push(byte); i += 1; }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A code block's top-right corner: its language and a Copy button, which shows a check
/// while `copied` holds this block's text.
fn code_actions(block: &gpui_base::text::CodeBlock, copied: &Option<SharedString>, app: &WeakEntity<AppWindow>) -> AnyElement {
    let code = block.code();
    let done = copied.as_ref() == Some(&code);
    let app = app.clone();
    div().flex().items_center().gap(px(6.)).pl(px(6.))
        .text_size(px(12.)).text_color(c("muted-foreground"))
        .children(block.lang().filter(|lang| !lang.is_empty()))
        .child(div().id("copy").p(px(4.)).rounded(px(ui::RADIUS_SM)).cursor_pointer()
            .hover(|d| d.bg(c("hover")))
            .tooltip(strip_tooltip("Copy".into(), None))
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(code.to_string()));
                let code = code.clone();
                let _ = app.update(cx, |this, cx| this.code_copied(code, cx));
            })
            .child(svg().path(if done { "icons/check.svg" } else { "icons/copy.svg" }).size(px(14.))
                .text_color(if done { c("accent") } else { c("muted-foreground") })))
        .into_any_element()
}

/// The ATX headings of Markdown `text` outside fenced code: level, title, and the byte
/// offset where the heading's line starts.
fn headings(text: &str) -> Vec<(u8, String, usize)> {
    let mut result = Vec::new();
    let mut fence = None;
    let mut start = 0;
    for raw in text.split_inclusive('\n') {
        let offset = start;
        start += raw.len();
        let line = raw.trim_end_matches(['\r', '\n']);
        let trimmed = line.trim_start_matches(' ');
        if line.len() - trimmed.len() <= 3
            && let Some(marker @ (b'`' | b'~')) = trimmed.bytes().next()
        {
            let count = trimmed.bytes().take_while(|&b| b == marker).count();
            if let Some((open, width)) = fence {
                if open == marker && count >= width && trimmed[count..].trim().is_empty() {
                    fence = None;
                }
            } else if count >= 3 && (marker != b'`' || !trimmed[count..].contains('`')) {
                fence = Some((marker, count));
            }
        }
        if fence.is_some() {
            continue;
        }
        let level = line.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&level)
            && let Some(title) = line[level..].strip_prefix(' ')
        {
            // A closing sequence (`## Title ##`) is not part of the title; `## C#` keeps its hash.
            let title = title.trim();
            let title = match title.trim_end_matches('#') {
                rest if rest.is_empty() || rest.ends_with(' ') => rest.trim_end(),
                _ => title,
            };
            result.push((level as u8, title.to_owned(), offset));
        }
    }
    result
}

/// The heading whose section is at the top of the view: the last one starting at or before
/// the top block's source offset, or the first while the view is above every heading.
fn active_heading(starts: &[usize], top: usize) -> usize {
    starts.iter().rposition(|&start| start <= top).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::{FileMode, ImageRef, Path, Previewable, active_heading, browser, headings, image_ref, previewable};

    #[test]
    fn extensions_and_default_modes() {
        for (ext, expected) in [
            ("md", Previewable::Markdown),
            ("markdown", Previewable::Markdown),
            ("mdx", Previewable::Markdown),
            ("jsonl", Previewable::Jsonl),
            ("svg", Previewable::Svg),
        ] {
            for ext in [ext.to_owned(), ext.to_ascii_uppercase()] {
                let path = Path::new("doc").with_extension(ext);
                assert_eq!(previewable(&path), Some(expected));
                assert_eq!(FileMode::default_for(&path), FileMode::Preview);
            }
        }
        for ext in ["html", "HTML", "htm", "HTM"] {
            let path = Path::new("doc").with_extension(ext);
            assert_eq!(previewable(&path), Some(Previewable::Html));
            assert_eq!(FileMode::default_for(&path), if browser::LOCAL_FILES_SUPPORTED { FileMode::Preview } else { FileMode::Source });
        }
        for path in [Path::new("doc"), Path::new("doc.txt")] {
            assert_eq!(previewable(path), None);
            assert_eq!(FileMode::default_for(path), FileMode::Source);
        }
    }

    #[test]
    fn outline_skips_fences_and_hashtags() {
        let text = "# Top\n#hashtag\n````md\n# Hidden\n```\n# Still hidden\n````\n~~~\n# Hidden\n~~~\n###### Final";
        assert_eq!(
            headings(text),
            vec![(1, "Top".into(), 0), (6, "Final".into(), 72)]
        );
        assert_eq!(headings("intro\r\n## Usage ##\r\n### C#"), vec![(2, "Usage".into(), 7), (3, "C#".into(), 20)]);
    }

    #[test]
    fn active_heading_is_the_section_at_the_top() {
        let starts = [10, 40, 90];
        assert_eq!(active_heading(&starts, 0), 0, "above every heading the first is active");
        assert_eq!(active_heading(&starts, 10), 0);
        assert_eq!(active_heading(&starts, 60), 1, "a paragraph inside a section");
        assert_eq!(active_heading(&starts, 500), 2);
    }

    #[test]
    fn images_resolve_against_the_document_folder() {
        let folder = Path::new("/docs/guide");
        let local = |path: &str| ImageRef::Local(path.into());
        assert_eq!(image_ref("shot.png", folder), local("/docs/guide/shot.png"));
        assert_eq!(image_ref("./img/a.png", folder), local("/docs/guide/./img/a.png"));
        assert_eq!(image_ref("../a.png", folder), local("/docs/guide/../a.png"));
        assert_eq!(image_ref("my%20shot.png?raw=1#x", folder), local("/docs/guide/my shot.png"));
        assert_eq!(image_ref("/abs/a.png", folder), local("/abs/a.png"));
        assert_eq!(image_ref("file:///abs/a%20b.png", folder), local("/abs/a b.png"));
        assert_eq!(image_ref("file://localhost/abs/a.png", folder), local("/abs/a.png"));
        assert_eq!(image_ref("/dev/zero", folder), ImageRef::External, "only image files load");
        assert_eq!(image_ref("notes.md", folder), ImageRef::External);
        assert_eq!(image_ref("A.PNG", folder), local("/docs/guide/A.PNG"));
        for external in ["https://x.dev/a.png", "HTTP://x.dev/a.png", "//cdn/a.png", "data:image/png;base64,AA", "file://host/a.png", ""] {
            assert_eq!(image_ref(external, folder), ImageRef::External, "{external}");
        }
    }
}
