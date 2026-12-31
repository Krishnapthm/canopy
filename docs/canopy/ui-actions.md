# UI actions that skip the command registry

Every place in `src/` and `crates/ai-elements` where a click, key, drag or menu item changes
something without going through `run`, `run_as` or a command name. It is the work list for
making every action a command. A row names the command that does the same thing, or "not needed"
and why. `tests/ui_actions.rs` counts, per file, the click handlers that name no command, and fails
when a count grows.

Line numbers are from before the commands were added. `cv/` is `src/window/canvas_view/`. A handler
either runs the command, or (a drag, and a press that starts one) calls the function the command
does. A row naming a command that already existed may still call Rust directly.

Left out: handlers that already run a command, text typed into a field or a program, hover
and scroll position, opening or closing a menu or popup that changes nothing else, and
collapsing a card in the chat. `crates/ai-elements` components only change their own view
state or call back into `src/`. Their one outside effect is copying to the clipboard
(`code_block.rs:60`, `markdown.rs:368`): not needed, it puts text the user is looking at on
their own clipboard.

## Canvas

| file:line | the user | command |
|---|---|---|
| src/window/canvas_view.rs:5393 | middle, Space or hand drag pans | not needed: moves only the camera; `canvas.go`, `canvas.fit`, `canvas.space` and `canvas.pane_go` reach any place |
| src/window/canvas_view.rs:5626 | drags: moves panes and spaces, pans, sizes a selection box | `canvas.pane_move`, `canvas.space_move`, `canvas.select` |
| src/window/canvas_view.rs:5652, 5668 | drops what was dragged | part of the rows above |
| src/window.rs:6200, cv/keyboard.rs:60 | holds Space to pan | not needed: the same pan as above |
| src/window/canvas_view.rs:5603 | presses empty canvas: leaves the pane, clears the selection | `canvas.leave` |
| src/window/canvas_view.rs:5126, 5205, 6026 | presses another pane: leaves the entered one, selects this one | `canvas.leave`; `canvas.select` |
| src/window/canvas_view.rs:5193, 5205 | double-clicks a pane: enters it | `canvas.enter {pane}` |
| src/window/canvas_view.rs:5974 | presses a terminal header: raise, select, Shift adds, drag, double-click enters | `canvas.front`, `canvas.enter`; `canvas.select` |
| src/window/canvas_view.rs:5193 | drags a pane by its header | `canvas.pane_move` |
| src/window/canvas_view.rs:5258 | drags a resize grip | `canvas.pane_resize` |
| src/window/canvas_view.rs:6056 | presses a pane's body in tile view: focuses it | `pane.focus` |
| src/window/canvas_view.rs:5752 | presses a space card: selects, activates, drags it | `space.select`; `canvas.space_move` |
| src/window/canvas_view.rs:5752, cv/shell.rs:665, 678 | double-clicks a space card, or picks a space or Home in the strip | `canvas.space`, `canvas.home` |
| src/window/canvas_view.rs:5557 | drops files on the canvas | `preview.open` |
| cv/tile.rs:572 | drags a tile divider | not needed: sizes cells of a temporary grid for the eye; a divider has no id to name |
| cv/terminal_header.rs:91 | drags a tile header onto another tile | `pane.swap` |
| cv/wire_view.rs:266, 349, cv/helper_bar.rs:304, 370 | drags or clicks a wire from a handle or Connect | `wire.connect` |
| cv/wire_view.rs:286 | presses Delete with a wire selected | `wire.remove` |
| cv/bar.rs:159 | clears the selection | `canvas.leave` |
| cv/bar.rs:122, 188 | previous and next pane arrows | `canvas.switch` |
| cv/bar.rs:108, 238 | picks a pane in the pane list | `canvas.pane_go` |
| cv/bar.rs:306, src/window.rs:6220, 6286 | picks or cancels in the pane switcher, cancels a pane drag | not needed: a held-key switcher; `canvas.pane_go` picks a pane directly |
| cv/visual_pane.rs:163, 174 | double-clicks a visual: opens it live | `canvas.visual_live` |
| cv/viewer.rs (`plan_changes_button`) | presses a plan's Changes button | not needed: only keeps the press from starting a pane drag; the click runs `plan.changes` |
| cv/dock.rs (`docked_panel`) | right-clicks a terminal tab's header | not needed: only opens the pane's menu, whose rows run commands |

## Tabs, sides and window

| file:line | the user | command |
|---|---|---|
| cv/shell.rs:755, 758 | picks the canvas tab | `canvas.tab {index: 1}` |
| cv/shell.rs:762, cv/keyboard.rs:60 | closes the expanded browser tab (also Escape) | `canvas.browser_expand` |
| cv/shell.rs:785 | picks a tab | `panel.show` |
| cv/shell.rs:786 | closes a file tab | `panel.close_tab` |
| cv/shell.rs:786 | closes a docked pane's tab | `panel.close_tab {pane}` |
| cv/shell.rs:792 | drags a tab to a new place | `panel.move_tab` |
| cv/shell.rs:486 | drags the files column wider | `panel.resize` |
| cv/surface.rs:167 | drags the orchestrator wider | `panel.resize` |
| cv/shell.rs:683 | expands or collapses spaces | `panel.spaces` |
| cv/shell.rs:721, 742 | opens usage or quick commands | `usage.open`, `quick_commands.open` |
| cv/file_column.rs:84 | searches files | not needed: text typed into a field |
| cv/file_column.rs:110 | picks Files, Changes or Comments | `panel.segment` |
| src/window.rs:5557, 6296, 6310 | drags a layout separator | `layout.resize` |
| src/window.rs:5404, 5472, 5485 | presses inside a layout block: focuses it | `pane.focus` |
| src/window/pane_drag.rs:64, 129 | drags a pane to another place in a tab layout | `pane.move` |
| src/window/floats.rs:236, 347 | drags a float to another corner | not needed: where a popup sits on screen, pointer placement only |
| src/window/movable.rs:119, 120, 170 | drags or raises a movable window | not needed: where a window sits, pointer placement only |
| src/window.rs:5687, 5703, 5718, 5719 | clicks outside an overlay: closes it | `overlay.close` |
| src/window/titlebar.rs:298 | minimize, maximize, close buttons | `window.minimize`, `window.maximize`, `window.close` |
| src/window/titlebar.rs:104, 374, cv/browser.rs:784 | double-clicks a title bar | `window.maximize` |
| src/window/titlebar.rs:104, 351, 374, 411, cv/browser.rs:784 | drags or resizes the window | not needed: the system moves and sizes windows |
| src/macos.rs:20-26 | Quit, Hide, Hide others, Show all, Minimize, Zoom menus | `app.quit`, `app.hide`, `app.hide_others`, `app.show_all`, `window.minimize`, `window.maximize` |
| src/macos.rs:27 | Full screen menu | `window.fullscreen` (the menu stays native: it acts on whichever window is active) |

## Terminal

| file:line | the user | command |
|---|---|---|
| src/terminal.rs:2551 | drops files on a terminal: types their paths | not needed: types into a program; agents use `agent.send`, and a raw typing command would be new power |
| src/terminal.rs:2562 | drags to select, clicks to move focus | `pane.focus`; not needed: text selection |
| src/terminal.rs:2562 | follows a link: file, address or another terminal | `preview.open`, `canvas.pane_new`, `terminal.peek` |
| src/terminal.rs:2618 | middle-clicks to paste | `terminal.paste` |
| src/terminal.rs:2552 | scrolls | `terminal.scroll` |
| src/find.rs:75 | find bar: next, previous, close | not needed: moves the highlight in the user's own find bar; agents read output |
| cv/viewer.rs:216 | Escape closes a file's find bar | not needed: closes the user's own find bar |

## Files, plans, changes and comments

| file:line | the user | command |
|---|---|---|
| src/window/canvas_view.rs:3927 | starts renaming a file in place | `file.rename` (the rename itself) |
| cv/changes_view.rs:379, 484 | folds one file or all files | not needed: folding a card is view state |
| cv/changes_view.rs:742 | picks a file in Changes: shows the pane and scrolls to it | `changes.reveal` |
| cv/changes_view.rs:386 | opens a changed file | `preview.open` |
| cv/changes_view.rs:466 | unified or split | `config.set {key: "changes.view"}` |
| cv/annotate.rs:2022 | shows or hides browser comments | `config.set {key: "browser.show_comments"}` |
| cv/file_view.rs:485, cv/image_pane.rs:281, 297 | selects text or drags a region to comment | `canvas.pane_comment_add` |
| cv/file_view.rs:392, cv/file_comments.rs:443 | selects source, presses Comment | `canvas.pane_comment_add` |
| cv/file_comments.rs:444, src/window/canvas_view.rs:6262 | Ask about a selection or file: fills the chat prompt | `chat.draft` |
| cv/file_comments.rs:191 | opens a comment from the list | `pane.focus`, `preview.open` |
| cv/file_comments.rs:216 | Send all | `canvas.comments_send_all` |
| cv/file_comments.rs:301, cv/comments_ui.rs:122 | sends one comment, or a pane's | `canvas.pane_comment_send` |
| cv/file_comments.rs:268, 348, cv/file_view.rs:541 | saves a comment's text | `canvas.pane_comment_edit` |
| cv/file_comments.rs:267 | cancels an edit, dropping an empty draft | not needed: closes the editor, dropping only a draft with nothing saved |
| cv/file_comments.rs:280 | deletes a comment | `canvas.pane_comment_delete` |

## Annotate, browser and simulator

| file:line | the user | command |
|---|---|---|
| cv/annotate.rs:2214, 2765, 2793, 2797, 2805, 2822 | tool, color, width, undo, redo, send, close | `canvas.annotate_action`, `canvas.annotate_send` |
| cv/annotate.rs:2280 | draws a mark or picks an element | not needed: freehand drawing is the user's message to the agent |
| cv/annotate.rs:2677, 2214 | saves a mark's text | not needed: text typed into a field |
| cv/annotate.rs:2326, 2343 | edits a mark | not needed: opens a text field on the mark |
| cv/annotate.rs:2332, 2214 | deletes a mark | `canvas.annotate_delete` |
| cv/annotate.rs:2671 | copies an element reference | not needed: the user's own clipboard |
| cv/browser.rs:695 | wakes a resting page | `canvas.browser_wake` |
| cv/browser_cef.rs:312-384 | clicks, types and scrolls in a page | page input, not a command |
| cv/sim/phone.rs:337 | picks a device for a pane | `canvas.sim_point` |
| cv/sim/phone.rs:366-388, 415 | pairs a phone over Wi-Fi: start, code, QR, cancel | `canvas.pane_new {kind: "phone"}` shows the QR code; the scan, and the typed code, stay the user's |
| cv/sim/phone.rs:400 | dismisses the phone explanation | not needed: dismisses a one-time explanation |
| cv/sim/agent.rs:295, 306 | gives, takes or cuts off agent control | `canvas.sim_control` |
| cv/sim_screen.rs:724-730 | presses a hardware button | `canvas.sim_press` |
| cv/sim_screen.rs:776, 789-793 | touches, swipes, scrolls and types on the screen | `canvas.sim_input` |

## Orchestrator chat

| file:line | the user | command |
|---|---|---|
| src/window/chat_view.rs:759 | picks a microphone | `config.set` |
| src/window/chat_view.rs:751, 764, cv/file_comments.rs mic button | starts or stops dictation | `voice.toggle`; not needed for a comment: dictation into a focused field |
| src/window/chat_view.rs:913 | copies a message | not needed: the user's own clipboard |
