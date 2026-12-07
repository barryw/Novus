//! The system libraries fontbook uses, and the few things `amiga-sys` only
//! offers as `unsafe`: reading the tables of a `TextFont`, the system font
//! list, the planes of a bitmap, `BitMapScale`, a scaled `OpenDiskFont`, the
//! outline font engine and the AppIcon. Each is wrapped here in a function
//! that checks what the vector's contract asks for, so the rest of the
//! program has no `unsafe` (the ReAction objects are in `boopsi.rs`).

use crate::fonts::{self, Entry, Metrics};
use crate::ilbm::Picture;
use amiga_sys::graphics::{BitMap, RastPort, TextFont};
use amiga_sys::intuition::Screen;
use amiga_sys::types as t;
use amiga_sys::{Bullet, Diskfont, Dos, Exec, Graphics, Icon, Iffparse, Intuition, OpenError, Tags, Utility, Workbench};
use std::ffi::CString;
use std::ptr::NonNull;

/// The largest font height opened. The Autodoc of `OpenDiskFont` gives no
/// limit, and the reviewed method notes that diskfont.library V47 makes a
/// broken font at 2047 and divides by zero at 16384.
pub const MAX_SIZE: u16 = 200;

/// The libraries, open for as long as the program runs. Those that are files
/// on disk before AmigaOS 3 are optional, and what needs them says so.
pub struct Libs {
    pub exec: Exec,
    pub dos: Dos,
    pub gfx: Graphics,
    pub intuition: Intuition,
    pub utility: Utility,
    pub diskfont: Option<Diskfont>,
    pub iffparse: Option<Iffparse>,
    pub icon: Option<Icon>,
    pub workbench: Option<Workbench>,
}

impl Libs {
    pub fn open() -> Result<Self, OpenError> {
        Ok(Self {
            exec: Exec::open(37)?,
            dos: Dos::open(37)?,
            gfx: Graphics::open(37)?,
            intuition: Intuition::open(37)?,
            utility: Utility::open(37)?,
            diskfont: Diskfont::open(37).ok(),
            iffparse: Iffparse::open(37).ok(),
            icon: Icon::open(37).ok(),
            workbench: Workbench::open(37).ok(),
        })
    }

    /// True once since the last call if Ctrl-C was pressed.
    pub fn interrupted(&self) -> bool {
        self.exec.SetSignal(0, t::SIGBREAKF_CTRL_C) & t::SIGBREAKF_CTRL_C != 0
    }

    /// Sends this task the Ctrl-C signal, as the shell's `Break` does.
    pub fn break_self(&self) {
        if let Some(task) = self.exec.FindTask(None) {
            // SAFETY: the calling task exists for the whole call, and SIGBREAKF_CTRL_C is a signal any task may be sent.
            unsafe { self.exec.Signal(task, t::SIGBREAKF_CTRL_C) };
        }
    }

    /// Free memory after the system has thrown out what nothing uses: an
    /// allocation that cannot succeed makes Exec ask every library and
    /// diskfont.library's font cache to give memory back.
    pub fn free_memory_flushed(&self) -> u32 {
        // A library that goes may leave another with no opener: ask until nothing more comes back.
        let mut free = 0;
        for _ in 0..8 {
            drop(self.exec.AllocMem(0x7FFF_FFF0, t::MEMF_PUBLIC));
            let now = self.exec.AvailMem(t::MEMF_ANY);
            if now <= free {
                break;
            }
            free = now;
        }
        free
    }
}

/// Runs `run` with the DOS requesters of this process switched off, so that
/// a missing volume such as `ENVARC:` is an error and not a "Please insert
/// volume" requester.
pub fn without_requesters<R>(libs: &Libs, run: impl FnOnce() -> R) -> R {
    let process = libs.exec.FindTask(None).filter(|_| amiga_sys::in_process()).map(|task| task.cast::<t::Process>());
    // SAFETY: FindTask(NULL) is the calling task, which `in_process` says is a
    // Process; pr_WindowPtr is the process's own field, -1 is its documented
    // "no requesters" value, and the old value is put back below.
    let old = process.map(|process| unsafe { std::mem::replace(&mut (*process.as_ptr()).pr_WindowPtr, usize::MAX as t::APTR) });
    let result = run();
    if let (Some(process), Some(old)) = (process, old) {
        // SAFETY: as above.
        unsafe { (*process.as_ptr()).pr_WindowPtr = old };
    }
    result
}

/// A font in the system list, with the number of programs that have it open.
pub struct Loaded {
    pub entry: Entry,
    pub accessors: u16,
}

/// The fonts in memory: graphics.library's public font list.
pub fn memory_fonts(libs: &Libs) -> Vec<Loaded> {
    // Filled with task switching forbidden, so it has its room already.
    let mut found: Vec<([u8; 40], u16, u8, u8, u16)> = Vec::with_capacity(512);
    let forbidden = libs.exec.Forbid();
    // SAFETY: GfxBase->TextFonts is a list of TextFont structures, which begin
    // with their node. It only changes when a task opens, adds or removes a
    // font, and none runs until `forbidden` is dropped; nothing here waits.
    // Each name is a NUL-terminated string, of which at most 39 bytes are read.
    unsafe {
        let mut node = (*libs.gfx.as_raw()).TextFonts.lh_Head;
        while !(*node).ln_Succ.is_null() && found.len() < found.capacity() {
            let font = node.cast::<t::TextFont>();
            let mut name = [0u8; 40];
            let text = (*node).ln_Name.cast::<u8>();
            if !text.is_null() {
                for (index, byte) in name.iter_mut().take(39).enumerate() {
                    *byte = text.add(index).read();
                    if *byte == 0 {
                        break;
                    }
                }
            }
            found.push((name, (*font).tf_YSize, (*font).tf_Style, (*font).tf_Flags, (*font).tf_Accessors));
            node = (*node).ln_Succ;
        }
    }
    drop(forbidden);
    found
        .into_iter()
        .map(|(name, size, style, flags, accessors)| {
            let length = name.iter().position(|&byte| byte == 0).unwrap_or(0);
            Loaded { entry: Entry { name: fonts::latin1(&name[..length]), size, style, flags, kind: fonts::AFF_MEMORY }, accessors }
        })
        .collect()
}

/// Every font the system knows: on disk and in memory with diskfont.library,
/// in memory without.
pub fn enumerate(libs: &Libs) -> Result<Vec<Entry>, String> {
    let Some(diskfont) = &libs.diskfont else {
        return Ok(memory_fonts(libs).into_iter().map(|loaded| loaded.entry).collect());
    };
    let mut buffer = vec![0u16; 4096];
    loop {
        match diskfont.AvailFonts(&mut buffer, t::AFF_MEMORY | t::AFF_DISK | t::AFF_SCALED | t::AFF_TYPE) {
            Ok(()) => return Ok(fonts::decode_avail_fonts(&buffer, buffer.as_ptr() as u32)),
            Err(amiga_sys::diskfont::AvailFontsError::TooSmall(more)) if buffer.len() < 1 << 20 => buffer.resize(buffer.len() + more.div_ceil(2) + 64, 0),
            Err(error) => return Err(error.to_string()),
        }
    }
}

/// Opens `name` (such as `topaz.font`) at `size`. With `designed` only a
/// size that exists is returned, the nearest one if need be; without it
/// diskfont.library scales a bitmap font or renders an outline. Without
/// diskfont.library only fonts in memory can be opened.
pub fn open_font<'l>(libs: &'l Libs, name: &str, size: u16, designed: bool) -> Option<TextFont<'l>> {
    let name = CString::new(fonts::to_latin1(name)).ok()?;
    if size == 0 || size > MAX_SIZE {
        return None;
    }
    let Some(diskfont) = &libs.diskfont else { return libs.gfx.OpenFont(&name, size, 0, 0) };
    let font = if designed {
        diskfont.OpenDiskFont(&name, size, 0, 0)?.into_raw()
    } else {
        if !amiga_sys::in_process() || name.to_bytes().split(|&byte| byte == b'/' || byte == b':').any(|part| part.len() > 30) {
            return None;
        }
        let mut attr = t::TextAttr { ta_Name: name.as_ptr().cast_mut().cast(), ta_YSize: size, ta_Style: 0, ta_Flags: 0 };
        // SAFETY: a plain TextAttr (no FSF_TAGGED) with a NUL-terminated name, valid
        // during the call, from a process. The name has no part over 30 characters,
        // the limit the reviewed method gives, and the height is 1 to MAX_SIZE,
        // far below the sizes at which the scaler was seen to fail.
        NonNull::new(unsafe { amiga_sys::diskfont::OpenDiskFont(diskfont.as_raw(), &mut attr) })?
    };
    // SAFETY: OpenDiskFont returned this font open for this caller, and nothing else closes it.
    Some(unsafe { TextFont::from_raw(&libs.gfx, font) })
}

/// Copies the fields and tables of an open font.
pub fn metrics(font: &TextFont<'_>) -> Metrics {
    // SAFETY: the guard keeps the font open. A TextFont's tf_CharLoc has two
    // words, and tf_CharSpace and tf_CharKern one word, for each character
    // from tf_LoChar to tf_HiChar and one more for the default glyph; a table
    // pointer that is NULL is not read.
    unsafe {
        let font = font.as_raw().as_ref();
        let glyphs = if font.tf_LoChar <= font.tf_HiChar { (font.tf_HiChar - font.tf_LoChar) as usize + 2 } else { 0 };
        let words = |table: t::APTR| (!table.is_null()).then(|| (0..glyphs).map(|index| table.cast::<i16>().add(index).read()).collect::<Vec<i16>>());
        let loc = font.tf_CharLoc.cast::<u16>();
        Metrics {
            y_size: font.tf_YSize,
            x_size: font.tf_XSize,
            baseline: font.tf_Baseline,
            bold_smear: font.tf_BoldSmear,
            style: font.tf_Style,
            flags: font.tf_Flags,
            accessors: font.tf_Accessors,
            lo_char: font.tf_LoChar,
            hi_char: font.tf_HiChar,
            modulo: font.tf_Modulo,
            char_loc: if loc.is_null() { Vec::new() } else { (0..glyphs).map(|index| (loc.add(index * 2).read(), loc.add(index * 2 + 1).read())).collect() },
            char_space: words(font.tf_CharSpace),
            char_kern: words(font.tf_CharKern),
        }
    }
}

/// The sizes a `.font` file lists: its kind (`FCH_ID`, `TFCH_ID` or
/// `OFCH_ID`) and the file, height, style and flags of each entry.
pub fn font_contents(libs: &Libs, file_name: &str) -> Option<(u16, Vec<(String, u16, u8, u8)>)> {
    let diskfont = libs.diskfont.as_ref()?;
    let name = CString::new(fonts::to_latin1(file_name)).ok()?;
    let directory = libs.dos.Lock(c"FONTS:", amiga_sys::dos::Access::Read).ok()?;
    let contents = diskfont.NewFontContents(&directory, &name)?;
    // SAFETY: NewFontContents returned a header followed by fch_NumEntries
    // entries of 260 bytes, FontContents or TFontContents, which have the
    // name first and the height, style and flags last; it is freed when
    // `contents` is dropped, after the copies are made.
    unsafe {
        let header = contents.as_raw();
        let first = header.as_ptr().add(1).cast::<t::FontContents>();
        let entries = (0..contents.len())
            .map(|index| {
                let entry = &*first.add(index);
                let length = entry.fc_FileName.iter().position(|&byte| byte == 0).unwrap_or(0);
                (fonts::latin1(&entry.fc_FileName[..length]), entry.fc_YSize, entry.fc_Style, entry.fc_Flags)
            })
            .collect();
        Some((header.as_ref().fch_FileID, entries))
    }
}

/// A bitmap of `depth` planes, not cleared.
// ponytail: InitBitMap on every system. V39's AllocBitMap returns a guard that
// borrows the temporary `V39` handle, so it cannot leave this function.
pub fn new_bitmap(libs: &Libs, width: u16, height: u16, depth: u8) -> Option<BitMap<'_>> {
    libs.gfx.InitBitMap(depth as i8, width, height)
}

/// Copies the top left `width` by `height` pixels of a bitmap out of chip
/// memory. `None` if the bitmap is smaller than that.
pub fn picture(libs: &Libs, bitmap: &BitMap<'_>, width: u16, height: u16, palette: Vec<[u8; 3]>) -> Option<Picture> {
    libs.gfx.WaitBlit();
    let interleaved = libs.gfx.v39().is_some_and(|v39| v39.GetBitMapAttr(bitmap, t::BMA_FLAGS) & t::BMF_INTERLEAVED != 0);
    let mut picture = Picture { width, height, planes: Vec::new(), palette };
    let row = picture.row_bytes();
    // SAFETY: the guard holds a standard planar bitmap, each of whose `Depth`
    // planes is `BytesPerRow` by `Rows` bytes (the planes of an interleaved
    // one alternate row by row); the rows read are checked to lie inside
    // that, and the blitter has finished writing them.
    unsafe {
        let raw = bitmap.as_raw().as_ref();
        if row > raw.BytesPerRow as usize || height > raw.Rows || raw.Depth > 8 {
            return None;
        }
        let stride = raw.BytesPerRow as usize * if interleaved { raw.Depth as usize } else { 1 };
        for &plane in &raw.Planes[..raw.Depth as usize] {
            if plane.is_null() {
                return None;
            }
            let mut bytes = Vec::with_capacity(row * height as usize);
            for y in 0..height as usize {
                bytes.extend_from_slice(std::slice::from_raw_parts(plane.add(y * stride), row));
            }
            picture.planes.push(bytes);
        }
    }
    Some(picture)
}

/// Enlarges the top left `width` by `height` pixels of `source` by a whole
/// `factor` into the top left of `target` (`BitMapScale`). False, with
/// nothing done, when a size is out of the vector's range or `target` is too
/// small.
pub fn scale(libs: &Libs, source: &BitMap<'_>, width: u16, height: u16, target: &BitMap<'_>, factor: u16) -> bool {
    let size = |bitmap: &BitMap<'_>| {
        // SAFETY: the guard keeps the bitmap valid; two fields are read.
        unsafe { (bitmap.as_raw().as_ref().BytesPerRow as u32 * 8, bitmap.as_raw().as_ref().Rows as u32) }
    };
    let (wide, tall) = (width as u32 * factor as u32, height as u32 * factor as u32);
    let fits = width >= 1 && height >= 1 && (1..=64).contains(&factor) && wide < 1008 && tall < 1008;
    if !fits || source.as_raw() == target.as_raw() || size(source).0 < width as u32 || size(source).1 < height as u32 || size(target).0 < wide || size(target).1 < tall {
        return false;
    }
    let mut args = t::BitScaleArgs {
        bsa_SrcX: 0, bsa_SrcY: 0, bsa_SrcWidth: width, bsa_SrcHeight: height, bsa_XSrcFactor: 1, bsa_YSrcFactor: 1,
        bsa_DestX: 0, bsa_DestY: 0, bsa_DestWidth: 0, bsa_DestHeight: 0, bsa_XDestFactor: factor, bsa_YDestFactor: factor,
        bsa_SrcBitMap: source.as_raw().as_ptr(), bsa_DestBitMap: target.as_raw().as_ptr(), bsa_Flags: 0,
        bsa_XDDA: 0, bsa_YDDA: 0, bsa_Reserved1: 0, bsa_Reserved2: 0,
    };
    // SAFETY: two different valid bitmaps; the source rectangle is inside the
    // source; the factors are 1 and 1 to 64; the scaled rectangle, whose size
    // ScalerDiv confirms, is inside the target and under 1008 pixels each way,
    // so `(DestX & 15) + DestWidth` stays below 1024; the flags are 0.
    unsafe {
        if libs.gfx.ScalerDiv(width, factor, 1) as u32 != wide || libs.gfx.ScalerDiv(height, factor, 1) as u32 != tall {
            return false;
        }
        libs.gfx.BitMapScale(&mut args);
    }
    libs.gfx.WaitBlit();
    true
}

/// The first `count` colours of a screen as red, green and blue bytes.
pub fn palette(libs: &Libs, screen: &Screen<'_>, count: usize) -> Vec<[u8; 3]> {
    // SAFETY: the guard keeps the screen, and so its ViewPort and the colour
    // map Intuition allocated for it, in existence; the map is only borrowed.
    let map = unsafe { NonNull::new(screen.view_port().as_ref().ColorMap).map(|map| amiga_sys::graphics::ColorMap::from_raw(&libs.gfx, map, false)) };
    let colour = |index: usize| {
        let rgb = map.as_ref().and_then(|map| libs.gfx.GetRGB4(map, index as i32)).unwrap_or(if index % 2 == 0 { 0xAAA } else { 0 });
        [(rgb >> 8 & 15) as u8 * 17, (rgb >> 4 & 15) as u8 * 17, (rgb & 15) as u8 * 17]
    };
    (0..count).map(colour).collect()
}

/// Runs `draw` with a window's RastPort, which clips to the window.
pub fn with_rast_port<R>(libs: &Libs, window: &amiga_sys::intuition::Window<'_>, draw: impl FnOnce(&RastPort<'_>) -> R) -> R {
    // SAFETY: an open window's RPort is an initialised RastPort with the
    // window's layer, its bitmap and an open font, all valid while the
    // window's guard is borrowed; this is the only guard for it, it lasts
    // for this call, and only this task draws into the window meanwhile.
    let port = unsafe { RastPort::from_raw(&libs.gfx, window.rast_port()) };
    draw(&port)
}

/// Links menu items as Intuition does when the user picks several in one
/// go: each one's `NextSelect` names the next, the last one's `MENUNULL`.
/// False, with nothing changed, if a number selects no item. For the
/// self-test, which has no user to pick two items.
pub fn chain_picks(libs: &Libs, menus: &mut amiga_sys::gadtools::Menus<'_>, picks: &[u16]) -> bool {
    let Some(items) = picks.iter().map(|&pick| libs.intuition.ItemAddress(menus, pick)).collect::<Option<Vec<_>>>() else { return false };
    for (index, item) in items.iter().enumerate() {
        // L1 gap: no method writes `NextSelect`; only Intuition does, for a real pick.
        // SAFETY: the item lives as long as its menus, which are borrowed
        // exclusively: no strip guard exists, so they are no window's strip
        // and Intuition does not read or write them now. `NextSelect` is a
        // word any menu number or MENUNULL may be in.
        unsafe { (*item.as_raw().as_ptr()).NextSelect = picks.get(index + 1).copied().unwrap_or(t::MENUNULL as u16) };
    }
    true
}

/// Sends a window the message Intuition sends when the user picks a menu
/// item (`IDCMP_MENUPICK` with the first item's menu number), runs `handle`,
/// which must take and reply everything at the window's port, and takes the
/// message back. For the self-test, which has no user to hold the mouse
/// button down. `None` if the window has no port or the message did not
/// come back; it and its reply port are then never freed.
pub fn with_menu_pick<R>(libs: &Libs, window: &amiga_sys::intuition::Window<'_>, code: u16, handle: impl FnOnce() -> R) -> Option<R> {
    let (port, reply) = (window.user_port()?, libs.exec.CreateMsgPort()?);
    // SAFETY: an ExtIntuiMessage is integers and pointers, for which all zeroes are valid.
    let mut message: Box<t::ExtIntuiMessage> = Box::new(unsafe { std::mem::zeroed() });
    let pick = &mut message.eim_IntuiMessage;
    pick.ExecMessage.mn_ReplyPort = reply.as_raw().as_ptr();
    pick.ExecMessage.mn_Length = size_of::<t::ExtIntuiMessage>() as u16;
    (pick.Class, pick.Code, pick.IDCMPWindow) = (t::IDCMP_MENUPICK, code, window.as_raw().as_ptr());
    let message = Box::into_raw(message);
    // L1 gap: only a user makes a MENUPICK; no method sends a window an event.
    // SAFETY: the port is that of the open window, whose owner takes every
    // message as an IntuiMessage and replies it. The message is a whole
    // ExtIntuiMessage in memory that stays allocated and untouched until it
    // has come back to the reply port, which lives until then too.
    unsafe { libs.exec.PutMsg(port, message.cast::<t::Message>()) };
    let result = handle();
    if libs.exec.GetMsg(&reply).is_none() {
        std::mem::forget(reply);
        return None;
    }
    // SAFETY: the message came back, so it is this function's again; it is the box made above.
    drop(unsafe { Box::from_raw(message) });
    Some(result)
}

/// What an outline font engine made of one character at one size.
pub struct EngineGlyph {
    /// Bytes in a row of `bits`.
    pub modulo: u16,
    /// The part of the bitmap that has ink.
    pub black: (u16, u16, u16, u16),
    /// The glyph's advance as a 16.16 fraction of the em.
    pub advance: i32,
    pub bits: Vec<u8>,
}

/// Asks the engine named in a family's `.otag` file for a glyph: `code` at
/// `points` high, at 72 dots an inch, so a point is a pixel.
pub fn engine_glyph(family: &str, code: u8, points: u16) -> Result<EngineGlyph, String> {
    let path = format!("FONTS:{family}.otag");
    let bytes = std::fs::read(&path).map_err(|error| format!("cannot read {path}: {error}"))?;
    let tags = fonts::parse_otag(&bytes)?;
    let engine_name = fonts::otag_engine(&tags).ok_or("the .otag file names no engine")?;
    // ponytail: the one engine AmigaOS ships; another is the same vectors under
    // a different library name, opened with exec's OpenLibrary and Bullet::from_raw.
    if engine_name != "bullet" {
        return Err(format!("font engine {engine_name}.library is not supported"));
    }
    if points == 0 || points > MAX_SIZE {
        return Err(format!("point size {points} is out of range"));
    }
    let bullet = Bullet::open(37).map_err(|error| error.to_string())?;
    let engine = bullet.OpenEngine().ok_or("bullet.library cannot make a glyph engine")?;
    // The tag list must sit where its indirect tags say it does.
    let mut list = vec![0u32; bytes.len().div_ceil(4)];
    let relocated = fonts::relocate_otag(&bytes, list.as_ptr() as u32);
    list.copy_from_slice(&relocated);
    let path = CString::new(path).map_err(|_| "font name contains a NUL")?;
    let check = |error: u32, what: &str| if error == 0 { Ok(()) } else { Err(format!("bullet.library: {what} failed with OTERR {error}")) };
    // SAFETY: the engine is open and used by this task alone. The tag lists
    // hold OT_ tags valid for setting: the path, NUL-terminated, and the
    // relocated contents of the .otag file at that path, both alive past
    // every later call; then numbers. `parse_otag` has checked that the list
    // ends and that its indirect data lies inside the file.
    unsafe {
        check(bullet.SetInfoA(engine.as_raw(), &Tags::new().tag(t::OT_OTagPath, path.as_c_str()).tag(t::OT_OTagList, list.as_ptr())), "selecting the typeface")?;
        let size = Tags::new().tag(t::OT_DeviceDPI, 72u32 << 16 | 72).tag(t::OT_PointHeight, (points as u32) << 16).tag(t::OT_GlyphCode, code as u32);
        check(bullet.SetInfoA(engine.as_raw(), &size), "setting the size")?;
    }
    let mut map = 0u32;
    // SAFETY: OT_GlyphMap is valid for inquiry and its destination is a ULONG.
    check(unsafe { bullet.ObtainInfoA(engine.as_raw(), &Tags::new().tag(t::OT_GlyphMap, &mut map)) }, "making the glyph")?;
    let glyph = map as *const t::GlyphMap;
    // SAFETY: a successful ObtainInfoA stored a pointer to a GlyphMap that is
    // the engine's until released; its bitmap is glm_BMModulo by glm_BMRows
    // bytes. It is copied, then given back once and not used again.
    unsafe {
        let copy = glyph.as_ref().filter(|glyph| !glyph.glm_BitMap.is_null() && (glyph.glm_BMModulo as usize * glyph.glm_BMRows as usize) < 1 << 20).map(|glyph| EngineGlyph {
            modulo: glyph.glm_BMModulo,
            black: (glyph.glm_BlackLeft, glyph.glm_BlackTop, glyph.glm_BlackWidth, glyph.glm_BlackHeight),
            advance: glyph.glm_Width,
            bits: std::slice::from_raw_parts(glyph.glm_BitMap, glyph.glm_BMModulo as usize * glyph.glm_BMRows as usize).to_vec(),
        });
        bullet.ReleaseInfoA(engine.as_raw(), &Tags::new().tag(t::OT_GlyphMap, map));
        copy.ok_or_else(|| "bullet.library returned no glyph bitmap".to_string())
    }
}

/// An icon on the Workbench backdrop that stands for the hidden window.
pub struct AppIcon<'l> {
    libs: &'l Libs,
    icon: NonNull<t::AppIcon>,
    port: amiga_sys::exec::MsgPort<'l>,
    _image: amiga_sys::icon::DiskObject<'l>,
    _title: CString,
}

impl<'l> AppIcon<'l> {
    /// Puts the icon up. Fails when Workbench is not running.
    pub fn add(libs: &'l Libs, title: &str) -> Result<Self, String> {
        let (Some(workbench), Some(icon)) = (&libs.workbench, &libs.icon) else { return Err("workbench.library and icon.library are needed to iconify".into()) };
        let image = icon.GetDiskObject(c"PROGDIR:fontbook").or_else(|| icon.GetDefDiskObject(amiga_sys::icon::IconType::Tool)).ok_or("no icon to show")?;
        let port = libs.exec.CreateMsgPort().ok_or("no memory for a message port")?;
        let title = CString::new(fonts::to_latin1(title)).map_err(|_| "title contains a NUL")?;
        // SAFETY: the icon is this program's own copy from icon.library, with
        // its images in chip memory; the fields the Autodoc wants cleared are
        // cleared. Title, icon and port live in the result until `drop` has
        // removed the AppIcon and replied every message. The lock is zero and
        // there are no tags, as every version accepts.
        let added = unsafe {
            let object = image.as_raw().as_ptr();
            (*object).do_Type = 0;
            (*object).do_CurrentX = t::NO_ICON_POSITION as i32;
            (*object).do_CurrentY = t::NO_ICON_POSITION as i32;
            workbench.AddAppIconA(0, 0, title.as_c_str(), port.as_raw(), t::BPTR::NULL, object, None)
        };
        let icon = added.ok_or("Workbench is not running, so there is nowhere to put the icon")?;
        Ok(Self { libs, icon, port, _image: image, _title: title })
    }

    pub fn signal_mask(&self) -> u32 {
        self.port.signal_mask()
    }

    /// True if the icon was double-clicked, or something dropped on it,
    /// since the last call.
    pub fn activated(&self) -> bool {
        let mut any = false;
        while let Some(message) = self.libs.exec.GetMsg(&self.port) {
            // SAFETY: the message came from this port and is replied once, untouched.
            unsafe { self.libs.exec.ReplyMsg(message) };
            any = true;
        }
        any
    }
}

impl Drop for AppIcon<'_> {
    fn drop(&mut self) {
        if let Some(workbench) = &self.libs.workbench {
            // SAFETY: AddAppIconA returned this AppIcon and it is removed once.
            unsafe { workbench.RemoveAppIcon(self.icon) };
        }
        // Messages sent before the removal are replied before the port goes.
        self.activated();
    }
}
