//! Pictures, sprites, and Copper lists for games, and a screen that shows
//! them alongside Intuition.
//!
//! The values come from the `amiga` crate's macros, which check them at
//! compile time: `include_ilbm!` makes a [`Picture`], `sprite!` a [`Sprite`],
//! and `copper!` a [`CopperList`]. Pictures and sprites keep their image data
//! in chip RAM (see [`Chip`]); `Screen` shows them without copying.

use crate::Chip;

/// A 16-pixel-wide image for the mouse pointer or a hardware sprite.
///
/// The data in chip RAM is what both `SetPointer` and `ChangeSprite` read:
/// two position words, two words for each line (the low then the high bit of
/// each pixel's colour), and two zero words that end the sprite.
pub struct Sprite {
    data: &'static Chip<[[u16; 2]]>,
}

impl Sprite {
    /// Wraps sprite data: position words, at least one line, and end words.
    #[doc(hidden)]
    pub const fn __new(data: &'static Chip<[[u16; 2]]>) -> Self {
        // Intuition takes the height as a signed word.
        assert!(data.as_ptr().len() >= 3 && data.as_ptr().len() - 2 <= i16::MAX as usize);
        Self { data }
    }

    /// Height in lines.
    pub const fn height(&self) -> u16 {
        (self.data.as_ptr().len() - 2) as u16
    }

    /// The image lines: for each line, the word of low colour bits and the
    /// word of high colour bits, leftmost pixel in bit 15.
    pub fn lines(&self) -> &[[u16; 2]] {
        // SAFETY: the operating system writes only the position words, never
        // the lines, which follow them.
        unsafe { core::slice::from_raw_parts(self.data.as_ptr().cast::<[u16; 2]>().add(1), self.height() as usize) }
    }

    /// The data the custom chips read.
    pub const fn data(&self) -> &'static Chip<[[u16; 2]]> {
        self.data
    }
}

/// One Copper instruction of a [`CopperList`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopperOp {
    /// Waits until the beam reaches `line`, counted from the top of the
    /// screen (0 to 255), and horizontal position `x` (0 to 222).
    Wait {
        /// Line from the top of the screen.
        line: u16,
        /// Horizontal beam position.
        x: u16,
    },
    /// Writes `value` to the register at `register`, its offset from
    /// `$DFF000`.
    Move {
        /// Register offset, such as `0x180` for `COLOR00`.
        register: u16,
        /// Value to write.
        value: u16,
    },
}

/// The most instructions a user Copper list holds, besides its end:
/// `UCopperListInit` takes a signed word.
const MAX_COPPER_OPS: usize = i16::MAX as usize - 1;

/// Whether a user Copper list may write the register at `offset`: a colour
/// (`COLOR00`-`COLOR31`), bitplane control (`BPLCON0`-`BPLCON4`), a bitplane
/// modulo, or a sprite's position, control, or data register. These change
/// only how the screen looks.
pub const fn copper_may_write(offset: u16) -> bool {
    matches!(offset, 0x100..=0x10C | 0x140..=0x17E | 0x180..=0x1BE) && offset.is_multiple_of(2)
}

/// Whether `offset` is a colour register, which holds 12-bit `$RGB`.
const fn colour_register(offset: u16) -> bool {
    matches!(offset, 0x180..=0x1BE)
}

/// Copper instructions to merge into a screen's display, checked so they
/// change only how that screen looks.
///
/// Make one with the `copper!` macro, or with [`CopperList::new`] at run time.
#[derive(Clone, Copy, Debug)]
pub struct CopperList<'a> {
    ops: &'a [CopperOp],
}

impl<'a> CopperList<'a> {
    /// Checks `ops`. Returns `None` if a `Wait` is out of range or before the
    /// one ahead of it, a `Move` writes a register outside
    /// [`copper_may_write`], or a colour value has more than 12 bits.
    pub const fn new(ops: &'a [CopperOp]) -> Option<Self> {
        if ops.len() > MAX_COPPER_OPS {
            return None;
        }
        let mut at = (0, 0);
        let mut index = 0;
        while index < ops.len() {
            match ops[index] {
                CopperOp::Wait { line, x } => {
                    if line > 255 || x > 222 || line < at.0 || (line == at.0 && x < at.1) {
                        return None;
                    }
                    at = (line, x);
                }
                CopperOp::Move { register, value } => {
                    if !copper_may_write(register) || (colour_register(register) && value > 0xFFF) {
                        return None;
                    }
                }
            }
            index += 1;
        }
        Some(Self { ops })
    }

    /// The instructions, in order.
    pub const fn ops(&self) -> &'a [CopperOp] {
        self.ops
    }
}

/// An ILBM picture: planar image data in chip RAM, its colours, and the
/// display mode it was drawn for.
pub struct Picture {
    data: &'static Chip<[u8]>,
    palette: &'static [u32],
    width: u16,
    height: u16,
    depth: u8,
    masked: bool,
    mode: u32,
}

impl Picture {
    /// Wraps planar data: each plane in turn, rows of [`row_bytes`] bytes,
    /// then the mask plane if `masked`.
    ///
    /// [`row_bytes`]: Picture::row_bytes
    #[doc(hidden)]
    pub const fn __new(
        data: &'static Chip<[u8]>,
        palette: &'static [u32],
        width: u16,
        height: u16,
        depth: u8,
        masked: bool,
        mode: u32,
    ) -> Self {
        let planes = depth as usize + masked as usize;
        // Graphics takes sizes as signed words.
        assert!(depth >= 1 && depth <= 8 && width > 0 && height > 0 && width <= 0x7FFF && height <= 0x7FFF);
        assert!(data.as_ptr().len() == planes * row_bytes(width) * height as usize);
        Self { data, palette, width, height, depth, masked, mode }
    }

    /// Width in pixels.
    pub const fn width(&self) -> u16 {
        self.width
    }

    /// Height in pixels.
    pub const fn height(&self) -> u16 {
        self.height
    }

    /// Number of bitplanes, 1 to 8.
    pub const fn depth(&self) -> u8 {
        self.depth
    }

    /// Whether the picture has a mask plane: drawing it leaves the
    /// background where the mask is clear.
    pub const fn has_mask(&self) -> bool {
        self.masked
    }

    /// The display mode identifier the picture was drawn for (`CAMG`).
    pub const fn mode(&self) -> u32 {
        self.mode
    }

    /// The colours, as `0xRRGGBB`.
    pub const fn palette(&self) -> &'static [u32] {
        self.palette
    }

    /// Bytes in one row of one plane: the width rounded up to 16 pixels.
    pub const fn row_bytes(&self) -> usize {
        row_bytes(self.width)
    }

    /// The data the custom chips read.
    pub const fn data(&self) -> &'static Chip<[u8]> {
        self.data
    }

    fn bytes(&self) -> &[u8] {
        // SAFETY: nothing writes picture data; the blitter only reads it.
        unsafe { &*self.data.as_ptr() }
    }

    /// The colour index of the pixel at `(x, y)`, or `None` outside the
    /// picture.
    pub fn pixel(&self, x: u16, y: u16) -> Option<u8> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let plane_size = self.row_bytes() * self.height as usize;
        let at = y as usize * self.row_bytes() + x as usize / 8;
        let bit = 0x80 >> (x % 8);
        let bytes = self.bytes();
        Some((0..self.depth as usize).fold(0, |colour, plane| {
            colour | (((bytes[plane * plane_size + at] & bit != 0) as u8) << plane)
        }))
    }

    /// Whether the mask covers the pixel at `(x, y)`; true everywhere in a
    /// picture without a mask, false outside the picture.
    pub fn opaque(&self, x: u16, y: u16) -> bool {
        if x >= self.width || y >= self.height {
            return false;
        }
        if !self.masked {
            return true;
        }
        let plane_size = self.row_bytes() * self.height as usize;
        let at = self.depth as usize * plane_size + y as usize * self.row_bytes() + x as usize / 8;
        self.bytes()[at] & (0x80 >> (x % 8)) != 0
    }
}

const fn row_bytes(width: u16) -> usize {
    (width as usize).div_ceil(16) * 2
}

#[cfg(all(target_arch = "m68k", any(feature = "std", feature = "runtime")))]
mod screen;
#[cfg(all(target_arch = "m68k", any(feature = "std", feature = "runtime")))]
pub use screen::{HardwareSprite, Screen};
#[cfg(all(target_arch = "m68k", any(feature = "std", feature = "runtime")))]
pub(crate) use screen::release_sprite;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copper_rules() {
        let wait = |line, x| CopperOp::Wait { line, x };
        let set = |register, value| CopperOp::Move { register, value };
        assert!(CopperList::new(&[wait(0, 0), set(0x180, 0xFFF), wait(10, 4), wait(10, 4), set(0x1BE, 0)]).is_some());
        assert!(CopperList::new(&[set(0x100, 0x4200), set(0x108, 0xFFFE), set(0x10C, 0x11), set(0x17E, 0xFFFF)]).is_some());
        // Backwards, out of range, protected, system-owned, odd, 13-bit colour.
        assert!(CopperList::new(&[wait(10, 4), wait(10, 2)]).is_none());
        assert!(CopperList::new(&[wait(10, 4), wait(9, 100)]).is_none());
        assert!(CopperList::new(&[wait(256, 0)]).is_none());
        assert!(CopperList::new(&[wait(0, 223)]).is_none());
        assert!(CopperList::new(&[set(0x040, 0)]).is_none());
        assert!(CopperList::new(&[set(0x02E, 0)]).is_none());
        assert!(CopperList::new(&[set(0x096, 0x8200)]).is_none());
        assert!(CopperList::new(&[set(0x088, 0)]).is_none());
        assert!(CopperList::new(&[set(0x181, 0)]).is_none());
        assert!(CopperList::new(&[set(0x180, 0x1000)]).is_none());
        assert!(CopperList::new(&[]).is_some());
    }

    crate::chip! {
        static SPRITE_DATA: [[u16; 2]; 4] = [[0, 0], [0x0990, 0x07E0], [0x8000, 0x0001], [0, 0]];
        static PICTURE_DATA: [u8; 12] = [
            0b1010_0000, 0, 0b0110_0000, 0, // plane 0, rows 0 and 1
            0b1100_0000, 0, 0b0000_0001, 0, // plane 1
            0b1110_0000, 0, 0b1000_0001, 0, // mask
        ];
    }
    static SPRITE: Sprite = Sprite::__new(&SPRITE_DATA);
    static PICTURE: Picture = Picture::__new(&PICTURE_DATA, &[0, 0xFF0000, 0xFF00, 0xFF], 16, 2, 2, true, 0);

    #[test]
    fn sprite_lines() {
        assert_eq!(SPRITE.height(), 2);
        assert_eq!(SPRITE.lines(), &[[0x0990, 0x07E0], [0x8000, 0x0001]]);
        assert_eq!(SPRITE.data().as_ptr() as *const u8 as usize % 8, 0);
    }

    #[test]
    fn picture_pixels() {
        assert_eq!(PICTURE.row_bytes(), 2);
        assert_eq!([0, 1, 2, 3].map(|x| PICTURE.pixel(x, 0).unwrap()), [3, 2, 1, 0]);
        assert_eq!(PICTURE.pixel(1, 1), Some(1));
        assert_eq!(PICTURE.pixel(7, 1), Some(2));
        assert_eq!(PICTURE.pixel(15, 1), Some(0));
        assert_eq!(PICTURE.pixel(16, 0), None);
        assert_eq!(PICTURE.pixel(0, 2), None);
        assert!(PICTURE.opaque(2, 0) && !PICTURE.opaque(3, 0) && PICTURE.opaque(7, 1) && !PICTURE.opaque(1, 1));
    }
}
