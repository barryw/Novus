//! Where a picture sits on a screen: centred when it is smaller, scrolled
//! when it is larger. No operating system here.

/// A rectangle to copy from the picture to the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    /// Its top left corner in the picture.
    pub source: (i32, i32),
    /// Its top left corner on the screen.
    pub target: (i32, i32),
    pub size: (i32, i32),
}

/// The part of a picture a screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub screen: (i32, i32),
    pub picture: (i32, i32),
    /// The picture pixel in the top left corner of the visible part.
    pub origin: (i32, i32),
}

impl Layout {
    pub fn new(screen: (i32, i32), picture: (i32, i32)) -> Layout {
        Layout { screen, picture, origin: (0, 0) }
    }

    /// The furthest the picture scrolls in each direction.
    pub fn limit(&self) -> (i32, i32) {
        ((self.picture.0 - self.screen.0).max(0), (self.picture.1 - self.screen.1).max(0))
    }

    /// Moves the visible part by this many pixels, as far as the picture
    /// goes. True when it moved.
    pub fn scroll(&mut self, dx: i32, dy: i32) -> bool {
        let limit = self.limit();
        let origin = (self.origin.0.saturating_add(dx).clamp(0, limit.0), self.origin.1.saturating_add(dy).clamp(0, limit.1));
        let moved = origin != self.origin;
        self.origin = origin;
        moved
    }

    /// The origin that shows the middle of the picture.
    pub fn centre(&self) -> (i32, i32) {
        let limit = self.limit();
        (limit.0 / 2, limit.1 / 2)
    }

    /// Moves the visible part to this origin, as far as the picture goes.
    /// True when it moved.
    pub fn scroll_to(&mut self, origin: (i32, i32)) -> bool {
        self.scroll(origin.0.saturating_sub(self.origin.0), origin.1.saturating_sub(self.origin.1))
    }

    /// What to copy to show the picture.
    pub fn visible(&self) -> Rect {
        let size = (self.picture.0.min(self.screen.0), self.picture.1.min(self.screen.1));
        Rect { source: self.origin, target: ((self.screen.0 - size.0) / 2, (self.screen.1 - size.1) / 2), size }
    }

    /// The screen position that shows a picture pixel, if it is visible.
    pub fn on_screen(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        let rect = self.visible();
        let (dx, dy) = (x - rect.source.0, y - rect.source.1);
        ((0..rect.size.0).contains(&dx) && (0..rect.size.1).contains(&dy)).then_some((rect.target.0 + dx, rect.target.1 + dy))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_picture_is_centred_and_fixed() {
        let mut layout = Layout::new((320, 256), (37, 21));
        assert_eq!(layout.visible(), Rect { source: (0, 0), target: (141, 117), size: (37, 21) });
        assert!(!layout.scroll(16, 16));
        assert_eq!(layout.on_screen(0, 0), Some((141, 117)));
        assert_eq!(layout.on_screen(37, 0), None);
    }

    #[test]
    fn large_picture_scrolls_to_its_edges() {
        let mut layout = Layout::new((320, 256), (400, 300));
        assert_eq!(layout.limit(), (80, 44));
        assert!(layout.scroll(16, 0));
        assert!(layout.scroll(1000, 1000));
        assert_eq!(layout.origin, (80, 44));
        assert!(!layout.scroll(1, 1));
        assert_eq!(layout.visible(), Rect { source: (80, 44), target: (0, 0), size: (320, 256) });
        assert_eq!(layout.on_screen(80, 44), Some((0, 0)));
        assert_eq!(layout.on_screen(79, 44), None);
        assert!(layout.scroll(i32::MIN, -10));
        assert_eq!(layout.origin, (0, 34));
        assert_eq!(layout.centre(), (40, 22));
        assert!(layout.scroll_to(layout.centre()) && layout.origin == (40, 22));
        assert!(!layout.scroll_to((40, 22)));
        assert!(layout.scroll_to((0, 0)) && layout.origin == (0, 0));
        assert_eq!(Layout::new((320, 256), (37, 21)).centre(), (0, 0));
    }
}
