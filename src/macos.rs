// Modified for Canopy.
use crate::keys::CommandBinding;
use gpui::*;
use gpui_shell::action::ShellAction;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSColor, NSFont, NSImage, NSMenu, NSMenuDelegate,
    NSMenuItem, NSMenuItemBadge, NSProgressIndicator, NSProgressIndicatorStyle, NSTextField, NSView,
    NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::{NSData, NSPoint, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString, NSTimer, ns_string};

actions!(herdr, [Quit, Hide, HideOthers, ShowAll, Settings, Minimize, Zoom, ToggleFullScreen]);

pub fn init(cx: &mut App, run_in_background: bool) {
    let status_item = create_status_item(cx, run_in_background);
    cx.set_global(BackgroundMode { enabled: run_in_background, status_item });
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

struct BackgroundMode {
    enabled: bool,
    status_item: Option<(Retained<NSStatusItem>, Retained<StatusTarget>)>,
}
impl Global for BackgroundMode {}

pub(crate) fn background_enabled(cx: &App) -> bool {
    cx.try_global::<BackgroundMode>().is_some_and(|mode| mode.enabled)
}

/// Update the status item when a valid settings.json change is applied.
pub(crate) fn set_background_enabled(enabled: bool, cx: &mut App) {
    let Some(mode) = cx.try_global::<BackgroundMode>() else { return };
    if mode.enabled == enabled { return; }
    let mode = cx.global_mut::<BackgroundMode>();
    mode.enabled = enabled;
    if let Some((item, _)) = &mode.status_item {
        item.setVisible(enabled);
    }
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

        #[unsafe(method(quitCanopy:))]
        fn quit_canopy(&self, _: &NSObject) {
            self.ivars().update(|cx| cx.quit());
        }
    }
);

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

impl StatusTarget {
    /// Read every agent's usage into the menu, followed by the app items.
    fn fill(&self, menu: &NSMenu) {
        let mtm = self.mtm();
        menu.removeAllItems();
        let readings = crate::usage::readings();
        for reading in &readings {
            menu.addItem(&header_item(&reading.name, mtm));
            if let Some(hint) = reading.hint() {
                let item = NSMenuItem::new(mtm);
                item.setTitle(&NSString::from_str(&hint));
                item.setEnabled(false);
                menu.addItem(&item);
            }
            for limit in reading.limits() {
                menu.addItem(&limit_item(&limit, mtm));
            }
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        if !readings.is_empty() {
            let refresh = unsafe {
                menu.addItemWithTitle_action_keyEquivalent(ns_string!("Refresh"), Some(sel!(refreshUsage:)), ns_string!(""))
            };
            unsafe { refresh.setTarget(Some(self)) };
            // The pill tag on the right, as macOS draws it from macOS 14.
            if let Some(updated) = crate::usage::updated_text(&readings)
                && objc2::available!(macos = 14.0)
            {
                let badge = NSMenuItemBadge::initWithString(NSMenuItemBadge::alloc(), &NSString::from_str(&updated));
                refresh.setBadge(Some(&badge));
            }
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

fn create_status_item(
    cx: &App,
    visible: bool,
) -> Option<(Retained<NSStatusItem>, Retained<StatusTarget>)> {
    let mtm = MainThreadMarker::new().expect("macOS status item runs on the main thread");
    let data = NSData::with_bytes(include_bytes!("../assets/icons/canopy-status.pdf"));
    let image = NSImage::initWithData(NSImage::alloc(), &data)?;
    image.setSize(NSSize::new(18.0, 18.0 * 832.0 / 892.0));
    image.setTemplate(true);
    image.setAccessibilityDescription(Some(ns_string!("Canopy")));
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
    item.setVisible(visible);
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
