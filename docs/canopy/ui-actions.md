# UI actions that skip the command registry

Every place in `src/` and `crates/ai-elements` where a click, key, drag or menu item changes
something without going through `run`, `run_as` or a command name. It is the work list for
making every action a command. "missing" rows propose a command; none are added yet.

Line numbers are from 2026-12-30. `cv/` is `src/window/canvas_view/`. A command in the second
table column means the command already does the same thing and the handler calls Rust instead.

Left out: handlers that already run a command, text typed into a field or a program, hover
and scroll position, opening or closing a menu or popup that changes nothing else, and
collapsing a card in the chat. `crates/ai-elements` components only change their own view
state or call back into `src/`. Their one outside effect is copying to the clipboard
(`code_block.rs:60`, `markdown.rs:368`): missing `clipboard.copy {text}`.

## Canvas

| file:line | the user | command |
|---|---|---|
| src/window/canvas_view.rs:5393 | middle, Space or hand drag pans | missing: `canvas.pan {x, y}` |
| src/window/canvas_view.rs:5626 | drags: moves panes and spaces, pans, sizes a selection box | missing: `canvas.pane_move {pane, x, y}`, `canvas.space_move {space, x, y}`, `canvas.select {panes}` |
| src/window/canvas_view.rs:5652, 5668 | drops what was dragged | part of the rows above |
| src/window.rs:6200, cv/keyboard.rs:60 | holds Space to pan | view of `canvas.pan` |
| src/window/canvas_view.rs:5603 | presses empty canvas: leaves the pane, clears the selection | `canvas.leave` |
| src/window/canvas_view.rs:5126, 5205, 6026 | presses another pane: leaves the entered one, selects this one | `canvas.leave`; missing: `canvas.select {panes}` |
| src/window/canvas_view.rs:5193, 5205 | double-clicks a pane: enters it | `canvas.enter` (selected pane only); missing: `canvas.enter {pane}` |
| src/window/canvas_view.rs:5974 | presses a terminal header: raise, select, Shift adds, drag, double-click enters | `canvas.front`, `canvas.enter`; missing: `canvas.select {panes}` |
| src/window/canvas_view.rs:5193 | drags a pane by its header | missing: `canvas.pane_move {pane, x, y}` |
| src/window/canvas_view.rs:5258 | drags a resize grip | missing: `canvas.pane_resize {pane, width, height}` |
| src/window/canvas_view.rs:6056 | presses a pane's body in tile view: focuses it | `pane.focus` |
| src/window/canvas_view.rs:5752 | presses a space card: selects, activates, drags it | `space.select`; missing: `canvas.space_move {space, x, y}` |
| src/window/canvas_view.rs:5752, cv/shell.rs:665, 678 | double-clicks a space card, or picks a space or Home in the strip | `canvas.space`, `canvas.home` |
| src/window/canvas_view.rs:5557 | drops files on the canvas | `preview.open` |
| cv/tile.rs:572 | drags a tile divider | missing: `canvas.tile_resize {divider, ratio}` |
| cv/terminal_header.rs:91 | drags a tile header onto another tile | `pane.swap` |
| cv/wire_view.rs:266, 349, cv/helper_bar.rs:304, 370 | drags or clicks a wire from a handle or Connect | `wire.connect` |
| cv/wire_view.rs:286 | presses Delete with a wire selected | `wire.remove` |
| cv/bar.rs:159 | clears the selection | `canvas.leave` |
| cv/bar.rs:122, 188 | previous and next pane arrows | `canvas.switch` |
| cv/bar.rs:108, 238 | picks a pane in the pane list | missing: `canvas.pane_go {pane}` |
| cv/bar.rs:306, src/window.rs:6220, 6286 | picks or cancels in the pane switcher, cancels a pane drag | missing: `canvas.switch_end {pane?}` |
| cv/visual_pane.rs:163, 174 | double-clicks a visual: opens it live | missing: `canvas.visual_live {pane}` |

## Tabs, sides and window

| file:line | the user | command |
|---|---|---|
| cv/shell.rs:755, 758 | picks the canvas tab | `canvas.tab {index: 1}` |
| cv/shell.rs:762, cv/keyboard.rs:60 | closes the expanded browser tab (also Escape) | `canvas.browser_expand` |
| cv/shell.rs:785 | picks a tab | `panel.show` |
| cv/shell.rs:786 | closes a file tab | `panel.close_tab` |
| cv/shell.rs:786 | closes a docked pane's tab | missing: `panel.close_tab {pane}` |
| cv/shell.rs:792 | drags a tab to a new place | missing: `panel.move_tab {from, to}` |
| cv/shell.rs:486 | drags the files column wider | missing: `panel.resize {side: "files", px}` |
| cv/surface.rs:167 | drags the orchestrator wider | missing: `panel.resize {side: "chat", px}` |
| cv/shell.rs:683 | expands or collapses spaces | missing: `panel.spaces {open}` |
| cv/shell.rs:721, 742 | opens usage or quick commands | missing: `app.tool {name: "usage"\|"quick"}` |
| cv/file_column.rs:84 | searches files | missing: `panel.search {query?}` |
| cv/file_column.rs:110 | picks Files, Changes or Comments | missing: `panel.segment {name}` |
| src/window.rs:5557, 6296, 6310 | drags a layout separator | `layout.resize` |
| src/window.rs:5404, 5472, 5485 | presses inside a layout block: focuses it | `pane.focus` |
| src/window/pane_drag.rs:64, 129 | drags a pane to another place in a tab layout | missing: `pane.move {pane, target, edge?}` |
| src/window/floats.rs:236, 347 | drags a float to another corner | missing: `overlay.move {id, edge, align}` |
| src/window/movable.rs:119, 120, 170 | drags or raises a movable window | missing: `overlay.move {id, x, y}` |
| src/window.rs:5687, 5703, 5718, 5719 | clicks outside an overlay: closes it | `overlay.close` |
| src/window/titlebar.rs:298 | minimize, maximize, close buttons | `window.minimize`, `window.maximize`, `window.close` |
| src/window/titlebar.rs:104, 374, cv/browser.rs:784 | double-clicks a title bar | `window.maximize` |
| src/window/titlebar.rs:104, 351, 374, 411, cv/browser.rs:784 | drags or resizes the window | missing: `window.bounds {x, y, width, height}` |
| src/macos.rs:20-26 | Quit, Hide, Hide others, Show all, Minimize, Zoom menus | `app.quit`, `app.hide`, `app.hide_others`, `app.show_all`, `window.minimize`, `window.maximize` |
| src/macos.rs:27 | Full screen menu | missing: `window.fullscreen {on?}` |

## Terminal

| file:line | the user | command |
|---|---|---|
| src/terminal.rs:2551 | drops files on a terminal: types their paths | missing: `terminal.send {terminal, text}` |
| src/terminal.rs:2562 | drags to select, clicks to move focus | `pane.focus`; missing: `terminal.select {terminal, from, to}` |
| src/terminal.rs:2562 | follows a link: file, address or another terminal | `preview.open`, `canvas.pane_new`, `terminal.peek` |
| src/terminal.rs:2618 | middle-clicks to paste | `terminal.paste` |
| src/terminal.rs:2552 | scrolls | `terminal.scroll` |
| src/find.rs:75 | find bar: next, previous, close | missing: `terminal.search_step {direction}`, `terminal.search_close` |
| cv/viewer.rs:216 | Escape closes a file's find bar | missing: `file.find_close {pane?}` |

## Files, plans, changes and comments

| file:line | the user | command |
|---|---|---|
| src/window/canvas_view.rs:3927 | starts renaming a file in place | `file.rename` (the rename itself) |
| cv/changes_view.rs:379, 484 | folds one file or all files | missing: `changes.fold {path?, folded}` |
| cv/changes_view.rs:742 | picks a file in Changes: shows the pane and scrolls to it | missing: `changes.reveal {path}` |
| cv/changes_view.rs:386 | opens a changed file | `preview.open` |
| cv/changes_view.rs:466 | unified or split | `config.set {key: "changes.view"}` |
| cv/annotate.rs:2022 | shows or hides browser comments | `config.set {key: "browser.show_comments"}` |
| cv/file_view.rs:485, cv/image_pane.rs:281, 297 | selects text or drags a region to comment | `canvas.pane_comment_add` |
| cv/file_view.rs:392, cv/file_comments.rs:443 | selects source, presses Comment | `canvas.pane_comment_add` |
| cv/file_comments.rs:444, src/window/canvas_view.rs:6262 | Ask about a selection or file: fills the chat prompt | missing: `chat.draft {text}` |
| cv/file_comments.rs:191 | opens a comment from the list | `pane.focus`, `preview.open` |
| cv/file_comments.rs:216 | Send all | missing: `canvas.comments_send_all {to?}` |
| cv/file_comments.rs:301, cv/comments_ui.rs:122 | sends one comment, or a pane's | `canvas.pane_comment_send` |
| cv/file_comments.rs:268, 348, cv/file_view.rs:541 | saves a comment's text | missing: `canvas.pane_comment_edit {target, id, text}` |
| cv/file_comments.rs:267 | cancels an edit, dropping an empty draft | missing: `canvas.pane_comment_cancel {target, id}` |
| cv/file_comments.rs:280 | deletes a comment | missing: `canvas.pane_comment_delete {target, id}` |

## Annotate, browser and simulator

| file:line | the user | command |
|---|---|---|
| cv/annotate.rs:2214, 2765, 2793, 2797, 2805, 2822 | tool, color, width, undo, redo, send, close | `canvas.annotate_action`, `canvas.annotate_send` |
| cv/annotate.rs:2280 | draws a mark or picks an element | missing: `canvas.annotate_add {pane, mark}` |
| cv/annotate.rs:2677, 2214 | saves a mark's text | part of `canvas.annotate_add` |
| cv/annotate.rs:2326, 2343 | edits a mark | missing: `canvas.annotate_edit {pane, index, text}` |
| cv/annotate.rs:2332, 2214 | deletes a mark | missing: `canvas.annotate_delete {pane, index}` |
| cv/annotate.rs:2671 | copies an element reference | missing: `clipboard.copy {text}` |
| cv/browser.rs:695 | wakes a resting page | missing: `canvas.browser_wake {pane}` |
| cv/browser_cef.rs:312-384 | clicks, types and scrolls in a page | page input, not a command |
| cv/sim/phone.rs:337 | picks a device for a pane | missing: `canvas.sim_point {pane, udid}` |
| cv/sim/phone.rs:366-388, 415 | pairs a phone over Wi-Fi: start, code, QR, cancel | missing: `canvas.sim_pair {pane, step, code?}` |
| cv/sim/phone.rs:400 | dismisses the phone explanation | missing: `canvas.sim_explained` |
| cv/sim/agent.rs:295, 306 | gives, takes or cuts off agent control | `canvas.sim_control` |
| cv/sim_screen.rs:724-730 | presses a hardware button | `canvas.sim_press` |
| cv/sim_screen.rs:776, 789-793 | touches, swipes, scrolls and types on the screen | `canvas.sim_input` |

## Orchestrator chat

| file:line | the user | command |
|---|---|---|
| src/window/chat_view.rs:759 | picks a microphone | `config.set` |
| src/window/chat_view.rs:751, 764, cv/file_comments.rs mic button | starts or stops dictation | `voice.toggle`; missing: `voice.toggle {target}` for a comment |
| src/window/chat_view.rs:913 | copies a message | missing: `clipboard.copy {text}` |
