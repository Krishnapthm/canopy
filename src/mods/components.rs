//! `canopy-ui`: the app's shared parts (crates/ai-elements) as mods draw them.

use std::sync::Arc;

use ai_elements::{DiffColors, FileDiff, diff_body, diff_line};
use ai_elements::{Button, ButtonSize, Card, ChoiceCard, Field, Label, ListRow, ScrollFade, Segments, Tokens, Variant, reveal_focus};
use gpui::{InteractiveElement as _, AnyElement, ElementId, IntoElement as _, ParentElement as _, prelude::FluentBuilder as _, Refineable as _, SharedString, Styled as _};
use gpui_shell::{
    ArgumentDescriptor, ArgumentSchema, ComponentArgument as Arg, ComponentCallbackArgument, ComponentDescriptor, ComponentPayload,
    ComponentRegistry, ConstructorDescriptor, MaterializeRequest, MethodDescriptor,
};

#[derive(Clone, Copy)]
enum Part { Name, Button, Segments, ListRow, ChoiceCard, Card, Field, ScrollFade, Diff, Drawing }

struct Args(Vec<Arg>);

/// The argument at `ix`, seen through `Optional`.
fn arg(args: &[Arg], ix: usize) -> Option<&Arg> {
    match args.get(ix) {
        Some(Arg::Optional(value)) => value.as_deref(),
        other => other,
    }
}

fn text(args: &[Arg], ix: usize) -> Option<SharedString> {
    match arg(args, ix) {
        Some(Arg::String(s) | Arg::Enum(s)) => Some(s.clone().into()),
        _ => None,
    }
}

fn flag(args: &[Arg], ix: usize) -> bool { arg(args, ix) == Some(&Arg::Boolean(true)) }

impl gpui_shell::ComponentMaterializer for Part {
    fn materialize(&self, mut request: MaterializeRequest<'_>) -> anyhow::Result<AnyElement> {
        let args = request.payload().downcast_ref::<Args>().ok_or_else(|| anyhow::anyhow!("a component's arguments are missing"))?.0.clone();
        let own = text(&args, 0);
        let id = own.clone().map_or_else(|| request.element_id().clone(), ElementId::from);
        let style = request.take_style();
        let click = request.on_click();
        let children = request.take_children()?;
        let pick = match (self, args.get(3)) {
            (Part::Segments, Some(callback)) => Some(request.resolve_callback(callback)?),
            _ => None,
        };
        let part = *self;
        request.with_window_app(|window, cx| {
            let label = || text(&args, 1).unwrap_or_default();
            // Controls the keyboard can reach scroll into view inside a ScrollFade.
            let reveal = |element: AnyElement, window: &mut gpui::Window, cx: &mut gpui::App| reveal_focus((id.clone(), "reveal"), element, window, cx);
            Ok(match part {
                Part::Name => {
                    let t = Tokens::of(cx);
                    let panel = t.surfaces.panel.background;
                    let mut name = Label::new(id.clone(), own.clone().unwrap_or_default(), if flag(&args, 1) { panel.blend(t.selected) } else { panel });
                    name.style().refine(&style);
                    name.into_any_element()
                }
                Part::Button => {
                    let variant = match text(&args, 2).as_deref() {
                        Some("solid") => Variant::Default,
                        Some("ghost") => Variant::Ghost,
                        _ => Variant::Outline,
                    };
                    let button = Button::new(id.clone()).variant(variant).size(ButtonSize::Sm).label(label()).child(label())
                        .when_some(click, |b, f| b.on_click(move |e, window, cx| f.invoke(e, window, cx)));
                    let mut wrap = reveal(button.into_any_element(), window, cx);
                    wrap.style().refine(&style);
                    wrap.into_any_element()
                }
                Part::Segments => {
                    let labels = match arg(&args, 2) {
                        Some(Arg::Array(items)) => items.iter().filter_map(|i| if let Arg::String(s) = i { Some(s.clone()) } else { None }).collect(),
                        _ => Vec::new(),
                    };
                    let selected = match arg(&args, 1) { Some(Arg::Number(n)) => *n as usize, _ => 0 };
                    let mut segments = labels.into_iter().fold(Segments::new(own.clone().unwrap_or_default(), selected), Segments::item);
                    if let Some(pick) = pick {
                        segments = segments.on_pick(move |ix, window, cx| {
                            if let Err(error) = pick.invoke_with(&[ComponentCallbackArgument::Number(ix as f64)], window, cx) {
                                tracing::error!("a mod's segment callback failed: {error:#}");
                            }
                        });
                    }
                    let mut wrap = reveal(segments.into_any_element(), window, cx);
                    wrap.style().refine(&style);
                    wrap.into_any_element()
                }
                Part::ListRow => {
                    let mut row = ListRow::new(id.clone(), label()).selected(flag(&args, 2));
                    if let Some(icon) = text(&args, 3) { row = row.icon(icon); }
                    if let Some(font) = text(&args, 4) { row = row.font(font); }
                    if let Some(f) = click { row = row.on_click(move |e, window, cx| f.invoke(e, window, cx)); }
                    let mut wrap = reveal(row.into_any_element(), window, cx);
                    wrap.style().refine(&style);
                    wrap.into_any_element()
                }
                Part::ChoiceCard => {
                    let mut card = ChoiceCard::new(id.clone(), label()).selected(flag(&args, 2));
                    card.style().refine(&style);
                    card.extend(children);
                    if let Some(f) = click { card = card.on_click(move |e, window, cx| f.invoke(e, window, cx)); }
                    reveal(card.into_any_element(), window, cx).into_any_element()
                }
                Part::Card => {
                    let mut card = Card::new();
                    card.style().refine(&style);
                    card.extend(children);
                    card.into_any_element()
                }
                Part::Field => {
                    let mut field = Field::new();
                    field.style().refine(&style);
                    field.extend(children);
                    // Its own style keeps the width; the wrapper only watches for focus.
                    reveal(field.into_any_element(), window, cx).flex_none().into_any_element()
                }
                Part::ScrollFade => {
                    // It stands on a dialog or a menu, the only places a mod has used it so far.
                    let mut scroll = ScrollFade::new(id.clone(), Tokens::of(cx).popover);
                    scroll.style().refine(&style);
                    scroll.extend(children);
                    scroll.into_any_element()
                }
                Part::Drawing => {
                    let mut tile = crate::window::drawing_tile(own.clone().unwrap_or_default(), &label(), window, cx);
                    tile.style().refine(&style);
                    tile.into_any_element()
                }
                Part::Diff => {
                    let color = crate::settings::color_or_literal;
                    let colors = DiffColors { added: color("added"), removed: color("removed"), added_line: color("diff-added"), removed_line: color("diff-removed") };
                    let file = FileDiff::parse(&text(&args, 1).unwrap_or_default(), usize::MAX);
                    let mut body = diff_body(cx).id(id.clone()).border_t_1().border_b_1()
                        .children(file.lines.iter().enumerate().map(|(i, line)| diff_line(("line", i), line, colors, None, cx)));
                    body.style().refine(&style);
                    body.into_any_element()
                }
            })
        })
    }
}

/// What mods can draw beyond the runtime's own elements.
pub(crate) fn components() -> gpui_shell::FrozenComponentRegistry {
    use ArgumentSchema as S;
    let opt = |schema| S::Optional(Box::new(schema));
    let a = ArgumentDescriptor::new;
    let parts: [(&str, Part, Vec<ArgumentDescriptor>, &str); 10] = [
        ("Name", Part::Name, vec![a("text", S::String), a("selected", opt(S::Boolean))],
            "A name on the panel's color that fades where it is cut off and slides under the pointer."),
        ("Button", Part::Button, vec![a("id", S::String), a("label", S::String), a("variant", opt(S::Enum(&["outline", "solid", "ghost"])))],
            "The app's button, 28 px tall. Outline unless a variant says otherwise."),
        ("Segments", Part::Segments, vec![a("id", S::String), a("selected", S::Number), a("labels", S::Array(Box::new(S::String))), a("onPick", S::Callback("(index: number) => void"))],
            "A few choices, one of them on."),
        ("ListRow", Part::ListRow, vec![a("id", S::String), a("label", S::String), a("selected", opt(S::Boolean)), a("icon", opt(S::String)), a("font", opt(S::String))],
            "A 30 px row of a list; the selected one has the muted fill."),
        ("ChoiceCard", Part::ChoiceCard, vec![a("id", S::String), a("label", S::String), a("selected", opt(S::Boolean))],
            "One of a few choices shown as a card around its children."),
        ("Card", Part::Card, vec![], "A block of related rows: a line around its children."),
        ("Field", Part::Field, vec![], "The filled box an Input sits in."),
        ("ScrollFade", Part::ScrollFade, vec![a("id", S::String)], "A scroll area for a dialog or menu that fades where there is more."),
        ("Diff", Part::Diff, vec![a("id", S::String), a("unified", S::String)], "A unified diff's lines, with their numbers and colors."),
        ("Drawing", Part::Drawing, vec![a("id", S::String), a("name", S::String)], "A canvas drawing by name, drawn small."),
    ];
    let mut registry = ComponentRegistry::new(gpui_shell::COMPONENT_REGISTRY_API_VERSION, "canopy-ui").expect("the module name is free");
    for (name, part, args, about) in parts {
        let constructor = ConstructorDescriptor::new(name, args, |args| Ok(ComponentPayload::new(Args(args.to_vec())).described(format!("{args:?}"))));
        let mut descriptor = ComponentDescriptor::new(name, Arc::new(part)).with_documentation(about).with_constructors(vec![constructor]);
        if matches!(part, Part::Button | Part::ListRow | Part::ChoiceCard) {
            let click = MethodDescriptor::new("on_click", vec![a("handler", S::Callback("(event: ClickEvent, cx: Context) => void"))], |args| Ok(ComponentPayload::new(Args(args.to_vec()))))
                .with_documentation("Runs when it is pressed.");
            descriptor = descriptor.with_methods(vec![click]);
        }
        registry.register(descriptor).expect("the part registers");
    }
    registry.freeze().expect("the catalog is consistent")
}
