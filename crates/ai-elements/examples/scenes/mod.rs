use super::Scene;
use gpui::*;

mod button;
mod chat;
mod conversation;
mod design;
mod diff;
mod model_selector;
mod parts;
mod prompt_input;

pub fn all() -> Vec<Scene> { [button::scenes(), design::scenes(), conversation::scenes(), model_selector::scenes(), prompt_input::scenes(), parts::scenes(), chat::scenes(), diff::scenes()].into_iter().flatten().collect() }

/// A view that only draws: `still(cx, |window, cx| element)`.
pub struct Still(Box<dyn Fn(&mut Window, &mut App) -> AnyElement>);
impl Render for Still {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement { (self.0)(window, cx) }
}
pub fn still<E: IntoElement>(cx: &mut App, f: impl Fn(&mut Window, &mut App) -> E + 'static) -> AnyView {
    cx.new(|_| Still(Box::new(move |w, cx| f(w, cx).into_any_element()))).into()
}
