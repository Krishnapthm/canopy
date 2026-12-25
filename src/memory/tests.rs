use super::cli::{Review, Role, Verb, parse, role_from, run};
use super::*;
use crate::settings::{MemoryBoot, ReviewMode};

fn at(d: u32, h: u32, m: u32) -> NaiveDateTime { NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_hms_opt(h, m, 0).unwrap() }
fn today() -> NaiveDateTime { at(20, 14, 30) }

struct Dir(PathBuf);
impl Drop for Dir { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

fn store(name: &str) -> (Store, Dir) {
    let dir = std::env::temp_dir().join(format!("canopy-memory-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    (Store::new(dir.clone(), Limits { profile_cap: 200, project_cap: 3000 }), Dir(dir))
}

fn slug(s: &str) -> ProjectSlug { ProjectSlug::parse(s).unwrap() }

#[test]
fn names_are_checked_once() {
    assert!(ProjectSlug::parse("Canopy-2").is_ok());
    assert_eq!(ProjectSlug::parse(" Canopy ").unwrap().as_str(), "canopy");
    for bad in ["", "../x", "a/b", "-x", "a b", "é"] { assert!(NoteTopic::parse(bad).is_err(), "{bad}"); }
    assert!(HelperId::parse("t7").is_ok());
    assert!(HelperId::parse("../t7").is_err());
    assert_eq!(Target::parse("notes/x.md").unwrap(), Target::Note(NoteTopic::parse("x").unwrap()));
    assert!(Target::parse("journal/2026-12-20.md").is_err());
    assert!(Target::parse("notes/../x.md").is_err());
}

#[test]
fn redaction_removes_keys_and_numbers_but_keeps_ordinary_text() {
    let r = redact;
    assert_eq!(r("key sk-ant-api03-abcdefghijklmnop1234 ok"), "key [redacted] ok");
    assert_eq!(r("ghp_abcdefghijklmnopqrstuvwxyz0123456789"), "[redacted]");
    assert_eq!(r("AKIAIOSFODNN7EXAMPLE and more"), "[redacted] and more");
    assert_eq!(r(&"a1b2c3d4".repeat(8)), "[redacted]");
    assert_eq!(r("Zm9vYmFyQmF6MTIzNDU2Nzg5MEFiY2RlZmdoaWprbG1ub3A"), "[redacted]");
    assert_eq!(r("card 4242 4242 4242 4242."), "card [redacted].");
    assert_eq!(r("account 123456789012"), "account [redacted]");
    assert_eq!(r("iban 1234-5678-9012"), "iban [redacted]");
    // Not secrets: a git commit, dates, issue numbers, a phone-sized group, plain long words.
    let sha = "0123456789abcdef0123456789abcdef01234567";
    assert_eq!(r(&format!("fixed in {sha}")), format!("fixed in {sha}"));
    assert_eq!(r("on 2026-12-20 at 14:30, issue #169, 3 of 10"), "on 2026-12-20 at 14:30, issue #169, 3 of 10");
    assert_eq!(r("internationalization-and-localization"), "internationalization-and-localization");
}

#[test]
fn remember_redacts_refuses_over_cap_and_keeps_history_out_of_the_cap() {
    let (s, _d) = store("cap");
    assert!(s.remember(None, "Prefers short answers. token sk-abcdefghijklmnopqrstuvwx").unwrap());
    assert!(!s.remember(None, "Prefers short answers. token sk-abcdefghijklmnopqrstuvwx").unwrap());
    assert_eq!(s.read(&s.profile_path()), "- Prefers short answers. token [redacted]\n");
    let err = s.remember(None, &"word ".repeat(60)).unwrap_err();
    assert!(matches!(err, MemoryError::OverCap { cap: 200, .. }), "{err:?}");
    let msg = err.to_string();
    assert!(msg.contains("profile.md") && msg.contains("200") && msg.contains("condense first"), "{msg}");
    // The refused write left the file as it was.
    assert_eq!(s.read(&s.profile_path()), "- Prefers short answers. token [redacted]\n");
    // History is outside the cap.
    for i in 0..30 { s.remember(None, &format!("line {i}")).ok(); }
    let before = s.card_text(&Card::Profile).chars().count();
    assert!(before <= 200);
    s.supersede_line(&Card::Profile, "line 3", today()).unwrap();
    assert!(s.read(&s.profile_path()).contains("## History\n- superseded 2026-12-20: line 3"));
    assert!(!s.card_text(&Card::Profile).contains("line 3\n"));
}

#[test]
fn project_cards_start_with_a_heading_and_update_in_place() {
    let (s, _d) = store("card");
    let p = slug("canopy");
    s.remember(Some(&p), "Epic 162 in progress").unwrap();
    assert_eq!(s.read(&s.project_path(&p)), "# canopy\n\n- Epic 162 in progress\n");
    s.update_line(&Card::Project(p.clone()), "Epic 162", "Epic 162 merged").unwrap();
    assert_eq!(s.read(&s.project_path(&p)), "# canopy\n\n- Epic 162 merged\n");
    s.supersede_line(&Card::Project(p.clone()), "merged", today()).unwrap();
    assert_eq!(s.read(&s.project_path(&p)), "# canopy\n\n## History\n- superseded 2026-12-20: Epic 162 merged\n");
    assert!(matches!(s.update_line(&Card::Project(p), "nope", "x"), Err(MemoryError::Invalid(_))));
}

#[test]
fn notes_keep_frontmatter_and_supersede_without_deleting() {
    let (s, _d) = store("note");
    let t = NoteTopic::parse("db-choice").unwrap();
    s.add_note(&t, NoteKind::Decision, "user", "Use SQLite for local state.", at(19, 9, 0)).unwrap();
    s.add_note(&t, NoteKind::Fact, "tidy", "Second line", today()).unwrap();
    let n = s.read_note(&t, today()).unwrap();
    assert_eq!((n.kind, n.created.as_str(), n.updated.as_str(), n.source.as_str()), (NoteKind::Decision, "2026-12-19", "2026-12-20", "user"));
    assert_eq!(n.body, "Use SQLite for local state.\nSecond line");
    assert!(s.read(&s.note_path(&t)).starts_with("---\ntype: decision\ncreated: 2026-12-19\nupdated: 2026-12-20\nsource: user\nstatus: active\nsuperseded_by: \n---\n"));
    s.supersede_note(&t, Some(NoteTopic::parse("db-2").unwrap()), today()).unwrap();
    let n = s.read_note(&t, today()).unwrap();
    assert_eq!((n.status, n.superseded_by.as_ref().map(NoteTopic::as_str)), (NoteStatus::Superseded, Some("db-2")));
    // A hand-written note without frontmatter still reads.
    std::fs::write(s.note_path(&NoteTopic::parse("plain").unwrap()), "just text\n").unwrap();
    assert_eq!(s.read_note(&NoteTopic::parse("plain").unwrap(), today()).unwrap().body, "just text");
}

#[test]
fn a_forgotten_fact_never_comes_back() {
    let (s, _d) = store("forget");
    let p = slug("canopy");
    s.remember(None, "Lives in Berlin").unwrap();
    s.add_note(&NoteTopic::parse("home").unwrap(), NoteKind::Fact, "user", "Lives in Berlin, flat 4", today()).unwrap();
    let changed = s.forget_text("lives in berlin", today()).unwrap();
    assert_eq!(changed, ["profile.md", "notes/home.md"]);
    assert!(!s.read(&s.profile_path()).contains("Berlin"));
    assert!(s.read(&s.forgotten_path()).contains("- 2026-12-20: lives in berlin"));
    assert_eq!(s.remember(Some(&p), "The user lives in Berlin!"), Err(MemoryError::Forgotten));
    assert_eq!(s.add_note(&NoteTopic::parse("x").unwrap(), NoteKind::Fact, "tidy", "lives in Berlin", today()), Err(MemoryError::Forgotten));
    // A tidy proposal for it is dropped in every mode, and nothing is queued or written.
    let json = r#"[{"op":"ADD","file":"notes/city.md","text":"User lives in Berlin"},{"op":"NOOP"}]"#;
    for mode in [ReviewMode::Ask, ReviewMode::Auto] {
        let out = apply_proposals(&s, json, mode, "tidy", today()).unwrap();
        assert!(out.applied.is_empty() && out.queued.is_empty() && out.dropped.len() == 1, "{out:?}");
    }
    assert!(s.review_items().is_empty());
    assert!(!s.note_path(&NoteTopic::parse("city").unwrap()).exists());
    // A file can be forgotten whole: its lines become tombstones.
    s.add_note(&NoteTopic::parse("old").unwrap(), NoteKind::Fact, "user", "the staging server is box-9.", today()).unwrap();
    s.forget_file("notes/old.md", today()).unwrap();
    assert!(!s.note_path(&NoteTopic::parse("old").unwrap()).exists());
    assert!(s.forget_file("forgotten.md", today()).is_err() && s.forgotten_path().exists(), "the tombstone list is never deleted by forgetting");
    assert!(s.is_forgotten("note: the staging server is box-9, still."));
}

#[test]
fn forgetting_matches_whole_words_and_lists_them_before_deleting() {
    let (s, _d) = store("forget-words");
    s.remember(None, "The dev server uses port 3000").unwrap();
    s.remember(None, "Writes the weekly report for support").unwrap();
    s.add_note(&NoteTopic::parse("trip").unwrap(), NoteKind::Reference, "user", "Important: the port of Hamburg", today()).unwrap();
    let go = |line: &str| run(&s, &Role::Person, parse(&line.split(' ').map(str::to_owned).collect::<Vec<_>>()).unwrap(), &no_editor).unwrap();
    let before = (s.read(&s.profile_path()), s.read(&s.note_path(&NoteTopic::parse("trip").unwrap())));
    let listed = go("forget port");
    assert!(listed.contains("Nothing was deleted") && listed.contains("port 3000") && listed.contains("port of Hamburg"), "{listed}");
    assert!(!listed.contains("weekly report"), "{listed}");
    assert_eq!((s.read(&s.profile_path()), s.read(&s.note_path(&NoteTopic::parse("trip").unwrap()))), before);
    assert!(!s.forgotten_path().exists(), "listing writes no tombstone");
    go("forget --yes port");
    let profile = s.read(&s.profile_path());
    assert!(!profile.contains("3000") && profile.contains("weekly report"), "{profile}");
    assert!(!s.is_forgotten("a new report"), "a tombstone matches whole words too");
    assert!(s.is_forgotten("Which port?"));
    // Frontmatter is not a fact: the note keeps its kind.
    go("forget reference --yes");
    assert!(s.read(&s.note_path(&NoteTopic::parse("trip").unwrap())).contains("type: reference"));
    // Phrases, punctuation and scripts without spaces or with combining marks.
    s.remember(None, "Likes box-9, Café und नमस्ते 喜欢喝茶").unwrap();
    for (words, hit) in [("box 9", true), ("BOX-9", true), ("café", true), ("caf", false), ("喜欢", true), ("नमस", false), ("नमस्ते", true), ("9 box", false)] {
        let found = s.would_forget(words).is_ok_and(|r| !r.is_empty());
        assert_eq!(found, hit, "{words}");
    }
}

#[test]
fn a_fact_is_not_found_by_a_piece_of_a_word() {
    let (s, _d) = store("revise-words");
    s.remember(None, "Writes the weekly report").unwrap();
    assert!(s.revise("port", "", today()).is_err());
    assert!(s.read(&s.profile_path()).contains("weekly report"));
}

#[test]
fn a_forgotten_card_does_not_forget_its_heading() {
    let (s, _d) = store("headings");
    let p = slug("my-website");
    s.remember(Some(&p), "Hosted on the old box").unwrap();
    s.forget_file("projects/my-website.md", today()).unwrap();
    assert!(!s.read(&s.forgotten_path()).contains("my-website"), "the heading is not a fact");
    assert!(s.remember(None, "Deploys my website on Fridays").unwrap());
    // A heading saved by an earlier version stops blocking once the project is known.
    s.write(&s.forgotten_path(), "# Forgotten\n\n- 2026-12-01: my-website\n- 2026-12-01: Hosted on the old box\n").unwrap();
    std::fs::create_dir_all(s.threads_dir(&p)).unwrap();
    assert!(s.remember(None, "Sells my website in May").unwrap());
    assert_eq!(s.remember(None, "Hosted on the old box"), Err(MemoryError::Forgotten), "facts still block");
}

#[test]
fn journal_lines_append_and_the_digest_keeps_the_last_five() {
    let (s, _d) = store("journal");
    let p = slug("canopy");
    for i in 0..7 { s.journal_append(at(20, 9, i), &p, "claude", &format!("ask {i} | with bar"), &format!("done {i} key sk-abcdefghijklmnopqrstuvwx")).unwrap(); }
    let text = s.read(&s.journal_path("2026-12-20"));
    assert!(text.starts_with("# 2026-12-20\n\n## Digest\n"));
    assert_eq!(text.matches("\n- 09:0").count(), 12);
    assert!(text.contains("- 09:00 | claude | canopy | ask: ask 0 / with bar | outcome: done 0 key [redacted]"));
    let digest = s.journal_digest("2026-12-20");
    assert_eq!(digest.len(), 5);
    assert!(digest[0].starts_with("09:02 ") && digest[4].starts_with("09:06 "));
    // Earlier turns are still in the Turns section, in order.
    let turns = text.split("## Turns\n").nth(1).unwrap();
    assert_eq!(turns.lines().filter(|l| l.starts_with("- ")).count(), 7);
}

fn fixture(s: &Store) {
    let p = slug("canopy");
    s.write(&s.profile_path(), "- Prefers short answers.\n- Works in Rust.\n").unwrap();
    s.write(&s.project_path(&p), "# canopy\n\n- Orchestrator epic 162 in progress.\n\n## History\n- superseded 2026-12-01: old plan\n").unwrap();
    for d in [17, 18, 19, 20] { s.journal_append(at(d, 10, 0), &p, "claude", &format!("ask {d}"), &format!("outcome {d}")).unwrap(); }
}

#[test]
fn l0_packet_is_exactly_the_expected_text_and_within_budget() {
    let (s, _d) = store("boot");
    fixture(&s);
    let packet = s.boot_packet(Some(&slug("canopy")), today().date(), 1500, MemoryBoot::Full);
    let expected = format!("# Canopy memory\n\n## How memory works\n{HOW}\n\n\
## Profile\n- Prefers short answers.\n- Works in Rust.\n\n\
## Project canopy\n# canopy\n\n- Orchestrator epic 162 in progress.\n\n\
## Journal 2026-12-20\n- 10:00 | claude | canopy | ask: ask 20 | outcome: outcome 20\n\n\
## Journal 2026-12-19\n- 10:00 | claude | canopy | ask: ask 19 | outcome: outcome 19\n\n\
## Journal 2026-12-18\n- 10:00 | claude | canopy | ask: ask 18 | outcome: outcome 18\n", HOW = super::boot::HOW);
    assert_eq!(packet, expected);
    assert!(tokens(&packet) <= 1500);
    assert!(!packet.contains("old plan"), "history is not loaded");
    // No project: the card is left out.
    assert!(!s.boot_packet(None, today().date(), 1500, MemoryBoot::Full).contains("## Project"));
}

#[test]
fn l0_trims_lowest_priority_first_and_never_passes_the_budget() {
    let (s, _d) = store("trim");
    fixture(&s);
    let p = slug("canopy");
    for i in 0..12 { s.remember(Some(&p), &format!("Card fact number {i} with some words")).unwrap(); }
    let how = tokens(&format!("# Canopy memory\n\n## How memory works\n{}\n", super::boot::HOW));
    let mut lines_before = 0;
    let mut saw_trim = false;
    for budget in (how..how + 400).step_by(5) {
        let packet = s.boot_packet(Some(&p), today().date(), budget, MemoryBoot::Full);
        assert!(tokens(&packet) <= budget, "budget {budget}: {} tokens", tokens(&packet));
        assert!(packet.contains("How memory works"));
        // More room never loses a line, and journals only show once the card is whole.
        let lines = packet.lines().count();
        assert!(lines >= lines_before, "budget {budget}");
        lines_before = lines;
        if packet.contains("## Journal") { assert!(!packet.contains("(trimmed") && packet.contains("Card fact number 11")); }
        if packet.contains("(trimmed") { saw_trim = true; assert!(!packet.contains("## Journal")); }
        // The profile comes before the card: no card line without the whole profile.
        if packet.contains("Card fact number 0") { assert!(packet.contains("- Works in Rust.")); }
    }
    assert!(saw_trim);
    assert_eq!(scaled_budget(1500, None), 1500);
    assert_eq!(scaled_budget(1500, Some(200_000)), 1500);
    assert_eq!(scaled_budget(1500, Some(8_000)), 500);
    assert_eq!(scaled_budget(1500, Some(1_000)), 200);
}

#[test]
fn search_ranks_caps_and_skips_scratch_and_superseded() {
    let (s, _d) = store("search");
    fixture(&s);
    let p = slug("canopy");
    s.add_note(&NoteTopic::parse("sqlite").unwrap(), NoteKind::Decision, "user", &format!("We chose SQLite for state. {}", "x".repeat(400)), today()).unwrap();
    s.add_note(&NoteTopic::parse("old-db").unwrap(), NoteKind::Decision, "user", "We chose sqlite once", today()).unwrap();
    s.supersede_note(&NoteTopic::parse("old-db").unwrap(), None, today()).unwrap();
    s.write(&s.scratch_dir(&HelperId::parse("t3").unwrap()).join("n.md"), "sqlite secret plan").unwrap();
    s.write(&s.threads_dir(&p).join("a.summary.md"), "Thread talked about sqlite and Rust").unwrap();
    let hits = s.search("SQLite rust");
    let files: Vec<&str> = hits.iter().map(|h| h.file.as_str()).collect();
    assert_eq!(files, ["threads/canopy/a.summary.md", "notes/sqlite.md", "profile.md"]);
    assert!(hits.iter().all(|h| h.snippet.chars().count() <= 163));
    for i in 0..9 { s.add_note(&NoteTopic::parse(&format!("n{i}")).unwrap(), NoteKind::Fact, "user", "sqlite again", today()).unwrap(); }
    assert_eq!(s.search("sqlite").len(), 5);
    assert!(s.search("   ").is_empty());
    assert!(s.search("zzzz").is_empty());
}

#[test]
fn search_reads_the_end_of_a_long_transcript() {
    let (s, _d) = store("search-tail");
    let dir = s.threads_dir(&slug("canopy"));
    let old = "{\"text\":\"ancient pangolin\"}\n";
    let filler = format!("{{\"text\":\"{}\"}}\n", "é".repeat(500));
    s.write(&dir.join("a.jsonl"), &format!("{old}{}{{\"text\":\"fresh quokka\"}}\n", filler.repeat(400))).unwrap();
    // One line longer than the limit: its end is still searched.
    s.write(&dir.join("b.jsonl"), &format!("{}narwhal\n", "é".repeat(200_000))).unwrap();
    assert_eq!(s.search("quokka").len(), 1);
    assert_eq!(s.search("narwhal").len(), 1);
    assert!(s.search("pangolin").is_empty(), "only the recent end is read");
}

fn helper(id: &str) -> Role { Role::Helper(HelperId::parse(id).unwrap()) }
fn no_editor(_: &std::path::Path) -> Result<(), String> { panic!("no editor in tests") }

#[test]
fn roles_follow_the_core_label() {
    let info = |role: Option<&str>, agent| crate::wire::TerminalInfo { role: role.map(str::to_owned), project: None, agent };
    assert_eq!(role_from(None, None).unwrap(), Role::Person);
    assert_eq!(role_from(Some("t1"), Some(&info(Some("orchestrator"), true))).unwrap(), Role::Orchestrator);
    assert_eq!(role_from(Some("t1"), Some(&info(None, true))).unwrap(), helper("t1"));
    assert_eq!(role_from(Some("t1"), Some(&info(None, false))).unwrap(), Role::Person);
    assert_eq!(role_from(Some("t1"), None).unwrap(), helper("t1"));
    assert!(role_from(Some("../x"), None).is_err());
}

#[test]
fn cli_arguments_parse() {
    let a = |s: &str| parse(&s.split(' ').filter(|w| !w.is_empty()).map(str::to_owned).collect::<Vec<_>>());
    assert_eq!(a("").unwrap(), Verb::List);
    assert_eq!(a("search sqlite rust").unwrap(), Verb::Search("sqlite rust".into()));
    assert_eq!(a("remember --project canopy ship it").unwrap(), Verb::Remember { project: Some("canopy".into()), text: "ship it".into() });
    assert_eq!(a("remember likes tea").unwrap(), Verb::Remember { project: None, text: "likes tea".into() });
    assert_eq!(a("review").unwrap(), Verb::Review(Review::List));
    assert_eq!(a("review accept 2").unwrap(), Verb::Review(Review::Accept(2)));
    assert_eq!(a("boot --project x").unwrap(), Verb::Boot { project: Some("x".into()) });
    for bad in ["remember", "read", "review accept", "review accept 0", "review nope", "frobnicate"] { assert!(a(bad).is_err(), "{bad}"); }
}

#[test]
fn helpers_write_only_to_their_scratch_and_the_orchestrator_promotes() {
    let (s, _d) = store("roles");
    fixture(&s);
    let me = helper("t3");
    let go = |role: &Role, line: &str| run(&s, role, parse(&line.split(' ').map(str::to_owned).collect::<Vec<_>>()).unwrap(), &no_editor);
    // A helper's remember lands in its scratch, redacted, not in the profile.
    let out = go(&me, "remember found ghp_abcdefghijklmnopqrstuvwxyz012345 in env").unwrap();
    assert!(out.contains("scratch/t3/notes.md"));
    assert_eq!(s.read(&s.root().join("scratch/t3/notes.md")), "- found [redacted] in env\n");
    assert!(!s.read(&s.profile_path()).contains("found"));
    // Everything else shared is refused for it.
    for line in ["forget profile.md", "edit profile.md", "edit scratch/t9/x.md", "promote scratch/t3/notes.md", "review accept 1", "boot", "read scratch/t9/x.md"] {
        assert!(go(&me, line).is_err(), "{line}");
    }
    s.write(&s.root().join("scratch/t9/x.md"), "other helper").unwrap();
    assert!(!go(&me, "list").unwrap().contains("scratch/t9"));
    assert!(go(&me, "list").unwrap().contains("scratch/t3/notes.md"));
    // It can read shared memory and remove its own scratch file.
    assert!(go(&me, "read profile.md").unwrap().contains("Prefers short answers"));
    assert!(go(&me, "forget scratch/t3/notes.md").unwrap().contains("Nothing was deleted"));
    assert!(s.root().join("scratch/t3/notes.md").exists());
    assert!(go(&me, "forget scratch/t3/notes.md --yes").is_ok());
    assert!(!s.root().join("scratch/t3/notes.md").exists());
    // The orchestrator promotes a scratch file: it waits in the review list, whatever the mode.
    s.write(&s.root().join("scratch/t3/Build Notes.md"), "Use CANOPY_HOME in tests.\n").unwrap();
    let out = go(&Role::Orchestrator, "promote scratch/t3/Build Notes.md").unwrap();
    assert!(out.contains("notes/build-notes.md"));
    let items = s.review_items();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].source, "promote:t3");
    assert!(go(&Role::Person, "review").unwrap().starts_with("1. ADD notes/build-notes.md: Use CANOPY_HOME in tests."));
    // Orchestrator output is wrapped as untrusted data; the person's is not.
    assert!(go(&Role::Orchestrator, "read profile.md").unwrap().starts_with("<pane-content"));
    assert!(!go(&Role::Person, "read profile.md").unwrap().contains("pane-content"));
    // Accepting applies it and empties the list; the note says where it came from.
    go(&Role::Person, "review accept 1").unwrap();
    assert!(s.review_items().is_empty());
    assert_eq!(s.read_note(&NoteTopic::parse("build-notes").unwrap(), today()).unwrap().source, "promote:t3");
    // Remember by the person or orchestrator goes to the profile or the card.
    go(&Role::Orchestrator, "remember --project canopy Reviews run on Fridays").unwrap();
    assert!(s.read(&s.project_path(&slug("canopy"))).contains("- Reviews run on Fridays"));
    assert!(go(&Role::Person, "remember --project Bad/Name x").is_err());
}

#[test]
fn tidy_is_due_at_a_new_day_or_after_a_thread_and_never_on_a_timer() {
    let (s, _d) = store("due");
    assert!(!s.tidy_due(today()), "nothing to tidy yet");
    fixture(&s);
    assert!(s.tidy_due(today()));
    s.tidy_done(today()).unwrap();
    assert!(!s.tidy_due(at(20, 23, 59)));
    s.note_thread_end().unwrap();
    assert!(s.tidy_due(at(20, 23, 59)));
    s.tidy_done(at(20, 23, 59)).unwrap();
    assert!(!s.tidy_due(at(20, 23, 59)));
    assert!(s.tidy_due(at(21, 0, 1)));
}

#[test]
fn tidy_prompt_names_the_ops_and_carries_the_files() {
    let (s, _d) = store("prompt");
    fixture(&s);
    s.add_note(&NoteTopic::parse("a").unwrap(), NoteKind::Fact, "user", "A fact", today()).unwrap();
    let p = s.tidy_prompt(today(), Some(&slug("canopy")));
    for needle in ["ADD", "UPDATE", "SUPERSEDE", "NOOP", "link related notes", "merge duplicate", "=== profile.md ===", "=== projects/canopy.md ===", "=== notes/a.md ===", "prefer its card"] {
        assert!(p.contains(needle), "{needle}\n{p}");
    }
}

#[test]
fn proposals_parse_from_a_noisy_reply_and_follow_the_review_mode() {
    let reply = "Here you go:\n```json\n[{\"op\":\"ADD\",\"file\":\"notes/tea.md\",\"text\":\"Likes tea\"},\
{\"op\":\"UPDATE\",\"file\":\"profile.md\",\"old\":\"short answers\",\"text\":\"Prefers very short answers\"},\
{\"op\":\"SUPERSEDE\",\"file\":\"profile.md\",\"old\":\"Works in Rust\"},\
{\"op\":\"ADD\",\"file\":\"../escape.md\",\"text\":\"bad\"},{\"op\":\"NOOP\"}]\n```";
    assert_eq!(parse_proposals(reply).unwrap().len(), 5);
    assert!(parse_proposals("no list").is_err());
    assert!(parse_proposals("[{\"op\":\"DELETE\"}]").is_err());

    let (s, _d) = store("modes");
    fixture(&s);
    let before = s.read(&s.profile_path());
    // off: everything dropped.
    let out = apply_proposals(&s, reply, ReviewMode::Off, "tidy", today()).unwrap();
    assert_eq!((out.applied.len(), out.queued.len(), out.dropped.len()), (0, 0, 4));
    assert_eq!(s.read(&s.profile_path()), before);
    // ask: the three good ones queue (the escape is dropped), nothing changes on disk, and a repeat adds nothing.
    let out = apply_proposals(&s, reply, ReviewMode::Ask, "tidy", today()).unwrap();
    assert_eq!((out.applied.len(), out.queued.len(), out.dropped.len()), (0, 3, 1));
    assert_eq!(s.read(&s.profile_path()), before);
    apply_proposals(&s, reply, ReviewMode::Ask, "tidy", today()).unwrap();
    assert_eq!(s.review_items().len(), 3);
    assert!(s.read(&s.review_path()).contains("### UPDATE profile.md\nsource: tidy\ndate: 2026-12-20\nold: short answers\n> Prefers very short answers\n"));
    s.review_reject(1).unwrap();
    assert_eq!(s.review_items().len(), 2);
    // auto: applied and logged.
    let out = apply_proposals(&s, reply, ReviewMode::Auto, "tidy", today()).unwrap();
    assert_eq!((out.applied.len(), out.dropped.len()), (3, 1));
    let profile = s.read(&s.profile_path());
    assert!(profile.contains("- Prefers very short answers\n") && !profile.contains("\n- Works in Rust"), "{profile}");
    assert!(profile.contains("## History\n- superseded 2026-12-20: Works in Rust."));
    assert!(s.read(&s.note_path(&NoteTopic::parse("tea").unwrap())).contains("Likes tea"));
    assert_eq!(s.read(&s.root().join("tidy-log.md")).lines().count(), 3);
}

#[test]
fn a_proposal_with_an_empty_old_changes_nothing() {
    let (s, _d) = store("empty-old");
    fixture(&s);
    s.add_note(&NoteTopic::parse("tea").unwrap(), NoteKind::Fact, "user", "Likes tea", today()).unwrap();
    let before = s.files();
    let json = r#"[{"op":"UPDATE","file":"profile.md","old":"","text":"Likes coffee"},{"op":"SUPERSEDE","file":"profile.md","old":" "},
        {"op":"UPDATE","file":"notes/tea.md","old":"","text":"Likes coffee"}]"#;
    let out = apply_proposals(&s, json, ReviewMode::Auto, "tidy", today()).unwrap();
    assert_eq!((out.applied.len(), out.dropped.len()), (0, 3), "{out:?}");
    assert_eq!(s.files(), before);
    s.write(&s.review_path(), "# Review\n\n### UPDATE profile.md\nsource: tidy\ndate: 2026-12-20\n> Likes coffee\n").unwrap();
    assert!(s.review_items().is_empty() && s.review_accept(1, today()).is_err());
}

#[test]
fn an_over_cap_proposal_is_dropped_not_half_applied() {
    let (s, _d) = store("overcap");
    fixture(&s);
    let json = serde_json::json!([{"op":"ADD","file":"profile.md","text":"word ".repeat(80)}]).to_string();
    let out = apply_proposals(&s, &json, ReviewMode::Auto, "tidy", today()).unwrap();
    assert!(out.applied.is_empty() && out.dropped.len() == 1 && out.dropped[0].contains("condense first"), "{out:?}");
}

#[test]
fn list_shows_files_and_hides_nothing_shared() {
    let (s, _d) = store("list");
    assert!(run(&s, &Role::Person, Verb::List, &no_editor).unwrap().starts_with("No memory yet"));
    fixture(&s);
    let out = run(&s, &Role::Person, Verb::List, &no_editor).unwrap();
    assert!(out.contains("profile.md  ") && out.contains("projects/canopy.md") && out.contains("journal/2026-12-20.md"));
    assert!(s.safe_path("../x").is_err() && s.safe_path("/etc/passwd").is_err());
}

/// The Memory pane's list: grouped files, working folders left out, review items numbered for `review accept <n>`.
#[test]
fn the_pane_index_groups_files_and_numbers_review_items() {
    let (s, _d) = store("index");
    assert_eq!(s.index()["groups"], serde_json::json!([]));
    fixture(&s);
    s.write(&s.root().join("threads/general/main.jsonl"), "{}\n").unwrap();
    s.write(&s.root().join("scratch/t1/notes.md"), "- x\n").unwrap();
    s.queue(vec![ReviewItem { proposal: Proposal::Add { file: "notes/x.md".into(), text: "a".into() }, source: "tidy".into(), date: "2026-12-20".into() }]).unwrap();
    let index = s.index();
    let titles: Vec<&str> = index["groups"].as_array().unwrap().iter().map(|g| g["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["Profile", "Projects", "Journal"]);
    assert!(!index.to_string().contains("threads/") && !index.to_string().contains("scratch/"));
    assert_eq!((index["review"][0]["n"].as_u64(), index["review"][0]["source"].as_str()), (Some(1), Some("tidy")));
}

#[test]
fn the_settings_have_the_documented_defaults() {
    let p = crate::settings::Person::default();
    assert_eq!((p.memory_enabled, p.memory_boot_budget, p.memory_review, p.memory_tidy_model.as_str(), p.memory_profile_cap, p.memory_project_cap), (true, 1500, ReviewMode::Ask, "", 2000, 3000));
    assert_eq!((p.thread_compact_at, p.thread_keep_turns), (0.7, 20));
}

#[test]
fn the_index_boot_loads_the_profile_and_one_line_per_note() {
    let (s, _dir) = store("boot-index");
    s.remember(None, "likes blue").unwrap();
    s.remember(Some(&slug("canopy")), "run the tests before a push\nalways").unwrap();
    let index = s.boot_packet(Some(&slug("canopy")), today().date(), 1500, MemoryBoot::Index);
    assert!(index.contains("## Profile\n- likes blue") && index.contains("## Index\n- projects/canopy.md: run the tests before a push"), "{index}");
    assert!(!index.contains("## Project ") && !index.contains("## Journal"), "{index}");
}
