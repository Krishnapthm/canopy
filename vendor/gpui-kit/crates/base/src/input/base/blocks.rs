//! Blocks under lines: an element with room of its own below a buffer line, such as a comment.
//! The room is part of the line's height, so scrolling, hit testing and the gutter follow it.
use std::rc::Rc;

use gpui::{AnyElement, App, Pixels, SharedString, Window, px};

/// What a block is until it has been drawn once.
const GUESS: f32 = 112.;

/// One block, drawn under `line`. Lines `from..=line` (0-based) are tinted with it.
#[derive(Clone)]
pub struct LineBlock {
    /// Stays the same while the block is the same one: its measured height is kept by it.
    pub key: SharedString,
    pub from: usize,
    pub line: usize,
    pub build: Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>,
}

/// A state's blocks, ordered by line, each with its height.
#[derive(Default)]
pub(crate) struct Blocks(Vec<(LineBlock, Pixels)>);

impl Blocks {
    /// Replaces the blocks, keeping the heights already measured. Says whether anything moved.
    pub(crate) fn set(&mut self, mut blocks: Vec<LineBlock>) -> bool {
        blocks.sort_by_key(|b| b.line);
        let same = blocks.len() == self.0.len()
            && blocks.iter().zip(&self.0).all(|(a, (b, _))| (&a.key, a.from, a.line) == (&b.key, b.from, b.line));
        self.0 = blocks.into_iter().map(|block| {
            let height = self.0.iter().find(|(old, _)| old.key == block.key).map_or(px(GUESS), |(_, h)| *h);
            (block, height)
        }).collect();
        !same
    }

    pub(crate) fn is_empty(&self) -> bool { self.0.is_empty() }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &(LineBlock, Pixels)> { self.0.iter() }

    /// Keeps a measured height. Says whether it differs from what was laid out.
    pub(crate) fn measured(&mut self, key: &str, height: Pixels) -> bool {
        let Some((_, old)) = self.0.iter_mut().find(|(b, _)| b.key == key) else { return false };
        let changed = (*old - height).abs() > px(0.5);
        *old = height;
        changed
    }

    /// The room above `line`'s first row.
    pub(crate) fn before(&self, line: usize) -> Pixels {
        self.0.iter().filter(|(b, _)| b.line < line).fold(px(0.), |sum, (_, h)| sum + *h)
    }

    /// The room between `line`'s last row and the next line.
    pub(crate) fn after(&self, line: usize) -> Pixels {
        self.0.iter().filter(|(b, _)| b.line == line).fold(px(0.), |sum, (_, h)| sum + *h)
    }

    pub(crate) fn total(&self) -> Pixels { self.0.iter().fold(px(0.), |sum, (_, h)| sum + *h) }

    pub(crate) fn tints(&self, line: usize) -> bool { self.0.iter().any(|(b, _)| (b.from..=b.line).contains(&line)) }

    /// `y` in the content as it would be without blocks. `bottom` is where a line's rows end
    /// without blocks. A `y` inside a block lands on the last row above it.
    pub(crate) fn without(&self, y: Pixels, bottom: impl Fn(usize) -> Option<Pixels>) -> Pixels {
        let mut above = px(0.);
        for (block, height) in &self.0 {
            let Some(bottom) = bottom(block.line) else { continue };
            let top = bottom + above;
            if y < top { break; }
            if y < top + *height { return (bottom - px(1.)).max(px(0.)); }
            above += *height;
        }
        y - above
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(key: &str, line: usize) -> LineBlock {
        LineBlock { key: key.to_owned().into(), from: line, line, build: Rc::new(|_, _| gpui::IntoElement::into_any_element(gpui::div())) }
    }

    #[test]
    fn room_under_lines_moves_what_follows() {
        let mut blocks = Blocks::default();
        assert!(blocks.set(vec![block("b", 5), block("a", 1)]));
        assert!(!blocks.set(vec![block("a", 1), block("b", 5)]));
        assert!(blocks.measured("a", px(100.)) && blocks.measured("b", px(50.)));
        assert!(!blocks.measured("a", px(100.)));
        assert_eq!([blocks.before(1), blocks.before(2), blocks.before(9)], [px(0.), px(100.), px(150.)]);
        assert_eq!((blocks.after(5), blocks.total()), (px(50.), px(150.)));
        // Rows are 20 px tall.
        let bottom = |line: usize| Some(px(20.) * (line + 1) as f32);
        assert_eq!(blocks.without(px(10.), bottom), px(10.));
        assert_eq!(blocks.without(px(90.), bottom), px(39.), "inside the first block");
        assert_eq!(blocks.without(px(150.), bottom), px(50.));
        assert_eq!(blocks.without(px(300.), bottom), px(150.));
    }
}
