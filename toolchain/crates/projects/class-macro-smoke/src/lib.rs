//! Public gadget class for `classprobe ... gadget`: fills its box with a
//! pen, hits only in its left half, and counts presses.
#![no_std]
#![forbid(unsafe_code)]

use amiga::class::prelude::*;

/// Tag of the fill pen attribute (OM_NEW, OM_SET, OM_GET, OM_UPDATE).
pub const LEVEL: u32 = 0x8556_0001;
/// Tag of the press counter attribute (OM_GET).
pub const PRESSES: u32 = 0x8556_0002;
/// Tag of the render counter attribute (OM_GET).
pub const RENDERS: u32 = 0x8556_0003;

#[amiga_class(name = "class-macro-smoke.gadget", version = 1, revision = 0, superclass = "gadgetclass", public)]
mod smoke {
    use super::*;

    /// Instance data of each gadget.
    #[instance]
    pub struct Smoke {
        #[attr(LEVEL, isgu)]
        level: u8,
        #[attr(PRESSES, g)]
        presses: u32,
        #[attr(RENDERS, g)]
        renders: u32,
        active: bool,
    }

    impl Class for Smoke {
        fn new() -> Option<Self> {
            Some(Smoke { level: 1, presses: 0, renders: 0, active: false })
        }
    }

    impl Gadget for Smoke {
        fn render(&mut self, draw: &mut Draw<'_>) {
            let (width, height) = (draw.width(), draw.height());
            let fill = if self.active { draw.pen(Pen::Fill) } else { self.level };
            draw.fill(fill, 0, 0, width, height);
            let outline = draw.pen(Pen::Shine);
            draw.frame(outline, 0, 0, width, height);
            self.renders = self.renders.wrapping_add(1);
        }

        fn hit_test(&mut self, hit: &mut HitTest<'_>) -> bool {
            let ((x, y), (width, height)) = (hit.mouse(), hit.size());
            (0..width / 2).contains(&x) && (0..height).contains(&y)
        }

        fn go_active(&mut self, input: &mut Input<'_>) -> Active {
            self.active = true;
            self.presses = self.presses.wrapping_add(1);
            input.redraw();
            Active::Continue
        }

        fn handle_input(&mut self, input: &mut Input<'_>) -> Active {
            // SELECTUP: the left button went up.
            match input.event() {
                Some(Event { code: 0xe8, .. }) => {
                    self.active = false;
                    input.redraw();
                    Active::Verify(self.presses as i32)
                }
                _ => Active::Continue,
            }
        }

        fn go_inactive(&mut self, inactive: &mut Inactive<'_>) {
            if self.active {
                self.active = false;
                inactive.redraw();
            }
        }
    }
}
