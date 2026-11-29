//! Typed comments shared by panes, with one app-home store per target.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// A stable identifier for a comment and its optional screenshot attachment.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Hash, Serialize)]
pub(crate) struct CommentId(String);

impl CommentId {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        Self(format!(
            "{time:x}-{:x}-{:x}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn attachment_key(&self) -> String {
        format!("{:x}", Sha256::digest(self.0.as_bytes()))
    }
}

/// The SHA-256 content revision of a file-backed target, or empty for a live target.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct Revision(String);

impl Revision {
    pub(crate) fn from_bytes(content: &[u8]) -> Self {
        Self(format!("{:x}", Sha256::digest(content)))
    }
}

/// The part of a pane a comment refers to.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Anchor {
    /// UTF-8 byte offsets into the target's content.
    Text {
        start: usize,
        end: usize,
        quote: String,
    },
    Region {
        rect: [f32; 4],
    },
    Element {
        selector: String,
        rect: [f32; 4],
    },
    Page {
        page: u32,
        rect: [f32; 4],
    },
    /// A selected passage on a PDF page, identified by its occurrence on that page.
    PageQuote {
        page: u32,
        quote: String,
        occurrence: usize,
    },
}

/// One unsent note attached to a pane target.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub(crate) struct Comment {
    pub(crate) id: CommentId,
    pub(crate) anchor: Anchor,
    pub(crate) text: String,
    pub(crate) created: u64,
}

impl Comment {
    pub(crate) fn new(anchor: Anchor, text: String) -> Self {
        Self {
            id: CommentId::new(),
            anchor,
            text,
            created: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        }
    }
}

/// A document or live pane that owns comments.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Hash, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub(crate) enum Target {
    File(PathBuf),
    Plan(PathBuf),
    Browser(String),
    Pdf(PathBuf),
    Image(PathBuf),
    Sim(String),
}

impl Target {
    fn file_path(&self) -> Option<&Path> {
        match self {
            Self::File(path) | Self::Plan(path) | Self::Pdf(path) | Self::Image(path) => Some(path),
            Self::Browser(_) | Self::Sim(_) => None,
        }
    }
}

/// The comments for one pane target and its last observed content revision.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub(crate) struct CommentSet {
    pub(crate) target: Target,
    pub(crate) revision: Revision,
    pub(crate) comments: Vec<Comment>,
}

impl CommentSet {
    fn empty(target: Target, revision: Revision) -> Self {
        Self {
            target,
            revision,
            comments: Vec::new(),
        }
    }
}

/// A terminal address selected for comment delivery.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct AgentAddr(pub(crate) String);

/// Plain-text payload and optional stills for the canvas sender.
pub(crate) struct Delivery {
    pub(crate) to: AgentAddr,
    pub(crate) text: String,
    pub(crate) images: Vec<String>,
    pub(crate) comment_ids: Vec<CommentId>,
    pub(crate) subject: &'static str,
    pub(crate) submit: bool,
}

/// The user's app-home comment store. Target files are named by their target hash.
pub(crate) struct Store {
    root: PathBuf,
}

impl Store {
    pub(crate) fn app_home() -> Self {
        Self::at(crate::mods::app_dir().join("comments"))
    }

    fn at(root: PathBuf) -> Self {
        Self { root }
    }

    fn target_path(&self, target: &Target) -> PathBuf {
        let bytes = serde_json::to_vec(target).expect("comment targets are serializable");
        self.root.join(format!("{:x}.json", Sha256::digest(bytes)))
    }

    /// Loads a target's comments, hashing file bytes and migrating anchors when content changed.
    pub(crate) fn load(&self, target: Target, content: Option<&[u8]>) -> io::Result<Load> {
        let path = self.target_path(&target);
        let stored = match std::fs::read(&path) {
            Ok(bytes) => Some(serde_json::from_slice::<CommentSet>(&bytes).map_err(invalid_data)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        let disk_content = match (content, target.file_path()) {
            (Some(_), _) | (None, None) => None,
            (None, Some(path)) => Some(std::fs::read(path)?),
        };
        let bytes = content.or(disk_content.as_deref());
        let revision = bytes.map(Revision::from_bytes).unwrap_or_default();
        let stored_exists = stored.is_some();
        let mut set = stored
            .filter(|set| set.target == target)
            .unwrap_or_else(|| CommentSet::empty(target.clone(), revision.clone()));
        let mut plan_changed = false;
        if set.revision != revision {
            let old_ids: Vec<_> = set
                .comments
                .iter()
                .map(|comment| comment.id.clone())
                .collect();
            if matches!(target, Target::Plan(_)) && !set.comments.is_empty() {
                set.comments.clear();
                plan_changed = true;
            } else if matches!(target, Target::File(_)) {
                if let Some(bytes) = bytes {
                    set.comments
                        .retain_mut(|comment| reanchor(&mut comment.anchor, bytes));
                }
            }
            set.revision = revision;
            if stored_exists {
                self.save(&set)?;
                for id in old_ids
                    .into_iter()
                    .filter(|id| !set.comments.iter().any(|comment| &comment.id == id))
                {
                    self.remove_still(&id)?;
                }
            }
        }
        Ok(Load { set, plan_changed })
    }

    /// Persists a complete set with atomic replacement.
    pub(crate) fn save(&self, set: &CommentSet) -> io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        let bytes = serde_json::to_vec_pretty(set).map_err(invalid_data)?;
        crate::persist::write_atomic(&self.target_path(&set.target), bytes)
    }

    /// Stable location for an optional still associated with a comment.
    pub(crate) fn still_path(&self, id: &CommentId) -> PathBuf {
        self.root
            .join("stills")
            .join(format!("{}.png", id.attachment_key()))
    }

    /// Removes a comment's still after the comment is sent or deleted.
    pub(crate) fn remove_still(&self, id: &CommentId) -> io::Result<()> {
        match std::fs::remove_file(self.still_path(id)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// Builds the payload that the shared canvas sender pastes into an agent prompt.
    pub(crate) fn send(&self, set: &CommentSet, to: AgentAddr) -> Delivery {
        let mut images = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut comment_ids = Vec::with_capacity(set.comments.len());
        for comment in &set.comments {
            comment_ids.push(comment.id.clone());
            let path = self.still_path(&comment.id);
            if path.is_file() && seen.insert(path.clone()) {
                images.push(path.to_string_lossy().into_owned());
            }
        }
        Delivery {
            to,
            text: format(set),
            images,
            comment_ids,
            subject: "comment",
            submit: true,
        }
    }
}

/// A plan whose revision changed must clear all comments and let the caller show one toast.
pub(crate) struct Load {
    pub(crate) set: CommentSet,
    pub(crate) plan_changed: bool,
}

/// Formats comments as one plain-text message for an agent.
pub(crate) fn format(set: &CommentSet) -> String {
    set.comments
        .iter()
        .map(|comment| {
            let source = match &set.target {
                Target::File(path)
                | Target::Plan(path)
                | Target::Pdf(path)
                | Target::Image(path) => path.display().to_string(),
                Target::Browser(url) => url.clone(),
                Target::Sim(device) => device.clone(),
            };
            let anchor = match (&set.target, &comment.anchor) {
                (_, Anchor::Text { quote, .. }) => {
                    format!(
                        "@{source}\n> {}",
                        quote.lines().collect::<Vec<_>>().join("\n> ")
                    )
                }
                (
                    _,
                    Anchor::Region {
                        rect: [x, y, width, height],
                    },
                ) => format!("@{source} region {x},{y} {width}x{height}"),
                (_, Anchor::Element { selector, .. }) => format!("@{source} {selector}"),
                (Target::Pdf(path), Anchor::PageQuote { page, quote, .. }) => {
                    format!("@{} page {page}\n> {}", path.display(), quote.lines().collect::<Vec<_>>().join("\n> "))
                }
                (_, Anchor::PageQuote { page, quote, .. }) => {
                    format!("@{source} page {page}\n> {}", quote.lines().collect::<Vec<_>>().join("\n> "))
                }
                (Target::Pdf(path), Anchor::Page { page, .. }) => {
                    format!("@{} page {page}", path.display())
                }
                (_, Anchor::Page { page, .. }) => format!("@{source} page {page}"),
            };
            format!("{anchor}\n\n{}", comment.text.trim())
        })
        .collect::<Vec<_>>()
        .join("\n\n---\n\n")
}

/// Labels pasted text when delivery stops after it landed but before submission.
pub(crate) fn not_submitted(subject: &str) -> String {
    format!("The {subject} is in the agent's prompt, not submitted")
}

/// Resolves an explicit choice first; with no choice, a sole wire is the default.
pub(crate) fn recipient(
    agents: &[(String, bool, Value)],
    chosen: Option<&str>,
) -> Result<AgentAddr, &'static str> {
    if let Some(chosen) = chosen {
        return agents
            .iter()
            .find(|agent| agent.0 == chosen)
            .map(|agent| AgentAddr(agent.0.clone()))
            .ok_or("Choose a running agent first");
    }
    let mut wired = agents.iter().filter(|agent| agent.1);
    if let (Some((address, ..)), None) = (wired.next(), wired.next()) {
        return Ok(AgentAddr(address.clone()));
    }
    Err(if agents.is_empty() {
        "No agent is running to send this to"
    } else {
        "Choose an agent first"
    })
}

fn reanchor(anchor: &mut Anchor, content: &[u8]) -> bool {
    let Anchor::Text { start, end, quote } = anchor else {
        return true;
    };
    if quote.is_empty() {
        return false;
    }
    let Some(found) = content
        .windows(quote.len())
        .enumerate()
        .filter(|(_, bytes)| *bytes == quote.as_bytes())
        .min_by_key(|(at, _)| at.abs_diff(*start))
        .map(|(at, _)| at)
    else {
        return false;
    };
    *start = found;
    *end = found + quote.len();
    true
}

fn invalid_data(error: serde_json::Error) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn comment(anchor: Anchor, text: &str) -> Comment {
        Comment {
            id: CommentId::new(),
            anchor,
            text: text.into(),
            created: 1,
        }
    }
    fn temp_root() -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        std::env::temp_dir().join(format!(
            "canopy-comments-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn anchors_round_trip_through_json() {
        let anchor = Anchor::Element {
            selector: "main > button".into(),
            rect: [1., 2., 3., 4.],
        };
        let value = serde_json::to_value(&anchor).unwrap();
        assert_eq!(serde_json::from_value::<Anchor>(value).unwrap(), anchor);
    }

    #[test]
    fn changed_plan_revision_drops_comments() {
        let root = temp_root();
        let store = Store::at(root.clone());
        let target = Target::Plan("plan.md".into());
        let mut set = store.load(target.clone(), Some(b"old")).unwrap().set;
        set.comments.push(comment(
            Anchor::Text {
                start: 0,
                end: 3,
                quote: "old".into(),
            },
            "why",
        ));
        let still = store.still_path(&set.comments[0].id);
        std::fs::create_dir_all(still.parent().unwrap()).unwrap();
        std::fs::write(&still, b"png").unwrap();
        store.save(&set).unwrap();
        let loaded = store.load(target, Some(b"new")).unwrap();
        assert!(loaded.plan_changed);
        assert!(loaded.set.comments.is_empty());
        assert!(!still.exists());
        let loaded_again = store.load(loaded.set.target.clone(), Some(b"new")).unwrap();
        assert!(!loaded_again.plan_changed);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn file_comments_reanchor_to_nearest_matching_quote_and_drop_missing_quotes() {
        let root = temp_root();
        let store = Store::at(root.clone());
        let target = Target::File("notes.md".into());
        let mut set = store
            .load(target.clone(), Some(b"before phrase after"))
            .unwrap()
            .set;
        set.comments.push(comment(
            Anchor::Text {
                start: 7,
                end: 13,
                quote: "phrase".into(),
            },
            "keep",
        ));
        set.comments.push(comment(
            Anchor::Text {
                start: 0,
                end: 3,
                quote: "old".into(),
            },
            "drop",
        ));
        store.save(&set).unwrap();
        let loaded = store.load(target, Some(b"phrase then phrase")).unwrap();
        assert_eq!(loaded.set.comments.len(), 1);
        assert_eq!(
            loaded.set.comments[0].anchor,
            Anchor::Text {
                start: 12,
                end: 18,
                quote: "phrase".into()
            }
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn text_anchor_offsets_are_utf8_bytes() {
        let mut anchor = Anchor::Text {
            start: 0,
            end: 2,
            quote: "é".into(),
        };
        assert!(reanchor(&mut anchor, "other é".as_bytes()));
        assert_eq!(
            anchor,
            Anchor::Text {
                start: 6,
                end: 8,
                quote: "é".into()
            }
        );
    }

    #[test]
    fn store_load_save_and_still_cleanup() {
        let root = temp_root();
        let store = Store::at(root.clone());
        let mut set = store
            .load(Target::Browser("https://example.test".into()), None)
            .unwrap()
            .set;
        let value = comment(
            Anchor::Element {
                selector: "#save".into(),
                rect: [1., 2., 3., 4.],
            },
            "check",
        );
        let still = store.still_path(&value.id);
        std::fs::create_dir_all(still.parent().unwrap()).unwrap();
        std::fs::write(&still, b"png").unwrap();
        set.comments.push(value.clone());
        store.save(&set).unwrap();
        let delivery = store.send(&set, AgentAddr("t1".into()));
        assert_eq!(delivery.to, AgentAddr("t1".into()));
        assert_eq!(delivery.text, format(&set));
        assert_eq!(delivery.images, vec![still.to_string_lossy().into_owned()]);
        assert_eq!(delivery.comment_ids, vec![value.id.clone()]);
        let loaded = store.load(set.target.clone(), None).unwrap();
        assert_eq!(loaded.set.comments, set.comments);
        store.remove_still(&value.id).unwrap();
        assert!(!still.exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn formatter_covers_each_anchor() {
        let mut set = CommentSet::empty(Target::Sim("phone".into()), Revision::default());
        set.comments = vec![
            comment(
                Anchor::Text {
                    start: 2,
                    end: 7,
                    quote: "hello\nworld".into(),
                },
                "change this",
            ),
            comment(
                Anchor::Region {
                    rect: [2., 3., 4., 5.],
                },
                "area",
            ),
            comment(
                Anchor::Element {
                    selector: "#buy".into(),
                    rect: [0., 0., 1., 1.],
                },
                "element",
            ),
            comment(
                Anchor::Page {
                    page: 3,
                    rect: [0., 0., 1., 1.],
                },
                "page",
            ),
            comment(
                Anchor::PageQuote {
                    page: 4,
                    quote: "selected passage".into(),
                    occurrence: 2,
                },
                "",
            ),
        ];
        assert_eq!(
            format(&set),
            concat!(
                "@phone\n> hello\n> world\n\nchange this\n\n---\n\n",
                "@phone region 2,3 4x5\n\narea\n\n---\n\n",
                "@phone #buy\n\nelement\n\n---\n\n",
                "@phone page 3\n\npage\n\n---\n\n",
                "@phone page 4\n> selected passage\n\n",
            )
        );
    }

    #[test]
    fn formatter_names_file_plan_browser_pdf_and_image_targets() {
        let targets = [
            (Target::File("/work/a.md".into()), "@/work/a.md\n> x"),
            (Target::Plan("/work/plan.md".into()), "@/work/plan.md\n> x"),
            (
                Target::Browser("https://example.test/".into()),
                "@https://example.test/\n> x",
            ),
            (Target::Pdf("/work/a.pdf".into()), "@/work/a.pdf page 2"),
            (Target::Image("/work/a.png".into()), "@/work/a.png\n> x"),
        ];
        for (target, expected) in targets {
            let mut set = CommentSet::empty(target, Revision::default());
            set.comments.push(comment(
                if matches!(set.target, Target::Pdf(_)) {
                    Anchor::Page {
                        page: 2,
                        rect: [0., 0., 1., 1.],
                    }
                } else {
                    Anchor::Text {
                        start: 1,
                        end: 2,
                        quote: "x".into(),
                    }
                },
                "review",
            ));
            assert!(format(&set).starts_with(expected));
        }
    }

    #[test]
    fn explicit_recipient_overrides_single_wire_but_is_validated() {
        let agents = [
            ("t1".into(), true, json!(null)),
            ("t2".into(), false, json!(null)),
        ];
        assert_eq!(recipient(&agents, None).unwrap(), AgentAddr("t1".into()));
        assert_eq!(
            recipient(&agents, Some("t2")).unwrap(),
            AgentAddr("t2".into())
        );
        assert!(recipient(&agents, Some("missing")).is_err());
    }
}
