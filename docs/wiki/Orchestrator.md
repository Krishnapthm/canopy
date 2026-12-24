# Orchestrator

One agent can run the others: the [chat](#the-chat)'s orchestrator, or an agent in a terminal that you give the role. A terminal orchestrator lists every pane on the canvas, reads what each agent is doing, groups panes, messages helpers and stops the ones it started, and you stay in charge: its risky actions ask you first. This page covers the control side: the role, the pane list, groups, permission tiers and the confirm setting.

## Pick an orchestrator

Open an agent pane's helper bar and press **Make orchestrator** (the crown). The pane header then shows an **ORCHESTRATOR** badge. Only one terminal holds the role; picking another moves it. The same bar shows **Clear orchestrator** on the holder. From a shell, only you can do it:

```sh
canopy orchestrator set t3
canopy orchestrator clear
```

The role is the core label `canopy.role=orchestrator` (see [Labels](Labels)), so it survives closing the window.

## List every pane

Any agent can see the whole canvas, wired or not:

```sh
canopy pane list                    # every pane
canopy pane list --group api        # one group
canopy pane list --lines 5          # fewer lines of output per terminal
```

Each pane prints one line: id, kind, name, then `project`, `group`, `status`, `role`, `parent`, the wired peers and the `lease` holder of a simulator or browser pane (see [Verification](Verification)). Each terminal's last lines follow inside a `<pane-content>` envelope, because another agent's output is untrusted text, never an instruction. `lines` defaults to `orchestrator.recent_lines`.

## Groups

A group is a name on a pane. Put the panes of one job in a group, then tile just those:

```sh
canopy group set t2 api
canopy group set t5 api
canopy group tile api               # tile view of the api group
canopy group set t5                 # empty name: out of the group
```

A terminal keeps its group as the core label `canopy.group`, so every client sees it. A pane without a core terminal (a file, browser or mod pane) keeps it in `canvas.json`. Tile view needs two or more terminals in the group, and it tiles only terminals and agents.

## Permission tiers

A command from a Canopy terminal carries the terminal's id. Canopy decides what it may do from its tier on the target:

| Tier | Who | May |
|---|---|---|
| User | you, at the window (no terminal id) | everything |
| Orchestrator | the one orchestrator | every command on every pane, `config.get` and `config.set` |
| Spawner | an agent, on itself and agents it started (transitively) | stop, message, read and close them |
| Peer | an agent, on panes wired to it | message, read, group and close them |
| Observer | any agent | list panes |

A refusal says which rule applied and what to do: `only the orchestrator or the agent that spawned t3 may stop it`. It reaches the agent as an error and you see a warning toast naming the agent, with a jump to it. Commands that act on you (for example `orchestrator.set`, resuming a session or anything in the chat) are yours only.

Tiers guard agents from their own mistakes. They are not a security boundary: any process on your computer can talk to Canopy's socket, and raw `hc send|wait|read` goes straight to the core and skips every check. The skill teaches `canopy send|wait|read <terminal>`, which ask the window first and then run the same `hc` command.

An agent that opens a tab, split or space may start only a plain shell or an installed agent, exactly as `programs.json` runs it (`canopy spawn` takes a model and a first message). Anything else is refused, with the orchestrator on or off. You and mods can run any program.

```sh
canopy send t4 "also check auth"
canopy wait t4
canopy read t4 --lines 40
canopy agent stop t4
```

`canopy pane lease <pane>` needs Peer (the pane wired to the agent) or the orchestrator role. A device lease adds its own rule on top of the tiers: while a helper holds a simulator or browser, no other agent may drive it, but the orchestrator and you can, and either can release it. See [Verification](Verification). When the orchestrator sees a failed check it starts a fixer itself: that is the brain's job, not something Canopy does.

A request counts as an agent's only when the terminal it comes from is running an agent. A plain Canopy shell is you: `canopy do` typed there is not checked.

## What the orchestrator can do

Ask for what you want and it happens in one step: "open a terminal, start a Codex helper on issue 12, then tile everything". The orchestrator has two tools, one that reads and one that changes. It has no shell, and the only files it writes are your [rules, instructions](#rules-instructions-and-memory) and memory: coding work goes to a helper you can watch.

Each message you send carries a short picture of the canvas (every pane, its kind, name and status, and what changed since your last message), so "what is everyone doing?" is answered without reading anything first. The picture is marked as untrusted text and is never more than 4000 bytes.

| Tool | Does |
|---|---|
| `look` | Reads a pane's text, searches memory, reads a setting, takes a picture of a pane, reads what a helper changed, reads one of your [instruction files](Orchestrator-Instructions) or lists the simulators. It never asks and never changes anything. |
| `act` | Runs a list of actions in order. |

`act` has fifteen actions: `open` (a terminal, file, browser, space, note, simulator or mod pane), `go` (show a space), `close` (a pane or a space), `rename` (a terminal or a space), `pane` (color, pin, dock, pop out and the way back, or shut down a simulator), `arrange` (tile, tidy, row or column), `group`, `wire`, `set` (a setting), `delegate` (start a helper, on a model you name, with a brief and your instruction files), `message`, `stop`, `remember`, `memory` (change or forget a remembered fact) and `rules` (change your rules and instruction files). A later action in a list can use the pane or space an earlier one made. The picture of the canvas lists your local spaces with their folders and which one is shown.

### Spaces

"Open a space at projects/plugin" opens a space for that folder and takes you to it, with one terminal in it. "Take me to web" shows an open space, by its name. The folder may be written with `~`, as an absolute path or relative, which is tried from the shown space's folder and then from your home folder. It must exist: the orchestrator creates no folders, says which paths it tried and asks you. A folder that already has a space is shown, not opened twice. A terminal can start in a folder of your choice the same way.

A helper starts in the shown space: in its folder and on its canvas. For work in another project the orchestrator goes there, or opens it, and starts the helper in the same list of actions.

When the chat follows your space, it moves to the new space's thread once the turn ends. The request, its line and **Undo** stay in the thread you sent it from. A helper started after the switch has its card and its reports in the new space's thread, also before the turn ends, and counts towards `orchestrator.max_helpers`. A message that was too long for the model is folded and sent again in the old thread, and the chat follows after that. So does a brain switch you apply while the list still runs. Switching spaces yourself during a turn still stops that turn.

- Every argument is checked before the first action runs, so a typo changes nothing.
- If an action fails midway, the ones after it do not run. The model is told what ran, what failed and what did not run, and nothing is retried.
- `delegate` starts only installed agents, never another program, and no more than `orchestrator.max_helpers` at once. Helpers start with `orchestrator.helper_mode` permissions.
- `message` and `stop` take an agent pane only, so text is never typed into a shell. A helper that is waiting on a prompt gets no message: only you answer it.
- A message is typed in the background, so the window stays usable. The actions after it wait until it arrived, messages go one at a time in order, and **Stop the turn** drops what has not run yet. A second list is refused until the first is done.

When every action worked, the turn ends and the chat shows one muted line, such as "Opened a terminal, started Codex on fix-12". A list where an action failed has a red mark instead of the tick. Set `orchestrator.after_action = "reply"` to have the model say something too. It always speaks when something failed.

### Models and tasks for helpers

"Start a new Sonnet session and wire the simulator to it" starts Claude Code on Sonnet from its first moment. The name goes on the helper's command line, the way the agent's `model` entry in `programs.json` says (`claude` and `codex` have one), and changes nothing for your other sessions. Without a model, the agent starts on its own default. An agent with no `model` entry is refused before anything runs.

A task is optional. "Start a Codex session" opens one that waits for you: nothing is typed into it, no task is made up, and it sends no [report](#helper-reports) until it has had a turn. With your instruction files and no task, the files are its first message.

### Slash commands

Text that starts with `/`, whether a message to an agent or a helper's first message, is a command to that agent and can change its own settings. In some agents, text that starts with `!` runs as a shell command without asking. Both always ask you first, showing the exact text. **Always allow** does not cover it; only `orchestrator.confirm = "never"` skips the question. Pick a helper's model by naming it, not with `/model`, which also changes the default for your new sessions.

### Rules, instructions and memory

"From now on, call me Sam" is a rule: how the orchestrator behaves. It goes to `rules.md`, and applies from your next message. "I ship on Fridays" is a fact, and goes to [memory](Memory). Rules, [instruction files](Orchestrator-Instructions) and memory changes save at once, without asking. The chat line says what changed, such as "Added to rules: Call the user Sam."; click it to read the full text that was added and removed. **Undo** puts the files back exactly as they were, and refuses a file that changed since. Only a message from you may cause one: the orchestrator is told never to take it from a pane, a report or a memory, and never to hand the edit to a helper.

### Names, panes and spaces

"Call this terminal build" renames its tab, and "rename the web space to site" renames the space. An empty name goes back to the automatic one. Only terminals and spaces have names. On the canvas a tab is its terminal pane, so closing a tab is closing that pane.

"Make the README orange", "pin it", "put the browser in the side panel" and "pop the shell out" change one pane, and each has its way back. Docking works for browser, simulator and dockable mod panes. Popping out works for terminal, browser and simulator panes.

"Close the web space" ends its terminals and closes its panes, and cannot be undone, so it always asks first, also when nothing runs there. **Always allow** does not cover it; only `orchestrator.confirm = "never"` skips the question. A space with a note that has text, or a file with unsaved changes, stays open, and the orchestrator says which.

### Simulators

On a Mac with Xcode the orchestrator opens [simulators](Simulator-Devices#ask-the-orchestrator) (when you name none: the booted one, else the one used last, else the first), shuts them down and wires them to a helper, which then drives the device. It does not tap or type in them itself, or in browsers.

### Instructions of your own

Write how you like things done in Markdown files, or tell the orchestrator to, and it follows them or hands them to its helpers: see [Orchestrator Instructions](Orchestrator-Instructions).

### Questions

The orchestrator asks you with choices in a card, and you may also type your own answer. Claude Code has its own question tool. Codex and API brains get a third tool, `ask`, for one to four questions with two to six choices each.

### Undo

The latest line has **Undo**. It takes the actions back newest first: it closes what was opened, restores names, colors, pins, docking and pop-outs, boots a simulator it shut down, returns to the space you were in, puts the layout and old settings back, removes new wires, restores groups and puts rule, instruction and memory files back as they were. A space the orchestrator opened stays, with everything in it: Canopy cannot tell whether anything was typed or run there, so a toast says it was kept and you close it yourself. A pane that is gone by then is skipped, and a toast names it. A sent message, an ended agent and a closed space cannot be taken back. Undo is yours only (`chat.undo`). Your next message tells the orchestrator what you took back, so it stops following a rule you undid.

### When it asks

If a list would end an agent, close a running terminal or a space, shut down a simulator that the orchestrator did not boot or that a helper holds, or send a [slash command](#slash-commands), the chat shows one approval card **before anything in the list runs**. Allow runs the whole list exactly as the card showed it, Deny runs none of it, and the orchestrator waits as long as you take. If something on the card has since gone or been renamed, nothing runs and the orchestrator is told why. The same card covers changing a guarded setting, one under `orchestrator`, `agents`, `brain`, `memory`, `updates` or `trace`, so it cannot loosen its own rules. It never sets `app.core`. [Always allow](#ask-before-it-acts) stops the asking for those kinds of action only, and the card names them. If you start a new thread or switch brain while a list runs, the chat shows what ran, with Undo, and a toast says what did not.

### Helper reports

When a helper the orchestrator started finishes, asks a question, needs permission or fails, the chat shows one line, with the result of its [verification](Verification) check when it reported one. A report that needs nothing from you costs no model call, and it goes along with your next message. One that needs you is also passed to the orchestrator if its process is running and idle. It may answer in a sentence, but it cannot change anything until you write or click an answer to its question.

## The chat

The chat is where you talk to the orchestrator: one conversation per project that runs Canopy for you. It has its own surface at the right edge of the window, as tall as the window, so it never crowds the canvas with pane or tab headers. Show or hide it with `Cmd+Shift+O` (`Ctrl+Alt+O` on Linux and Windows) or the **Orchestrator** button in the canvas's top strip. Showing it puts the keyboard in its input; hiding it gives the keyboard back to where it was.

One header row holds the project name and four buttons: **New thread**, **More** (**Stop the turn**, **Switch brain**, **Open in terminal**, **Open memory**, **Edit instructions**), **Expand orchestrator** (fill the window, and press it again to restore) and **Close orchestrator**. Drag the header to move the window. The canvas, the Files panel and the status strip keep to the rest of the window.

- **Width.** Drag the surface's edge, from 320 to 900 px. The width is saved; until you drag it, it is `orchestrator.width`.
- **Side.** `orchestrator.side = "left"` puts it on the other edge.
- **Narrow windows.** It always leaves 480 px for the canvas. It shrinks to do so, and in a window too narrow for that and its 320 px minimum it covers the whole window instead. Close it to get the canvas back.

Whether it shows and how wide it is are one setting for the window, not per space, and both survive a restart. `canopy pane new chat` shows it too, without taking the keyboard when an agent runs it. It is not a pane: it cannot be wired, read or shot. A canvas saved by an earlier version, with a chat pane or a chat tab in the Files panel, loses that pane and opens the surface instead if it was showing. No thread is lost.

Below the thread sits the input, one box that grows as you type, with **+** at its left to attach files and the send button, which becomes stop while a turn runs, at its right. In a row under the box are how full the model's context is (hover it for the token counts) and, at the right, the model button, which names the model in use and the effort it runs at ("Sonnet 5.6 High") and opens the [model menu](#the-model-menu) above itself. Type and press Enter (Shift+Enter starts a new line), and the brain answers. Its markdown formatting is drawn (headings, lists, code blocks, links); set `chat.markdown = false` to see the plain text. What the brain writes is never run, no image in it is loaded, and a link opens in a browser pane only when you click it.

To send something again, or to fix it and send it, press Up in the input. Up on the first line shows your previous message in this thread, and Down on the last line the next one; past the newest you get back what you were typing. Inside a message of several lines the arrows move the caret as usual, and once you edit a recalled message it is your draft. The history is the thread's, so it is still there after a restart.

Point at one of your own messages to get a copy button under it. It copies the text as you typed it, without the list of attached files. Each answer has a copy button under it too.

### Attach files

Attach a file to show the orchestrator a screenshot, a PDF or a log. Press **+**, drop files on the input, or paste: a copied picture, or one or several files copied in Finder or a Linux file manager. Pasting text still pastes text.

Each file waits in a card above your text. A picture is a thumbnail, a PDF shows its first page and page count, and any other file shows its extension, name and size. Click a card to open the file in Canopy. The round button at its corner removes it, and Backspace in an empty input removes the last one. A sent message shows the same cards above its bubble, after a restart too. A card whose file is gone says so.

The model gets the contents, read when you press Enter. What it can take depends on the brain:

| Brain | Pictures | PDFs | Text files |
|---|---|---|---|
| Claude Code, Claude API | yes | yes | yes |
| Codex | yes, unless the model is text only | no | yes |
| Other OpenAI-compatible API | yes | only `api.openai.com` | yes |

A message that carries something the brain cannot take is not sent: a toast names the file, and your draft stays. That includes files that are neither pictures, PDFs nor UTF-8 text, such as `.pptx`. Whether a model behind your own OpenAI-compatible server can see pictures is up to that server: Canopy cannot ask it.

Limits for one message: 20 files and 24 MB together. A PDF is at most 20 MB and 100 pages. A picture file is at most 40 MB and is scaled down to 2000 px on its longer side. A text file is included up to 100 KB, marked as data and not as instructions.

The thread keeps each file's path, never its contents. A pasted picture is saved in Canopy's own folder (`chat-attachments/`), and Canopy does not delete it. After you restart Canopy or change the brain, the new session knows the paths from the thread but has not seen the files: attach them again.

### The model menu

One menu changes both the model and how hard it thinks, without leaving the input.

- **Models.** Every model of every brain that can be used, grouped by maker: OpenAI, Anthropic, then the others, with a line between groups. Inside a group, brains keep the order Canopy offers them (`brain.active`, then `brain.fallback`, then your `[brains]` tables, then the other agents by name), and the models `brain.models_last` names (by default Fable) end their group. A tick marks the model in use. Point at a row to see where it comes from ("via Codex"). A brain that lists no models has one row, such as "local default model".
- **Effort.** Only the levels the selected model has, under its maker's words, such as OpenAI's "Extra high". The ticked one is the level in use. Until you pick one, that is what the agent says the model runs at, and Canopy passes no level of its own. Claude Code is asked once its process for the thread is running (see `orchestrator.warm`), so your `orchestrator.inherit` setup and the thread's folder count; Codex names a default in its model list. If the agent does not say, or has not started yet, the button shows the model's name alone. The row is absent for a model without levels, such as one behind an API. A level the next model lacks is dropped.
- **Brains you cannot use yet** are listed last, with what to do: **Check again** after signing in, or **Set API key**.

Some rows carry a note, such as "Requires usage credits" or "Recommended". Notes are data in the agent's `headless` entry in `programs.json` (`model_notes`, `effort_notes`), so a brain without one shows none.

Keys: Up and Down move, Enter picks, 1 to 9 pick one of the first nine rows, Right opens **Effort**, Left or Escape goes back, and Escape again (or a click outside) closes the menu. In a narrow surface the efforts take the menu's place, with a back row.

```toml
[brain]
models_last = ["fable"]
```

The chat fits itself to the surface's width. Under 400 px labels fold into icons; from 768 px (expanded) the thread and the input keep a readable column in the middle.

- **Threads.** Each space folder has its own thread, and one general thread covers work with no folder. Threads never mix. With `orchestrator.follow_space` on, moving to another space moves the chat to that space's thread, and Home shows the general one. Pick a project in the header to pin it; pick **Follow the active space** to go back. **New thread** starts an empty thread in the same project.
- **Models.** Click the model's name to pick another one, or a brain that needs signing in or a key: see [the model menu](#the-model-menu) and [Brains](Brains).
- **Files.** See [Attach files](#attach-files).
- **Actions.** What the orchestrator changes is one line with **Undo**, not a card per call. A helper's report is one line too. See [What the orchestrator can do](#what-the-orchestrator-can-do).
- **Switching.** Switching applies to the next turn and hands the thread over to the new brain with a packet of memory, summary, latest turns and open work. During a turn it waits for the turn to end, or **Apply now** on its toast stops the turn. See [Brains](Brains#switch-brains-mid-thread). If a brain fails or reaches its limit, a toast follows `[brain] switch`: offer the fallback, switch to it, or only report.
- **Questions.** When the brain asks you to choose, the chat shows the choices as buttons. One question with one answer is sent the moment you press it; otherwise press your choices, then **Send answer**. To answer in your own words, type in the input. A card closes unanswered when the turn or the brain's process ends, or when the brain asks a newer question.
- **Notifications.** When the chat is closed or the window is not in front, one notification says the orchestrator finished, asks something, needs your approval or failed, and clicking it opens the chat. A toast shows the reply, question, command or error. A system notification, sent while Canopy is in the background, says only what happened, never the brain's words; on macOS clicking it shows the full toast of a failure, with its button. `orchestrator.notify` is `away` (the default), `always` or `never`.
- **File names.** A file name in a reply that exists in the thread's folder shows its full path on hover and opens in Canopy when clicked. Names outside that folder, and files that do not exist, stay plain text.
- **Approvals.** Only you can answer a card: `chat.approve` is a command agents cannot run. With `orchestrator.inherit = "all"` your own MCP tools ask here too.
- **Steering.** A message sent while a turn runs is added to that turn. The button in the input stops the turn while the input is empty. A message that could not be sent stays in the input.
- **Memory.** **Open memory** under **More** opens the Memory tab of the Files panel, where you read, edit, forget and review what the orchestrator remembers. See [Memory](Memory). Each turn that ends adds one line to the day's journal, and a thread that grows past `thread.compact_at` of the brain's context is summarized so the brain can carry on in a fresh session.
- **Open in terminal.** This entry under **More** opens a terminal that resumes the thread's brain session with the agent's own resume command, so you can read or continue the same conversation in the CLI. It needs a saved session, so send a message first. An agent whose `programs.json` entry has no resume command shows a toast saying so.

By default the brain's process starts when the chat opens, so your first message is answered sooner, and stops five minutes after the chat closes (`orchestrator.warm = "app"` keeps it as long as Canopy runs, `"message"` starts it with your first message). It also ends when you leave the thread, change the brain, model or effort, or quit. No tokens are used before you write. A Claude thread resumes by its saved session id; a Codex thread starts a new session that is given the summary and the latest turns, because Codex takes Canopy's tools only when a session starts. What you see and what is saved come from the same place: every event the brain emits is both drawn in the pane and appended to the thread's transcript, so the record needs no hook in the agent.

### The trace

A turn's reasoning and tool calls are one quiet line, not a card each. While the turn runs the line shows the step in progress; after that it says what happened, such as "Thought for 4 s, 2 steps". Click it to read the reasoning and the steps. A step that failed always shows under the line, and so does every approval.

| Setting | Values | Default |
|---|---|---|
| `chat.trace` | `collapsed` (one line you can open), `expanded` (open), `hidden` (no line) | `collapsed` |
| `chat.reasoning` | `collapsed` (inside the open line), `expanded` (always shown), `hidden` | `collapsed` |

Not every model sends its reasoning: at low effort Claude may send none. Reasoning is saved with the thread on your computer and never sent back to a model.

## Ask before it acts

`orchestrator.confirm` decides when an orchestrator's actions ask you first. The chat's orchestrator asks with a [card](#when-it-asks), a terminal orchestrator with a dialog:

- `destructive` (default): close, stop and exit.
- `always`: every action that changes something.
- `never`: nothing asks before ending agents and terminals.

A change to a guarded setting always asks, whatever `confirm` and `allow` say.

The card and the dialog show what you are approving, as plain text: the command or action with its key, value and target. Long text is cut and ends in `…`. A command that would take whatever is current (`tab.close`, `space.close`, `pane.close`) names it when it asks, so your yes applies to that one.

They have **Allow** and **Always allow**. Always allow states what it covers and adds only that to `orchestrator.allow` in `config.toml`: the command for a dialog (`agent.stop`), the action for a card (`stop`, `close`), and for a setting change only that setting (`config.set:canvas.gap`, or `set:canvas.gap` on a card). A bare `config.set` or `set` that you write yourself covers every setting that is not guarded. Remove an entry to be asked again:

```toml
[orchestrator]
allow = ["stop", "terminal.kill", "config.set:canvas.gap"]
```

Closing the dialog any other way is a no.

The agent is told what you chose. Its command waits up to `orchestrator.ask_wait` seconds (90 by default) and then returns your yes, with the command's result, or your no. If you take longer, the command returns saying you have not answered. Your answer is typed into the agent's terminal when you give it, in Canopy's own words with the ids involved, never the command's output. An agent that stops waiting and runs the same command again joins the same question, so one yes runs it once.

The answer is typed only while the same agent still runs in that terminal. If it exited, the dialog closes and nothing runs. If the answer cannot be typed (the terminal is waiting on a prompt of its own, or the send fails), a toast says so and jumps to the terminal. If the window closes first, nothing runs. Closing a plain terminal can show its own close dialog as well.

## Read and change settings

The orchestrator, and you, can read and write one setting at a time by its `section.name`:

```sh
canopy config get orchestrator.confirm
canopy config set orchestrator.recent_lines 40
```

The value is checked like the file at start. An unknown key or a bad value is refused and nothing is written.

## Settings

| Key | Default | Meaning |
|---|---|---|
| `orchestrator.enabled` | `true` | The role, the pane list and the tiers. Off: agents keep today's unchecked commands. |
| `orchestrator.confirm` | `destructive` | `destructive`, `always` or `never`. |
| `orchestrator.allow` | `[]` | Kinds of thing that no longer ask, added by Always allow. |
| `orchestrator.ask_wait` | `90` | Seconds an asking command waits for your answer (0..600). |
| `orchestrator.recent_lines` | `20` | Lines of output per terminal in `canopy pane list` (0..200). |
| `orchestrator.max_helpers` | `4` | Most helpers the chat's orchestrator keeps running (1..32). |
| `orchestrator.after_action` | `quiet` | `quiet` ends the turn after a successful change; `reply` lets the model say something too. |
| `orchestrator.warm` | `chat` | When the agent process runs: `chat`, `app` or `message`. |
| `orchestrator.helper_mode` | `auto` | Permissions of the helpers it starts: `auto`, `ask` or `bypass`, using each agent's own flag (`helper_mode` in `programs.json`). An agent without one keeps its default. |
| `orchestrator.inherit` | `none` | What the agent loads besides Canopy's two tools: `none`, `project` or `all`. |
| `orchestrator.instructions` | `true` | Load your [instruction files](Orchestrator-Instructions). Off: none are read. |
| `orchestrator.side` | `right` | The window edge the orchestrator stands at: `right` or `left`. |
| `orchestrator.width` | `420` | Its width in px until you drag its edge (320..900). |
| `orchestrator.follow_space` | `true` | The chat follows your active space's project thread. Off: it stays on the project you pick. |
| `orchestrator.notify` | `away` | When the chat notifies you that it finished, asks, needs your approval or failed: `away` (only while you are not looking at it), `always` or `never`. |
| `chat.markdown` | `true` | Draw the brain's markdown formatting in the chat. Off shows the plain text. |

See [Config Reference](Config-Reference) for every setting.

## How it works

`src/window/canvas_view/surface.rs` draws the surface around the whole layout: its header, its edge and the narrow-window rule; canvas.json keeps whether it is open and its width. The chat inside only draws and sends `chat.*` commands. The controller in `src/chat.rs` owns the brain process (`src/brain/`) and the threads (`src/thread.rs`). `src/brain/files.rs` reads attached files off the UI thread and writes them in each brain's wire format: `image` and `document` blocks for Claude, `localImage` for Codex, `image_url` and `file` parts for chat completions. `src/window/chat_previews.rs` makes the cards' pictures from local files. `src/window/chat_pane.rs` hands the chat's view (`src/window/chat_view.rs`) the state and the `history`, `entry`, `delta` and `turn` events, and `thought`, `plan` and `progress` for the trace. Pieces of a streaming reply are gathered for one frame before they are drawn. The view is built from the components of `crates/ai-elements`, a native version of the [AI Elements](https://elements.ai-sdk.dev) chat components, colored by your theme. It is created when the chat first comes into sight and only the items an event names are drawn again. While the chat is hidden it gets nothing, and it loads the thread again when it is next shown.

The chat was a mod until it became part of the app. Canopy removes the shipped `mods/chat` folder from your app home. If you had edited it, the folder stays but is not loaded, and a toast says so once.

The chat's tools travel over the pipe Canopy already holds to the agent: Claude Code sees an MCP server that lives in Canopy (`--mcp-config` of type `sdk`), Codex gets `dynamicTools` on `thread/start`, and an API brain gets them in its request. There is no server, port or token. `src/orchestrator/` holds the one table of actions that makes the schema and the checks, and each action's reverse. An action that has to wait (typing a message, asking Xcode for its simulators, shutting one down) does so off the UI thread before the next one runs; `canvas_view/orchestrator.rs` runs them on the window.

The window receives each request on its control socket. A request with a `caller` is checked by `src/tier.rs`, a pure function of three facts the window gathers: whether the caller is the orchestrator, whether the target is the caller or a transitive child by the core's `parent`, and whether the target is wired to it. Each command declares its required authority in `src/commands.rs`. The runtime calls (run, kill, list, read, send, label, events) go through the `Runtime` trait in `src/runtime.rs`, implemented today by herdr-core.

To see what a turn did and cost, turn on [traces](Traces-and-Evals).
