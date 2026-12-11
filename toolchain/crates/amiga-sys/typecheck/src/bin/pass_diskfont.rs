//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Asl, Bullet, Diskfont, Dos, Icon, Workbench};
use core::ptr::NonNull;

use amiga_sys::diskfont::{AvailFontsError, Font, FontContents};
use amiga_sys::dos::Access;

fn check(diskfont: &Diskfont, dos: &Dos) -> Result<(), AvailFontsError> {
    let font: Option<Font<'_>> = diskfont.OpenDiskFont(c"topaz.font", 8, 0, 0);
    let font = diskfont.OpenDiskFont(c"topaz.font", 9, t::FSF_BOLD as u8, t::FPF_DESIGNED as u8).unwrap();
    let raw: NonNull<t::TextFont> = font.as_raw();
    // As a graphics.library font: measured with, set in a RastPort, kept by a window.
    if let Ok(gfx) = amiga_sys::Graphics::open(37) {
        let measured: amiga_sys::graphics::TextFont<'_> = diskfont.OpenDiskFont(c"topaz.font", 8, 0, 0).unwrap().into_text_font(&gfx).unwrap();
        let ruler = gfx.InitRastPort(None).unwrap();
        let _: (bool, Option<i16>) = (gfx.SetFont(&ruler, &measured), gfx.TextLength(&ruler, b"text"));
    }
    // SAFETY: compile-only; the next line takes it back.
    let kept = unsafe { font.into_raw() };
    // SAFETY: compile-only.
    drop(unsafe { Font::from_raw(diskfont, kept) });

    let mut buffer = [0u16; 512];
    diskfont.AvailFonts(&mut buffer, t::AFF_MEMORY | t::AFF_DISK)?;
    let outcome: Result<(), AvailFontsError> = diskfont.AvailFonts(&mut buffer[..0], t::AFF_MEMORY);
    if let Err(AvailFontsError::TooSmall(more)) = outcome {
        let _: usize = more;
    }

    let fonts = dos.Lock(c"FONTS:", Access::Read).unwrap();
    let contents: Option<FontContents<'_>> = diskfont.NewFontContents(&fonts, c"topaz.font");
    let contents = contents.unwrap();
    let header: NonNull<t::FontContentsHeader> = contents.as_raw();
    let sizes: usize = contents.len();
    let none: bool = contents.is_empty();
    diskfont.DisposeFontContents(contents);
    // SAFETY: compile-only; the next line takes it back.
    let kept = unsafe { diskfont.NewFontContents(&fonts, c"topaz.font").unwrap().into_raw() };
    // SAFETY: compile-only.
    drop(unsafe { FontContents::from_raw(diskfont, kept) });

    if let Some(v45) = diskfont.v45() {
        let cache: i32 = v45.GetDiskFontCtrl(t::DFCTRL_CACHE as i32);
    }
    Ok(())
}
fn main() {}
