//! The visual pane: a native pane for what agents draw (src/visual.rs). SVG and images draw like
//! an image pane, with region comments that name the SVG elements marked. An HTML visual shows a
//! still on the canvas and goes live when entered (double-click): in its pane where the platform
//! embeds a web view (macOS), annotated like a browser page, else in the system browser, with the
//! still made by an installed browser and commented like an image. A new file never replaces the last good render until it draws. Comments belong to the
//! visual, not one version. docs/site/content/visuals.md explains it.
use super::*;
use crate::menu::Item;
use crate::visual::{Format, Version, Visual};

/// How a visual's newest file is getting on its way to the screen.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::window) enum Redraw {
    /// Being decoded or rendered; the last good render stays meanwhile.
    Pending,
    /// The newest file did not draw: the last good render stays, with this reason.
    Kept(String),
}

/// The comment target of a visual pane showing `path`.
pub(super) fn target(path: &str) -> Option<crate::comments::Target> {
    Visual::parse(Path::new(path)).map(|v| crate::comments::Target::Visual(v.dir()))
}

/// Whether `pane` shows a version of the visual in `dir`.
pub(super) fn shows(pane: &canvas::Pane, dir: &Path) -> bool {
    matches!(&pane.kind, canvas::Kind::Visual { path, .. } if Path::new(path).parent() == Some(dir))
}

/// The pane kind for a visual file. An HTML visual gets a page where the platform embeds a web
/// view (none on Linux: `browser_target_url` refuses): it draws the still, and goes live there.
pub(super) fn kind(path: &str) -> canvas::Kind {
    let page = (Format::of(Path::new(path)) == Some(Format::Html))
        .then(|| browser::browser_target_url(path).ok()).flatten()
        .map(|url| canvas::Tab { id: "t1".into(), url, title: String::new() });
    canvas::Kind::Visual { path: path.to_owned(), page }
}

/// A drawing's natural size, so its pane opens at it (pages use the browser size).
pub(super) fn natural(path: &Path) -> Option<canophy::Natural> {
    let (w, h) = match Format::of(path)? {
        Format::Svg => crate::visual::svg_size(&std::fs::read(path).ok()?).ok()?,
        Format::Raster => image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_dimensions().ok()?,
        Format::Html => return None,
    };
    Some(canophy::Natural { content: canophy::WorldSize::new(w as f32, h as f32), chrome: canophy::WorldSize::default() })
}

/// The Versions rows for a visual pane: Latest, the newest versions, and Restore for an older one.
fn version_items(id: &str, visual: &Visual) -> Vec<Item> {
    let now = std::time::SystemTime::now();
    let mut items = vec![
        Item::heading("Versions"),
        Item::new("Latest", "canvas.visual_show", json!({"pane": id, "version": "latest"})).checked(visual.at == Version::Working),
    ];
    let snapshots = crate::visual::snapshots(&visual.dir()).unwrap_or_default();
    // shortcut: the menu lists the 12 newest; older ones are reached with canopy visual ls, add paging if people keep more.
    for s in snapshots.iter().rev().take(12) {
        let label = format!("v{} · {}", s.n, crate::visual::ago(s.at, now));
        items.push(Item::new(label, "canvas.visual_show", json!({"pane": id, "version": s.n})).checked(visual.at == Version::Snapshot(s.n)));
    }
    if let Version::Snapshot(n) = visual.at {
        items.push(Item::new(format!("Restore v{n}"), "canvas.visual_restore", json!({"pane": id})));
    }
    items
}

/// Where an installed browser can draw a page without a window: Chromium-family browsers, then
/// Firefox, found on PATH. Nothing is shipped or downloaded.
#[cfg(not(target_os = "macos"))]
fn headless_browser() -> Option<(std::path::PathBuf, bool)> {
    const CHROMIUM: &[&str] = &["chromium", "chromium-browser", "google-chrome", "google-chrome-stable", "brave-browser", "microsoft-edge"];
    let path = std::env::var_os("PATH")?;
    let find = |name: &str| std::env::split_paths(&path).map(|dir| dir.join(name)).find(|p| p.is_file());
    CHROMIUM.iter().find_map(|name| find(name).map(|p| (p, true))).or_else(|| find("firefox").map(|p| (p, false)))
}

/// Draws an HTML visual to a PNG with an installed browser, network blocked: Chromium resolves
/// no host, Firefox gets a throwaway profile whose proxy goes nowhere.
#[cfg(not(target_os = "macos"))]
fn headless_still(page: &Path) -> Result<image::RgbaImage, String> {
    let (browser, chromium) = headless_browser().ok_or("no Chromium, Chrome or Firefox is installed to draw HTML visuals")?;
    let scratch = std::env::temp_dir().join(format!("canopy-visual-still-{}-{:x}", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
    std::fs::create_dir_all(&scratch).map_err(|e| e.to_string())?;
    let out = scratch.join("still.png");
    let url = format!("file://{}", page.display());
    let size = format!("{},{}", browser::SIZE[0] as u32, browser::SIZE[1] as u32);
    let mut command = crate::spawn::command(&browser);
    if chromium {
        command.args(["--headless=new", "--hide-scrollbars", "--disable-gpu", "--no-first-run", "--host-resolver-rules=MAP * ~NOTFOUND"])
            .arg(format!("--user-data-dir={}", scratch.join("profile").display()))
            .arg(format!("--window-size={size}")).arg(format!("--screenshot={}", out.display())).arg(&url);
    } else {
        let profile = scratch.join("profile");
        std::fs::create_dir_all(&profile).map_err(|e| e.to_string())?;
        std::fs::write(profile.join("user.js"), "user_pref(\"network.proxy.type\", 1);\nuser_pref(\"network.proxy.http\", \"127.0.0.1\");\nuser_pref(\"network.proxy.http_port\", 9);\nuser_pref(\"network.proxy.ssl\", \"127.0.0.1\");\nuser_pref(\"network.proxy.ssl_port\", 9);\n").map_err(|e| e.to_string())?;
        command.args(["--headless", "--no-remote", "--profile"]).arg(&profile)
            .arg("--window-size").arg(&size).arg("--screenshot").arg(&out).arg(&url);
    }
    // The page's scripts are the agent's: one that never settles must not hold a browser open.
    let status = crate::mods::run_command(command, &browser.to_string_lossy(), std::time::Duration::from_secs(30));
    let still = status.and_then(|(code, ..)| if code == 0 { image::open(&out).map(|i| i.to_rgba8()).map_err(|e| e.to_string()) } else { Err(format!("{} could not draw the page", browser.display())) });
    let _ = std::fs::remove_dir_all(&scratch);
    still
}

impl AppWindow {
    /// The version label (`latest`, `v3`) the pane commenting on `target` shows, for visuals.
    pub(super) fn shown_visual_version(&self, target: &crate::comments::Target) -> Option<String> {
        let crate::comments::Target::Visual(dir) = target else { return None };
        let pane = self.canvas_state.doc.panes.iter().find(|p| shows(p, dir))?;
        Some(Visual::parse(Path::new(pane.path()?))?.at.label())
    }

    /// A visual pane: its name and version in the header, the drawing below.
    pub(super) fn visual_card(&self, card: &canvas::Pane, path: &str, camera: canophy::Camera, cx: &mut Context<Self>) -> AnyElement {
        let visual = Visual::parse(Path::new(path));
        let title = visual.as_ref().map_or_else(|| file_name(path), |v| v.name.as_str().to_owned());
        let detail = visual.as_ref().map_or_else(String::new, |v| v.at.label());
        let body = self.visual_body(card, path, canophy::layout(camera, card), cx);
        self.pane_card(card, "icons/layers.svg".into(), title, detail, None, body, camera, cx)
    }

    /// The drawing: natively for SVG and images, a still or the live page for HTML. Also used by
    /// a docked visual.
    pub(super) fn visual_body(&self, card: &canvas::Pane, path: &str, layout: canophy::Layout, cx: &mut Context<Self>) -> AnyElement {
        let Some(target) = target(path) else { return div().p_3().child("Not a visual").into_any_element() };
        let body = match Format::of(Path::new(path)) {
            Some(Format::Svg | Format::Raster) => self.image_body(card, path, target, cx),
            Some(Format::Html) => self.page_body(card, path, layout, cx),
            None => div().p_3().child("Not a visual").into_any_element(),
        };
        let note = self.canvas_state.visual_redraw.get(path).map(|redraw| {
            let (icon, text) = match redraw {
                Redraw::Pending => ("icons/rotate-cw.svg", "Redrawing".to_owned()),
                Redraw::Kept(why) => ("icons/layers.svg", format!("Kept the last good version: {why}")),
            };
            div().absolute().bottom(px(8.)).left(px(8.)).max_w(px(360.)).flex().items_center().gap(px(6.))
                .px(px(8.)).py(px(4.)).rounded(px(ui::RADIUS_SM)).bg(c("popover")).border_1().border_color(c("border"))
                .text_size(px(12.)).text_color(c("muted-foreground"))
                .child(svg().path(icon).size(px(12.)).flex_none().text_color(c("muted-foreground")))
                .child(div().truncate().child(text))
        });
        div().size_full().relative().child(body).children(note).into_any_element()
    }

    /// An HTML visual: live in its pane while entered or annotated, else its last still.
    /// Double-click goes live. Without a page of its own, the still takes comments like an image.
    fn page_body(&self, card: &canvas::Pane, path: &str, layout: canophy::Layout, cx: &mut Context<Self>) -> AnyElement {
        let annotating = self.canvas_state.annotation_starts.contains_key(&card.id)
            || self.canvas_state.annotations.get(&card.id).is_some_and(|a| a.annotating());
        if card.page().is_some() && (annotating || self.canvas_state.entered() == Some(card.id.as_str())) {
            return self.browser_body(card, layout, cx);
        }
        let still = match card.page() {
            Some(_) => self.page_still(&card.id),
            None => self.canvas_state.visual_stills.get(path).cloned(),
        };
        let id = card.id.clone();
        if card.page().is_none() && still.is_some() && let Some(target) = target(path) {
            return div().size_full().child(self.image_body(card, path, target, cx))
                .capture_any_mouse_down(cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    if e.button == MouseButton::Left && e.click_count == 2 { this.run("canvas.visual_live", json!({"pane": id}), window, cx); }
                }))
                .into_any_element();
        }
        // The page's own background shows until its still lands: no white flash in dark mode.
        let body = div().id(SharedString::from(format!("visual-{id}"))).size_full().bg(c("surface")).flex().items_center().justify_center()
            .child(match still {
                Some(shot) => img(ImageSource::Render(shot)).size_full().object_fit(gpui::ObjectFit::Contain).into_any_element(),
                None => div().text_color(c("muted-foreground")).child("Drawing…").into_any_element(),
            })
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                if e.click_count == 2 { this.run("canvas.visual_live", json!({"pane": id}), window, cx); }
            }))
            .into_any_element();
        // Comments kept from an annotation stay on the still.
        self.annotate_body(card, body, layout.body_size(), cx)
    }

    /// Shows the picture an installed browser drew of the HTML visual at `path`. Its size is what
    /// region comments are measured in.
    #[cfg(any(not(target_os = "macos"), test))]
    pub(in crate::window) fn still_landed(&mut self, path: String, still: std::sync::Arc<gpui::RenderImage>) {
        let size = still.size(0);
        self.canvas_state.image_sizes.insert(path.clone(), (size.width.into(), size.height.into()));
        self.canvas_state.visual_redraw.remove(&path);
        self.canvas_state.visual_stills.insert(path, still);
    }

    /// Entering an HTML visual: live in its pane, or in the system browser.
    pub(super) fn go_live(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pane) = self.canvas_state.doc.panes.iter().find(|p| p.id == id) else { return };
        if pane.page().is_some() && self.person.visuals_open_live == settings::OpenLive::Pane {
            if let Err(error) = self.wake_browser_result(id, window, cx) {
                self.toast(Toast { title: "Visual not opened live".into(), body: Some(error), level: Level::Error, action: None }, window, cx);
            }
        } else if let Some(path) = pane.path() {
            crate::links::open(&crate::links::Target::File(path.into()));
        }
    }

    /// Makes sure every HTML visual has a still: a hidden page loads (macOS), or an installed
    /// browser draws one (elsewhere). Runs when panes change and when a visual's file changes.
    pub(super) fn sync_visual_stills(&mut self, #[cfg_attr(target_os = "macos", allow(unused_variables))] changed: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let pages: Vec<(String, String, bool)> = self.canvas_state.doc.panes.iter().filter_map(|pane| match &pane.kind {
            canvas::Kind::Visual { path, page } if Format::of(Path::new(path)) == Some(Format::Html) => Some((pane.id.clone(), path.clone(), page.is_some())),
            _ => None,
        }).collect();
        self.canvas_state.visual_stills.retain(|path, _| pages.iter().any(|(_, p, _)| p == path));
        for (id, path, embedded) in pages {
            if embedded {
                // A page with a view reloads with its file (the watcher) and says when it drew
                // (Event::Drew); one without loads hidden now, and page_ready takes its still.
                if !self.page_has_view(&id) && let Err(error) = self.ensure_view(&id, window, cx) {
                    self.canvas_state.visual_redraw.insert(path, Redraw::Kept(error));
                }
                continue;
            }
            #[cfg(target_os = "macos")]
            continue;
            #[cfg(not(target_os = "macos"))]
            {
                let fresh = changed == Some(path.as_str());
                if !fresh && self.canvas_state.visual_stills.contains_key(&path) { continue; }
                // Pending or failed: only a changed file tries again, not every canvas sync.
                if !fresh && self.canvas_state.visual_redraw.contains_key(&path) { continue; }
                self.canvas_state.visual_redraw.insert(path.clone(), Redraw::Pending);
                cx.spawn_in(window, async move |this, cx| {
                    let file = path.clone();
                    let written = |path: &str| std::fs::metadata(path).and_then(|m| m.modified()).ok();
                    let drawn = written(&path);
                    let still = cx.background_executor().spawn(async move { headless_still(Path::new(&file)) }).await;
                    // The file changed while this drew: the render that change started has the answer.
                    if written(&path) != drawn { return; }
                    let _ = this.update(cx, |this, cx| {
                        match still {
                            Ok(rgba) => this.still_landed(path, browser::render_image(rgba)),
                            Err(why) => { this.canvas_state.visual_redraw.insert(path, Redraw::Kept(why)); }
                        }
                        cx.notify();
                    });
                }).detach();
            }
        }
    }

    /// Shows version `at` of the visual in pane `id`, keeping the pane where it is.
    fn show_visual_version(&mut self, id: &str, at: Version, window: &mut Window, cx: &mut Context<Self>) -> Result<String, String> {
        let pane = self.canvas_state.doc.panes.iter_mut().find(|p| p.id == id).ok_or_else(|| format!("no pane {id}"))?;
        let visual = pane.path().and_then(|p| Visual::parse(Path::new(p))).ok_or_else(|| format!("pane {id} does not show a visual"))?;
        let file = visual.file(at).ok_or_else(|| format!("{} has no {}", visual.name.as_str(), at.label()))?;
        crate::visual::check(&file)?;
        pane.kind = kind(&file.to_string_lossy());
        let url = pane.url().map(str::to_owned);
        self.load_previews(None, window, cx);
        // The page keeps its key across versions: point it at the version shown.
        if let Some(url) = url { self.load_browser(id, &url, false, window, cx)?; }
        self.canvas_changed(cx);
        cx.notify();
        Ok(at.label())
    }

    /// `canvas.visual_*` on a visual pane (`pane`, else the selected one), and `canvas.visual_seen`
    /// from the agent hook.
    pub(in crate::window) fn visual_command(&mut self, name: &str, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        if name == "canvas.visual_seen" { return self.visual_seen_command(a, window, cx); }
        let id = a["pane"].as_str().map(str::to_owned)
            .or_else(|| (self.canvas_state.selected.len() == 1).then(|| self.canvas_state.selected[0].clone()));
        let Some((id, visual)) = id.and_then(|id| {
            let pane = self.canvas_state.doc.panes.iter().find(|p| p.id == id)?;
            let canvas::Kind::Visual { path, .. } = &pane.kind else { return None };
            Some((id, Visual::parse(Path::new(path))?))
        }) else { return self.fail("select a visual pane first") };
        let result = match name {
            "canvas.visual_versions" => {
                let items = version_items(&id, &visual);
                self.open_menu(MenuTab::CanvasPane, json!({"pane": id, "items": items}), Some(window.mouse_position()), window, cx);
                Ok(json!({"pane": id}))
            }
            "canvas.visual_show" => {
                let at = match &a["version"] {
                    Value::String(s) => Version::parse_label(s),
                    Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0).map(Version::Snapshot),
                    _ => None,
                };
                match at {
                    Some(at) => self.show_visual_version(&id, at, window, cx).map(|v| json!({"pane": id, "version": v})),
                    None => Err("version must be \"latest\", \"v3\" or a version number".into()),
                }
            }
            "canvas.visual_restore" => match visual.at {
                Version::Snapshot(n) => crate::visual::restore(&visual.dir(), n, self.person.visuals_keep)
                    .map_err(|e| format!("cannot restore v{n}: {e}"))
                    .and_then(|saved| self.show_visual_version(&id, Version::Working, window, cx).map(|_| json!({"pane": id, "restored": n, "saved": saved}))),
                Version::Working => Err("choose an older version to restore first".into()),
            },
            "canvas.visual_open_outside" => match visual.file(visual.at) {
                Some(file) => { crate::links::open(&crate::links::Target::File(file.clone())); Ok(json!({"pane": id, "path": file})) }
                None => Err(format!("{} has no {}", visual.name.as_str(), visual.at.label())),
            },
            _ => Err(format!("unknown visual command {name}")),
        };
        match result {
            Ok(reply) => self.answer(Ok(reply)),
            Err(e) => self.command_error("Visual", &e, window, cx),
        }
    }

    /// `canvas.visual_seen {cwd, terminal?}`: an agent in `terminal` just used a tool in `cwd`.
    fn visual_seen_command(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let Some(cwd) = a["cwd"].as_str().map(std::path::PathBuf::from).filter(|p| p.is_absolute()) else {
            return self.fail("canvas.visual_seen needs an absolute cwd");
        };
        let terminal = a["terminal"].as_str().filter(|t| !t.is_empty()).map(str::to_owned);
        self.visuals_changed(vec![(cwd, terminal)], window, cx);
        self.answer(Ok(json!({})));
    }

    /// Opens what agents drew since last seen: each changed visual under these folders gets a pane
    /// wired to the agent's terminal (or keeps the one it has, switched to a new format), records
    /// which session drew it, and a toast when it lands out of sight. Called by the agent hook
    /// after each tool use and, for harnesses without hooks, when an agent's turn ends.
    /// A restored version is no new drawing: a pane showing it follows, and nothing else changes.
    pub(in crate::window) fn visuals_changed(&mut self, folders: Vec<(std::path::PathBuf, Option<String>)>, window: &mut Window, cx: &mut Context<Self>) {
        let since = self.canvas_state.visuals_since;
        for (cwd, terminal) in folders {
            for dir in crate::visual::changed_since(&cwd, since) {
                let Some(working) = crate::visual::working(&dir) else { continue };
                let modified = working.metadata().and_then(|m| m.modified()).unwrap_or(since);
                if self.canvas_state.visual_seen.get(&dir).is_some_and(|seen| *seen >= modified) { continue; }
                self.canvas_state.visual_seen.insert(dir.clone(), modified);
                let restored = crate::visual::is_restore(&dir, modified);
                let terminal = terminal.as_deref().filter(|_| !restored);
                if self.person.visuals_gitignore && let Some(root) = dir.parent() && !root.join(".gitignore").exists() {
                    let _ = crate::persist::write_atomic(&root.join(".gitignore"), b"*\n");
                }
                let agent = terminal.and_then(|t| self.canvas_state.doc.panes.iter().find(|p| p.id == t))
                    .and_then(|p| match &p.kind { canvas::Kind::Terminal { agent, .. } => agent.clone(), _ => None });
                if let Some(agent) = &agent && let Err(e) = crate::visual::set_drawn_by(&dir, agent) {
                    self.toast(Toast { title: "Could not record which agent drew a visual".into(), body: Some(e.to_string()), level: Level::Warning, action: None }, window, cx);
                }
                let shown = self.canvas_state.doc.panes.iter().find(|p| shows(p, &dir)).map(|p| (p.id.clone(), p.path().map(str::to_owned)));
                // The agent drawing it is wired to it, so `canopy wire` lists its drawing boards
                // (a resumed session included, the first time it redraws).
                if let (Some(t), Some((id, _))) = (terminal, &shown) && self.canvas_state.doc.connect(t, id) { self.canvas_changed(cx); }
                let working_path = working.to_string_lossy().into_owned();
                match shown {
                    // The agent switched format (index.svg to index.html): follow it when showing latest.
                    Some((id, Some(path))) if path != working_path && Visual::parse(Path::new(&path)).is_some_and(|v| v.at == Version::Working) => {
                        if let Err(e) = self.show_visual_version(&id, Version::Working, window, cx) {
                            self.toast(Toast { title: "Visual not redrawn".into(), body: Some(e), level: Level::Error,
                                action: Some(("pane.focus".into(), json!({"pane": id}))) }, window, cx);
                        }
                    }
                    Some(_) => {}
                    None if restored => {}
                    None => match self.pane_new(&json!({"kind": "file", "path": working_path, "wire": terminal}), false, window, cx) {
                        Ok(reply) => if let Some(id) = reply["pane"].as_str() { self.toast_out_of_view(id, window, cx); },
                        Err(e) => self.toast(Toast { title: "Visual not opened".into(), body: Some(e), level: Level::Error,
                            action: Some(("file.reveal".into(), json!({"path": working}))) }, window, cx),
                    },
                }
            }
        }
    }

    /// Starts the agent session that drew the visual in `dir` again, in a new terminal beside the
    /// project, with `text` (the comments) as its first prompt: the harness's own resume
    /// command from programs.json, so no paste races a starting agent.
    pub(super) fn resume_visual_agent(&mut self, dir: &Path, agent: &canvas::SavedAgent, text: String, pane: Option<&str>, done: impl FnOnce(&mut Self, bool, &mut Window, &mut Context<Self>) + 'static, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let name = crate::programs::saved_program(&agent.program)["name"].as_str().unwrap_or(&agent.program.0).to_owned();
        let mut argv = crate::programs::resume_argv(&agent.program, agent.session.as_ref())
            .filter(|_| agent.session.is_some())
            .ok_or_else(|| format!("{name} cannot resume the session that drew this: choose a running agent"))?;
        let exe = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| "canopy".into());
        let env = crate::programs::session_launch(&mut argv, &exe);
        let mut argv = crate::programs::env_argv(argv, env);
        argv.push(text);
        // The project: the folder holding .canopy/visuals.
        let project = dir.ancestors().nth(3).unwrap_or(dir).to_string_lossy().into_owned();
        let mut args = vec!["run".to_owned(), "--bg".into(), "--no-parent".into(), "--cwd".into(), project];
        if let Some(space) = pane.and_then(|id| self.canvas_state.doc.panes.iter().find(|p| p.id == id)).and_then(|p| p.space.as_ref()) {
            args.extend(["--label".into(), format!("herdr.space={space}")]);
        }
        args.push("--".into());
        args.extend(argv);
        let jump = pane.map(|id| ("pane.focus".to_owned(), json!({"pane": id})));
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_executor().spawn(async move {
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                match crate::wire::hc(&refs, Duration::from_secs(30)) {
                    Ok((0, ..)) => Ok(()),
                    Ok((_, _, error)) | Err(error) => Err(error),
                }
            }).await;
            let resumed = result.is_ok();
            let toast = match result {
                Ok(()) => Toast { title: format!("Resumed {name} with your comments"), body: None, level: Level::Info, action: jump },
                Err(error) => Toast { title: format!("Could not resume {name}"), body: Some(error), level: Level::Error, action: jump },
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.toast(toast, window, cx);
                done(this, resumed, window, cx);
            });
        }).detach();
        Ok(())
    }

    /// Toasts each new version of a visual whose pane is not on screen (`[visuals] new_version_toast`).
    pub(in crate::window) fn toast_new_versions(&mut self, taken: &[(std::path::PathBuf, u32)], window: &mut Window, cx: &mut Context<Self>) {
        if self.person.visuals_new_version_toast == settings::VersionToast::Off { return; }
        for (dir, n) in taken {
            let pane = self.canvas_state.doc.panes.iter().find(|p| shows(p, dir));
            let on_screen = pane.is_some_and(|p| {
                let doc = &self.canvas_state.doc;
                p.pinned.is_some() || doc.docked(&p.id)
                    || doc.shown(p) && canophy::visible(doc.camera, p.rect, self.canvas_state.viewport.size)
            });
            if on_screen && self.person.visuals_new_version_toast == settings::VersionToast::Away { continue; }
            let name = dir.file_name().unwrap_or_default().to_string_lossy();
            let action = match pane {
                Some(p) => ("pane.focus".to_owned(), json!({"pane": p.id})),
                None => ("file.reveal".to_owned(), json!({"path": dir})),
            };
            self.toast(Toast { title: format!("{name}: v{n} drawn"), body: None, level: Level::Info, action: Some(action) }, window, cx);
        }
    }
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned()
}
