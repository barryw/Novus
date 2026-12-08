//@ pass
#![no_std]
#![no_main]
#![forbid(unsafe_code)]
use amiga::class::prelude::*;

#[amiga_class(name = "typecheck.gadget", version = 2, revision = 5, superclass = "button.gadget")]
mod knob {
    use super::*;

    #[instance]
    pub struct Knob {
        #[attr(0x8551_0001, isgu)]
        value: i32,
        pressed: bool,
    }

    impl Class for Knob {
        fn new() -> Option<Self> {
            Some(Knob { value: 0, pressed: false })
        }
    }

    impl Gadget for Knob {
        fn render(&mut self, draw: &mut Draw<'_>) {
            let pen = draw.pen(if self.pressed || draw.selected() { Pen::Fill } else { Pen::Background });
            let (width, height) = (draw.width(), draw.height());
            draw.fill(pen, 0, 0, width, height);
            if draw.disabled() {
                draw.forward();
            }
        }

        fn hit_test(&mut self, hit: &mut HitTest<'_>) -> bool {
            let ((x, y), (width, height)) = (hit.mouse(), hit.size());
            x >= 0 && y >= 0 && x < width && y < height
        }

        fn go_active(&mut self, input: &mut Input<'_>) -> Active {
            self.pressed = true;
            input.redraw();
            Active::Continue
        }

        fn handle_input(&mut self, input: &mut Input<'_>) -> Active {
            match input.event() {
                Some(Event { code: 0xe8, .. }) => {
                    self.pressed = false;
                    input.redraw();
                    Active::Verify(self.value)
                }
                Some(Event { class: 0x02, .. }) => Active::Continue,
                Some(_) => input.forward(),
                None => Active::Done,
            }
        }

        fn go_inactive(&mut self, inactive: &mut Inactive<'_>) {
            if inactive.aborted() {
                self.pressed = false;
            }
            inactive.forward();
        }
    }
}
