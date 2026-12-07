//! Window layout by rows and columns.
//!
//! A layout is a tree: a [`row`] or [`column`] of children, each of them
//! another row or column, a [`leaf`] with the smallest size its gadget or
//! drawing needs, or a [`spacer`]. [`Node::min`] gives the smallest area the
//! tree fits in, which is what a window's minimum size should be, and
//! [`Node::place`] gives every leaf its rectangle inside an area: once when
//! the window opens and once each time it is resized.
//!
//! The crate computes rectangles and nothing else. It makes no system call,
//! so the same tree places GadTools gadgets, ReAction objects or a program's
//! own drawing, and it can be tested on the build host. The caller measures
//! its leaves, for example a button as `TextLength` of its label in the
//! screen's font plus the frame.
//!
//! ```
//! use amiga_layout::{Rect, Size, column, leaf, row, spacer};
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
//! Across its direction every child fills it. An area smaller than
//! [`Node::min`] is not an error: the children keep their smallest sizes and
//! reach past the area, so give the window that minimum size.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec::Vec;

/// A width and a height in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    pub w: i16,
    pub h: i16,
}

/// A rectangle in pixels: left, top, width and height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i16,
    pub y: i16,
    pub w: i16,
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
}

/// One node of a layout tree; `K` is what the caller names its leaves with.
#[derive(Clone, Debug)]
pub struct Node<K> {
    kind: Kind<K>,
    min: Size,
    grow: u16,
}

#[derive(Clone, Debug)]
enum Kind<K> {
    Leaf(K),
    Space,
    Stack { across: bool, children: Vec<Node<K>>, gap: i16, pad: i16, equal: bool },
}

/// A place for one gadget or drawing, at least `min` in size.
pub fn leaf<K>(key: K, min: Size) -> Node<K> {
    Node { kind: Kind::Leaf(key), min, grow: 0 }
}

/// Empty space that takes whatever its row or column has left.
pub fn spacer<K>() -> Node<K> {
    Node { kind: Kind::Space, min: Size::default(), grow: 1 }
}

/// Children side by side, left to right.
pub fn row<K>(children: impl IntoIterator<Item = Node<K>>) -> Node<K> {
    stack(true, children)
}

/// Children one below the other.
pub fn column<K>(children: impl IntoIterator<Item = Node<K>>) -> Node<K> {
    stack(false, children)
}

fn stack<K>(across: bool, children: impl IntoIterator<Item = Node<K>>) -> Node<K> {
    Node { kind: Kind::Stack { across, children: children.into_iter().collect(), gap: 0, pad: 0, equal: false }, min: Size::default(), grow: 0 }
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

    /// Leaves `pixels` between the children of a row or column.
    pub fn gap(mut self, pixels: i16) -> Self {
        if let Kind::Stack { gap, .. } = &mut self.kind {
            *gap = pixels;
        }
        self
    }

    /// Leaves `pixels` free around the children of a row or column.
    pub fn pad(mut self, pixels: i16) -> Self {
        if let Kind::Stack { pad, .. } = &mut self.kind {
            *pad = pixels;
        }
        self
    }

    /// Gives every child of a row the same width, or every child of a column
    /// the same height: that of the largest, plus an equal share of what is
    /// left. A bank of buttons wants this.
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
        let Kind::Stack { across, children, gap, pad, equal } = &self.kind else { return self.min };
        let (mut along, mut widest, mut cross) = (0i16, 0i16, 0i16);
        for child in children {
            let (a, c) = split(*across, child.min());
            along = along.saturating_add(a);
            widest = widest.max(a);
            cross = cross.max(c);
        }
        let count = children.len() as i16;
        if *equal {
            along = widest.saturating_mul(count);
        }
        along = along.saturating_add(gap.saturating_mul((count - 1).max(0))).saturating_add(2 * pad);
        let (w, h) = join(*across, along, cross.saturating_add(2 * pad));
        Size { w: w.max(self.min.w), h: h.max(self.min.h) }
    }

    /// Calls `leaf` with the key and rectangle of every leaf, in the order
    /// the tree was built, for the node placed in `area`.
    pub fn place(&self, area: Rect, leaf: &mut impl FnMut(&K, Rect)) {
        let (across, children, gap, pad, equal) = match &self.kind {
            Kind::Leaf(key) => return leaf(key, area),
            Kind::Space => return,
            Kind::Stack { across, children, gap, pad, equal } => (*across, children, *gap, *pad, *equal),
        };
        let inner = area.inset(pad);
        let (mut at, cross_at) = split(across, Size { w: inner.x, h: inner.y });
        let (along, cross) = split(across, Size { w: inner.w, h: inner.h });
        let sizes: Vec<i16> = children.iter().map(|child| split(across, child.min()).0).collect();
        let widest = sizes.iter().copied().max().unwrap_or(0);
        let weight = |child: &Node<K>| if equal { 1 } else { child.grow as i32 };
        let used: i32 = sizes.iter().map(|&size| if equal { widest } else { size } as i32).sum::<i32>() + gap as i32 * (children.len() as i32 - 1).max(0);
        let mut spare = (along as i32 - used).max(0);
        let mut weights: i32 = children.iter().map(weight).sum();
        for (child, &size) in children.iter().zip(&sizes) {
            // Each growing child takes its share of what is still left, so
            // the shares add up to exactly the spare space.
            let share = if weight(child) > 0 { spare * weight(child) / weights } else { 0 };
            spare -= share;
            weights -= weight(child);
            let size = if equal { widest } else { size } + share as i16;
            let (x, y) = join(across, at, cross_at);
            let (w, h) = join(across, size, cross);
            child.place(Rect { x, y, w, h }, leaf);
            at += size + gap;
        }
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
        assert_eq!(placed(&column::<u8>([]), AREA), vec![]);
        assert_eq!(column::<u8>([]).pad(3).min(), Size { w: 6, h: 6 });
    }
}
