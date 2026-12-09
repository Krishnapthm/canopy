use super::traits::{Enter, Traits};

/// Where a pane is shown. Derived each time from window state, never stored.
pub enum Placement {
    Canvas { entered: bool },
    /// On the canvas, not entered, while tile view locks it (law 12).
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

/// Law 10: a plain wheel scrolls content when the person is working in it. Over any other pane
/// it pans the canvas. Cmd/Ctrl+wheel zooms the canvas before this is asked. Law 12: in tile
/// view the canvas never pans, so a tile that scrolls gets the wheel without being entered.
pub fn wheel_owner(t: &Traits, at: Placement) -> Owner {
    match at {
        Placement::Canvas { entered: false } => Owner::Canvas,
        Placement::Canvas { entered: true } | Placement::Tiled | Placement::Docked | Placement::Popped => {
            if t.scrolls { Owner::Content } else { Owner::Canvas }
        }
    }
}

/// Law 11: a press on a pane you have not entered moves it, when entering takes a double-click.
/// Content that enters on a click, or is never entered, takes the press itself.
pub fn press_owner(t: &Traits, at: Placement) -> Owner {
    match at {
        Placement::Canvas { entered: false } | Placement::Tiled => match t.enter {
            Enter::DoubleClick => Owner::Canvas,
            Enter::Click | Enter::Never => Owner::Content,
        },
        Placement::Canvas { entered: true } | Placement::Docked | Placement::Popped => Owner::Content,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{canvas::Kind, canophy::traits};

    #[test]
    fn pinch_follows_the_content_and_its_placement() {
        let browser = traits(&Kind::Browser { tabs: vec![], active: 0, home: String::new(), viewport: None, source: None });
        assert_eq!(pinch_owner(&browser, Placement::Canvas { entered: false }), Owner::Canvas);
        for at in [Placement::Canvas { entered: true }, Placement::Docked, Placement::Popped] {
            assert_eq!(pinch_owner(&browser, at), Owner::Content);
        }
        for kind in [Kind::Pdf { path: String::new(), highlights: vec![] }, Kind::Terminal { size: [400., 250.], view: crate::canvas::TermView::Open, agent: None }] {
            assert_eq!(pinch_owner(&traits(&kind), Placement::Canvas { entered: true }), Owner::Canvas);
        }
    }

    #[test]
    fn wheel_scrolls_entered_content_and_pans_otherwise() {
        let pdf = traits(&Kind::Pdf { path: String::new(), highlights: vec![] });
        assert_eq!(wheel_owner(&pdf, Placement::Canvas { entered: false }), Owner::Canvas);
        for kind in [Kind::Pdf { path: String::new(), highlights: vec![] }, Kind::File { path: String::new(), role: crate::canvas::FileRole::Doc }, Kind::Terminal { size: [400., 250.], view: crate::canvas::TermView::Open, agent: None }] {
            assert_eq!(wheel_owner(&traits(&kind), Placement::Canvas { entered: true }), Owner::Content);
        }
        let image = traits(&Kind::Image { path: String::new() });
        assert_eq!(wheel_owner(&image, Placement::Canvas { entered: true }), Owner::Canvas);
    }

    #[test]
    fn tile_view_scrolls_tiles_without_entering_them() {
        let terminal = traits(&Kind::Terminal { size: [400., 250.], view: crate::canvas::TermView::Open, agent: None });
        assert_eq!(wheel_owner(&terminal, Placement::Tiled), Owner::Content);
        let image = traits(&Kind::Image { path: String::new() });
        assert_eq!(wheel_owner(&image, Placement::Tiled), Owner::Canvas);
        assert_eq!(pinch_owner(&terminal, Placement::Tiled), Owner::Canvas);
        assert_eq!(press_owner(&terminal, Placement::Tiled), Owner::Canvas);
    }

    #[test]
    fn press_moves_a_pane_until_it_is_entered() {
        for kind in [Kind::Pdf { path: String::new(), highlights: vec![] }, Kind::File { path: String::new(), role: crate::canvas::FileRole::Doc }, Kind::Terminal { size: [400., 250.], view: crate::canvas::TermView::Open, agent: None }] {
            let t = traits(&kind);
            assert_eq!(press_owner(&t, Placement::Canvas { entered: false }), Owner::Canvas);
            for at in [Placement::Canvas { entered: true }, Placement::Docked, Placement::Popped] {
                assert_eq!(press_owner(&t, at), Owner::Content);
            }
        }
        let browser = traits(&Kind::Browser { tabs: vec![], active: 0, home: String::new(), viewport: None, source: None });
        let image = traits(&Kind::Image { path: String::new() });
        for t in [browser, image] {
            assert_eq!(press_owner(&t, Placement::Canvas { entered: false }), Owner::Content);
        }
    }
}
