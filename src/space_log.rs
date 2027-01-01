//! Temporary: finds where Canopy loses a press of Space. Remove it once the cause is known.
//!
//! Only Space is recorded, never another key, in `space-key.log` in Canopy's home. One press makes
//! up to three lines, and the last one says how far it got:
//! - `arrived`: the press is in this process. Lists what has the keyboard and any menu item on bare Space.
//! - `canopy`: it got past the menus into the window, and whether the canvas took it.
//! - `terminal`: a terminal took it, and how many bytes that made.
//!
//! A web page that has the keyboard takes the press itself, so only `arrived` shows.
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, msg_send};
use objc2_app_kit::{NSApplication, NSEvent, NSEventMask, NSEventModifierFlags, NSMenu};
use std::io::Write;

/// The macOS hardware key code of Space.
const SPACE: u16 = 49;
const MAX_BYTES: u64 = 1 << 20;

/// Adds one line. A full file starts over.
pub fn note(line: std::fmt::Arguments) {
    // Tests press Space too, and some run without a home of their own.
    if cfg!(test) { return; }
    let path = crate::mods::app_dir().join("space-key.log");
    let full = std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES);
    let file = std::fs::OpenOptions::new().create(true).write(true).append(!full).truncate(full).open(path);
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    if let Ok(mut file) = file { let _ = writeln!(file, "{}.{:03} {line}", at.as_secs(), at.subsec_millis()); }
}

/// Watches Space for as long as the app runs, before the menus see it. The event goes on unchanged.
pub fn watch() {
    let handler = block2::RcBlock::new(|event: std::ptr::NonNull<NSEvent>| {
        // SAFETY: AppKit passes a live event for the length of this call.
        let e = unsafe { event.as_ref() };
        if e.keyCode() == SPACE && !e.isARepeat() { arrived(e); }
        event.as_ptr()
    });
    // SAFETY: a local monitor sees only this application's events and returns them unchanged.
    let monitor = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &handler) };
    // Never removed, so the token is not kept.
    std::mem::forget(monitor);
}

fn arrived(event: &NSEvent) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    // SAFETY: both getters return an object or nil, and nil is `None`.
    let keyboard: Option<Retained<AnyObject>> = unsafe {
        let window: Option<Retained<AnyObject>> = msg_send![&*app, keyWindow];
        window.and_then(|window| msg_send![&*window, firstResponder])
    };
    let keyboard = keyboard.map_or("nothing".into(), |view| view.class().name().to_string_lossy().into_owned());
    let mut taken = vec![];
    if let Some(menu) = app.mainMenu() { bare_space(&menu, &mut taken); }
    note(format_args!("arrived modifiers={:#x} keyboard={keyboard} menu_items_on_space={taken:?}", event.modifierFlags().0));
}

/// The items of `menu` and its submenus that bare Space would run.
fn bare_space(menu: &NSMenu, taken: &mut Vec<String>) {
    let held = NSEventModifierFlags::Command | NSEventModifierFlags::Control | NSEventModifierFlags::Option | NSEventModifierFlags::Shift | NSEventModifierFlags::Function;
    for item in menu.itemArray() {
        if item.keyEquivalent().to_string() == " " && !item.keyEquivalentModifierMask().intersects(held) { taken.push(item.title().to_string()); }
        if let Some(submenu) = item.submenu() { bare_space(&submenu, taken); }
    }
}
