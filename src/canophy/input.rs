use super::traits::{Enter, Traits};

/// Where a pane is shown. Derived each time from window state, never stored.
pub enum Placement {
    Canvas { entered: bool },
    /// A tile of tile view, not entered (law 12).
    Tiled,
    Docked,
    Popped,
}

/// Who handles a pinch or wheel over the pane.
#[derive(Debug, PartialEq, Eq)]
pub enum Owner {
    Canvas,
    Content,
}

/// Law 7: a pinch zooms content with its own zoom when the person is working in it.
pub fn pinch_owner(t: &Traits, at: Placement) -> Owner {
    match at {
        Placement::Canvas { entered: false } | Placement::Tiled => Owner::Canvas,
        Placement::Canvas { entered: true } | Placement::Docked | Placement::Popped => {
            if t.zooms { Owner::Content } else { Owner::Canvas }
        }
    }
}

/// Law 10: a plain wheel scrolls the content of an entered pane, at its ends too, so the canvas
/// never moves under it. Over any other pane it pans the canvas. Cmd/Ctrl+wheel zooms the canvas
/// before this is asked. Law 12: in tile view the canvas never pans, so a tile gets the wheel
/// without being entered.
pub fn wheel_owner(t: &Traits, at: Placement) -> Owner {
    match at {
        Placement::Canvas { entered: false } => Owner::Canvas,
        Placement::Canvas { entered: true } | Placement::Tiled | Placement::Docked | Placement::Popped => match t.enter {
            Enter::Program | Enter::Content => Owner::Content,
            Enter::Opens => Owner::Canvas,
        },
    }
}

/// Law 11: a press on a pane you have not entered moves it, whatever it holds.
pub fn press_owner(at: Placement) -> Owner {
    match at {
        Placement::Canvas { entered: false } => Owner::Canvas,
        Placement::Canvas { entered: true } | Placement::Tiled | Placement::Docked | Placement::Popped => Owner::Content,
    }
}

/// Whether Escape leaves an entered pane of these traits. A program keeps Escape for itself.
pub fn escape_leaves(t: &Traits) -> bool {
    match t.enter {
        Enter::Content => true,
        Enter::Program | Enter::Opens => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{canvas::{FileRole, Kind, TermView}, canophy::traits};

    /// One of every pane kind, with what entering it gives. The match below has no catch-all, so
    /// a new kind does not compile until it is listed.
    fn kinds() -> Vec<(&'static str, Kind, Enter)> {
        let path = String::new;
        let all = vec![
            ("terminal", Kind::Terminal { size: [400., 250.], view: TermView::Open, agent: None }, Enter::Program),
            ("agent", Kind::Terminal { size: [400., 250.], view: TermView::Open, agent: Some(crate::canvas::SavedAgent { program: crate::programs::ProgramKey("codex".into()), session: None }) }, Enter::Program),
            ("sub-agent", Kind::Sub { parent: path(), sub: path() }, Enter::Opens),
            ("file", Kind::File { path: path(), role: FileRole::Doc }, Enter::Content),
            ("image", Kind::Image { path: path() }, Enter::Content),
            ("pdf", Kind::Pdf { path: path(), highlights: vec![] }, Enter::Content),
            ("browser", Kind::Browser { page: crate::canvas::Tab { id: "t1".into(), url: String::new(), title: String::new() }, home: path(), viewport: None, source: None }, Enter::Program),
            ("live visual", Kind::Visual { path: "a.html".into(), page: Some(crate::canvas::Tab { id: "t1".into(), url: String::new(), title: String::new() }) }, Enter::Program),
            ("visual", Kind::Visual { path: "a.svg".into(), page: None }, Enter::Content),
            ("simulator", Kind::Sim { udid: path() }, Enter::Content),
            ("note", Kind::Mod { kind: "mod:note".into(), props: Default::default() }, Enter::Content),
        ];
        for (_, kind, _) in &all {
            match kind {
                Kind::Terminal { .. } | Kind::Sub { .. } | Kind::File { .. } | Kind::Image { .. } | Kind::Pdf { .. }
                | Kind::Browser { .. } | Kind::Visual { .. } | Kind::Sim { .. } | Kind::Mod { .. } => {}
            }
        }
        all
    }

    /// Entering, scrolling and leaving, for every pane kind.
    #[test]
    fn every_kind_is_entered_scrolled_and_left_by_one_rule() {
        for (name, kind, enter) in kinds() {
            let t = traits(&kind);
            assert_eq!(t.enter, enter, "{name}");
            // Not entered: a press moves it and the wheel pans.
            assert_eq!(press_owner(Placement::Canvas { entered: false }), Owner::Canvas, "{name}");
            assert_eq!(wheel_owner(&t, Placement::Canvas { entered: false }), Owner::Canvas, "{name}");
            // Entered, tiled or docked: the content takes the wheel, except where there is none.
            let owner = if enter == Enter::Opens { Owner::Canvas } else { Owner::Content };
            for at in [Placement::Canvas { entered: true }, Placement::Tiled, Placement::Docked, Placement::Popped] {
                assert_eq!(press_owner(at), Owner::Content, "{name}");
            }
            assert_eq!(wheel_owner(&t, Placement::Canvas { entered: true }), owner, "{name}");
            assert_eq!(wheel_owner(&t, Placement::Tiled), if enter == Enter::Opens { Owner::Canvas } else { Owner::Content }, "{name}");
            // Escape leaves content, never a program that needs it.
            assert_eq!(escape_leaves(&t), enter == Enter::Content, "{name}");
        }
    }

    #[test]
    fn pinch_follows_the_content_and_its_placement() {
        let browser = traits(&Kind::Browser { page: crate::canvas::Tab { id: "t1".into(), url: String::new(), title: String::new() }, home: String::new(), viewport: None, source: None });
        assert_eq!(pinch_owner(&browser, Placement::Canvas { entered: false }), Owner::Canvas);
        for at in [Placement::Canvas { entered: true }, Placement::Docked, Placement::Popped] {
            assert_eq!(pinch_owner(&browser, at), Owner::Content);
        }
        for kind in [Kind::Pdf { path: String::new(), highlights: vec![] }, Kind::Terminal { size: [400., 250.], view: TermView::Open, agent: None }] {
            assert_eq!(pinch_owner(&traits(&kind), Placement::Canvas { entered: true }), Owner::Canvas);
        }
        assert_eq!(pinch_owner(&browser, Placement::Tiled), Owner::Canvas);
    }
}
