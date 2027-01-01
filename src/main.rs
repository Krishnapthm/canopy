// Modified for Canopy.
// Windows: a window app, but tests inherit Cargo's console for their child processes.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod bench;
mod brain;
mod caller;
mod changes;
mod chat;
mod handoff;
mod app_menu;
mod commands;
mod config;
mod comments;
mod control;
mod core_bin;
mod file_ops;
mod files;
mod find;
mod hc;
mod keys;
mod canophy;
mod canvas;
mod layout;
mod layout_sync;
mod links;
mod memory;
mod menu;
mod model;
mod mirror;
mod mirror_sync;
mod panes;
mod plan_review;
mod secret;
mod android;
mod device;
mod device_cli;
mod drawing;
mod sim;
#[cfg(target_os = "macos")]
mod sim_live;
mod skill;
mod place;
mod persist;
mod usage;
mod voice;
mod visual;
mod lease;
mod verify;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod background;
#[cfg(target_os = "macos")]
mod macos_check;
mod mods;
mod mod_files;
mod process_cwd;
mod propose;
mod orch_cli;
mod orchestrator;
mod runtime;
mod tier;
mod trace;
#[cfg(test)]
mod eval;
mod work_hook;
mod programs;
mod quick_command;
mod remote_shell;
mod run;
mod settings;
mod setup;
mod notice;
#[cfg(target_os = "macos")]
mod notify_mac;
mod sound;
#[cfg(target_os = "macos")]
mod space_log;
mod spawn;
mod sprites;
mod terminal;
mod thread;
mod update;
mod vt;
mod win32_keys;
mod window;
mod wire;

use gpui::*;

const HELP: &str = "\
canopy: the Canopy desktop app. With no arguments it opens the window.

Usage:
  canopy                        open the window
  canopy ls                     spaces, their tabs and terminals, in the open window
  canopy ping                   report whether this terminal can reach its Canopy window by exit code
  canopy do <command> [args]    run a command: --name api --argv '[\"pi\"]', or one JSON object
  canopy run [steps.json]       run a JSON list of steps in one go (stdin without a file); --js [script.js] runs a script; --show <run> prints one
  canopy test <file|folder>...  run each run file against a window on a test home; exit 1 when one fails
  canopy find <words...>        the commands that match, with their arguments
  canopy commands [--tools]     every command, its arguments, what it does (--tools: what an API brain's model is given)
  canopy status                 what the window shows, and any errors
  canopy shot [file.png]        save the last window frame (default: canopy-shot.png)
  canopy hook session-end|wire|status|work|idle|visual|notify|plan claude|codex  report a session hook (JSON on stdin, best effort)
  canopy wire                   who you are, and the peers and panes wired to you
  canopy pane new file <path> [--wire|--no-wire] | read|shot|close <pane> | open <pane> <target>  canvas panes; auto-wired to caller
  canopy pane new browser <url> [--wire|--no-wire] | new sim [<device>] [--url <url>] [--wire|--no-wire]  reuse wired panes; --fresh or --place panel|canvas|pinned opens a separate pane
  canopy pane new plan <path> [--no-wire]  open a rendered Markdown plan in a tab
  canopy pane list [--group <name>] [--lines <n>]  every pane: kind, name, project, group, status, wired peers, recent output
  canopy group set <pane> <name> | group tile <name>  put a pane in a group (empty name clears); tile one group
  canopy orchestrator set <terminal> | clear  the person picks the one orchestrator agent
  canopy agent stop <terminal>  end an agent you spawned (the orchestrator: any)
  canopy changes <terminal>     everything changed in its repository since it started
  canopy config get <key> | config set <key> <value>  read or write one config.toml setting (the orchestrator)
  canopy send <terminal> <text>  message an agent, tier-checked (raw hc is not); with no window, only your parent
  canopy wait <terminal>        wait on an agent, tier-checked
  canopy read <terminal> [--lines <n>]  read an agent's output, tier-checked
  canopy pane devices           the available simulators and phones: udid, name, runtime, state
  canopy device list | tools | see | tap | swipe | type | press | open | launch | stop | install | apps | logs   use the simulator or Android phone wired to you
  canopy pane lease <pane> | release <pane>  hold a simulator or browser pane so no other agent drives it; give it back
  canopy verify report --check <name> --pass|--fail [--shot <png>]... [--steps \"<repro>\"]  report a check with evidence to the chat
  canopy notify [--kind question|permission|finished|usage|failed|note] [\"<text>\"]  notify the person: a task done, or you are blocked
  canopy spawn <program> --name <n> [--model <m>] [--device sim[:<udid>]|browser[:<url>]] [-- <message>]  start an agent beside this one, wired to it (--device: and leasing it a device)
  canopy visual ls [<name>] | show <name> [<version>] | check <name> | restore <name> <version>  list, open, check or bring back what agents drew in .canopy/visuals
  canopy edit <file>            the editor agents open ($VISUAL): Markdown in a tab, else your editor
  canopy check <mod folder>     load a mod once and report what's wrong
  canopy memory list|search|read|edit|forget|remember|review|promote|boot  the local memory files (remember and boot take --project <name>; forget deletes only with --yes)
  canopy config                 Settings defaults and explanations
  canopy --skill                Agent Skill: driving the window, and where hc fits
  canopy skill remove           delete the skill Canopy installed for your agents
  canopy update [--check]       install the newest release (--check: only say whether there is one)
  canopy --version

The terminals run in herdr-core (`hc`), which keeps them alive when the
window closes. `hc --help`: start, read, wait on and talk to terminals and
agents. The app shows them and arranges them in spaces and tabs.

Home: ~/.config/canopy (CANOPY_HOME picks another).
";

/// A Windows window app has no console: answers to `canopy ls` and the
/// like go to the terminal it was started from. Output already piped (agents,
/// scripts) keeps its pipes.
#[cfg(windows)]
fn attach_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE};
    // Attaching would point the output at the console instead of the pipe or file.
    let out = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    if out.is_null() || out == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
}

fn main() {
    // The bundle's LSEnvironment asks macOS for its space efficient malloc: freed memory goes back
    // to the system instead of waiting in caches, 8 to 10 MB for the app. It has done its work by
    // now, and the programs in terminals must not inherit it.
    // SAFETY: no other thread is running yet.
    #[cfg(target_os = "macos")]
    unsafe { std::env::remove_var("MallocSpaceEfficient") };
    let args: Vec<String> = std::env::args().collect();
    #[cfg(target_os = "macos")]
    if args.get(1).is_some_and(|s| s == "--background") {
        if let Err(err) = background::run() {
            eprintln!("canopy background: {err}");
            std::process::exit(1);
        }
        return;
    }
    // A live sim pane's helper, started by Canopy itself under sandbox-exec: nothing else runs.
    #[cfg(target_os = "macos")]
    if args.get(1).is_some_and(|s| s == "--sim-helper") {
        sim_live::helper_main(&args[2..]);
    }
    #[cfg(unix)]
    core_bin::hand_off_to_owner(&args);
    if args.get(1).is_some_and(|s| s == "hook") {
        match args.get(2).map(String::as_str) {
            Some("wire") => wire::hook(args.get(3).map(String::as_str)),
            Some("status") => usage::hook_status(),
            Some("work") => work_hook::run(),
            Some("idle") => wire::hook_idle(),
            Some("visual") => visual::hook(),
            Some("notify") => notice::hook(args.get(3).map(String::as_str)),
            Some("plan") if args.get(3).is_some_and(|s| s == "claude") => plan_review::hook_claude(),
            Some("plan") if args.get(3).is_some_and(|s| s == "codex") => plan_review::hook_codex(),
            // Only a proven terminal: an inherited id would end another terminal's session. Hooks
            // an older Canopy installed (`sub-start`) fall through quietly.
            Some("session-end") => { if let Some(caller) = caller::trusted() { wire::end_session(&caller.id); } }
            _ => {}
        }
        return;
    }
    #[cfg(unix)]
    if args.get(1).is_some_and(|s| s == "edit") {
        std::process::exit(plan_review::edit_cli(&args[2..]));
    }
    if args.get(1).is_some_and(|s| s == "wire") {
        std::process::exit(wire::cli(&args[2..]));
    }
    if args.get(1).is_some_and(|s| s == "memory") {
        std::process::exit(memory::cli(&args[2..]));
    }
    if args.get(1).is_some_and(|s| s == "notify") {
        std::process::exit(notice::cli(&args[2..]));
    }
    if args.get(1).is_some_and(|s| s == "spawn") {
        std::process::exit(wire::spawn_cli(&args[2..]));
    }
    if matches!(args.get(1).map(String::as_str), Some("group" | "orchestrator" | "agent" | "changes" | "send" | "wait" | "read"))
        || (args.get(1).is_some_and(|s| s == "config") && args.len() > 2)
    {
        std::process::exit(orch_cli::cli(&args[1..]));
    }
    if args.get(1).is_some_and(|s| s == "pane") { std::process::exit(panes::cli(&args[2..])); }
    if args.get(1).is_some_and(|s| s == "run") { std::process::exit(run::cli(&args[2..])); }
    if args.get(1).is_some_and(|s| s == "test") { std::process::exit(run::test::cli(&args[2..])); }
    if args.get(1).is_some_and(|s| s == "find") { std::process::exit(run::find_cli(&args[2..])); }
    if args.get(1).is_some_and(|s| s == "device") { std::process::exit(device_cli::cli(&args[2..])); }
    if args.get(1).is_some_and(|s| s == "verify") { std::process::exit(verify::cli(&args[2..])); }
    if args.get(1).is_some_and(|s| s == "update") { std::process::exit(update::cli(&args[2..])); }
    if args.get(1).is_some_and(|s| s == "skill") { std::process::exit(skill::cli(&args[2..])); }
    if args.get(1).is_some_and(|s| s == "visual") { std::process::exit(visual::cli(&args[2..])); }
    #[cfg(target_os = "macos")]
    macos_check::startup(&args);
    #[cfg(windows)]
    if args.len() > 1 {
        attach_console();
    }
    // `canopy check <mod>` / `canopy types <mod>`: gpui-shell's own checker, with Canopy's module installed.
    if matches!(args.get(1).map(String::as_str), Some("check" | "types")) {
        mods::install_check_policy();
        gpui_shell::host::main_with_components(mods::components());
        return;
    }
    if matches!(args.get(1).map(String::as_str), Some("do" | "status" | "ls" | "commands" | "shot" | "ping")) {
        std::process::exit(control::client(&args[1..]));
    }
    // Anything else from a shell answers in the shell; only a bare launch opens the window.
    match args.get(1).map(String::as_str) {
        // Already open on this home: that window comes to the front.
        None if control::raise_running() => return,
        None => {}
        Some("-h" | "--help" | "help") => return print!("{HELP}"),
        Some("config") => return print!("{}", settings::config()),
        Some("--skill") => return print!("{}", skill::printed()),
        Some("-V" | "--version" | "version") => return println!("canopy {}", control::shown_build(control::build())),
        Some(other) => {
            eprint!("canopy: unknown argument {other:?}\n\n{HELP}");
            std::process::exit(2);
        }
    }

    #[cfg(target_os = "macos")]
    {
        background::retire();
        core_bin::fill_path();
    }
    #[cfg(unix)]
    core_bin::put_cli_on_path();
    tracing_subscriber::fmt()
        .with_env_filter(
            mods::app_env("LOG").and_then(|filter| tracing_subscriber::EnvFilter::try_new(filter.to_string_lossy()).ok())
                .unwrap_or_else(|| "warn,canopy=info,gpui_shell=info".into()),
        )
        .init();

    // A first start sizes the app to the screen and the system's text size. A home from
    // before config.toml (settings.json) is not a first start: `ensure` moves it in.
    let fresh = !settings::path().exists() && !mods::app_dir().join("settings.json").exists();
    config::ensure();
    // The core people installed; without one, show manual setup instructions.
    let person = settings::load_person();
    let configured = person.as_ref().ok().and_then(|p| p.core.clone());
    let core: Result<std::sync::Arc<hc::Core>, setup::Need> = match core_bin::find(configured.as_deref()) {
        None => Err(setup::Need::Install),
        Some(bin) => {
            core_bin::use_core(bin);
            match hc::Core::connect() {
                // One that can't serve this app gets the screen that fixes it.
                Ok(core) => hc::check(&core.hello).map(|()| core).map_err(setup::Need::Fix),
                Err(e) => {
                    eprintln!("canopy: {e:#}");
                    Err(setup::Need::connection(e))
                }
            }
        }
    };
    #[cfg(target_os = "macos")]
    core_bin::install_cli_link();
    bench::start();
    if let Err(e) = mods::write_workspace() {
        eprintln!("canopy: cannot write {}: {e}", mods::app_dir().display());
    }

    gpui_platform::application()
        // Mods run programs already; the user's own links (dotfiles, Nix) may point out.
        .with_assets(gpui_shell::AppAssets::new(mods::app_dir()).following_links())
        .run(move |cx| {
            let fonts = settings::BUNDLED_FONTS.iter().map(|f| std::borrow::Cow::Borrowed(*f)).collect();
            if let Err(e) = cx.text_system().add_fonts(fonts) {
                tracing::warn!("bundled fonts not loaded: {e:#}");
            }
            settings::note_fonts(cx.text_system().all_font_names());
            settings::load_home_fonts(cx);
            mods::init(cx);
            cx.on_app_quit(|cx| {
                #[cfg(target_os = "macos")]
                let mut start_tile = macos::background_enabled(cx);
                let deadline = std::time::Instant::now() + std::time::Duration::from_millis(250);
                // Where the window was, for the next start (a quit never asks the window).
                for w in cx.windows() {
                    if let Some(w) = w.downcast::<window::AppWindow>() {
                        let _ = w.update(cx, |this, window, cx| {
                            this.drain_documents(window, cx);
                            this.stop_chat();
                            #[cfg(target_os = "macos")]
                            if start_tile && this.has_live_terminals() {
                                start_tile = false;
                                // The window is closing, so a toast would never be seen.
                                if let Err(err) = background::spawn() {
                                    tracing::warn!("cannot start the background Dock tile: {err}");
                                }
                            }
                            this.close_mods_now(deadline, window, cx);
                            place::save(window, cx);
                        });
                    }
                }
                mods::finish_shared();
                // GPUI drops the windows before polling this future, so WebKit can remove the store.
                async { drop(window::forget_browser_data_if_until_quit()); }
            })
            .detach();
            #[cfg(target_os = "macos")]
            {
                // A missing or unreadable config counts as background off and default quick commands.
                let defaults = settings::Person::default();
                let quick = macos::QuickMenu::of(person.as_ref().unwrap_or(&defaults));
                macos::init(cx, person.as_ref().is_ok_and(|p| p.run_in_background), quick);
            }
            if fresh {
                let width = cx.primary_display().map(|d| f32::from(d.bounds().size.width));
                let zoom = settings::first_zoom(width);
                if zoom != 1.0 {
                    let _ = settings::write_person(&settings::Person { zoom, ..Default::default() });
                }
            }
            let requests = mods::install_policy();
            #[cfg(target_os = "macos")]
            notify_mac::init(cx);
            if let Some(tx) = mods::request_sender() {
                control::listen(tx);
            }
            match core {
                Ok(core) => open_main(core, requests, cx),
                Err(need) => setup::open(need, requests, cx),
            }
        });
}

const LINUX_APP_ID: &str = "canopy";

/// Identifies Canopy to the desktop shell. Linux matches the installed canopy.desktop.
fn desktop_app_id() -> String {
    std::env::var("HERDR_APP_ID")
        .ok()
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| if cfg!(target_os = "linux") { LINUX_APP_ID } else { "dev.canopy.app" }.into())
}

#[cfg(test)]
mod desktop_tests {
    use super::LINUX_APP_ID;

    #[test]
    fn linux_app_id_matches_both_installers() {
        let wm_class = format!("StartupWMClass={LINUX_APP_ID}");
        let icon = format!("Icon={LINUX_APP_ID}");
        for installer in [
            include_str!("../scripts/install-linux"),
            include_str!("../distribution/install.sh"),
        ] {
            assert!(installer.contains(&format!("applications/{LINUX_APP_ID}.desktop")));
            assert!(installer.lines().any(|line| line == wm_class));
            assert!(installer.lines().any(|line| line == icon));
        }
    }
}

/// The main window, on a connected core.
pub fn open_main(core: std::sync::Arc<hc::Core>, requests: async_channel::Receiver<mods::Request>, cx: &mut App) {
    // Never waits on WebKit: a page opened before the removal ends keeps its cookies for one more run.
    if let Some(removal) = window::forget_browser_data_if_until_quit() {
        cx.background_executor().spawn(async move {
            if let Err(e) = removal.await { tracing::warn!("cannot remove the browser data store at startup: {e}"); }
        }).detach();
    }
            let (window_bounds, display_id) = place::initial(cx);
            let options = WindowOptions {
                window_bounds: Some(window_bounds),
                display_id,
                // macOS: always see-through, so a layout can draw its own title bar
                // live; the app drags the window (window/titlebar.rs).
                titlebar: Some(TitlebarOptions {
                    title: Some("Canopy".into()),
                    // Windows: hidden for good (it can't change live); the app draws it.
                    appears_transparent: cfg!(any(target_os = "macos", windows)),
                    traffic_light_position: cfg!(target_os = "macos").then(|| point(px(12.0), px(13.0))),
                }),
                app_owns_titlebar_drag: cfg!(target_os = "macos"),
                // Linux: open with the title bar the shipped layouts draw. Turning the
                // system's off on the first render, while KWin maps the window, shrinks
                // it to 20x20; turning it on later (a "system" layout) is fine.
                window_decorations: Some(WindowDecorations::Client),
                // Canopy Dev and other side-by-side builds get their own dock icon.
                app_id: Some(desktop_app_id()),
                ..Default::default()
            };
            cx.open_window(options, |window, cx| cx.new(|cx| window::AppWindow::new(core, requests, window, cx)))
                .expect("cannot open the Canopy window");
            cx.activate(true);
}
