//@ pass
#![no_std]
#![no_main]
#![forbid(unsafe_code)]
use amiga::class::prelude::*;

#[amiga_class(name = "typecheck.image", version = 1, revision = 0, superclass = "imageclass", public)]
mod stub {
    use super::*;

    #[instance]
    pub struct Stub {
        #[attr(0x8550_0001, isg)]
        pen: u8,
        #[attr(0x8550_0002, sgu)]
        visible: bool,
        #[attr(0x8550_0003, i)]
        offset: i16,
        #[attr(0x8550_0004, g)]
        draws: u32,
        #[attr(0x8550_0005, isgu)]
        delta: i32,
        #[attr(0x8550_0006, ig)]
        level: u16,
        #[attr(0x8550_0007, s)]
        shift: i8,
        cache: u64,
    }

    impl Class for Stub {
        fn new() -> Option<Self> { Some(Stub { pen: 1, visible: true, offset: 0, draws: 0, delta: 0, level: 0, shift: 0, cache: 0 }) }
    }

    impl Image for Stub {
        fn draw(&mut self, draw: &mut Draw<'_>) {
            if !self.visible {
                draw.forward();
                return;
            }
            let (width, height) = (draw.width(), draw.height());
            draw.fill(self.pen, 0, 0, width, height);
            let shine = draw.pen(Pen::Shine);
            draw.frame(shine, 0, 0, width, height);
            draw.pixel(draw.pen(Pen::Shadow), self.offset, 0);
            self.draws = self.draws.wrapping_add(1);
        }
    }

    #[message]
    pub struct Add {
        pub amount: u32,
        pub negative: bool,
    }

    #[message]
    pub struct Point(pub i16, pub i16);

    #[message]
    pub struct Reset;

    impl Stub {
        #[method(0x8550_0101)]
        fn add(&mut self, message: &Add) -> u32 {
            self.draws = if message.negative { self.draws.wrapping_sub(message.amount) } else { self.draws.wrapping_add(message.amount) };
            self.draws
        }

        #[method(0x8550_0102)]
        fn point(&mut self, message: &Point) -> i32 {
            i32::from(message.0) + i32::from(message.1) + self.delta + i32::from(self.level) + i32::from(self.shift)
        }

        #[method(0x8550_0103)]
        fn reset(&mut self, _message: &Reset) {
            self.cache = 0;
        }

        #[method(0x8550_0104)]
        fn draws(&mut self) -> u32 {
            self.draws
        }

        fn helper(&self) -> u8 {
            self.pen
        }
    }
}
