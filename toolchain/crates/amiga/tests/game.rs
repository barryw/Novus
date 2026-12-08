//! The game macros' output, checked on the host.

use amiga::game::{CopperList, CopperOp, Picture, Sprite, copper, include_ilbm, sprite};

static SCENE: Picture = include_ilbm!("../../tests/gameprobe/scene.iff");
static SHIP: Picture = include_ilbm!("../../tests/gameprobe/ship.iff");
static ARROW: Sprite = sprite! {
    "21..",
    "3121",
    "2...",
};
static SKY: CopperList = copper! {
    WAIT 0, 0; MOVE COLOR00, 0x00F;
    WAIT 100, 4; MOVE COLOR00, 0xF00; MOVE BPLCON3, 0x0C00;
    END;
};

amiga::chip! {
    static WAVE: [i8; 4] = [127, 127, -128, -128];
}

#[test]
fn scene_decodes() {
    assert_eq!((SCENE.width(), SCENE.height(), SCENE.depth(), SCENE.mode()), (320, 256, 5, 0));
    assert!(!SCENE.has_mask());
    assert_eq!(SCENE.palette().len(), 32);
    assert_eq!(SCENE.palette()[8], 0xFFDD33);
    assert_eq!(SCENE.row_bytes(), 40);
    // The colour bar along the bottom has every colour in turn.
    for index in 0..32u8 {
        assert_eq!(SCENE.pixel(index as u16 * 10 + 5, 245), Some(index));
    }
    assert_eq!(SCENE.pixel(250, 60), Some(8)); // the sun
    assert_eq!(SCENE.pixel(5, 120), Some(0)); // sky
    assert_eq!(SCENE.data().as_ptr() as *const u8 as usize % 8, 0);
}

#[test]
fn ship_has_a_mask_from_its_transparent_colour() {
    assert_eq!((SHIP.width(), SHIP.height(), SHIP.depth()), (32, 16, 2));
    assert!(SHIP.has_mask());
    assert_eq!(SHIP.pixel(15, 8), Some(2));
    assert!(SHIP.opaque(15, 8) && SHIP.opaque(1, 8));
    assert!(!SHIP.opaque(0, 0) && !SHIP.opaque(31, 15));
    assert_eq!(SHIP.pixel(0, 0), Some(0));
}

#[test]
fn sprite_lines() {
    assert_eq!(ARROW.height(), 3);
    assert_eq!(ARROW.lines(), &[[0x4000, 0x8000], [0xD000, 0xA000], [0x0000, 0x8000]]);
}

#[test]
fn copper_ops() {
    assert_eq!(SKY.ops(), &[
        CopperOp::Wait { line: 0, x: 0 },
        CopperOp::Move { register: 0x180, value: 0x00F },
        CopperOp::Wait { line: 100, x: 4 },
        CopperOp::Move { register: 0x180, value: 0xF00 },
        CopperOp::Move { register: 0x106, value: 0x0C00 },
    ]);
}

#[test]
fn chip_static() {
    // SAFETY: nothing else uses this data in the test.
    assert_eq!(unsafe { *WAVE.as_ptr() }, [127, 127, -128, -128]);
}
