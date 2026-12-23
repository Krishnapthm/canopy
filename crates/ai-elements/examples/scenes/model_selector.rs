use super::*;
use ai_elements::*;

pub fn scenes() -> Vec<Scene> {
    vec![
        Scene { name: "model-open", size: (560., 520.), act: None, build: |w, cx| pane(w, cx, plain()) },
        Scene { name: "model-search", size: (560., 520.), act: Some(|w, cx| typed(w, cx, "son")), build: |w, cx| pane(w, cx, plain()) },
        Scene { name: "model-empty", size: (560., 520.), act: Some(|w, cx| typed(w, cx, "zzz")), build: |w, cx| pane(w, cx, plain()) },
        Scene { name: "model-hover", size: (560., 520.), act: Some(|w, cx| hover(w, cx, point(px(120.), px(349.)))), build: |w, cx| pane(w, cx, plain()) },
        Scene { name: "model-narrow", size: (320., 520.), act: None, build: |w, cx| pane(w, cx, plain()) },
        Scene { name: "model-desktop", size: (800., 520.), act: None, build: |w, cx| pane(w, cx, plain()) },
        // No counterpart in the reference: the smallest pane with everything long, and the trigger.
        Scene { name: "model-tiny", size: (280., 240.), act: None, build: |w, cx| pane(w, cx, long()) },
        Scene { name: "model-long", size: (560., 520.), act: None, build: |w, cx| pane(w, cx, long()) },
        Scene { name: "model-trigger", size: (280., 120.), act: None, build: |w, cx| triggers(w, cx) },
    ]
}

fn group(id: &'static str, label: &'static str, logo: &'static str, models: &[&'static str]) -> ModelGroup {
    ModelGroup { id: id.into(), label: label.into(), logo: Some(Logo::new(logo, false)), note: None,
        models: models.iter().map(|&name| Model { id: name.into(), name: name.into(), detail: None }).collect() }
}

fn plain() -> Vec<ModelGroup> {
    vec![group("claude", "Claude Code", "icons/claude.svg", &["Opus 5.6", "Sonnet 5.6", "Fable 5.2"]), group("codex", "Codex", "icons/codex.svg", &["GPT-5.5", "GPT-5.5 Mini"])]
}

fn long() -> Vec<ModelGroup> {
    let mut groups = plain();
    groups[0].models[0] = Model { id: "long".into(), name: "A model with a name far too long for any narrow pane to hold".into(), detail: Some("1M context window, extended thinking".into()) };
    let note = |id: &'static str, label: &'static str, text: &'static str, action: Option<&'static str>| ModelGroup {
        id: id.into(), label: label.into(), logo: None, models: vec![], note: Some(GroupNote { text: text.into(), action: action.map(Into::into) }) };
    groups.insert(1, note("api", "Acme API", "No key for this endpoint yet", Some("Set API key")));
    groups.insert(2, note("off", "Offline", "Not signed in", None));
    groups
}

fn selector(window: &mut Window, cx: &mut App, groups: Vec<ModelGroup>, selected: &str) -> Entity<ModelSelector> {
    let selected: SharedString = selected.to_owned().into();
    cx.new(|cx| {
        let mut selector = ModelSelector::new(window, cx);
        selector.set_groups(groups, cx);
        selector.set_selected(Some(("claude".into(), selected)), cx);
        selector
    })
}

struct Pane(Entity<ModelSelector>);
impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement { div().size_full().relative().child(self.0.clone()) }
}

fn pane(window: &mut Window, cx: &mut App, groups: Vec<ModelGroup>) -> AnyView {
    let selector = selector(window, cx, groups, "Opus 5.6");
    selector.update(cx, |s, cx| s.open(window, cx));
    cx.new(|_| Pane(selector)).into()
}

/// The trigger as it sits in the prompt footer (muted text), wide and compact.
fn triggers(window: &mut Window, cx: &mut App) -> AnyView {
    let a = selector(window, cx, plain(), "Opus 5.6");
    let b = selector(window, cx, long(), "long");
    still(cx, move |_, cx| {
        let row = |s: &Entity<ModelSelector>, width| div().flex().w_full().child(s.read(cx).trigger(width));
        div().flex().flex_col().gap(u(8.)).p(u(12.)).text_color(Tokens::of(cx).muted_foreground)
            .child(row(&a, Width::Regular)).child(row(&a, Width::Compact)).child(row(&b, Width::Regular))
    })
}

fn typed(window: &mut Window, cx: &mut App, text: &str) {
    for c in text.chars() {
        let key = Keystroke { key: c.to_string(), key_char: Some(c.to_string()), ..Default::default() };
        window.dispatch_keystroke(key, cx);
        window.draw(cx).clear(cx);
    }
}

fn hover(window: &mut Window, cx: &mut App, position: Point<Pixels>) {
    window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx);
}
