//! Weighted splits for tile view. Each node divides its own area along one axis.
use super::{Point, Rect};
use crate::layout::Axis;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Split {
    Leaf(String),
    Node { axis: Axis, kids: Vec<(Split, f32)> },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Arrangement {
    #[default]
    Grid,
    Columns,
    Rows,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            _ => None,
        }
    }

    pub fn axis(self) -> Axis {
        match self {
            Self::Left | Self::Right => Axis::Row,
            Self::Up | Self::Down => Axis::Column,
        }
    }

    fn forward(self) -> bool { matches!(self, Self::Right | Self::Down) }
}

#[derive(Clone, Debug)]
pub struct Divider {
    pub path: Vec<usize>,
    pub index: usize,
    pub axis: Axis,
    pub rect: Rect,
}

fn coordinate(axis: Axis) -> usize {
    match axis { Axis::Row => 0, Axis::Column => 1 }
}

fn spans(area: Rect, axis: Axis, kids: &[(Split, f32)], gap: f32) -> impl Iterator<Item = Rect> + '_ {
    let i = coordinate(axis);
    let gaps = kids.len().saturating_sub(1) as f32;
    let gap = if gaps > 0. { gap.min((area[i + 2] - kids.len() as f32).max(0.) / gaps) } else { 0. };
    let available = (area[i + 2] - gap * gaps).max(0.);
    let total = kids.iter().map(|(_, weight)| weight.max(f32::MIN_POSITIVE)).sum::<f32>();
    let mut start = area[i];
    kids.iter().map(move |(_, weight)| {
        let mut rect = area;
        rect[i] = start;
        rect[i + 2] = (available * (weight.max(f32::MIN_POSITIVE) / total)).max(f32::MIN_POSITIVE);
        start += rect[i + 2] + gap;
        rect
    })
}

impl Split {
    /// A tree of `ids` in reading order. A grid has about as many columns as rows, `most_cols` at
    /// most, and its last row stretches, so no cell is empty.
    pub fn from_order(ids: &[String], arrangement: Arrangement, most_cols: usize) -> Option<Self> {
        let group = |ids: &[String], axis| Self::group(axis, ids.iter().cloned().map(Self::Leaf));
        match arrangement {
            Arrangement::Grid if !ids.is_empty() => {
                let cols = ((ids.len() as f32).sqrt().ceil() as usize).min(most_cols.max(1));
                Self::group(Axis::Column, ids.chunks(cols).filter_map(|row| group(row, Axis::Row)))
            }
            Arrangement::Grid | Arrangement::Columns => group(ids, Axis::Row),
            Arrangement::Rows => group(ids, Axis::Column),
        }
    }

    fn group(axis: Axis, kids: impl Iterator<Item = Self>) -> Option<Self> {
        let mut kids: Vec<_> = kids.map(|kid| (kid, 1.)).collect();
        match kids.len() {
            0 => None,
            1 => kids.pop().map(|(kid, _)| kid),
            _ => Some(Self::Node { axis, kids }),
        }
    }

    pub fn grow_grid_focus(&mut self, id: &str) {
        let Self::Node { axis, kids } = self else { return };
        let Some(index) = kids.iter().position(|(kid, _)| kid.contains(id)) else { return };
        // Match the old grid's 60% share, growing a row further when a shorter row stretches.
        let row_len = |kid: &Self| match kid {
            Self::Leaf(_) => 1,
            Self::Node { kids, .. } => kids.len(),
        };
        let share = if *axis == Axis::Column {
            let width = if row_len(&kids[index].0) > 1 { 0.6 } else { 1. };
            let fewest = kids.iter().enumerate().filter(|(i, _)| *i != index)
                .map(|(_, (kid, _))| row_len(kid)).min().unwrap_or(1);
            (1. / (1. + width * ((kids.len() - 1) * fewest) as f32) + 0.05).clamp(0.6, 0.9)
        } else { 0.6 };
        let others = (1. - share) / (kids.len() - 1) as f32;
        for (i, (_, weight)) in kids.iter_mut().enumerate() {
            *weight = if i == index { share } else { others };
        }
        kids[index].0.grow_grid_focus(id);
    }

    pub fn rects(&self, area: Rect, gap: f32) -> Vec<(String, Rect)> {
        fn visit(split: &Split, area: Rect, gap: f32, out: &mut Vec<(String, Rect)>) {
            match split {
                Split::Leaf(id) => out.push((id.clone(), area)),
                Split::Node { axis, kids } => {
                    for ((kid, _), rect) in kids.iter().zip(spans(area, *axis, kids, gap)) {
                        visit(kid, rect, gap, out);
                    }
                }
            }
        }
        let mut out = vec![];
        visit(self, area, gap, &mut out);
        out
    }

    /// The cells as drawn: `rects` with every edge on the display's pixels (`snap`). They are cut
    /// at the origin and then moved, so a grid that moves never changes a terminal's size.
    pub fn cells(&self, [ax, ay, w, h]: Rect, gap: f32, scale: f32) -> Vec<(String, Rect)> {
        let area = [0., 0., w, h];
        self.rects(area, gap).into_iter().map(|(id, rect)| {
            let [x, y, w, h] = snap(area, scale, rect);
            (id, [ax + x, ay + y, w, h])
        }).collect()
    }

    /// Every pane id, in reading order of the splits. The first one's cell is at the area's corner.
    pub fn leaves(&self) -> Vec<&str> {
        match self {
            Self::Leaf(id) => vec![id],
            Self::Node { kids, .. } => kids.iter().flat_map(|(kid, _)| kid.leaves()).collect(),
        }
    }

    /// Whether a saved tree can be laid out: every node splits something, by real shares.
    pub fn sound(&self) -> bool {
        match self {
            Self::Leaf(_) => true,
            Self::Node { kids, .. } => kids.len() > 1 && kids.iter().all(|(kid, share)| share.is_finite() && *share > 0. && kid.sound()),
        }
    }

    pub fn dividers(&self, area: Rect, gap: f32) -> Vec<Divider> {
        fn visit(split: &Split, area: Rect, gap: f32, path: &mut Vec<usize>, out: &mut Vec<Divider>) {
            let Split::Node { axis, kids } = split else { return };
            let i = coordinate(*axis);
            let mut rects = spans(area, *axis, kids, gap).peekable();
            for (index, (kid, _)) in kids.iter().enumerate() {
                let Some(rect) = rects.next() else { break };
                if let Some(next) = rects.peek() {
                    let mut strip = area;
                    strip[i] = rect[i] + rect[i + 2];
                    strip[i + 2] = (next[i] - strip[i]).max(0.);
                    out.push(Divider { path: path.clone(), index, axis: *axis, rect: strip });
                }
                path.push(index);
                visit(kid, rect, gap, path, out);
                path.pop();
            }
        }
        let mut out = vec![];
        visit(self, area, gap, &mut vec![], &mut out);
        out
    }

    pub fn first_leaf(&self) -> &str {
        match self {
            Self::Leaf(id) => id,
            Self::Node { kids, .. } => kids[0].0.first_leaf(),
        }
    }

    pub fn contains(&self, id: &str) -> bool {
        match self {
            Self::Leaf(key) => key == id,
            Self::Node { kids, .. } => kids.iter().any(|(kid, _)| kid.contains(id)),
        }
    }

    /// Gives a new pane `ratio` of the target's space, on the side `dir` names. An existing
    /// divider keeps its weight.
    pub fn split(&mut self, target: &str, new_id: String, dir: Direction, ratio: f32) -> bool {
        let axis = dir.axis();
        // Left and up put the new pane first.
        let first = !dir.forward();
        match self {
            Self::Leaf(id) if id == target => {
                let (old, new) = ((Self::Leaf(id.clone()), 1. - ratio), (Self::Leaf(new_id), ratio));
                *self = Self::Node { axis, kids: if first { vec![new, old] } else { vec![old, new] } };
                true
            }
            Self::Leaf(_) => false,
            Self::Node { axis: parent, kids } => {
                let Some(i) = kids.iter().position(|(kid, _)| kid.contains(target)) else { return false };
                if *parent == axis && matches!(kids[i].0, Self::Leaf(_)) {
                    let weight = kids[i].1;
                    kids[i].1 = weight * (1. - ratio);
                    kids.insert(i + usize::from(!first), (Self::Leaf(new_id), weight * ratio));
                    true
                } else {
                    kids[i].0.split(target, new_id, dir, ratio)
                }
            }
        }
    }

    /// Moves `id` next to `target` (`dir` side, taking `ratio` of it). False, with the tree
    /// unchanged, when either is missing or they are the same pane.
    pub fn move_pane(&mut self, id: &str, target: &str, dir: Direction, ratio: f32) -> bool {
        if id == target || !self.contains(id) || !self.contains(target) { return false; }
        let mut moved = self.clone();
        if !moved.remove(id) || !moved.split(target, id.to_owned(), dir, ratio) { return false; }
        *self = moved;
        true
    }

    /// Returns false when the last leaf was removed and the caller should drop the tree.
    pub fn remove(&mut self, id: &str) -> bool {
        match self {
            Self::Leaf(key) => key != id,
            Self::Node { kids, .. } => {
                kids.retain_mut(|(kid, _)| kid.remove(id));
                if kids.len() == 1 { *self = kids.pop().unwrap().0; }
                true
            }
        }
    }

    pub fn swap(&mut self, a: &str, b: &str) -> bool {
        if !self.contains(a) || !self.contains(b) { return false; }
        fn visit(split: &mut Split, a: &str, b: &str) {
            match split {
                Split::Leaf(id) if id == a => *id = b.to_owned(),
                Split::Leaf(id) if id == b => *id = a.to_owned(),
                Split::Leaf(_) => {}
                Split::Node { kids, .. } => kids.iter_mut().for_each(|(kid, _)| visit(kid, a, b)),
            }
        }
        visit(self, a, b);
        true
    }

    pub fn neighbor(&self, id: &str, dir: Direction, area: Rect, gap: f32) -> Option<String> {
        neighbor_in(&self.rects(area, gap), id, dir, true)
    }

    /// Moves one divider without giving or taking space from any other siblings.
    pub fn resize(&mut self, path: &[usize], index: usize, delta_px: f32, area: Rect, gap: f32, min: f32) -> bool {
        let Self::Node { axis, kids } = self else { return false };
        if let Some((&head, tail)) = path.split_first() {
            let Some(rect) = spans(area, *axis, kids, gap).nth(head) else { return false };
            return kids[head].0.resize(tail, index, delta_px, rect, gap, min);
        }
        let i = coordinate(*axis) + 2;
        let (first, second) = {
            let mut rects = spans(area, *axis, kids, gap).skip(index);
            let (Some(first), Some(second)) = (rects.next(), rects.next()) else { return false };
            (first[i], second[i])
        };
        // An undersized window can leave either side below min. Only allow movement that improves it.
        let delta = delta_px.clamp((min - first).min(0.), (second - min).max(0.));
        if delta == 0. { return false; }
        let weight = kids[index].1 + kids[index + 1].1;
        kids[index].1 = weight * (first + delta) / (first + second);
        kids[index + 1].1 = weight - kids[index].1;
        true
    }

    pub fn resize_pane(&mut self, id: &str, dir: Direction, step: f32, area: Rect, gap: f32, min: f32) -> bool {
        fn divider(split: &Split, id: &str, dir: Direction, path: &mut Vec<usize>) -> Option<usize> {
            let Split::Node { axis, kids } = split else { return None };
            let i = kids.iter().position(|(kid, _)| kid.contains(id))?;
            path.push(i);
            if let Some(index) = divider(&kids[i].0, id, dir, path) { return Some(index); }
            path.pop();
            if *axis != dir.axis() { return None; }
            if dir.forward() { (i + 1 < kids.len()).then_some(i) } else { i.checked_sub(1) }
        }
        let mut path = vec![];
        let Some(index) = divider(self, id, dir, &mut path) else { return false };
        self.resize(&path, index, if dir.forward() { step } else { -step }, area, gap, min)
    }

    /// Splits every row and column evenly: a side made of three columns gets three shares.
    pub fn equalize(&mut self) {
        if let Self::Node { axis, kids } = self {
            for (kid, weight) in kids {
                *weight = kid.span(*axis) as f32;
                kid.equalize();
            }
        }
    }

    /// How many panes stand side by side along `axis`, at the most.
    fn span(&self, axis: Axis) -> usize {
        match self {
            Self::Leaf(_) => 1,
            Self::Node { axis: own, kids } => {
                let spans = kids.iter().map(|(kid, _)| kid.span(axis));
                if *own == axis { spans.sum() } else { spans.max().unwrap_or(1) }
            }
        }
    }
}

/// `rect` with its edges on the display's pixels, counted from the corner of `area`. Two cells
/// that meet round their shared edge alike, so they neither overlap nor leave a seam.
pub fn snap([ax, ay, ..]: Rect, scale: f32, [x, y, w, h]: Rect) -> Rect {
    let to = |v: f32, from: f32| from + ((v - from) * scale).round() / scale;
    let (left, top) = (to(x, ax), to(y, ay));
    [left, top, to(x + w, ax) - left, to(y + h, ay) - top]
}

/// Finds the closest center in the requested direction. Tiled navigation requires a shared edge band.
pub fn neighbor_in(rects: &[(String, Rect)], id: &str, dir: Direction, overlap: bool) -> Option<String> {
    let from = rects.iter().find(|(key, _)| key == id)?.1;
    let i = coordinate(dir.axis());
    let j = 1 - i;
    let center = |r: Rect, axis: usize| r[axis] + r[axis + 2] / 2.;
    rects.iter().filter_map(|(key, rect)| {
        if overlap && (rect[j] >= from[j] + from[j + 2] || from[j] >= rect[j] + rect[j + 2]) { return None; }
        let along = center(*rect, i) - center(from, i);
        if along == 0. || (along > 0.) != dir.forward() { return None; }
        let across = center(*rect, j) - center(from, j);
        Some((key, along * along + across * across))
    }).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(key, _)| key.clone())
}

/// The side of `rect` that `at` is nearest, or None in its middle (where a drop swaps).
/// The middle is the central half, so each edge band is a quarter of the pane.
pub fn drop_zone(rect: Rect, at: Point) -> Option<Direction> {
    let (u, v) = ((at[0] - rect[0]) / rect[2] - 0.5, (at[1] - rect[1]) / rect[3] - 0.5);
    if u.abs().max(v.abs()) < 0.25 { return None; }
    Some(match (u.abs() > v.abs(), u < 0., v < 0.) {
        (true, true, _) => Direction::Left,
        (true, false, _) => Direction::Right,
        (false, _, true) => Direction::Up,
        (false, _, false) => Direction::Down,
    })
}
