//! Shows an ILBM picture on a screen of its own, with a masked ship drawn
//! over it, a custom mouse pointer, a hardware sprite, and a Copper gradient
//! behind the mountains. Any key or click ends it.
//!
//! `gameprobe probe FRAMES` also checks that the image data is in chip RAM
//! and reads the screen's pixels and colours back, then keeps the display
//! for FRAMES frames (default 250) and exits, with return code 10 if a check
//! failed. `gameprobe exit FRAMES` exits after FRAMES frames without closing
//! anything, with return code 5, for the SDK's exit cleanup to close.

use amiga::game::{AmigaError, CopperList, Event, Picture, Screen, Sprite, copper, include_ilbm, sprite};
use amiga_sys::{exec, types as t};

static SCENE: Picture = include_ilbm!("../scene.iff");
static SHIP: Picture = include_ilbm!("../ship.iff");
const SHIP_AT: (i16, i16) = (40, 150);

static POINTER: Sprite = sprite! {
    "33.........",
    "313........",
    "3113.......",
    "31113......",
    "311113.....",
    "3111113....",
    "31111113...",
    "311111113..",
    "3111111113.",
    "31111133333",
    "3113113....",
    "313.3113...",
    "33...3113..",
    "......3113.",
    ".......33..",
};

static BALL: Sprite = sprite! {
    "......1111......",
    "....11222211....",
    "...1222333221...",
    "..122233332221..",
    ".12223333332221.",
    ".12233333333221.",
    "1222333333332221",
    "1223333333333221",
    "1223333333333221",
    "1222333333332221",
    ".12233333333221.",
    ".12223333332221.",
    "..122233332221..",
    "...1222333221...",
    "....11222211....",
    "......1111......",
};

// Night to sunset behind the mountains, then black again for the ground.
static SKY: CopperList = copper! {
    WAIT 0, 0;   MOVE COLOR00, 0x003;
    WAIT 8, 0;   MOVE COLOR00, 0x004;
    WAIT 16, 0;  MOVE COLOR00, 0x015;
    WAIT 24, 0;  MOVE COLOR00, 0x026;
    WAIT 32, 0;  MOVE COLOR00, 0x027;
    WAIT 40, 0;  MOVE COLOR00, 0x138;
    WAIT 48, 0;  MOVE COLOR00, 0x249;
    WAIT 56, 0;  MOVE COLOR00, 0x34A;
    WAIT 64, 0;  MOVE COLOR00, 0x45B;
    WAIT 72, 0;  MOVE COLOR00, 0x56B;
    WAIT 80, 0;  MOVE COLOR00, 0x66C;
    WAIT 88, 0;  MOVE COLOR00, 0x76C;
    WAIT 96, 0;  MOVE COLOR00, 0x86B;
    WAIT 104, 0; MOVE COLOR00, 0x96A;
    WAIT 112, 0; MOVE COLOR00, 0xA69;
    WAIT 120, 0; MOVE COLOR00, 0xB68;
    WAIT 128, 0; MOVE COLOR00, 0xC67;
    WAIT 136, 0; MOVE COLOR00, 0xD66;
    WAIT 144, 0; MOVE COLOR00, 0xD75;
    WAIT 152, 0; MOVE COLOR00, 0xE74;
    WAIT 160, 0; MOVE COLOR00, 0xE83;
    WAIT 168, 0; MOVE COLOR00, 0xF82;
    WAIT 176, 0; MOVE COLOR00, 0xF91;
    WAIT 184, 0; MOVE COLOR00, 0xFA0;
    WAIT 192, 0; MOVE COLOR00, 0xFB0;
    WAIT 200, 0; MOVE COLOR00, 0x000;
    END;
};

/// A normal static: in fast RAM when the machine has some.
static CONTROL: [u8; 64] = [0; 64];

/// A colour the probe sets and reads back.
const SET_INDEX: u8 = 31;
const SET_RGB: u32 = 0x123456;

fn main() -> Result<(), AmigaError> {
    let mut arguments = std::env::args().skip(1);
    let mode = arguments.next();
    let probe = mode.as_deref() == Some("probe");
    let frames: u32 = arguments.next().and_then(|frames| frames.parse().ok()).unwrap_or(250);

    let screen = Screen::open(&SCENE)?;
    // Twice, so the second replaces (and frees) the first.
    screen.set_copper(&SKY)?;
    screen.set_copper(&SKY)?;
    screen.draw(&SHIP, SHIP_AT.0, SHIP_AT.1);
    screen.set_pointer(&POINTER, 0, 0);
    let mut ball = screen.show_sprite(&BALL, 150, 120)?;

    let mut failures = 0;
    if probe {
        failures = check(&screen, ball.number(), ball.first_color());
    }

    let mut frame = 0;
    let mut x = 150;
    let mut step = 1;
    loop {
        if let Some(event) = screen.poll_event() {
            println!("event {event:?}");
            if !probe || event == Event::CloseRequested {
                break;
            }
        }
        if probe && frame >= frames {
            break;
        }
        if mode.as_deref() == Some("exit") && frame >= frames {
            // Exits with the screen and sprite open: the SDK's exit cleanup
            // must release them.
            println!("exiting with the screen open");
            std::process::exit(5);
        }
        screen.wait_frame();
        frame += 1;
        // The ball rolls back and forth above the ridge.
        x += step;
        if !(120..=260).contains(&x) {
            step = -step;
        }
        ball.move_to(x, 120);
    }
    drop(ball);
    drop(screen);
    if failures > 0 {
        println!("{failures} checks failed");
        std::process::exit(10);
    }
    if probe {
        println!("all checks passed");
    }
    Ok(())
}

fn type_of_memory<T: ?Sized>(data: *const T) -> u32 {
    // SAFETY: TypeOfMem only looks the address up in Exec's memory list.
    unsafe { exec::TypeOfMem(amiga_sys::exec_base(), data.cast()) }
}

fn check(screen: &Screen, sprite: u8, first_color: u8) -> usize {
    let mut failures = 0;
    let mut expect = |ok: bool, what: &str| {
        println!("{} {what}", if ok { "ok  " } else { "FAIL" });
        failures += !ok as usize;
    };

    for (name, address, in_chip) in [
        ("scene", SCENE.data().as_ptr() as *const u8, SCENE.data().in_chip_ram()),
        ("ship", SHIP.data().as_ptr() as *const u8, SHIP.data().in_chip_ram()),
        ("pointer", POINTER.data().as_ptr() as *const u8, POINTER.data().in_chip_ram()),
        ("ball", BALL.data().as_ptr() as *const u8, BALL.data().in_chip_ram()),
    ] {
        let attributes = type_of_memory(address);
        expect(in_chip && attributes & t::MEMF_CHIP != 0, &format!("{name} data at {address:p} is chip RAM (TypeOfMem {attributes:#x})"));
    }
    let control = type_of_memory(CONTROL.as_ptr());
    let kind = if control & t::MEMF_FAST != 0 { "fast" } else { "chip" };
    println!("info control static at {:p}: TypeOfMem {control:#x} ({kind})", CONTROL.as_ptr());

    if let Ok(exec) = amiga::Exec::attach()
        && let Ok(graphics) = amiga::Graphics::open(&exec)
    {
        println!("info chip set {:?}", graphics.chipset());
    }
    println!("info screen {}x{}, hardware sprite {sprite}, its colours from register {first_color}", screen.width(), screen.height());
    expect((1..=7).contains(&sprite), "the ball has a hardware sprite other than the pointer's");

    // Every 7th pixel across, every 5th down: the scene, with the ship over it.
    let (mut checked, mut wrong) = (0, 0);
    for y in (0..SCENE.height()).step_by(5) {
        for x in (0..SCENE.width()).step_by(7) {
            let (ship_x, ship_y) = (x as i16 - SHIP_AT.0, y as i16 - SHIP_AT.1);
            let on_ship = ship_x >= 0 && ship_y >= 0 && SHIP.opaque(ship_x as u16, ship_y as u16);
            let expected = if on_ship { SHIP.pixel(ship_x as u16, ship_y as u16) } else { SCENE.pixel(x, y) };
            let actual = screen.pixel(x as i16, y as i16);
            checked += 1;
            if actual != expected {
                if wrong < 5 {
                    println!("     pixel ({x}, {y}) is {actual:?}, expected {expected:?}");
                }
                wrong += 1;
            }
        }
    }
    expect(wrong == 0, &format!("{checked} pixels read back as drawn, {wrong} differ"));
    let mut ship_wrong = 0;
    for y in 0..SHIP.height() {
        for x in 0..SHIP.width() {
            let screen_pixel = screen.pixel(SHIP_AT.0 + x as i16, SHIP_AT.1 + y as i16);
            if SHIP.opaque(x, y) && screen_pixel != SHIP.pixel(x, y) {
                ship_wrong += 1;
            }
        }
    }
    expect(ship_wrong == 0, &format!("every ship pixel drawn through its mask, over deeper planes ({ship_wrong} differ)"));

    // Colours: exact from graphics.library 39, 4 bits a component before.
    screen.set_color(SET_INDEX, SET_RGB);
    let four_bit = |rgb: u32| [16, 8, 0].iter().fold(0, |colour, shift| colour << 8 | (rgb >> shift & 0xF0) / 16 * 0x11);
    let mut wrong_colours = 0;
    for (index, &rgb) in SCENE.palette().iter().enumerate() {
        let wanted = if index as u8 == SET_INDEX { SET_RGB } else { rgb };
        let actual = screen.color(index as u8);
        if actual != Some(wanted) && actual != Some(four_bit(wanted)) {
            println!("     colour {index} is {actual:x?}, expected {wanted:06x}");
            wrong_colours += 1;
        }
    }
    let bits = if screen.color(SET_INDEX) == Some(SET_RGB) { 8 } else { 4 };
    expect(wrong_colours == 0, &format!("{} colours read back as set, {bits} bits a component", SCENE.palette().len()));
    failures
}
