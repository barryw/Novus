//! Window layout by rows and columns.
//!
//! A layout is a tree: a [`row`] or [`column`](fn@column) of children, each of them
//! another row or column, a [`leaf`] with the smallest size its gadget or
//! drawing needs, or a [`spacer`]. [`Node::min`] gives the smallest area the
//! tree fits in, which is what a window's minimum size should be, and
//! [`Node::place`] gives every leaf its rectangle inside an area: once when
//! the window opens and once each time it is resized.
//!
//! The module computes rectangles and nothing else. It makes no system call,
//! so the same tree places GadTools gadgets, ReAction objects or a program's
//! own drawing, and it can be tested on the build host. The caller measures
//! its leaves, for example a button as `TextLength` of its label in the
//! screen's font plus the frame.
//!
//! ```
//! use amiga::layout::{Rect, Size, column, leaf, row, spacer};
//!
//! let button = Size { w: 60, h: 14 };
//! let ui = column([
//!     leaf("list", Size { w: 200, h: 40 }).grow(1),
//!     row([leaf("ok", button), spacer(), leaf("cancel", button)]),
//! ])
//! .pad(4)
//! .gap(3);
//! assert_eq!(ui.min(), Size { w: 208, h: 65 });
//! let mut placed = Vec::new();
//! ui.place(Rect { x: 0, y: 0, w: 300, h: 100 }, &mut |key, rect| placed.push((*key, rect)));
//! assert_eq!(placed[0], ("list", Rect { x: 4, y: 4, w: 292, h: 75 }));
//! assert_eq!(placed[2], ("cancel", Rect { x: 236, y: 82, w: 60, h: 14 }));
//! ```
//!
//! Along its direction a row or column gives every child its smallest size
//! and shares what is left among the children that [`Node::grow`], by weight.
//! Across its direction every child fills it. A [`grid`] lines its children
//! up in columns as well as rows, as a form of labels and fields wants. An area smaller than
//! [`Node::min`] is not an error: the children keep their smallest sizes and
//! reach past the area, so give the window that minimum size.
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec::Vec;

/// A width and a height in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    /// Width in pixels.
    pub w: i16,
    /// Height in pixels.
    pub h: i16,
}

/// A rectangle in pixels: left, top, width and height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    /// Left edge.
    pub x: i16,
    /// Top edge.
    pub y: i16,
    /// Width in pixels.
    pub w: i16,
    /// Height in pixels.
    pub h: i16,
}

impl Rect {
    /// The rightmost column of the rectangle.
    pub fn right(&self) -> i16 {
        self.x + self.w - 1
    }

    /// The lowest line of the rectangle.
    pub fn bottom(&self) -> i16 {
        self.y + self.h - 1
    }

    /// The rectangle `by` pixels inside this one on every side.
    pub fn inset(&self, by: i16) -> Rect {
        Rect { x: self.x + by, y: self.y + by, w: self.w - 2 * by, h: self.h - 2 * by }
    }

    /// True when `other` lies wholly inside this rectangle.
    pub fn contains(&self, other: &Rect) -> bool {
        other.x >= self.x && other.y >= self.y && other.x as i32 + other.w as i32 <= self.x as i32 + self.w as i32 && other.y as i32 + other.h as i32 <= self.y as i32 + self.h as i32
    }

    /// True when the two rectangles share at least one pixel.
    pub fn intersects(&self, other: &Rect) -> bool {
        let apart = |a: i16, an: i16, b: i16, bn: i16| a as i32 + an as i32 <= b as i32 || b as i32 + bn as i32 <= a as i32;
        self.w > 0 && self.h > 0 && other.w > 0 && other.h > 0 && !apart(self.x, self.w, other.x, other.w) && !apart(self.y, self.h, other.y, other.h)
    }
}

/// One node of a layout tree; `K` is what the caller names its leaves with.
#[derive(Clone, Debug)]
pub struct Node<K> {
    /// What `place` and `leaves` report the node as; empty space has none.
    key: Option<K>,
    kind: Kind<K>,
    min: Size,
    max: Size,
    step: Size,
    grow: u16,
    spacing: Spacing,
}

#[derive(Clone, Debug)]
enum Kind<K> {
    Leaf,
    Stack { across: bool, children: Vec<Node<K>>, equal: bool },
    Grid { columns: usize, children: Vec<Node<K>> },
}

fn node<K>(key: Option<K>, kind: Kind<K>, min: Size, grow: u16) -> Node<K> {
    Node { key, kind, min, max: Size { w: i16::MAX, h: i16::MAX }, step: Size { w: 1, h: 1 }, grow, spacing: Spacing::default() }
}

/// A place for one gadget or drawing, at least `min` in size.
pub fn leaf<K>(key: K, min: Size) -> Node<K> {
    node(Some(key), Kind::Leaf, min, 0)
}

/// Empty space that takes whatever its row or column has left.
pub fn spacer<K>() -> Node<K> {
    node(None, Kind::Leaf, Size::default(), 1)
}

/// Empty space of a fixed size.
pub fn space<K>(size: Size) -> Node<K> {
    node(None, Kind::Leaf, size, 0)
}

/// Children side by side, left to right.
pub fn row<K>(children: impl IntoIterator<Item = Node<K>>) -> Node<K> {
    node(None, Kind::Stack { across: true, children: children.into_iter().collect(), equal: false }, Size::default(), 0)
}

/// Children one below the other.
pub fn column<K>(children: impl IntoIterator<Item = Node<K>>) -> Node<K> {
    node(None, Kind::Stack { across: false, children: children.into_iter().collect(), equal: false }, Size::default(), 0)
}

/// Children in rows of `columns` (at least one), left to right and then
/// down. A column is as wide as its widest child and a row as high as its
/// highest, so the children line up both ways: labels in one column, fields
/// in the next. A column whose children [`Node::grow`] shares the spare
/// width, by its largest weight; rows keep their heights.
// ponytail: rows do not grow; put the grid in a column beside what should
// take spare height, and add row weights when a form needs them.
pub fn grid<K>(columns: usize, children: impl IntoIterator<Item = Node<K>>) -> Node<K> {
    node(None, Kind::Grid { columns: columns.max(1), children: children.into_iter().collect() }, Size::default(), 0)
}

/// What a row, column or grid leaves free between its children and around them.
#[derive(Clone, Copy, Debug, Default)]
struct Spacing {
    gap: i16,
    pad: Size,
}

impl<K> Node<K> {
    /// Takes a share of the space its row or column has left, in proportion
    /// to `weight` among the children that grow. Zero, the default for all
    /// but a spacer, keeps the node at its smallest size.
    pub fn grow(mut self, weight: u16) -> Self {
        self.grow = weight;
        self
    }

    /// Makes the node at least this large, whatever is inside it.
    pub fn at_least(mut self, min: Size) -> Self {
        self.min = Size { w: self.min.w.max(min.w), h: self.min.h.max(min.h) };
        self
    }

    /// Stops the node growing past this size along its row or column. What
    /// it cannot take goes to the growing children after it.
    pub fn at_most(mut self, max: Size) -> Self {
        self.max = max;
        self
    }

    /// Lets the node grow along its row or column only in whole steps of
    /// this many pixels: a list that shows whole lines grows by the height
    /// of a line. What is left over goes to the growing children after it,
    /// or stays free at the end.
    pub fn step(mut self, step: Size) -> Self {
        self.step = Size { w: step.w.max(1), h: step.h.max(1) };
        self
    }

    /// Reports a row, column or grid to `place` and `leaves` under `key`,
    /// before its children, so that a frame can be drawn around the group.
    pub fn named(mut self, key: K) -> Self {
        self.key = Some(key);
        self
    }

    /// Leaves `pixels` between the children of a row, column or grid.
    pub fn gap(mut self, pixels: i16) -> Self {
        self.spacing.gap = pixels;
        self
    }

    /// Leaves `pixels` free around the children of a row, column or grid.
    pub fn pad(self, pixels: i16) -> Self {
        self.pad_by(pixels, pixels)
    }

    /// Leaves `x` pixels free left and right of the children of a row,
    /// column or grid and `y` above and below.
    pub fn pad_by(mut self, x: i16, y: i16) -> Self {
        self.spacing.pad = Size { w: x, h: y };
        self
    }

    /// Gives every child of a row the same width, or every child of a column
    /// the same height: that of the largest, plus an equal share of what is
    /// left (a remainder goes to the last children). Empty space counts as a
    /// child. A bank of buttons wants this.
    pub fn equal(mut self) -> Self {
        if let Kind::Stack { equal, .. } = &mut self.kind {
            *equal = true;
        }
        self
    }

    /// The smallest size the node and everything in it fits in.
    // ponytail: recomputed for each level by `place`, quadratic in the depth
    // of the tree; keep the sizes in the nodes if a window ever has hundreds.
    pub fn min(&self) -> Size {
        let Spacing { gap, pad } = self.spacing;
        let gaps = |count: usize| gap.saturating_mul((count as i16 - 1).max(0));
        let (w, h) = match &self.kind {
            Kind::Leaf => return self.min,
            Kind::Stack { across, children, equal } => {
                let (mut along, mut widest, mut cross) = (0i16, 0i16, 0i16);
                for child in children {
                    let (a, c) = split(*across, child.min());
                    along = along.saturating_add(a);
                    widest = widest.max(a);
                    cross = cross.max(c);
                }
                if *equal {
                    along = widest.saturating_mul(children.len() as i16);
                }
                join(*across, along.saturating_add(gaps(children.len())), cross)
            }
            Kind::Grid { columns, children } => {
                let (widths, heights) = tracks(*columns, children);
                let sum = |tracks: &[i16]| tracks.iter().fold(0i16, |sum, &track| sum.saturating_add(track)).saturating_add(gaps(tracks.len()));
                (sum(&widths), sum(&heights))
            }
        };
        Size { w: w.saturating_add(2 * pad.w).max(self.min.w), h: h.saturating_add(2 * pad.h).max(self.min.h) }
    }

    /// Calls `each` with the key and smallest size of every leaf and named
    /// group, in the order `place` reports them.
    pub fn leaves(&self, each: &mut impl FnMut(&K, Size)) {
        if let Some(key) = &self.key {
            each(key, self.min());
        }
        if let Kind::Stack { children, .. } | Kind::Grid { children, .. } = &self.kind {
            children.iter().for_each(|child| child.leaves(each));
        }
    }

    /// Calls `each` with the key and rectangle of every leaf and named
    /// group, in the order the tree was built (a group before its children),
    /// for the node placed in `area`.
    pub fn place(&self, area: Rect, each: &mut impl FnMut(&K, Rect)) {
        // Too small an area is treated as the smallest one that fits, in
        // both directions, so no child is ever below its smallest size.
        let min = self.min();
        let area = Rect { w: area.w.max(min.w), h: area.h.max(min.h), ..area };
        if let Some(key) = &self.key {
            each(key, area);
        }
        let Spacing { gap, pad } = self.spacing;
        let inner = Rect { x: area.x + pad.w, y: area.y + pad.h, w: area.w - 2 * pad.w, h: area.h - 2 * pad.h };
        match &self.kind {
            Kind::Leaf => {}
            Kind::Stack { across, children, equal } => {
                let (at, cross_at) = split(*across, Size { w: inner.x, h: inner.y });
                let (along, cross) = split(*across, Size { w: inner.w, h: inner.h });
                let mut sizes: Vec<i16> = children.iter().map(|child| split(*across, child.min()).0).collect();
                if *equal {
                    let widest = sizes.iter().copied().max().unwrap_or(0);
                    sizes.fill(widest);
                }
                let limits = children.iter().map(|child| (if *equal { 1 } else { child.grow }, split(*across, child.max).0, split(*across, child.step).0));
                share(&mut sizes, limits, along, gap);
                let mut at = at;
                for (child, size) in children.iter().zip(sizes) {
                    let (x, y) = join(*across, at, cross_at);
                    let (w, h) = join(*across, size, cross);
                    child.place(Rect { x, y, w, h }, each);
                    at += size + gap;
                }
            }
            Kind::Grid { columns, children } => {
                let (mut widths, heights) = tracks(*columns, children);
                let weights: Vec<u16> = (0..widths.len()).map(|column| children.iter().skip(column).step_by(*columns).map(|child| child.grow).max().unwrap_or(0)).collect();
                share(&mut widths, weights.into_iter().map(|weight| (weight, i16::MAX, 1)), inner.w, gap);
                let mut y = inner.y;
                for (cells, height) in children.chunks(*columns).zip(heights) {
                    let mut x = inner.x;
                    for (child, &width) in cells.iter().zip(&widths) {
                        child.place(Rect { x, y, w: width, h: height }, each);
                        x += width + gap;
                    }
                    y += height + gap;
                }
            }
        }
    }

    /// The key and rectangle of every leaf and named group for the node
    /// placed in `area`, as `place` reports them.
    pub fn rects(&self, area: Rect) -> Vec<(K, Rect)>
    where
        K: Clone,
    {
        let mut rects = Vec::new();
        self.place(area, &mut |key: &K, rect| rects.push((key.clone(), rect)));
        rects
    }
}

/// The width of each column and the height of each row of a grid.
fn tracks<K>(columns: usize, children: &[Node<K>]) -> (Vec<i16>, Vec<i16>) {
    let mut widths = alloc::vec![0i16; columns.min(children.len())];
    let mut heights = alloc::vec![0i16; children.len().div_ceil(columns)];
    for (index, child) in children.iter().enumerate() {
        let min = child.min();
        widths[index % columns] = widths[index % columns].max(min.w);
        heights[index / columns] = heights[index / columns].max(min.h);
    }
    (widths, heights)
}

/// Adds to `sizes` what `along` has left after them and their gaps, by the
/// (weight, largest size, step) of each.
fn share(sizes: &mut [i16], limits: impl Iterator<Item = (u16, i16, i16)> + Clone, along: i16, gap: i16) {
    let used: i32 = sizes.iter().map(|&size| size as i32).sum::<i32>() + gap as i32 * (sizes.len() as i32 - 1).max(0);
    let mut spare = (along as i32 - used).max(0);
    let mut weights: i32 = limits.clone().map(|(weight, ..)| weight as i32).sum();
    for (size, (weight, max, step)) in sizes.iter_mut().zip(limits) {
        if weight == 0 {
            continue;
        }
        // Each growing child takes its share of what is still left, so the
        // shares add up to the spare space; what a limit or a step keeps
        // it from taking stays for the children after it.
        let wanted = (spare * weight as i32 / weights).min((max as i32 - *size as i32).max(0));
        let taken = wanted - wanted % step as i32;
        spare -= taken;
        weights -= weight as i32;
        *size += taken as i16;
    }
}

/// A size as (along the direction, across it).
fn split(across: bool, size: Size) -> (i16, i16) {
    if across { (size.w, size.h) } else { (size.h, size.w) }
}

/// The opposite of `split`: (width, height).
fn join(across: bool, along: i16, cross: i16) -> (i16, i16) {
    if across { (along, cross) } else { (cross, along) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn placed(node: &Node<u8>, area: Rect) -> Vec<(u8, Rect)> {
        let mut out = Vec::new();
        node.place(area, &mut |key, rect| out.push((*key, rect)));
        out
    }

    const AREA: Rect = Rect { x: 10, y: 20, w: 100, h: 50 };
    const SMALL: Size = Size { w: 10, h: 8 };

    #[test]
    fn spare_space_goes_to_growing_children_by_weight_and_adds_up() {
        let ui = row([leaf(1, SMALL).grow(1), leaf(2, SMALL), leaf(3, SMALL).grow(2)]).gap(2);
        assert_eq!(ui.min(), Size { w: 34, h: 8 });
        let rects = placed(&ui, AREA);
        // 66 spare: 22 and 44. Children fill the row's height.
        assert_eq!(rects, vec![
            (1, Rect { x: 10, y: 20, w: 32, h: 50 }),
            (2, Rect { x: 44, y: 20, w: 10, h: 50 }),
            (3, Rect { x: 56, y: 20, w: 54, h: 50 }),
        ]);
        // A remainder is not lost: 3 children share 100 - 30 = 70 as 23, 23, 24.
        let rects = placed(&row([leaf(1, SMALL).grow(1), leaf(2, SMALL).grow(1), leaf(3, SMALL).grow(1)]), AREA);
        assert_eq!(rects.iter().map(|(_, rect)| rect.w).collect::<Vec<_>>(), [33, 33, 34]);
        assert_eq!(rects[2].1.right(), AREA.right());
    }

    #[test]
    fn equal_children_match_the_largest() {
        let ui = row([leaf(1, SMALL), leaf(2, Size { w: 30, h: 12 }), leaf(3, SMALL)]).equal().gap(5).pad(1);
        assert_eq!(ui.min(), Size { w: 102, h: 14 });
        let widths: Vec<_> = placed(&ui, Rect { x: 0, y: 0, w: 114, h: 14 }).iter().map(|(_, rect)| (rect.x, rect.w)).collect();
        assert_eq!(widths, [(1, 34), (40, 34), (79, 34)]);
    }

    #[test]
    fn nesting_spacer_and_minimum() {
        let ui = column([row([leaf(1, SMALL), spacer(), leaf(2, SMALL)]), leaf(3, SMALL).grow(1)]).at_least(Size { w: 40, h: 0 });
        assert_eq!(ui.min(), Size { w: 40, h: 16 });
        assert_eq!(placed(&ui, AREA), vec![
            (1, Rect { x: 10, y: 20, w: 10, h: 8 }),
            (2, Rect { x: 100, y: 20, w: 10, h: 8 }),
            (3, Rect { x: 10, y: 28, w: 100, h: 42 }),
        ]);
    }

    #[test]
    fn too_small_an_area_keeps_the_smallest_sizes() {
        let ui = column([leaf(1, SMALL).grow(1), leaf(2, SMALL)]);
        let rects = placed(&ui, Rect { x: 0, y: 0, w: 4, h: 4 });
        assert_eq!((rects[0].1.h, rects[1].1.y, rects[1].1.h), (8, 8, 8));
        // Across the direction too, and the padding is kept.
        assert_eq!(rects[0].1.w, 10);
        let rects = placed(&column([leaf(1, SMALL)]).pad(2), Rect { x: 0, y: 0, w: 4, h: 4 });
        assert_eq!(rects, vec![(1, Rect { x: 2, y: 2, w: 10, h: 8 })]);
        assert_eq!(placed(&column::<u8>([]), AREA), vec![]);
        assert_eq!(placed(&grid::<u8>(0, []), AREA), vec![]);
        assert_eq!(column::<u8>([]).pad(3).min(), Size { w: 6, h: 6 });
    }

    #[test]
    fn limits_steps_and_names() {
        // 70 spare: the first may take 5, the second 32 in steps of 9 (27), the third the rest.
        let ui = row([
            leaf(1, SMALL).grow(1).at_most(Size { w: 15, h: 8 }),
            leaf(2, SMALL).grow(1).step(Size { w: 9, h: 1 }),
            leaf(3, SMALL).grow(1),
        ])
        .named(9);
        let rects = ui.rects(AREA);
        assert_eq!(rects[0], (9, AREA));
        assert_eq!(rects[1..].iter().map(|(_, rect)| rect.w).collect::<Vec<_>>(), [15, 37, 48]);
        let mut mins = Vec::new();
        ui.leaves(&mut |key: &u8, min| mins.push((*key, min.w)));
        assert_eq!(mins, [(9, 30), (1, 10), (2, 10), (3, 10)]);
        // A step with nobody after it leaves the remainder free at the end.
        let rects = column([leaf(1, SMALL).grow(1).step(Size { w: 1, h: 9 }), leaf(2, SMALL)]).rects(AREA);
        assert_eq!((rects[0].1.h, rects[1].1.y), (8 + 27, 20 + 35));
        // Fixed space and padding that differs by direction.
        let ui = row([space(Size { w: 4, h: 0 }), leaf(1, SMALL).grow(1)]).pad_by(8, 2);
        assert_eq!(ui.min(), Size { w: 30, h: 12 });
        assert_eq!(ui.rects(AREA), vec![(1, Rect { x: 22, y: 22, w: 80, h: 46 })]);
    }

    #[test]
    fn grid_lines_up_columns_and_rows() {
        let wide = Size { w: 30, h: 8 };
        let tall = Size { w: 10, h: 12 };
        let ui = grid(2, [leaf(1, SMALL), leaf(2, tall).grow(1), leaf(3, wide), leaf(4, SMALL), leaf(5, SMALL)]).gap(2).pad(1);
        assert_eq!(ui.min(), Size { w: 30 + 2 + 10 + 2, h: 12 + 2 + 8 + 2 + 8 + 2 });
        assert_eq!(ui.rects(AREA), vec![
            (1, Rect { x: 11, y: 21, w: 30, h: 12 }),
            (2, Rect { x: 43, y: 21, w: 66, h: 12 }),
            (3, Rect { x: 11, y: 35, w: 30, h: 8 }),
            (4, Rect { x: 43, y: 35, w: 66, h: 8 }),
            (5, Rect { x: 11, y: 45, w: 30, h: 8 }),
        ]);
    }

    #[test]
    fn rectangles_compare() {
        let inner = Rect { x: 12, y: 22, w: 10, h: 10 };
        assert!(AREA.contains(&inner) && AREA.contains(&AREA) && !inner.contains(&AREA));
        assert!(AREA.intersects(&inner) && !inner.intersects(&Rect { x: 22, y: 22, w: 5, h: 5 }));
        assert!(inner.intersects(&Rect { x: 21, y: 31, w: 5, h: 5 }) && !inner.intersects(&Rect { x: 12, y: 22, w: 0, h: 5 }));
    }
}
