//! Which drawing the canvas shows (src/drawing.rs), and the commands that make, choose, rename and
//! remove one. art.rs paints it.
use super::art::{self, Art};
use super::*;
use crate::drawing::{self, Choice, Name, Undo};

/// The drawing on screen: loaded when it is first shown, freed when another takes its place.
pub(super) struct Shown {
    name: Name,
    /// `None`: it could not be read, which was said once.
    art: Option<Entity<Art>>,
    _repaint: Option<Subscription>,
}

/// What `canvas.draw` was asked to show.
enum Wanted { New(Value), Saved(Name), Plain, Default }

impl AppWindow {
    fn chosen(&self) -> Option<&Choice> {
        let doc = &self.canvas_state.doc;
        let room = doc.room.as_ref()?;
        doc.spaces.iter().find(|s| &s.space == room)?.drawing.as_ref()
    }

    /// The drawing of the space in front, else everyone's.
    fn drawing_here(&self) -> Option<&Name> {
        match self.chosen() {
            Some(Choice::Plain) => None,
            Some(Choice::Named(name)) => Some(name),
            None => self.person.canvas_drawing.as_ref(),
        }
    }

    /// Loads what the canvas should show, once, before it is drawn.
    pub(in crate::window) fn sync_drawing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let want = self.drawing_here();
        if want == self.canvas_state.drawing.as_ref().map(|s| &s.name) { return; }
        let Some(name) = want.cloned() else { self.canvas_state.drawing = None; return };
        let art = load(&name).map_err(|e| self.drawing_failed(&name, e, window, cx)).ok();
        self.show_drawing(name, art, window, cx);
    }

    fn show_drawing(&mut self, name: Name, drawing: Option<drawing::Drawing>, window: &Window, cx: &mut Context<Self>) {
        // A picture never needs more pixels than the screen this window is on.
        let screen = window.display(cx).map_or(window.viewport_size(), |d| d.bounds().size);
        let pixels = f32::from(screen.width) * f32::from(screen.height) * window.scale_factor().powi(2);
        let art = drawing.map(|d| cx.new(|cx| Art::new(d, pixels, cx)));
        let repaint = art.as_ref().map(|art| cx.observe(art, |_, _, cx| cx.notify()));
        self.canvas_state.drawing = Some(Shown { name, art, _repaint: repaint });
    }

    fn drawing_failed(&mut self, name: &Name, problem: String, window: &mut Window, cx: &mut Context<Self>) {
        let path = name.path();
        let action = (!name.shipped() && path.is_file()).then(|| ("canvas.pane_new".to_owned(), json!({"kind": "file", "path": path})));
        // Rendering asks for this too, and a toast is another view.
        cx.defer_in(window, move |this, window, cx| this.toast(Toast { title: "The drawing was not applied".into(), body: Some(problem), level: Level::Error, action }, window, cx));
    }

    /// A file in drawings/ changed: the one on screen is read again, and a broken save keeps it.
    pub(in crate::window) fn drawings_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(name) = self.canvas_state.drawing.as_ref().map(|s| s.name.clone()) {
            match load(&name) {
                Ok(drawing) => self.show_drawing(name, Some(drawing), window, cx),
                Err(e) => self.drawing_failed(&name, e, window, cx),
            }
        }
        self.drawings_told(window, cx);
        cx.notify();
    }

    /// The gallery reads the list again.
    fn drawings_told(&mut self, window: &Window, cx: &mut Context<Self>) {
        if mods::publish_window(self.window_json(window)) { self.refresh_snapshot_mods(cx); }
        mods::send_command("frame-settings", "config");
    }

    fn drawing_data<'a>(&'a self, cx: &'a App) -> Option<&'a drawing::Drawing> { Some(self.canvas_state.drawing.as_ref()?.art.as_ref()?.read(cx).drawing()) }

    /// The canvas's color, when a drawing or `canvas.color` sets one.
    pub(in crate::window) fn canvas_color(&self, cx: &App) -> Option<String> {
        self.drawing_data(cx).and_then(|d| Some(d.color.as_ref()?.as_str().to_owned())).or_else(|| self.person.canvas_color.clone())
    }

    /// The color of a wire that has none of its own.
    pub(super) fn wire_color(&self, cx: &App) -> Hsla {
        c(self.drawing_data(cx).and_then(|d| Some(d.wires.as_ref()?.as_str())).unwrap_or("muted-foreground"))
    }

    /// What lies between the canvas's color and its panes.
    pub(super) fn backdrop(&self, camera: canophy::Camera, cx: &App) -> Option<AnyElement> {
        if let Some(art) = self.canvas_state.drawing.as_ref().and_then(|s| s.art.clone()) {
            let moves = self.person.canvas_drawing_moves.then(|| self.canvas_state.doc.room.clone().unwrap_or_default());
            return Some(art::layer(art, camera, moves, self.person.canvas_drawing_opacity).into_any_element());
        }
        self.person.canvas_dots.then(|| dots::layer(camera, Tokens::of(cx).foreground).into_any_element())
    }

    /// For `window()`: the space in front and what it shows.
    pub(in crate::window) fn drawing_json(&self) -> Value {
        let space = self.canvas_state.doc.room.as_deref().and_then(|id| self.model.space(id));
        json!({"space": space.map(|s| json!({"id": s.id, "name": self.model.space_name(s, &home()), "drawing": self.chosen().map_or("default", said)}))})
    }

    pub(in crate::window) fn drawing_command(&mut self, name: &str, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let named = |key: &str| Name::try_from(Self::owned(a, key).unwrap_or_default());
        let result = match name {
            "canvas.draw" => self.draw(a, window, cx).map(|undo| {
                let shown = self.drawing_here().map(Name::as_str);
                json!({"drawing": undo.shows, "path": undo.file.as_ref().map(|(name, ..)| name.path()), "in_front": shown})
            }),
            "canvas.drawing_image" => match Self::owned(a, "path") {
                Some(path) => self.add_picture(Path::new(&path), Self::owned(a, "space"), window, cx),
                None => return self.pick_picture(a.clone(), window, cx),
            },
            "canvas.drawing_rename" => match (named("name"), Self::owned(a, "to")) {
                (Err(e), _) => Err(e),
                (Ok(from), None) => {
                    let spec = json!({"mod": "prompt", "kind": "dialog", "width": 380, "props": {"title": "rename drawing", "value": from, "field": "to",
                        "hint": "letters, digits, - and _", "command": {"name": name, "args": {"name": from}}}});
                    self.open_overlay("rename-drawing".into(), spec, window, cx);
                    Ok(json!({"asked": true}))
                }
                (Ok(from), Some(to)) => self.rename_drawing(&from, to, window, cx),
            },
            _ => named("name").and_then(|name| self.remove_drawing(&name, window, cx)),
        };
        self.answer(result);
    }

    /// Shows a drawing everywhere or in one space, saving it first when it is new.
    pub(in crate::window) fn draw(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) -> Result<Undo, String> {
        let space = Self::owned(a, "space");
        if let Some(id) = &space && !self.canvas_state.doc.spaces.iter().any(|s| &s.space == id) { return Err(format!("no space {id:?} on the canvas")); }
        let wanted = match &a["drawing"] {
            Value::Object(_) => Wanted::New(a["drawing"].clone()),
            Value::String(s) if s == "none" => Wanted::Plain,
            Value::String(s) if s == "default" => Wanted::Default,
            Value::String(s) => Wanted::Saved(Name::try_from(s.clone())?),
            _ => return Err("drawing is a drawing, the name of a saved one, none or default".into()),
        };
        let mut file = None;
        let choice = match wanted {
            Wanted::Plain => Some(Choice::Plain),
            Wanted::Default => None,
            Wanted::Saved(name) => {
                if !drawing::exists(&name) {
                    let names: Vec<String> = drawing::SHIPPED.iter().map(|(n, _)| (*n).to_owned()).chain(drawing::own().into_iter().map(String::from)).collect();
                    return Err(format!("there is no drawing called {name}. There are: {}", names.join(", ")));
                }
                Some(Choice::Named(name))
            }
            Wanted::New(value) => {
                let text = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())? + "\n";
                art::check(&drawing::parse(&text).map_err(|p| p.join("\n"))?)?;
                let name = match Self::owned(a, "name") { Some(name) => Name::try_from(name)?, None => fresh() };
                if name.shipped() { return Err(format!("{name} is Canopy's own drawing: use another name")); }
                let before = std::fs::read_to_string(name.path()).ok();
                if name.path().exists() && a["replace"] != true { return Err(format!("there is a drawing called {name} already: pass replace to change it, or use another name")); }
                write(&name, &text)?;
                file = Some((name.clone(), before, text));
                Some(Choice::Named(name))
            }
        };
        let shows = choice.as_ref().map_or("default", said).to_owned();
        let before = self.choose(space.as_deref(), choice, window, cx);
        if file.is_some() { self.drawings_changed(window, cx); }
        Ok(Undo { space, before, shows, file })
    }

    /// Takes a `canvas.draw` back: what was shown, then the file, unless someone edited it since.
    pub(in crate::window) fn undo_draw(&mut self, undo: &Undo, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        self.choose(undo.space.as_deref(), undo.before.clone(), window, cx);
        let Some((name, before, wrote)) = &undo.file else { return Ok(()) };
        if std::fs::read_to_string(name.path()).ok().as_ref() != Some(wrote) { return Err(format!("the drawing {name} changed since: its file is kept")); }
        match before {
            Some(text) => write(name, text)?,
            None => std::fs::remove_file(name.path()).map_err(|e| e.to_string())?,
        }
        self.drawings_changed(window, cx);
        Ok(())
    }

    /// Sets what a space shows, or everywhere without one. Returns what was set before.
    fn choose(&mut self, space: Option<&str>, choice: Option<Choice>, window: &mut Window, cx: &mut Context<Self>) -> Option<Choice> {
        let before = match space {
            Some(id) => {
                let before = self.canvas_state.doc.spaces.iter_mut().find(|s| s.space == id).and_then(|s| std::mem::replace(&mut s.drawing, choice));
                self.canvas_changed(cx);
                before
            }
            None => {
                let before = self.person.canvas_drawing.clone().map(Choice::Named);
                let name = match choice { Some(Choice::Named(name)) => Some(name), Some(Choice::Plain) | None => None };
                if self.person.canvas_drawing != name { self.write_person(|p| p.canvas_drawing = name, window, cx); }
                before
            }
        };
        self.drawings_told(window, cx);
        cx.notify();
        before
    }

    /// Puts `to` wherever `name` is chosen; without one those spaces follow the others again.
    fn replace_choice(&mut self, name: &Name, to: Option<&Name>, window: &mut Window, cx: &mut Context<Self>) {
        let own = Choice::Named(name.clone());
        for space in &mut self.canvas_state.doc.spaces {
            if space.drawing.as_ref() == Some(&own) { space.drawing = to.cloned().map(Choice::Named); }
        }
        if self.person.canvas_drawing.as_ref() == Some(name) { self.write_person(|p| p.canvas_drawing = to.cloned(), window, cx); }
        self.canvas_changed(cx);
        self.drawings_changed_to(window, cx);
    }

    /// The choice moved with its file: load by the new name, without a word about the old one.
    fn drawings_changed_to(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.canvas_state.drawing = None;
        self.drawings_told(window, cx);
        cx.notify();
    }

    fn rename_drawing(&mut self, from: &Name, to: String, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        let to = Name::try_from(to.trim().replace(' ', "-"))?;
        own_file(from)?;
        if to == *from { return Ok(json!({"drawing": to})); }
        // The same file under another casing is this one, on a Mac.
        let same = to.as_str().eq_ignore_ascii_case(from.as_str());
        if to.shipped() || (!same && to.path().exists()) { return Err(format!("there is a drawing called {to} already")); }
        std::fs::rename(from.path(), to.path()).map_err(|e| e.to_string())?;
        self.replace_choice(from, Some(&to), window, cx);
        Ok(json!({"drawing": to}))
    }

    fn remove_drawing(&mut self, name: &Name, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        own_file(name)?;
        let pictures = |name: &Name| drawing::read(name).map(|d| d.pictures()).unwrap_or_default();
        let mine = pictures(name);
        std::fs::remove_file(name.path()).map_err(|e| e.to_string())?;
        // Its pictures go too, unless another drawing shows them. One that cannot be read may.
        let rest = drawing::own();
        if rest.iter().all(|n| drawing::read(n).is_ok()) {
            let kept: Vec<String> = rest.iter().flat_map(pictures).collect();
            for file in mine.into_iter().filter(|f| !kept.contains(f)) { let _ = std::fs::remove_file(drawing::dir().join(file)); }
        }
        self.replace_choice(name, None, window, cx);
        Ok(json!({"removed": name}))
    }

    fn pick_picture(&mut self, a: Value, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Use picture".into()) });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            this.update_in(cx, |this, window, cx| {
                if let Err(e) = this.add_picture(&path, Self::owned(&a, "space"), window, cx) {
                    this.toast(Toast { title: "That picture cannot be used".into(), body: Some(e), level: Level::Error, action: None }, window, cx);
                }
            }).ok();
        }).detach();
    }

    /// Copies a picture into drawings/ and shows it as a drawing of its own.
    fn add_picture(&mut self, path: &Path, space: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        let kind = art::picture_kind(path)?;
        let name = fresh();
        let file = format!("{name}.{kind}");
        std::fs::create_dir_all(drawing::dir()).map_err(|e| e.to_string())?;
        std::fs::copy(path, drawing::dir().join(&file)).map_err(|e| format!("cannot copy {}: {e}", path.display()))?;
        let drawn = self.draw(&json!({"drawing": {"layers": [{"kind": "image", "file": file, "fit": "fill"}]}, "name": name, "space": space}), window, cx);
        if drawn.is_err() { let _ = std::fs::remove_file(drawing::dir().join(&file)); }
        drawn.map(|undo| json!({"drawing": undo.shows}))
    }
}

/// How commands and mods spell a choice.
fn said(choice: &Choice) -> &str {
    match choice { Choice::Plain => "none", Choice::Named(name) => name.as_str() }
}

fn load(name: &Name) -> Result<drawing::Drawing, String> {
    let drawing = drawing::read(name)?;
    art::check(&drawing).map_err(|e| format!("drawings/{name}.json: {e}"))?;
    Ok(drawing)
}

fn write(name: &Name, text: &str) -> Result<(), String> {
    std::fs::create_dir_all(drawing::dir()).map_err(|e| e.to_string())?;
    crate::persist::write_atomic(&name.path(), text).map_err(|e| format!("cannot write drawings/{name}.json: {e}"))
}

fn own_file(name: &Name) -> Result<(), String> {
    if name.shipped() { return Err(format!("{name} is Canopy's own drawing")); }
    if name.path().is_file() { Ok(()) } else { Err(format!("there is no drawing called {name}")) }
}

fn fresh() -> Name {
    let names = drawing::own();
    Name::fresh(|n| names.iter().any(|own| own.as_str().eq_ignore_ascii_case(n)) || Name::try_from(n.to_owned()).is_ok_and(|n| n.shipped()))
}
