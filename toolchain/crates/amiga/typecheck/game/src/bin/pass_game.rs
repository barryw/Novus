//@ pass
// A whole program in safe code: the macros' chip data needs no unsafe.
#![forbid(unsafe_code)]
use amiga::game::{AmigaError, CopperList, Event, Picture, Screen, Sprite, copper, include_ilbm, sprite};

static LOGO: Picture = include_ilbm!("../../fixtures/logo.iff");
static POINTER: Sprite = sprite! {
    "33..",
    "313.",
    "3113",
    "33..",
};
static SKY: CopperList = copper! {
    WAIT 0, 0;   MOVE COLOR00, 0x004;
    wait 100, 0; move color00, 0x248;
    WAIT 100, 0; MOVE SPR2POS, 0x4040; MOVE BPLCON3, 0x0C00;
    END;
};
amiga::chip! {
    /// One cycle of a square wave for audio DMA.
    pub static WAVE: [i8; 4] = [127, 127, -128, -128];
}

fn main() -> Result<(), AmigaError> {
    let screen = Screen::open(&LOGO)?;
    screen.draw(&LOGO, 10, 10);
    screen.set_copper(&SKY)?;
    screen.set_pointer(&POINTER, 0, 0);
    let mut sprite = screen.show_sprite(&POINTER, 50, 50)?;
    sprite.move_to(60, 60);
    screen.set_color(sprite.first_color(), 0xFF8800);
    let _ = (screen.pixel(0, 0), screen.color(0), WAVE.in_chip_ram());
    while screen.wait_event() != Event::CloseRequested {
        screen.wait_frame();
    }
    Ok(())
}
