// Modified for Canopy.
use crate::keys::CommandBinding;
use gpui::*;
use gpui_shell::action::ShellAction;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSButton, NSColor, NSFont, NSImage, NSMenu, NSMenuDelegate,
    NSMenuItem, NSProgressIndicator, NSResponder, NSProgressIndicatorStyle, NSTextField, NSView,
    NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::{NSData, NSPoint, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString, NSTimer, ns_string};

actions!(herdr, [Quit, Hide, HideOthers, ShowAll, Settings, Minimize, Zoom, ToggleFullScreen]);

pub fn init(cx: &mut App, run_in_background: bool, quick: QuickMenu) {
    crate::space_log::watch();
    let status_item = create_status_item(cx);
    cx.set_global(BackgroundMode { quick, enabled: run_in_background, status_item, shown: crate::quick_command::Activity::Idle });
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Settings, _| crate::mods::request(crate::mods::Request::Run { name: "app.settings".into(), args: serde_json::Value::Null }));
    cx.on_action(|_: &Minimize, cx| with_window(cx, Window::minimize_window));
    cx.on_action(|_: &Zoom, cx| with_window(cx, Window::zoom_window));
    cx.on_action(|_: &ToggleFullScreen, cx| with_window(cx, Window::toggle_fullscreen));
    // Bound before the first keys.json install, so they survive its reloads as kit keys.
    cx.bind_keys([KeyBinding::new("cmd-m", Minimize, None), KeyBinding::new("ctrl-cmd-f", ToggleFullScreen, None)]);
    set_menus(cx);
}

/// The `[quick_commands]` settings the menu bar menu reads.
#[derive(Clone, Copy)]
pub(crate) struct QuickMenu {
    pub mode: crate::settings::QuickMenu,
    pub submenu_after: u8,
    pub pulse: bool,
    /// Whether the status icon may show the running dot (`running_dot`).
    pub dot: bool,
}

impl QuickMenu {
    pub(crate) fn of(person: &crate::settings::Person) -> Self {
        Self { mode: person.quick_commands_menu_bar, submenu_after: person.quick_commands_submenu_after, pulse: person.quick_commands_pulse, dot: person.quick_commands_running_dot.menu_bar() }
    }
}

struct BackgroundMode {
    quick: QuickMenu,
    /// `run_in_background`: keep a Dock tile after Quit while terminals run.
    enabled: bool,
    status_item: Option<(Retained<NSStatusItem>, Retained<StatusTarget>)>,
    /// What the status icon's dot shows now.
    shown: crate::quick_command::Activity,
}
impl Global for BackgroundMode {}

pub(crate) fn background_enabled(cx: &App) -> bool {
    cx.try_global::<BackgroundMode>().is_some_and(|mode| mode.enabled)
}

/// Show a small dot on the status icon while any quick command runs (if `running_dot` allows),
/// and a red one while any run, global or in a space, has failed. The window calls it each
/// time the terminal list changes; the icon is swapped only when the answer changes.
pub(crate) fn show_activity(activity: crate::quick_command::Activity, cx: &mut App) {
    use crate::quick_command::Activity;
    let Some(mode) = cx.try_global::<BackgroundMode>() else { return };
    let activity = match activity {
        Activity::Running if !mode.quick.dot => Activity::Idle,
        other => other,
    };
    if mode.shown == activity { return; }
    let Some(image) = status_image(activity) else { return };
    let mode = cx.global_mut::<BackgroundMode>();
    mode.shown = activity;
    let Some(mtm) = MainThreadMarker::new() else { return };
    if let Some(button) = mode.status_item.as_ref().and_then(|(item, _)| item.button(mtm)) {
        button.setImage(Some(&image));
    }
}

/// The Canopy menu bar icon, with a dot at its lower right unless idle. Running is a template
/// image, so macOS tints icon and dot alike for a light or dark menu bar. Failed can't be a
/// template (its dot is red): it tints the glyph itself with the label color of the bar it is drawn in.
fn status_image(activity: crate::quick_command::Activity) -> Option<Retained<NSImage>> {
    use crate::quick_command::Activity;
    let dot = activity != Activity::Idle;
    let failed = activity == Activity::Failed;
    let data = NSData::with_bytes(include_bytes!("../assets/icons/canopy-status.pdf"));
    let icon = NSImage::initWithData(NSImage::alloc(), &data)?;
    let size = NSSize::new(18.0, 18.0 * 832.0 / 892.0);
    icon.setSize(size);
    let image = if dot {
        let draw = block2::RcBlock::new(move |rect: NSRect| {
            icon.drawInRect(rect);
            let fill = |at: NSRect| unsafe {
                let path: Retained<AnyObject> = msg_send![class!(NSBezierPath), bezierPathWithRect: at];
                let _: () = msg_send![&*path, fill];
            };
            let circle = |d: f64| unsafe {
                let at = NSRect::new(NSPoint::new(size.width - 3. - d / 2., 3. - d / 2.), NSSize::new(d, d));
                let path: Retained<AnyObject> = msg_send![class!(NSBezierPath), bezierPathWithOvalInRect: at];
                let _: () = msg_send![&*path, fill];
            };
            unsafe {
                // Cut a ring around the dot so it reads apart from the glyph.
                let context: Option<Retained<AnyObject>> = msg_send![class!(NSGraphicsContext), currentContext];
                let op = |mode: usize| if let Some(c) = &context { let _: () = msg_send![&**c, setCompositingOperation: mode]; };
                if failed {
                    NSColor::labelColor().set();
                    op(5); // source atop: recolor only the glyph's own pixels
                    fill(rect);
                }
                NSColor::blackColor().set();
                op(0); // clear
                circle(8.);
                op(2); // source over
                if failed { NSColor::systemRedColor().set(); }
                circle(5.);
            }
            objc2::runtime::Bool::YES
        });
        NSImage::imageWithSize_flipped_drawingHandler(size, false, &draw)
    } else {
        icon
    };
    image.setTemplate(!failed);
    image.setAccessibilityDescription(Some(match activity {
        Activity::Idle => ns_string!("Canopy"),
        Activity::Running => ns_string!("Canopy, a quick command is running"),
        Activity::Failed => ns_string!("Canopy, a quick command failed"),
    }));
    Some(image)
}

/// Update the status item and its quick commands when a valid config.toml change is applied.
pub(crate) fn apply_person(person: &crate::settings::Person, cx: &mut App) {
    if cx.try_global::<BackgroundMode>().is_none() { return; }
    let mode = cx.global_mut::<BackgroundMode>();
    mode.quick = QuickMenu::of(person);
    // `running_dot` may have changed: redraw the icon from the terminals the window last listed.
    show_activity(crate::quick_command::activity(&crate::mods::live_terminals()), cx);
    cx.global_mut::<BackgroundMode>().enabled = person.run_in_background;
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = AsyncApp]
    struct StatusTarget;

    unsafe impl NSObjectProtocol for StatusTarget {}

    unsafe impl NSMenuDelegate for StatusTarget {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            self.fill(menu);
        }
    }

    impl StatusTarget {
        #[unsafe(method(showCanopy:))]
        fn show_from_menu(&self, _: &NSObject) {
            self.show_canopy();
        }

        #[unsafe(method(refreshUsage:))]
        fn refresh_usage(&self, _: &NSObject) {
            // A plain menu item closes the menu; open it again right after, which rereads every agent.
            let Some(button) = self.ivars().update(|cx| {
                cx.try_global::<BackgroundMode>()?.status_item.as_ref()?.0.button(self.mtm())
            }) else { return; };
            let block = block2::RcBlock::new(move |_: std::ptr::NonNull<NSTimer>| unsafe { button.performClick(None) });
            unsafe {
                let timer = NSTimer::timerWithTimeInterval_repeats_block(0., false, &block);
                NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
            }
        }

        /// A Start or Stop button in a quick command row; its identifier says which.
        #[unsafe(method(commandAction:))]
        fn command_action(&self, sender: &NSObject) {
            let id: Option<Retained<NSString>> = unsafe { msg_send![sender, identifier] };
            if let Some(id) = id.map(|id| id.to_string()) {
                if let Some(command) = id.strip_prefix("start:") {
                    // The menu bar lists global commands only.
                    crate::mods::request(crate::mods::Request::Run { name: "quick-commands.run".into(), args: serde_json::json!({"id": command, "scope": "global"}) });
                } else if let Some(terminal) = id.strip_prefix("stop:") {
                    crate::mods::request(crate::mods::Request::Run { name: "terminal.kill".into(), args: serde_json::json!({"terminal": terminal}) });
                }
            }
            // A view inside a menu doesn't close it; close it like a plain item would.
            let item: Option<Retained<NSMenuItem>> = unsafe { msg_send![sender, enclosingMenuItem] };
            if let Some(menu) = item.and_then(|item| unsafe { item.menu() }) { menu.cancelTracking(); }
        }

        #[unsafe(method(quitCanopy:))]
        fn quit_canopy(&self, _: &NSObject) {
            self.ivars().update(|cx| cx.quit());
        }
    }
);

define_class!(
    /// A plain-looking row drawn at the usage rows' width: Refresh and the "Quick commands" submenu.
    /// Once any item has a submenu, AppKit gives every plain item an arrow column beside its badge
    /// and widens the whole menu past the usage rows, so these draw their own title, tag, chevron
    /// and highlight. Ivars: the title, the tag, and whether the tag is a pill (like
    /// NSMenuItemBadge) or muted text.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = (String, Option<String>, bool)]
    struct MenuRow;

    impl MenuRow {
        /// A click runs the item's action, as a plain item would; a submenu row only opens.
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSObject) {
            let Some(item) = self.enclosingMenuItem() else { return };
            if item.submenu().is_some() { return; }
            let Some(menu) = (unsafe { item.menu() }) else { return };
            menu.cancelTracking();
            if let (Some(action), Some(target)) = (item.action(), item.target()) {
                let _: () = unsafe { msg_send![&*target, performSelector: action, withObject: &*item] };
            }
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let lit = self.enclosingMenuItem().is_some_and(|item| item.isHighlighted());
            let size = self.bounds().size;
            if lit {
                let fill = NSRect::new(NSPoint::new(5., 0.), NSSize::new(size.width - 10., size.height));
                unsafe {
                    NSColor::controlAccentColor().set();
                    let path: Retained<AnyObject> = msg_send![class!(NSBezierPath), bezierPathWithRoundedRect: fill, xRadius: 5f64, yRadius: 5f64];
                    let _: () = msg_send![&*path, fill];
                }
            }
            let (title, tag, pill) = self.ivars();
            let ink = |muted: bool| if lit { NSColor::whiteColor() } else if muted { NSColor::secondaryLabelColor() } else { NSColor::labelColor() };
            // The chevron at the right edge, where AppKit puts its own.
            let mut right = size.width - 14.;
            let submenu = self.enclosingMenuItem().is_some_and(|item| item.submenu().is_some());
            if submenu && let Some(symbol) = NSImage::imageWithSystemSymbolName_accessibilityDescription(ns_string!("chevron.right"), None) {
                unsafe {
                    let colors: Retained<AnyObject> = msg_send![class!(NSArray), arrayWithObject: &*ink(false)];
                    let config: Retained<AnyObject> = msg_send![class!(NSImageSymbolConfiguration), configurationWithPaletteColors: &*colors];
                    let tinted: Option<Retained<NSImage>> = msg_send![&*symbol, imageWithSymbolConfiguration: &*config];
                    let image = tinted.unwrap_or(symbol);
                    let s = image.size();
                    right -= s.width;
                    image.drawInRect(NSRect::new(NSPoint::new(right, ((size.height - s.height) / 2.).round()), s));
                }
            }
            let measure = |text: &str, font: &NSFont| unsafe {
                let keys = [ns_string!("NSFont")];
                let values: [&AnyObject; 1] = [font];
                let attrs: Retained<AnyObject> = msg_send![class!(NSDictionary), dictionaryWithObjects: values.as_ptr(), forKeys: keys.as_ptr(), count: 1usize];
                let s: NSSize = msg_send![&*NSString::from_str(text), sizeWithAttributes: &*attrs];
                s
            };
            let draw = |text: &str, font: Retained<NSFont>, color: Retained<NSColor>, right_edge: Option<f64>| unsafe {
                let keys = [ns_string!("NSFont"), ns_string!("NSColor")];
                let values: [&AnyObject; 2] = [&font, &color];
                let attrs: Retained<AnyObject> = msg_send![class!(NSDictionary), dictionaryWithObjects: values.as_ptr(), forKeys: keys.as_ptr(), count: 2usize];
                let text = NSString::from_str(text);
                let s: NSSize = msg_send![&*text, sizeWithAttributes: &*attrs];
                let x = right_edge.map_or(14., |edge| edge - s.width);
                let _: () = msg_send![&*text, drawAtPoint: NSPoint::new(x, ((size.height - s.height) / 2.).round()), withAttributes: &*attrs];
                s.width
            };
            draw(title, NSFont::menuFontOfSize(0.), ink(false), None);
            match (tag, pill) {
                (Some(tag), true) => {
                    // NSMenuItemBadge's look: a capsule of a faint fill around small semibold text.
                    let font = NSFont::systemFontOfSize_weight(11., 0.3);
                    let text = measure(tag, &font);
                    let (width, height) = (text.width + 14., 17.);
                    let capsule = NSRect::new(NSPoint::new(right + 4. - width, ((size.height - height) / 2.).round()), NSSize::new(width, height));
                    unsafe {
                        let fill = if lit { NSColor::whiteColor().colorWithAlphaComponent(0.25) } else { NSColor::quaternaryLabelColor() };
                        fill.set();
                        let path: Retained<AnyObject> = msg_send![class!(NSBezierPath), bezierPathWithRoundedRect: capsule, xRadius: height / 2., yRadius: height / 2.];
                        let _: () = msg_send![&*path, fill];
                    }
                    draw(tag, font, ink(false), Some(right + 4. - 7.));
                }
                (Some(tag), false) => { draw(tag, NSFont::menuFontOfSize(11.), ink(true), Some(right - 8.)); }
                (None, _) => {}
            }
        }
    }
);

/// A row as wide as the usage rows (see MenuRow). `tag` is a pill when `pill`, else muted text.
/// Give the item a submenu, or an action and target, after.
fn row_item(title: &str, tag: Option<String>, pill: bool, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let frame = NSRect::new(NSPoint::new(0., 0.), NSSize::new(crate::usage::WIDTH as f64, 24.));
    let view: Retained<MenuRow> = unsafe {
        msg_send![super(MenuRow::alloc(mtm).set_ivars((title.to_owned(), tag, pill))), initWithFrame: frame]
    };
    let item = NSMenuItem::new(mtm);
    // The title still serves type-select and VoiceOver.
    item.setTitle(&NSString::from_str(title));
    item.setView(Some(&view));
    item
}

/// A muted note under an agent's name, wrapped to the usage rows' width instead of widening the menu.
fn hint_item(text: &str, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    const WIDTH: f64 = crate::usage::WIDTH as f64;
    const INSET: f64 = 14.;
    let field = NSTextField::wrappingLabelWithString(&NSString::from_str(text), mtm);
    field.setFont(Some(&NSFont::menuFontOfSize(0.)));
    field.setTextColor(Some(&NSColor::secondaryLabelColor()));
    field.setPreferredMaxLayoutWidth(WIDTH - 2. * INSET);
    let height = field.fittingSize().height.ceil();
    let rect = |x, y, width, height| NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
    let view = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 0., WIDTH, height + 6.));
    field.setFrame(rect(INSET, 3., WIDTH - 2. * INSET, height));
    view.addSubview(&field);
    let item = NSMenuItem::new(mtm);
    item.setView(Some(&view));
    item
}

/// One menu row for a limit, laid out like macOS's own usage menus: grey title on the left,
/// `36% · Resets 3h` on the right, a bar below. The Usage mod draws the same layout in the app.
fn limit_item(limit: &crate::usage::LimitRow, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    const WIDTH: f64 = crate::usage::WIDTH as f64;
    const INSET: f64 = 14.;
    const HEIGHT: f64 = 50.;
    const ROW: f64 = 17.;
    const BAR: f64 = 8.;
    let frame = |x, y, width, height| NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
    let view = NSView::initWithFrame(NSView::alloc(mtm), frame(0., 0., WIDTH, HEIGHT));
    // AppKit counts y from the bottom, so a row 6 points below the top edge sits at HEIGHT - 6 - ROW.
    let label = |text: &str, right: bool, muted: bool| {
        let field = NSTextField::labelWithString(&NSString::from_str(text), mtm);
        field.setFont(Some(&NSFont::menuFontOfSize(0.)));
        let color = if muted { NSColor::secondaryLabelColor() } else { NSColor::labelColor() };
        field.setTextColor(Some(&color));
        field.sizeToFit();
        let width = field.frame().size.width;
        field.setFrame(frame(if right { WIDTH - INSET - width } else { INSET }, HEIGHT - 6. - ROW, width, ROW));
        view.addSubview(&field);
    };
    label(limit.title, false, true);
    label(&format!("{} · {}", limit.value, limit.reset), true, true);
    let bar = NSProgressIndicator::initWithFrame(NSProgressIndicator::alloc(mtm), frame(INSET, HEIGHT - 31. - BAR, WIDTH - 2. * INSET, BAR));
    bar.setStyle(NSProgressIndicatorStyle::Bar);
    bar.setIndeterminate(false);
    bar.setMinValue(0.);
    bar.setMaxValue(100.);
    bar.setDoubleValue(f64::from(limit.percent));
    view.addSubview(&bar);
    let item = NSMenuItem::new(mtm);
    item.setView(Some(&view));
    item
}

/// An agent's name heading its limits: a little larger than the rows, in full color.
fn header_item(name: &str, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    const HEIGHT: f64 = 24.;
    let rect = |x, y, width, height| NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
    let view = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 0., crate::usage::WIDTH as f64, HEIGHT));
    let field = NSTextField::labelWithString(&NSString::from_str(name), mtm);
    field.setFont(Some(&NSFont::systemFontOfSize_weight(15., 0.4)));
    field.setTextColor(Some(&NSColor::labelColor()));
    field.sizeToFit();
    let size = field.frame().size;
    field.setFrame(rect(14., ((HEIGHT - size.height) / 2.).floor(), size.width, size.height));
    view.addSubview(&field);
    let item = NSMenuItem::new(mtm);
    item.setView(Some(&view));
    item
}

/// Fades the dot in and out while its command runs. Core Animation drives it, so the menu costs
/// nothing once it closes.
fn pulse(view: &NSView) {
    view.setWantsLayer(true);
    let Some(layer) = view.layer() else { return };
    unsafe {
        let animation: Retained<AnyObject> = msg_send![class!(CABasicAnimation), animationWithKeyPath: ns_string!("opacity")];
        let from: Retained<AnyObject> = msg_send![class!(NSNumber), numberWithDouble: 1.0f64];
        let to: Retained<AnyObject> = msg_send![class!(NSNumber), numberWithDouble: 0.35f64];
        let _: () = msg_send![&*animation, setFromValue: &*from];
        let _: () = msg_send![&*animation, setToValue: &*to];
        let _: () = msg_send![&*animation, setDuration: 0.8f64];
        let _: () = msg_send![&*animation, setAutoreverses: true];
        let _: () = msg_send![&*animation, setRepeatCount: f32::INFINITY];
        let _: () = msg_send![&*layer, addAnimation: &*animation, forKey: ns_string!("pulse")];
    }
}

/// Fades the last `fade` points of a label that is wider than its frame, so a long name never wraps
/// or shows an ellipsis.
fn fade_end(label: &NSTextField, fade: f64) {
    let size = label.frame().size;
    label.setWantsLayer(true);
    let Some(layer) = label.layer() else { return };
    unsafe {
        let mask: Retained<AnyObject> = msg_send![class!(CAGradientLayer), new];
        let black = NSColor::blackColor();
        let clear = NSColor::clearColor();
        let colors: [*const AnyObject; 2] = [msg_send![&*black, CGColor], msg_send![&*clear, CGColor]];
        let colors: Retained<AnyObject> = msg_send![class!(NSArray), arrayWithObjects: colors.as_ptr(), count: 2usize];
        let at: Retained<AnyObject> = msg_send![class!(NSNumber), numberWithDouble: ((size.width - fade) / size.width).max(0.)];
        let end: Retained<AnyObject> = msg_send![class!(NSNumber), numberWithDouble: 1.0f64];
        let locations: Retained<AnyObject> = msg_send![class!(NSArray), arrayWithObjects: [&*at as *const AnyObject, &*end as *const AnyObject].as_ptr(), count: 2usize];
        let _: () = msg_send![&*mask, setFrame: NSRect::new(NSPoint::new(0., 0.), size)];
        let _: () = msg_send![&*mask, setColors: &*colors];
        let _: () = msg_send![&*mask, setLocations: &*locations];
        let _: () = msg_send![&*mask, setStartPoint: NSPoint::new(0., 0.5)];
        let _: () = msg_send![&*mask, setEndPoint: NSPoint::new(1., 0.5)];
        let _: () = msg_send![&*layer, setMask: &*mask];
    }
}

/// One quick command row: a dot (pulsing while it runs), the name (fading when long), a muted
/// state tag and one Start or Stop button at the right edge. Only the button acts.
fn command_item(target: &StatusTarget, name: &str, id: &str, state: &crate::quick_command::State, quick: QuickMenu, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    use crate::quick_command::State;
    const WIDTH: f64 = crate::usage::WIDTH as f64;
    const INSET: f64 = 14.;
    const HEIGHT: f64 = 26.;
    const BUTTON: f64 = 20.;
    let frame = |x, y, width, height| NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
    let view = NSView::initWithFrame(NSView::alloc(mtm), frame(0., 0., WIDTH, HEIGHT));
    let label = |text: &str, font: Retained<NSFont>, color: Retained<NSColor>| {
        let field = NSTextField::labelWithString(&NSString::from_str(text), mtm);
        field.setFont(Some(&font));
        field.setTextColor(Some(&color));
        field.sizeToFit();
        field
    };
    let centered = |field: &NSTextField, x: f64| {
        let size = field.frame().size;
        field.setFrame(frame(x, ((HEIGHT - size.height) / 2.).floor(), size.width, size.height));
    };

    // The button, right edge first, so the name knows how much room it has.
    let (symbol, word, tip, tag) = match state {
        State::Running { terminal, since_ms } => (
            "stop.fill", format!("stop:{terminal}"),
            since_ms.map_or_else(|| "Running".into(), |since| crate::quick_command::running_for(since, now_ms())), Some("running")),
        State::Done { .. } => ("play.fill", format!("start:{id}"), "Finished, shell still open".into(), Some("done")),
        State::Failed { code, .. } => ("play.fill", format!("start:{id}"), format!("Failed with exit code {code}, shell still open"), Some("failed")),
        State::Off => ("play.fill", format!("start:{id}"), "Not run yet".into(), None),
    };
    let icon = NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(symbol), None);
    let button = unsafe { NSButton::buttonWithImage_target_action(&icon.unwrap_or_default(), Some(target), Some(sel!(commandAction:)), mtm) };
    button.setBordered(false);
    button.setFrame(frame(WIDTH - INSET - BUTTON, (HEIGHT - BUTTON) / 2., BUTTON, BUTTON));
    let _: () = unsafe { msg_send![&*button, setIdentifier: &*NSString::from_str(&word)] };
    button.setToolTip(Some(&NSString::from_str(if symbol == "stop.fill" { "Stop" } else { "Start" })));
    view.addSubview(&button);

    // The tag, muted like the Refresh tag.
    let mut right = WIDTH - INSET - BUTTON - 8.;
    if let Some(tag) = tag {
        let field = label(tag, NSFont::menuFontOfSize(11.), NSColor::secondaryLabelColor());
        let width = field.frame().size.width;
        right -= width;
        centered(&field, right);
        view.addSubview(&field);
        right -= 8.;
    }

    // The dot, then the name in the room left between it and the tag.
    let color = match state {
        State::Running { .. } => NSColor::systemGreenColor(),
        State::Done { .. } => NSColor::secondaryLabelColor(),
        State::Failed { .. } => NSColor::systemRedColor(),
        State::Off => NSColor::tertiaryLabelColor(),
    };
    let dot = label("\u{25CF}", NSFont::systemFontOfSize(9.), color);
    centered(&dot, INSET);
    if quick.pulse && matches!(state, State::Running { .. }) { pulse(&dot); }
    view.addSubview(&dot);
    let name = label(name, NSFont::menuFontOfSize(0.), NSColor::labelColor());
    let x = INSET + 16.;
    let room = (right - x).max(0.);
    let wide = name.frame().size.width > room;
    centered(&name, x);
    name.setFrame(frame(x, name.frame().origin.y, name.frame().size.width.min(room), name.frame().size.height));
    if wide { fade_end(&name, 18.); }
    view.addSubview(&name);

    view.setToolTip(Some(&NSString::from_str(&tip)));
    let item = NSMenuItem::new(mtm);
    item.setView(Some(&view));
    item
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

impl StatusTarget {
    /// Read every agent's usage into the menu, followed by the app items.
    fn fill(&self, menu: &NSMenu) {
        let mtm = self.mtm();
        menu.removeAllItems();
        let readings = crate::usage::readings();
        for reading in &readings {
            menu.addItem(&header_item(&reading.name, mtm));
            if let Some(hint) = reading.hint() {
                menu.addItem(&hint_item(&hint, mtm));
            }
            for limit in reading.limits() {
                menu.addItem(&limit_item(&limit, mtm));
            }
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        self.add_quick_commands(menu);
        if !readings.is_empty() {
            // Drawn like NSMenuItemBadge, so a submenu's arrow column can't widen the menu (see MenuRow).
            let refresh = row_item("Refresh", crate::usage::updated_text(&readings), true, mtm);
            unsafe {
                refresh.setAction(Some(sel!(refreshUsage:)));
                refresh.setTarget(Some(self));
            }
            menu.addItem(&refresh);
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        unsafe {
            menu.addItemWithTitle_action_keyEquivalent(
                ns_string!("Open Canopy"), Some(sel!(showCanopy:)), ns_string!(""),
            ).setTarget(Some(self));
            menu.addItemWithTitle_action_keyEquivalent(
                ns_string!("Quit Canopy"), Some(sel!(quitCanopy:)), ns_string!(""),
            ).setTarget(Some(self));
        }
    }

    /// The saved global quick commands, as a section or a submenu per `[quick_commands]`, and a
    /// row that opens Canopy when a space's own command failed (those are listed only in the app).
    fn add_quick_commands(&self, menu: &NSMenu) {
        use crate::quick_command::{Placement, State, placement, saved, state_of};
        let mtm = self.mtm();
        let Some(quick) = self.ivars().update(|cx| cx.try_global::<BackgroundMode>().map(|mode| mode.quick)) else { return };
        let commands = saved(&crate::settings::path().with_file_name("quick-commands.json"));
        let layout = placement(quick.mode, commands.len(), quick.submenu_after);
        let live = crate::mods::live_terminals();
        let failed_in_spaces = crate::quick_command::failed_in_spaces(&live);
        if failed_in_spaces > 0 {
            let item = row_item(&format!("{failed_in_spaces} failed in spaces"), Some("Open".into()), true, mtm);
            unsafe {
                item.setAction(Some(sel!(showCanopy:)));
                item.setTarget(Some(self));
            }
            menu.addItem(&item);
            if layout == Placement::Hidden { menu.addItem(&NSMenuItem::separatorItem(mtm)); }
        }
        if layout == Placement::Hidden { return; }
        let states: Vec<_> = commands.iter().map(|c| state_of(&live, &c.id)).collect();
        let rows: Vec<_> = commands.iter().zip(&states).map(|(c, state)| command_item(self, &c.name, &c.id, state, quick, mtm)).collect();
        match layout {
            Placement::Hidden => {}
            Placement::Section => {
                menu.addItem(&header_item("Quick commands", mtm));
                rows.iter().for_each(|row| menu.addItem(row));
            }
            Placement::Submenu => {
                let submenu = NSMenu::new(mtm);
                rows.iter().for_each(|row| submenu.addItem(row));
                let count = |f: fn(&State) -> bool| states.iter().filter(|s| f(s)).count();
                let (failed, running) = (count(|s| matches!(s, State::Failed { .. })), count(|s| matches!(s, State::Running { .. })));
                let tag = if failed > 0 { Some(format!("{failed} failed")) } else { (running > 0).then(|| format!("{running} running")) };
                let item = row_item("Quick commands", tag, false, mtm);
                item.setSubmenu(Some(&submenu));
                menu.addItem(&item);
            }
        }
        menu.addItem(&NSMenuItem::separatorItem(mtm));
    }

    fn show_canopy(&self) {
        NSApplication::sharedApplication(self.mtm()).unhide(None);
        self.ivars().update(|cx| {
            cx.activate(true);
            let windows = cx.windows();
            // Bring the main window forward even if a pop-out was last active.
            if let Some(w) = windows.iter().find(|w| w.downcast::<crate::window::AppWindow>().is_some())
                .or_else(|| windows.first())
            {
                let _ = w.update(cx, |_, window, _| window.activate_window());
            }
        });
    }
}

/// The Canopy menu bar icon. It shows for as long as the app runs, whatever `run_in_background` says.
fn create_status_item(cx: &App) -> Option<(Retained<NSStatusItem>, Retained<StatusTarget>)> {
    let mtm = MainThreadMarker::new().expect("macOS status item runs on the main thread");
    let image = status_image(crate::quick_command::Activity::Idle)?;
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    let button = item.button(mtm)?;
    let target: Retained<StatusTarget> = unsafe {
        msg_send![super(StatusTarget::alloc(mtm).set_ivars(cx.to_async())), init]
    };
    button.setImage(Some(&image));
    button.setToolTip(Some(ns_string!("Canopy")));
    let menu = NSMenu::new(mtm);
    menu.setDelegate(Some(ProtocolObject::from_ref(&*target)));
    item.setMenu(Some(&menu));
    Some((item, target))
}

fn with_window(cx: &mut App, f: fn(&Window)) {
    if let Some(w) = cx.active_window() {
        let _ = w.update(cx, |_, window, _| f(window));
    }
}

/// The menu bar. Items run app commands, so they show the keys bound to them;
/// call again after the keymap changes.
pub fn set_menus(cx: &mut App) {
    let view = cx.try_global::<ActiveView>().map(|v| &v.0).cloned().unwrap_or_default();
    let mut menus = vec![
        Menu::new("Canopy").items([
            MenuItem::action("Settings", Settings),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide Canopy", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit Canopy", Quit),
        ]),
    ];
    menus.extend(crate::app_menu::groups(&view).into_iter().map(|(name, rows)| {
        let mut items: Vec<_> = rows.into_iter().map(|row| {
            if row.is_null() { return MenuItem::separator(); }
            let label = row[0].as_str().unwrap().to_owned();
            let command = row[1].as_str().unwrap();
            let item = if row[2].as_object().is_some_and(|args| !args.is_empty()) {
                let binding = CommandBinding { value: serde_json::json!({"command":command,"args":row[2]}).as_object().unwrap().clone() };
                MenuItem::action(label, binding)
            } else {
                let action = ShellAction::new(command.to_owned());
                match command {
                    "terminal.copy" => MenuItem::os_action(label, action, OsAction::Copy),
                    "terminal.paste" => MenuItem::os_action(label, action, OsAction::Paste),
                    "terminal.select_all" => MenuItem::os_action(label, action, OsAction::SelectAll),
                    _ => MenuItem::action(label, action),
                }
            };
            item.checked(row[3] == true)
        }).collect();
        if name == "View" { items.extend([MenuItem::separator(), MenuItem::action("Toggle Full Screen", ToggleFullScreen)]); }
        Menu::new(name).items(items)
    }));
    // Keep Help last; macOS also lists open windows in the Window menu.
    menus.insert(menus.len() - 1, Menu::new("Window").items([MenuItem::action("Minimize", Minimize), MenuItem::action("Zoom", Zoom)]));
    cx.set_menus(menus);
}

struct ActiveView(crate::canvas::View);
impl Global for ActiveView {}

/// Updates the native view checkmark when a canvas view is loaded or changed.
pub fn set_view(view: &crate::canvas::View, cx: &mut App) {
    if cx.try_global::<ActiveView>().is_some_and(|v| &v.0 == view) { return; }
    cx.set_global(ActiveView(view.clone()));
    set_menus(cx);
}

pub fn action(name: &str) -> Option<Box<dyn Action>> {
    match name {
        "app.quit" => Some(Box::new(Quit)),
        "app.hide" => Some(Box::new(Hide)),
        "app.hide_others" => Some(Box::new(HideOthers)),
        "app.show_all" => Some(Box::new(ShowAll)),
        "app.settings" => Some(Box::new(Settings)),
        _ => None,
    }
}
