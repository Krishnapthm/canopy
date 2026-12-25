//! `canopy memory ...`: local files, no window needed (like `canopy config`). Who is calling decides
//! what a verb may touch: the person and the orchestrator reach all of memory; a helper writes only
//! to `scratch/<its terminal id>/`.

use super::{HelperId, MemoryError, ProjectSlug, Store, now};

/// Who runs the command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Role {
    /// Outside a Canopy terminal, or in a plain terminal of the person's.
    Person,
    /// The terminal labelled `canopy.role=orchestrator`.
    Orchestrator,
    /// Any other agent terminal of Canopy.
    Helper(HelperId),
}

/// The role from `$HC_TERMINAL_ID` and what the core says about that terminal: its `canopy.role`
/// label and whether an agent runs in it. When the id is unproven (`crate::caller`) or the core is
/// unreachable (None), a set terminal id means helper, the role that may do least.
pub fn role_from(terminal: Option<&str>, core: Option<&crate::wire::TerminalInfo>) -> Result<Role, MemoryError> {
    let Some(id) = terminal.filter(|t| !t.is_empty()) else { return Ok(Role::Person) };
    match core {
        Some(info) if info.role.as_deref() == Some("orchestrator") => Ok(Role::Orchestrator),
        Some(info) if !info.agent => Ok(Role::Person),
        Some(_) | None => Ok(Role::Helper(HelperId::parse(id)?)),
    }
}

fn role_here() -> Result<Role, MemoryError> {
    let terminal = std::env::var("HC_TERMINAL_ID").ok();
    let info = crate::caller::trusted().and_then(|caller| crate::wire::terminal_info(&caller.id));
    role_from(terminal.as_deref(), info.as_ref())
}

#[derive(Debug, PartialEq, Eq)]
pub enum Review { List, Accept(usize), Reject(usize) }

#[derive(Debug, PartialEq, Eq)]
pub enum Verb {
    List,
    Search(String),
    Read(String),
    Edit(String),
    /// Without `yes` it only lists what would go.
    Forget { what: String, yes: bool },
    Remember { project: Option<String>, text: String },
    Review(Review),
    Promote(String),
    Boot { project: Option<String> },
}

const USAGE: &str = "usage: canopy memory list | search <terms> | read <file> | edit <file> | forget <text-or-file> [--yes] | remember [--project <name>] <text> | review [accept|reject <n>] | promote <scratch file> | boot [--project <name>]";

pub fn parse(args: &[String]) -> Result<Verb, String> {
    let rest = |from: usize| args[from..].join(" ");
    let need = |from: usize, what: &str| if args.len() > from { Ok(rest(from)) } else { Err(format!("{what}\n{USAGE}")) };
    let project = |args: &[String]| -> Result<(Option<String>, Vec<String>), String> {
        match args {
            [flag, name, tail @ ..] if flag == "--project" => Ok((Some(name.clone()), tail.to_vec())),
            _ => Ok((None, args.to_vec())),
        }
    };
    match args.first().map(String::as_str) {
        Some("list") | None => Ok(Verb::List),
        Some("search") => need(1, "search needs terms").map(Verb::Search),
        Some("read") => need(1, "read needs a file").map(Verb::Read),
        Some("edit") => need(1, "edit needs a file").map(Verb::Edit),
        Some("forget") => {
            let mut words = args[1..].to_vec();
            let flag = |w: Option<&String>| w.is_some_and(|w| w == "--yes");
            let yes = if flag(words.first()) { words.remove(0); true } else if flag(words.last()) { words.pop(); true } else { false };
            if words.is_empty() { return Err(format!("forget needs text or a file\n{USAGE}")); }
            Ok(Verb::Forget { what: words.join(" "), yes })
        }
        Some("promote") => need(1, "promote needs a scratch file").map(Verb::Promote),
        Some("remember") => {
            let (project, tail) = project(&args[1..])?;
            if tail.is_empty() { return Err(format!("remember needs text\n{USAGE}")); }
            Ok(Verb::Remember { project, text: tail.join(" ") })
        }
        Some("boot") => Ok(Verb::Boot { project: project(&args[1..])?.0 }),
        Some("review") => match args.get(1).map(String::as_str) {
            None => Ok(Verb::Review(Review::List)),
            Some(act @ ("accept" | "reject")) => {
                let n: usize = args.get(2).and_then(|n| n.parse().ok()).filter(|n| *n > 0).ok_or_else(|| format!("review {act} needs the item number\n{USAGE}"))?;
                Ok(Verb::Review(if act == "accept" { Review::Accept(n) } else { Review::Reject(n) }))
            }
            Some(other) => Err(format!("review {other:?}: use accept or reject\n{USAGE}")),
        },
        Some(other) => Err(format!("unknown memory verb {other:?}\n{USAGE}")),
    }
}

/// Memory text is data: for an agent's terminal it comes back inside the untrusted-content envelope.
fn untrusted(role: &Role, id: &str, text: &str) -> String {
    match role { Role::Person => text.to_owned(), Role::Orchestrator | Role::Helper(_) => crate::canvas::envelope(id, "memory", &[], text) }
}

fn own_scratch(store: &Store, helper: &HelperId, rel: &str) -> bool {
    rel.starts_with(&format!("scratch/{}/", helper.as_str())) && store.safe_path(rel).is_ok()
}

/// Runs one verb. The returned text is what the command prints; Edit opens an editor and prints nothing.
pub fn run(store: &Store, role: &Role, verb: Verb, edit: &dyn Fn(&std::path::Path) -> Result<(), String>) -> Result<String, String> {
    let now = now();
    let denied = |what: &str| Err(format!("{what} is for the orchestrator or the person; a helper writes only to scratch/<its terminal id>/ (canopy memory remember)"));
    let slug = |s: &Option<String>| s.as_deref().map(ProjectSlug::parse).transpose().map_err(|e| e.to_string());
    match verb {
        Verb::List => {
            let files = store.list().into_iter().filter(|(r, _)| match role { Role::Helper(h) => !r.starts_with("scratch/") || own_scratch(store, h, r), Role::Person | Role::Orchestrator => true }).collect::<Vec<_>>();
            if files.is_empty() { return Ok(format!("No memory yet in {}\n", store.root().display())); }
            Ok(files.iter().map(|(r, n)| format!("{r}  {n} bytes\n")).collect())
        }
        Verb::Search(terms) => {
            let hits = store.search(&terms);
            let body: String = if hits.is_empty() { "No matches.\n".into() } else { hits.iter().map(|h| format!("{}: {}\n", h.file, h.snippet)).collect() };
            Ok(untrusted(role, "search", &body))
        }
        Verb::Read(rel) => {
            let path = store.safe_path(&rel).map_err(|e| e.to_string())?;
            if let Role::Helper(h) = role { if rel.starts_with("scratch/") && !own_scratch(store, h, &rel) { return Err("a helper reads only its own scratch folder".into()); } }
            let text = std::fs::read_to_string(&path).map_err(|_| format!("no memory file {rel}; `canopy memory list` shows them"))?;
            Ok(untrusted(role, &rel, &text))
        }
        Verb::Edit(rel) => {
            if let Role::Helper(h) = role { if !own_scratch(store, h, &rel) { return denied("editing shared memory"); } }
            let path = store.safe_path(&rel).map_err(|e| e.to_string())?;
            if let Some(dir) = path.parent() { std::fs::create_dir_all(dir).map_err(|e| e.to_string())?; }
            edit(&path)?;
            Ok(String::new())
        }
        Verb::Forget { what, yes } => {
            let is_file = store.safe_path(&what).is_ok_and(|p| p.is_file());
            if let Role::Helper(h) = role { if !is_file || !own_scratch(store, h, &what) { return denied("forgetting"); } }
            if !yes { return would_forget(store, role, &what, is_file); }
            match role {
                Role::Helper(_) => { std::fs::remove_file(store.safe_path(&what).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?; Ok(format!("Removed {what}\n")) }
                Role::Person | Role::Orchestrator if is_file => { store.forget_file(&what, now).map_err(|e| e.to_string())?; Ok(format!("Forgot {what}: its lines are tombstoned in forgotten.md\n")) }
                Role::Person | Role::Orchestrator => {
                    let changed = store.forget_text(&what, now).map_err(|e| e.to_string())?;
                    Ok(format!("Forgotten. Removed from {}\n", if changed.is_empty() { "no file (tombstone written)".into() } else { changed.join(", ") }))
                }
            }
        }
        Verb::Remember { project, text } => match role {
            Role::Helper(h) => {
                let rel = format!("scratch/{}/notes.md", h.as_str());
                let path = store.scratch_dir(h).join("notes.md");
                let line = super::redact(&text.split_whitespace().collect::<Vec<_>>().join(" "));
                let old = store.read(&path);
                store.write(&path, &format!("{old}- {line}\n")).map_err(|e| e.to_string())?;
                Ok(format!("Saved to your scratch ({rel}). The orchestrator promotes what is worth sharing.\n"))
            }
            Role::Person | Role::Orchestrator => {
                let project = slug(&project)?;
                let added = store.remember(project.as_ref(), &text).map_err(|e| e.to_string())?;
                let file = project.map_or("profile.md".to_owned(), |p| format!("projects/{p}.md"));
                Ok(if added { format!("Saved to {file}\n") } else { format!("Already in {file}\n") })
            }
        },
        Verb::Promote(rel) => match role {
            Role::Helper(_) => denied("promote"),
            Role::Person | Role::Orchestrator => {
                let note = store.promote(&rel, now).map_err(|e| e.to_string())?;
                Ok(format!("Added a proposal for {note} to the review list: canopy memory review\n"))
            }
        },
        Verb::Review(act) => match role {
            Role::Helper(_) => denied("review"),
            Role::Person | Role::Orchestrator => match act {
                Review::List => {
                    let items = store.review_items();
                    if items.is_empty() { return Ok("Nothing to review.\n".into()); }
                    let body: String = items.iter().enumerate().map(|(i, it)| format!("{}. {} ({}, {})\n", i + 1, it.summary(), it.source, it.date)).collect();
                    Ok(untrusted(role, "review", &body))
                }
                Review::Accept(n) => store.review_accept(n, now).map(|s| format!("Applied {s}\n")).map_err(|e| e.to_string()),
                Review::Reject(n) => store.review_reject(n).map(|s| format!("Dropped {s}\n")).map_err(|e| e.to_string()),
            },
        },
        Verb::Boot { project } => match role {
            Role::Helper(_) => denied("boot"),
            Role::Person | Role::Orchestrator => {
                let person = crate::settings::read_person();
                Ok(store.boot_packet(slug(&project)?.as_ref(), now.date(), super::scaled_budget(person.memory_boot_budget, None), person.memory_boot))
            }
        },
    }
}

/// What `forget` lists before anyone says `--yes`. Deletes and writes nothing.
fn would_forget(store: &Store, role: &Role, what: &str, is_file: bool) -> Result<String, String> {
    let body = if is_file {
        let path = store.safe_path(what).map_err(|e| e.to_string())?;
        let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {what}: {e}"))?;
        format!("The whole file {what}:\n{}\n", text.trim_end())
    } else {
        let removals = store.would_forget(what).map_err(|e| e.to_string())?;
        if removals.is_empty() { return Ok("No line holds these words. Nothing was changed. With --yes they are added to forgotten.md, so they are not saved later.\n".into()); }
        removals.iter().map(|r| format!("{}:\n{}", r.file, r.lines.iter().map(|l| format!("  {l}\n")).collect::<String>())).collect()
    };
    Ok(format!("Nothing was deleted. This would go:\n{}To delete it, run the same command with --yes.\n", untrusted(role, "forget", &body)))
}

fn open_editor(path: &std::path::Path) -> Result<(), String> {
    let chosen = ["VISUAL", "EDITOR"].iter().filter_map(|k| std::env::var(k).ok()).find(|v| !v.trim().is_empty());
    let (program, mut args): (String, Vec<String>) = match chosen {
        Some(cmd) => { let mut parts = cmd.split_whitespace().map(str::to_owned); (parts.next().unwrap_or_default(), parts.collect()) }
        None => (std::env::current_exe().map_err(|e| e.to_string())?.to_string_lossy().into_owned(), vec!["edit".into()]),
    };
    args.push(path.to_string_lossy().into_owned());
    let status = std::process::Command::new(&program).args(&args).status().map_err(|e| format!("could not start {program}: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("{program} exited with {status}")) }
}

/// A verb as the person, for the app's own buttons (the Memory pane): what the command prints,
/// or why it refused. The same code as `canopy memory forget` and `review accept`.
pub fn run_as_person(args: &[&str]) -> Result<String, String> { run_args(&Role::Person, args) }

/// A verb as the orchestrator, for an API brain's tools: the same code as `canopy memory` in the
/// orchestrator's terminal.
pub fn run_as_orchestrator(args: &[&str]) -> Result<String, String> { run_args(&Role::Orchestrator, args) }

fn run_args(role: &Role, args: &[&str]) -> Result<String, String> {
    let store = Store::open().ok_or("memory is off ([memory] enabled = false in config.toml)")?;
    let verb = parse(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>())?;
    run(&store, role, verb, &|_| Err("edit memory files in a file pane".into()))
}

/// `canopy memory ...`; the exit code: 0 done, 1 refused, 2 usage.
pub fn cli(args: &[String]) -> i32 {
    let verb = match parse(args) { Ok(v) => v, Err(e) => { eprintln!("canopy memory: {e}"); return 2; } };
    let person = crate::settings::read_person();
    if !person.memory_enabled { eprintln!("canopy memory: memory is off ([memory] enabled = false in config.toml)"); return 1; }
    let role = match role_here() { Ok(r) => r, Err(e) => { eprintln!("canopy memory: {e}"); return 1; } };
    let store = Store::new(Store::default_root(), super::Limits::from_person(&person));
    match run(&store, &role, verb, &open_editor) {
        Ok(out) => { print!("{out}"); 0 }
        Err(e) => { eprintln!("canopy memory: {e}"); 1 }
    }
}

/// The L0 text for an API brain's system prompt (no terminal to ask): None when memory is off.
pub fn chat_boot(project: Option<&ProjectSlug>, context_tokens: u32) -> Option<String> {
    let person = crate::settings::read_person();
    if !person.memory_enabled { return None; }
    let store = Store::new(Store::default_root(), super::Limits::from_person(&person));
    let packet = store.boot_packet(project, now().date(), super::scaled_budget(person.memory_boot_budget, Some(context_tokens)), person.memory_boot);
    // The chat's brain has two tools and no shell.
    Some(packet.replace(super::boot::HOW, super::boot::CHAT_HOW))
}

/// The L0 text for a session start in this terminal: only for the orchestrator, only when memory
/// is on. None for everyone else, so the hook stays silent. `context_tokens` scales the budget down.
pub fn boot_note(terminal: &str, context_tokens: Option<u32>) -> Option<String> {
    let person = crate::settings::read_person();
    if !person.memory_enabled { return None; }
    let info = crate::wire::terminal_info(terminal)?;
    if info.role.as_deref() != Some("orchestrator") { return None; }
    let project = info.project.as_deref().and_then(|p| ProjectSlug::parse(p).ok());
    let store = Store::new(Store::default_root(), super::Limits::from_person(&person));
    Some(store.boot_packet(project.as_ref(), now().date(), super::scaled_budget(person.memory_boot_budget, context_tokens), person.memory_boot))
}
