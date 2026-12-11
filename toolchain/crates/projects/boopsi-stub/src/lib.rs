//! Public image class: fills its box with a pen and outlines it.
#![no_std]
#![forbid(unsafe_code)]

use amiga::class::prelude::*;

/// Tag of the fill pen attribute (OM_NEW, OM_SET, OM_GET).
pub const FILL_PEN: u32 = 0x8550_0001;
/// Tag of the draw counter attribute (OM_GET).
pub const DRAWS: u32 = 0x8550_0002;
/// Method that adds its `amount` to the draw counter and returns the sum.
pub const ADD: u32 = 0x8550_0101;
/// Test method that panics, for classprobe's `panic` mode: the call must
/// fail alone. Delete it in a real class.
pub const FAIL: u32 = 0x8550_0102;

#[amiga_class(name = "boopsi-stub.image", version = 1, revision = 0, superclass = "imageclass", public)]
mod stub {
    use super::*;

    /// Instance data of each object.
    #[instance]
    pub struct Stub {
        #[attr(FILL_PEN, isg)]
        pen: u8,
        #[attr(DRAWS, g)]
        draws: u32,
    }

    impl Class for Stub {
        fn new() -> Option<Self> {
            Some(Stub { pen: 1, draws: 0 })
        }
    }

    impl Image for Stub {
        fn draw(&mut self, draw: &mut Draw<'_>) {
            let (width, height) = (draw.width(), draw.height());
            draw.fill(self.pen, 0, 0, width, height);
            let outline = draw.pen(if draw.selected() { Pen::Shadow } else { Pen::Shine });
            draw.frame(outline, 0, 0, width, height);
            self.draws = self.draws.wrapping_add(1);
        }
    }

    /// Message of [`ADD`].
    #[message]
    pub struct Add {
        /// Value added to the draw counter.
        pub amount: u32,
    }

    impl Stub {
        #[method(ADD)]
        fn add(&mut self, message: &Add) -> u32 {
            self.draws = self.draws.wrapping_add(message.amount);
            self.draws
        }

        #[method(FAIL)]
        fn fail(&mut self) -> u32 {
            panic!("boopsi-stub test panic")
        }
    }
}
