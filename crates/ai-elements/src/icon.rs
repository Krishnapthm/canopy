//! Lucide icons, provider logos and the spinner. All come from the app's asset source.

use std::time::Duration;

use gpui::{Animation, AnimationExt as _, App, Hsla, IntoElement, RenderOnce, SharedString, Styled, Transformation, Window, img, percentage, svg};

use crate::u;

/// `icons/<name>.svg`, 16 px unless sized, in the text color unless given one.
#[derive(IntoElement)]
pub struct Icon { name: SharedString, size: f32, color: Option<Hsla> }

impl Icon {
    pub fn new(name: impl Into<SharedString>) -> Self { Self { name: name.into(), size: 16., color: None } }
    pub fn size(mut self, size: f32) -> Self { self.size = size; self }
    pub fn color(mut self, color: Hsla) -> Self { self.color = Some(color); self }
}

fn path(name: &str) -> SharedString {
    if name.contains('/') { name.to_owned().into() } else { format!("icons/{name}.svg").into() }
}

impl RenderOnce for Icon {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or_else(|| window.text_style().color);
        svg().path(path(&self.name)).size(u(self.size)).flex_none().text_color(color)
    }
}

/// A provider's or agent's mark: drawn in its own colors, or tinted with the text color.
#[derive(Clone, Debug, PartialEq, IntoElement)]
pub struct Logo { pub path: SharedString, pub tint: bool, pub size: f32 }

impl Logo {
    /// `ModelSelectorLogo`'s 12 px.
    pub fn new(path: impl Into<SharedString>, tint: bool) -> Self { Self { path: path.into(), tint, size: 12. } }
    pub fn size(mut self, size: f32) -> Self { self.size = size; self }
}

impl RenderOnce for Logo {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        if self.tint { return Icon::new(self.path).size(self.size).into_any_element(); }
        img(self.path).size(u(self.size)).flex_none().into_any_element()
    }
}

/// `Spinner`: loader-circle turning once a second. It repaints while shown, so show it only
/// while something runs.
#[derive(IntoElement)]
pub struct Spinner { size: f32 }

impl Spinner {
    pub fn new() -> Self { Self { size: 16. } }
    pub fn size(mut self, size: f32) -> Self { self.size = size; self }
}

impl Default for Spinner { fn default() -> Self { Self::new() } }

impl RenderOnce for Spinner {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let icon = svg().path(path("loader-circle")).size(u(self.size)).flex_none().text_color(window.text_style().color);
        if cx.reduce_motion() { return icon.into_any_element(); }
        icon.with_animation("spinner", Animation::new(Duration::from_secs(1)).repeat(),
            |icon, t| icon.with_transformation(Transformation::rotate(percentage(t)))).into_any_element()
    }
}
