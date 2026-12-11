//! diskfont.library: fonts, the list of fonts, and font contents.

use crate::Check;
use amiga_sys::diskfont::AvailFontsError;
use amiga_sys::dos::Access;
use amiga_sys::types as t;
use amiga_sys::{Diskfont, Dos};
use std::ffi::{CStr, CString};

pub fn check() -> Check {
    let Ok(diskfont) = Diskfont::open(37) else {
        println!("ndk: diskfont skipped");
        return Ok(());
    };
    let dos = Dos::open(37).map_err(|error| error.to_string())?;

    // A font in ROM is found without a disk; closing gives back its accessor.
    let topaz = diskfont.OpenDiskFont(c"topaz.font", 8, 0, 0).ok_or("no topaz 8")?;
    // SAFETY: the font is open while `topaz` lives.
    let accessors = || unsafe { topaz.as_raw().as_ref().tf_Accessors };
    // SAFETY: as above.
    ensure!(unsafe { topaz.as_raw().as_ref().tf_YSize } == 8);
    let before = accessors();
    let again = diskfont.OpenDiskFont(c"topaz.font", 8, 0, 0).ok_or("no second topaz 8")?;
    ensure!(again.as_raw() == topaz.as_raw() && accessors() == before + 1);
    drop(again);
    ensure!(accessors() == before);
    // As a graphics.library font it is measured with, and closed once.
    if let Ok(gfx) = amiga_sys::Graphics::open(37) {
        let font = diskfont.OpenDiskFont(c"topaz.font", 8, 0, 0).ok_or("no third topaz 8")?.into_text_font(&gfx).ok_or("no graphics")?;
        ensure!(font.as_raw() == topaz.as_raw() && accessors() == before + 1);
        {
            let ruler = gfx.InitRastPort(None).ok_or("InitRastPort failed")?;
            ensure!(gfx.SetFont(&ruler, &font) && gfx.TextLength(&ruler, b"disk") == Some(32) && gfx.FontExtent(&font).te_Height == 8);
        }
        drop(font);
        ensure!(accessors() == before);
    }
    // FSF_TAGGED is cleared: the attributes carry no tag list.
    ensure!(diskfont.OpenDiskFont(c"topaz.font", 8, t::FSF_TAGGED as u8, 0).is_some());
    ensure!(accessors() == before);
    ensure!(diskfont.OpenDiskFont(c"novus-no-such.font", 8, 0, 0).is_none());
    ensure!(diskfont.OpenDiskFont(c"a-font-name-that-is-much-too-long.font", 8, 0, 0).is_none());
    ensure!(diskfont.OpenDiskFont(c"", 8, 0, 0).is_none());
    // No height: refused. Heights topaz was not designed in: the nearest designed one, never a scaled one.
    ensure!(diskfont.OpenDiskFont(c"topaz.font", 0, 0, 0).is_none() && diskfont.OpenDiskFont(c"topaz.font", 0, 0, t::FPF_DESIGNED as u8).is_none());
    for size in [1, 127, 255, 2047, 16384, u16::MAX] {
        if let Some(font) = diskfont.OpenDiskFont(c"topaz.font", size, 0, 0) {
            // SAFETY: the font is open while `font` lives.
            let height = unsafe { font.as_raw().as_ref().tf_YSize };
            ensure!(height != size && (8..=11).contains(&height));
        }
    }
    ensure!(accessors() == before);

    // AvailFonts says how much room it needs, then fills it.
    let Err(AvailFontsError::TooSmall(needed)) = diskfont.AvailFonts(&mut [], t::AFF_MEMORY) else {
        return Err("AvailFonts filled an empty buffer".into());
    };
    ensure!(needed >= 2 + 10);
    let mut small = [0xa5a5u16; 2];
    ensure!(matches!(diskfont.AvailFonts(&mut small[..1], t::AFF_MEMORY), Err(AvailFontsError::TooSmall(_))));
    ensure!(small[1] == 0xa5a5);
    let mut buffer = vec![0u16; needed.div_ceil(2)];
    let flags = t::AFF_MEMORY | t::AFF_DISK;
    loop {
        match diskfont.AvailFonts(&mut buffer, flags) {
            Ok(()) => break,
            Err(AvailFontsError::TooSmall(more)) => buffer.resize(buffer.len() + more.div_ceil(2), 0),
            Err(error) => return Err(error.to_string()),
        }
    }
    let count = buffer[0] as usize;
    ensure!(count >= 1 && 2 + count * 10 <= buffer.len() * 2);
    let range = buffer.as_ptr_range();
    let mut on_disk = None;
    for index in 0..count {
        // SAFETY: AvailFonts filled `count` AvailFonts entries after the header.
        let entry = unsafe { &*buffer.as_ptr().add(1).cast::<t::AvailFonts>().add(index) };
        let name = entry.af_Attr.ta_Name.cast_const();
        // The names lie in the buffer, as the method's documentation says.
        ensure!(name.cast() >= range.start && name.cast() < range.end);
        // A size designed as a bitmap on disk: an outline font scaled to a size has no
        // bitmap file, and its font contents may list no sizes at all (CGTimes on Miggy1200).
        let designed = entry.af_Type as u32 & t::AFF_SCALED == 0 && entry.af_Attr.ta_Flags as u32 & t::FPF_DESIGNED != 0;
        if entry.af_Type as u32 & t::AFF_DISK != 0 && designed && on_disk.is_none() {
            // SAFETY: the name is a NUL-terminated string in the buffer.
            on_disk = Some((unsafe { CStr::from_ptr(name.cast()) }.to_owned(), entry.af_Attr.ta_YSize));
        }
    }
    println!("ndk: diskfont {count} fonts, on disk: {on_disk:?}");

    // Font contents, when there is a fonts directory with a font in it.
    if let (Ok(fonts), Some((name, size))) = (dos.Lock(c"FONTS:", Access::Read), on_disk) {
        let contents = diskfont.NewFontContents(&fonts, &name).ok_or("NewFontContents failed")?;
        println!("ndk: diskfont contents of {name:?}: {} sizes", contents.len());
        ensure!(!contents.is_empty() && contents.len() < 1000);
        diskfont.DisposeFontContents(contents);
        for _ in 0..64 {
            ensure!(diskfont.NewFontContents(&fonts, &name).is_some());
        }
        ensure!(diskfont.NewFontContents(&fonts, c"novus-no-suffix").is_none());
        ensure!(diskfont.NewFontContents(&fonts, c"novus-no-such.font").is_none_or(|contents| contents.is_empty()));
        let long = CString::new("x".repeat(400) + ".font").map_err(|error| error.to_string())?;
        ensure!(diskfont.NewFontContents(&fonts, &long).is_none());
        // A font listed on disk loads, and closes when dropped.
        if let Some(font) = diskfont.OpenDiskFont(&name, size, 0, 0) {
            // SAFETY: the font is open while `font` lives.
            ensure!(unsafe { font.as_raw().as_ref().tf_YSize } == size);
        }
    }

    // The global settings can be read with any tag.
    if let Some(v45) = diskfont.v45() {
        ensure!(v45.GetDiskFontCtrl(t::DFCTRL_XDPI as i32) > 0);
        let _ = v45.GetDiskFontCtrl(t::DFCTRL_CACHE as i32);
        for tag in [0, 1, -1, i32::MAX, i32::MIN, t::TAG_USER as i32] {
            let _ = v45.GetDiskFontCtrl(tag);
        }
    }
    Ok(())
}
