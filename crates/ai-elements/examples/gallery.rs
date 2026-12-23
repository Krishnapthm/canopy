//! Draws every component state to PNG files, for comparing with the React originals:
//! `cargo run -p ai-elements --example gallery -- <out dir> [name filter]`.
//! Each scene is `<name>-<light|dark>.png` at 2x.
//! `scenes()` in each `scenes/*.rs` file lists one component's states.

use gpui::*;

mod scenes;

/// One picture: a name, its size in CSS px and what builds the view.
pub struct Scene {
    pub name: &'static str,
    pub size: (f32, f32),
    pub build: fn(&mut Window, &mut App) -> AnyView,
    /// Runs after the first draw (type, click, scroll), then it is drawn again.
    pub act: Option<fn(&mut Window, &mut App)>,
}

/// The app's icons, read from the repository.
struct Icons;
impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<std::borrow::Cow<'static, [u8]>>> {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../defaults").join(path);
        Ok(std::fs::read(file).ok().map(Into::into))
    }
    fn list(&self, _: &str) -> Result<Vec<SharedString>> { Ok(vec![]) }
}

struct Root(AnyView);
impl Render for Root {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = ai_elements::Tokens::of(cx);
        div().size_full().bg(t.background).text_color(t.foreground).font_family(t.font_sans)
            .text_size(ai_elements::u(16.)).line_height(ai_elements::u(24.)).child(self.0.clone())
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out = std::path::PathBuf::from(args.next().unwrap_or_else(|| "target/ai-elements".into()));
    let filter = args.next().unwrap_or_default();
    std::fs::create_dir_all(&out).unwrap();
    let mut cx = HeadlessAppContext::with_platform(
        gpui_platform::current_platform(true).text_system(), std::sync::Arc::new(Icons), gpui_platform::current_headless_renderer);
    cx.update(|cx| {
        gpui_base::init(cx);
        let fonts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
        let load = |f: &str| std::borrow::Cow::Owned(std::fs::read(fonts.join(f)).unwrap());
        cx.text_system().add_fonts(vec![load("Geist.ttf"), load("Geist-Medium.ttf"), load("Geist-SemiBold.ttf"), load("Geist-Italic.ttf"), load("GeistMono-Variable.ttf")]).unwrap();
        // Animations end at once, so a picture never depends on the clock.
        cx.set_reduce_motion(true);
    });
    for dark in [false, true] {
        for scene in scenes::all().into_iter().filter(|s| s.name.contains(&filter)) {
            cx.update(|cx| if dark { ai_elements::Tokens::dark() } else { ai_elements::Tokens::light() }.set(cx));
            let window = cx.open_window(size(px(scene.size.0), px(scene.size.1)), |window, cx| {
                window.set_rem_size(px(13.));
                let view = (scene.build)(window, cx);
                cx.new(|_| Root(view))
            }).unwrap();
            // Between steps the executor runs, so images decode and events reach their subscribers.
            cx.update_window(window.into(), |_, window, cx| {
                window.draw(cx).clear(cx);
                if let Some(act) = scene.act { act(window, cx); }
            }).unwrap();
            for _ in 0..3 {
                cx.run_until_parked();
                cx.update_window(window.into(), |_, window, cx| { window.refresh(); window.draw(cx).clear(cx); }).unwrap();
            }
            let image = cx.update_window(window.into(), |_, window, _| window.render_to_image().unwrap()).unwrap();
            let file = out.join(format!("{}-{}.png", scene.name, if dark { "dark" } else { "light" }));
            image.save(&file).unwrap();
            println!("{}", file.display());
        }
    }
}
