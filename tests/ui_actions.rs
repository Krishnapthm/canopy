//! A click that changes something runs a command, so an agent can do it too. This scans the
//! source for click handlers that name none and fails when a file gains one.
//! docs/canopy/ui-actions.md is the list behind the numbers.

use std::{collections::BTreeMap, fs, path::Path};

const HANDLERS: [&str; 6] = [".on_click(", ".on_mouse_down(", ".on_drop(", ".on_drop::<", ".on_resize(", ".on_pick("];
/// What shows that a handler names a command.
const RUNS: [&str; 5] = ["run(", "run_as(", "run_key(", "dispatch(", "Request::Run"];

/// Handlers naming no command, by file. Lower a number when you wire one up; never raise it
/// without adding the reason to docs/canopy/ui-actions.md.
const ALLOWED: &[(&str, usize)] = &[
    ("src/find.rs", 2),
    ("src/mods/components.rs", 5),
    ("src/terminal.rs", 4),
    ("src/window/canvas_view/annotate.rs", 16),
    ("src/window/canvas_view/bar.rs", 8),
    ("src/window/canvas_view/browser.rs", 10),
    ("src/window/canvas_view/browser_cef.rs", 1),
    ("src/window/canvas_view/changes_view.rs", 4),
    ("src/window/canvas_view/comments_ui.rs", 2),
    ("src/window/canvas_view/dock.rs", 4),
    ("src/window/canvas_view/file_column.rs", 5),
    ("src/window/canvas_view/file_comments.rs", 11),
    ("src/window/canvas_view/file_view.rs", 1),
    ("src/window/canvas_view/helper_bar.rs", 2),
    ("src/window/canvas_view/image_pane.rs", 1),
    ("src/window/canvas_view/pdf.rs", 1),
    ("src/window/canvas_view/shell.rs", 16),
    ("src/window/canvas_view/sim/agent.rs", 3),
    ("src/window/canvas_view/sim/phone.rs", 4),
    ("src/window/canvas_view/sim_screen.rs", 2),
    ("src/window/canvas_view/surface.rs", 3),
    ("src/window/canvas_view/terminal_header.rs", 1),
    ("src/window/canvas_view/tile.rs", 1),
    ("src/window/canvas_view/viewer.rs", 1),
    ("src/window/canvas_view/wire_view.rs", 2),
    ("src/window/chat_view.rs", 7),
    ("src/window/floats.rs", 1),
    ("src/window/movable.rs", 1),
    ("src/window/pane_drag.rs", 1),
    ("src/window/titlebar.rs", 6),
    ("src/window.rs", 5),
];

/// The argument list opening at `at`, skipping strings and line comments.
fn arguments(source: &str, at: usize) -> &str {
    let bytes = source.as_bytes();
    let (mut i, mut depth) = (at, 0);
    while i < bytes.len() {
        match bytes[i] {
            b'"' => { i += 1; while i < bytes.len() && bytes[i] != b'"' { i += 1 + usize::from(bytes[i] == b'\\'); } }
            b'\'' if bytes.get(i + 2) == Some(&b'\'') => i += 2,
            b'/' if bytes.get(i + 1) == Some(&b'/') => while i < bytes.len() && bytes[i] != b'\n' { i += 1; },
            b'(' => depth += 1,
            b')' => { depth -= 1; if depth == 0 { return &source[at..i]; } }
            _ => {}
        }
        i += 1;
    }
    &source[at..]
}

fn count(source: &str) -> usize {
    // Test modules close a file; their clicks are simulated ones.
    let source = source.split("\n#[cfg(test)]\nmod ").next().unwrap_or(source);
    HANDLERS.iter().flat_map(|handler| source.match_indices(handler))
        .filter(|(at, handler)| {
            let Some(open) = source[at + handler.len() - 1..].find('(') else { return false };
            let body = arguments(source, at + handler.len() - 1 + open);
            !RUNS.iter().any(|run| body.contains(run))
        })
        .count()
}

fn scan(folder: &Path, root: &Path, found: &mut BTreeMap<String, usize>) {
    for entry in fs::read_dir(folder).expect("source folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan(&path, root, found);
        } else if path.extension().is_some_and(|e| e == "rs") && !path.to_string_lossy().ends_with("tests.rs") {
            let n = count(&fs::read_to_string(&path).expect("source file"));
            if n > 0 { found.insert(path.strip_prefix(root).expect("under the root").display().to_string(), n); }
        }
    }
}

#[test]
fn no_new_click_skips_the_commands() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = BTreeMap::new();
    scan(&root.join("src"), root, &mut found);
    let allowed: BTreeMap<&str, usize> = ALLOWED.iter().copied().collect();
    let grown: Vec<String> = found.iter().filter(|(file, n)| **n > allowed.get(file.as_str()).copied().unwrap_or(0))
        .map(|(file, n)| format!("    (\"{file}\", {n}), // was {}", allowed.get(file.as_str()).copied().unwrap_or(0))).collect();
    assert!(grown.is_empty(), "a click handler names no command:\n{}\nHave it call self.run(\"<command>\", ..) (src/commands.rs). If it changes nothing an agent could want, say why in docs/canopy/ui-actions.md and raise the number in tests/ui_actions.rs.", grown.join("\n"));
}

#[test]
fn the_scan_tells_the_two_apart() {
    assert_eq!(count(r#"a.on_click(move |_| this.run("x.y", json!(")"), w, cx))"#), 0);
    assert_eq!(count("a.on_mouse_down(Left, |_, _| this.open = true)\n.on_click(go)"), 2);
}
