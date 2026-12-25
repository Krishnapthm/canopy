use super::*;
use ai_elements::*;

/// The scene's input, for `act`.
struct Current(Entity<PromptInput>, Entity<ModelPicker>);
impl Global for Current {}

fn input(window: &mut Window, cx: &mut App, setup: impl FnOnce(&mut PromptInput, &mut Window, &mut Context<PromptInput>)) -> AnyView {
    let mut model = None;
    let entity = cx.new(|cx| {
        let mut input = PromptInput::new(window, cx);
        let picker = cx.new(|cx| {
            let mut picker = ModelPicker::new(|_| vec![ai_elements::MenuItem::new("opus", "Opus 5.6").selected(true).digit(1), ai_elements::MenuItem::new("sonnet", "Sonnet 5.6").digit(2)]);
            picker.set_label("Opus 5.6", Some("High".into()), "Model: Opus 5.6, effort High", "Model and effort", cx);
            picker
        });
        model = Some(picker.clone());
        input.set_model(picker, cx);
        input.set_previews(std::rc::Rc::new(|file, _| preview(file)), cx);
        setup(&mut input, window, cx);
        input
    });
    cx.set_global(Current(entity.clone(), model.expect("built above")));
    still(cx, move |_, _| div().p(u(16.)).child(entity.clone()))
}


fn plain(window: &mut Window, cx: &mut App) -> AnyView {
    input(window, cx, |_, _, _| {})
}

fn update(window: &mut Window, cx: &mut App, f: impl FnOnce(&mut PromptInput, &mut Window, &mut Context<PromptInput>)) {
    let entity = cx.global::<Current>().0.clone();
    entity.update(cx, |input, cx| f(input, window, cx));
}

fn open_model(window: &mut Window, cx: &mut App) {
    let picker = cx.global::<Current>().1.clone();
    picker.update(cx, |picker, cx| picker.toggle(true, window, cx));
}

/// What a host would make of each sample file.
fn preview(file: &Attachment) -> Preview {
    let picture = |w, h| std::sync::Arc::new(gpui::RenderImage::new(vec![image::Frame::new(image::RgbaImage::from_fn(w, h, |x, y| {
        let t = (x + y) as f32 / (w + h) as f32;
        let mix = |a: f32, b: f32| (a + (b - a) * t).round() as u8;
        image::Rgba([mix(248., 114.), mix(189., 114.), mix(56., 244.), 255])
    }))]));
    match file.path.extension().and_then(|e| e.to_str()) {
        Some("png") => Preview::Image(picture(128, 128)),
        Some("pdf") => Preview::Pdf { page: picture(90, 128), pages: 78 },
        _ => Preview::File { size: 13_700_000 },
    }
}

/// One of each card.
fn files() -> Vec<Attachment> {
    let dir = std::env::temp_dir().join("ai-elements-gallery");
    std::fs::create_dir_all(&dir).unwrap();
    let shot = dir.join("canvas-shot.png");
    image::RgbaImage::from_fn(80, 80, |x, y| {
        let t = (x + y) as f32 / 158.;
        let mix = |a: f32, b: f32| (a + (b - a) * t).round() as u8;
        image::Rgba([mix(56., 244.), mix(189., 114.), mix(248., 182.), 255])
    }).save(&shot).unwrap();
    vec![Attachment::from_path(shot), Attachment::from_path(dir.join("release-notes.pdf")), Attachment::from_path(dir.join("deck.pptx"))]
}

fn status(window: &mut Window, cx: &mut App, status: PromptStatus) -> AnyView {
    input(window, cx, move |input, _, cx| input.set_status(status, cx))
}

fn click(at: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let (position, button, click_count) = (at, MouseButton::Left, 1);
    window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers: Default::default() }), cx);
    window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { position, button, click_count, ..Default::default() }), cx);
    window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { position, button, click_count, ..Default::default() }), cx);
    // Away from the trigger, so the picture has no hover look.
    window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: point(px(1.), px(1.)), pressed_button: None, modifiers: Default::default() }), cx);
}

pub fn scenes() -> Vec<Scene> {
    let scene = |name, size, build, act| Scene { name, size, build, act };
    let std = (560., 260.);
    vec![
        scene("prompt-empty", std, plain, None),
        scene("prompt-focus", std, plain, Some(|w: &mut Window, cx: &mut App| update(w, cx, |i, w, cx| i.focus(w, cx)))),
        scene("prompt-text", std, plain, Some(|w: &mut Window, cx: &mut App| update(w, cx, |i, w, cx| {
            i.focus(w, cx);
            i.set_text("Check the flaky resize test.\nPin the layout seed if that is the cause,\nthen run the whole suite twice.", w, cx);
        }))),
        scene("prompt-long", (560., 300.), plain, Some(|w: &mut Window, cx: &mut App| update(w, cx, |i, w, cx| {
            i.focus(w, cx);
            let text = (1..=20).map(|n| format!("Line {n}: check one more part of the layout.")).collect::<Vec<_>>().join("\n");
            i.set_text(text, w, cx);
        }))),
        scene("prompt-attachments", std, |w, cx| {
            let view = plain(w, cx);
            update(w, cx, |i, _, cx| i.add_attachments(files(), cx));
            view
        }, None),
        // The picker in a row under the box, and its menu in both places.
        scene("prompt-model-below", std, plain, Some(|w: &mut Window, cx: &mut App| update(w, cx, |i, _, cx| i.set_placement(Placement::Below, cx)))),
        scene("prompt-model-menu-inside", std, plain, Some(|w: &mut Window, cx: &mut App| open_model(w, cx))),
        scene("prompt-model-menu-below", std, |w, cx| {
            let view = plain(w, cx);
            update(w, cx, |i, _, cx| i.set_placement(Placement::Below, cx));
            view
        }, Some(|w: &mut Window, cx: &mut App| open_model(w, cx))),
        // Not in the reference: the hovered chip shows its remove button.
        scene("prompt-chip-hover", std, |w, cx| {
            let view = plain(w, cx);
            update(w, cx, |i, _, cx| i.add_attachments(files(), cx));
            view
        }, Some(|w: &mut Window, cx: &mut App| {
            w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: point(px(150.), px(60.)), pressed_button: None, modifiers: Default::default() }), cx);
        })),
        scene("prompt-streaming", std, |w, cx| status(w, cx, PromptStatus::Streaming), None),
        scene("prompt-submitted", std, |w, cx| status(w, cx, PromptStatus::Submitted), None),
        scene("prompt-error", std, |w, cx| status(w, cx, PromptStatus::Error), None),
        scene("prompt-disabled", std, |w, cx| input(w, cx, |i, _, cx| i.set_disabled(true, cx)), None),
        scene("prompt-menu-open", std, plain, Some(|w: &mut Window, cx: &mut App| click(point(px(45.), px(121.)), w, cx))),
        // Not in the reference: no room below, so the menu opens above its trigger.
        scene("prompt-menu-above", (560., 160.), plain, Some(|w: &mut Window, cx: &mut App| click(point(px(45.), px(121.)), w, cx))),
        scene("prompt-narrow", (300., 260.), plain, None),
        // Not in the reference: long names at the narrowest pane.
        scene("prompt-crowded", (280., 320.), plain, Some(|w: &mut Window, cx: &mut App| update(w, cx, |i, _, cx| {
            let mut files = files();
            files.push(Attachment::from_path("/tmp/a-very-long-file-name-that-can-never-fit-in-a-narrow-pane.rs"));
            i.add_attachments(files, cx);
        }))),
    ]
}
