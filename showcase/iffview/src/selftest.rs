//! `--selftest`: the program's own code paths, run without a user. Pictures
//! are made in memory, written and read back through iffparse.library, shown
//! on real screens and read back from the display, scrolled by synthetic
//! events, loaded again through datatypes.library, and damaged on purpose.

use crate::display::{self, Ended, Event, Shown};
use crate::ilbm::{self, BMHD, BODY, CMAP, EXTRA_HALFBRITE, HAM, Header, ILBM, Masking, Picture, Report};
use crate::sys::Sys;
use crate::{datatype, iff};
use amiga_sys::Iffparse;
use amiga_sys::dos::OpenMode;
use amiga_sys::types as t;
use std::ffi::CStr;
use std::process::ExitCode;

const SAVED: &CStr = c"RAM:iffview-selftest.iff";
const GRABBED: &CStr = c"RAM:iffview-selftest-grab.iff";
const DAMAGED: &CStr = c"RAM:iffview-selftest-bad.iff";

type Step<T = ()> = Result<T, String>;

macro_rules! ensure {
    ($condition:expr, $($why:tt)+) => {
        if !$condition {
            return Err(format!($($why)+));
        }
    };
}

struct Case {
    name: &'static str,
    width: u16,
    height: u16,
    planes: u8,
    camg: Option<u32>,
}

const CASES: [Case; 7] = [
    Case { name: "1 plane 37x21", width: 37, height: 21, planes: 1, camg: None },
    Case { name: "4 planes 320x200", width: 320, height: 200, planes: 4, camg: Some(0) },
    Case { name: "5 planes 123x67", width: 123, height: 67, planes: 5, camg: None },
    Case { name: "half-brite 64x40", width: 64, height: 40, planes: 6, camg: Some(EXTRA_HALFBRITE) },
    Case { name: "hold-and-modify 81x50", width: 81, height: 50, planes: 6, camg: Some(HAM) },
    Case { name: "2 planes 400x300", width: 400, height: 300, planes: 2, camg: Some(0) },
    Case { name: "8 planes 61x33", width: 61, height: 33, planes: 8, camg: None },
];

struct Test<'a> {
    sys: Sys<'a>,
    steps: usize,
    skipped: usize,
}

impl Test<'_> {
    fn ok(&mut self, what: &str, detail: impl std::fmt::Display) {
        self.steps += 1;
        println!("ok   {what}: {detail}");
    }

    fn skip(&mut self, what: &str, why: &str) {
        self.skipped += 1;
        println!("skip {what}: {why}");
    }
}

pub fn run(sys: Sys<'_>) -> ExitCode {
    let mut test = Test { sys, steps: 0, skipped: 0 };
    let result = all(&mut test);
    for name in [SAVED, GRABBED, DAMAGED] {
        // The files are gone already unless a step failed half way.
        let _ = sys.dos.DeleteFile(name);
    }
    match result {
        Ok(()) => {
            println!("PASS selftest ({} steps, {} skipped)", test.steps, test.skipped);
            ExitCode::SUCCESS
        }
        Err(why) => {
            println!("FAIL selftest: {why}");
            ExitCode::from(20)
        }
    }
}

fn all(test: &mut Test<'_>) -> Step {
    let sys = test.sys;
    println!(
        "iffview selftest: graphics {}, intuition {}, iffparse {}, asl {}, datatypes {}",
        sys.gfx.version(),
        sys.intuition.version(),
        sys.iffparse.map_or("none".to_string(), |library| library.version().to_string()),
        sys.asl.map_or("none".to_string(), |library| library.version().to_string()),
        sys.datatypes.map_or("none".to_string(), |library| library.version().to_string()),
    );
    for case in &CASES {
        ensure!(!sys.interrupted(), "interrupted");
        let picture = ilbm::test_picture(case.width, case.height, case.planes, case.camg).map_err(|error| format!("{}: {error}", case.name))?;
        one_case(test, case, &picture).map_err(|why| format!("{}: {why}", case.name))?;
    }
    match sys.iffparse {
        Some(iffparse) => damaged_files(test, iffparse)?,
        None => test.skip("damaged files", "no iffparse.library"),
    }
    match datatype::requester_available(&sys) {
        Some(available) => {
            ensure!(available, "asl: no file requester");
            test.ok("asl", "file requester allocated and freed (showing it needs a user)");
        }
        None => test.skip("asl", "no asl.library"),
    }
    ensure!(crate::same_name(&sys, c"RAM:Picture.IFF", c"ram:picture.iff") && !crate::same_name(&sys, c"RAM:a.iff", c"RAM:b.iff"), "utility: Stricmp compares names wrongly");
    test.ok("utility", "file names compare without case");
    Ok(())
}

fn one_case(test: &mut Test<'_>, case: &Case, picture: &Picture) -> Step {
    let sys = test.sys;
    if let Some(iffparse) = sys.iffparse {
        let body = iff::save(&sys, iffparse, SAVED, picture).map_err(|error| format!("save: {error}"))?;
        let loaded = iff::load(&sys, iffparse, SAVED).map_err(|error| format!("reload: {error}"))?;
        ensure!(loaded.picture == *picture, "the reloaded picture differs from the one saved");
        ensure!(loaded.body_size == body && loaded.header == picture.header, "the reloaded header or body size differs");
        let unpacked = case.height as usize * case.planes as usize * picture.header.row_bytes();
        test.ok(case.name, format_args!("saved and reloaded bit for bit, body {body} of {unpacked} bytes, file {} bytes", loaded.file_size));
        if case.planes == 5 {
            let name = SAVED.to_string_lossy();
            println!("{}", Report { name: &name, kind: "IFF ILBM", file_size: Some(loaded.file_size), header: loaded.header, picture: &loaded.picture, body_size: Some(loaded.body_size) });
        }
    } else {
        test.skip(case.name, "no iffparse.library: not saved and reloaded");
    }

    match display::show(sys, picture, |shown| displayed(test, case, picture, shown)) {
        Ok(checked) => checked?,
        // The original and enhanced chip sets show six planes at most.
        Err(error @ display::Error::TooDeep { .. }) if case.planes > 6 => test.ok(case.name, format_args!("refused: {error}")),
        Err(error) => return Err(format!("show: {error}")),
    }

    if case.planes == 5 || case.planes == 4 {
        match (sys.datatypes, sys.iffparse) {
            (Some(_), Some(_)) => {
                let loaded = datatype::load(&sys, SAVED).map_err(|error| format!("datatypes: {error}"))?;
                ensure!(loaded.picture.same_pixels(picture), "datatypes.library decoded different pixels");
                ensure!(loaded.picture.palette == picture.palette, "datatypes.library gave different colours");
                test.ok(case.name, format_args!("datatypes.library ({}) decoded the same pixels and {} colours, mode {}", loaded.kind, loaded.picture.palette.len(), loaded.picture.camg.map_or("none".to_string(), |mode| format!("{mode:#x}"))));
            }
            _ => test.skip(case.name, "no datatypes.library 39 or no iffparse.library: data type not tried"),
        }
    }
    if sys.iffparse.is_some() {
        sys.dos.DeleteFile(SAVED).map_err(|error| format!("delete: {error}"))?;
    }
    Ok(())
}

/// The checks made while a picture is on its screen.
fn displayed(test: &mut Test<'_>, case: &Case, picture: &Picture, shown: &mut Shown<'_>) -> Step {
    let sys = test.sys;
    let (wide, tall) = (case.width as i32, case.height as i32);
    let screen = shown.screen_size();

    // The colours the screen shows are the picture's, to the four bits every chip set has.
    ensure!(shown.colours == picture.registers(), "{} colour registers loaded, the picture uses {}", shown.colours, picture.registers());
    let palette = shown.palette(shown.colours);
    let same_colours = palette.len() == shown.colours && palette.iter().zip(&picture.palette).all(|(shown, wanted)| shown.map(|part| part >> 4) == wanted.map(|part| part >> 4));
    ensure!(same_colours, "the screen's colours differ from the picture's: {:?}", &palette[..palette.len().min(4)]);

    // The pixels the display has are the picture's: all of a small picture, a grid of a large one.
    let all = wide * tall <= 10_000;
    let mut read = 0;
    for y in (0..tall).filter(|y| all || y % 5 == 0 || *y == tall - 1) {
        for x in (0..wide).filter(|x| all || x % 7 == 0 || *x == wide - 1) {
            if let Some((sx, sy)) = shown.layout.on_screen(x, y) {
                let (pen, wanted) = (shown.pixel(sx, sy), picture.pixel(x as usize, y as usize) as u32);
                ensure!(pen == Some(wanted), "ReadPixel at ({sx}, {sy}) is {pen:?}, the picture has {wanted} at ({x}, {y})");
                read += 1;
            }
        }
    }
    if shown.layout.on_screen(0, 0) != Some((0, 0)) {
        ensure!(shown.pixel(0, 0) == Some(0), "the screen is not clear beside the picture");
    }
    sys.dos.Delay(25);
    test.ok(case.name, format_args!("shown on {} (from {}), {}x{} screen, {} colours, {read} pixels read back", shown.mode.name, shown.mode.source, screen.0, screen.1, shown.colours));

    // What `--save` writes: the screen's own bitmap and colours.
    let grabbed = shown.grab().map_err(|error| format!("grab: {error}"))?;
    let rect = shown.layout.visible();
    if rect.size == (wide, tall) {
        ensure!(grabbed.same_pixels(picture), "the screen's bitmap differs from the picture");
    } else {
        let same = (0..rect.size.1).step_by(3).all(|y| (0..rect.size.0).step_by(3).all(|x| grabbed.pixel(x as usize, y as usize) == picture.pixel((x + rect.source.0) as usize, (y + rect.source.1) as usize)));
        ensure!(same, "the visible part of the screen's bitmap differs from the picture");
    }
    ensure!(grabbed.camg == Some(shown.mode.id) && grabbed.palette == palette, "the grabbed picture has the wrong mode or colours");
    if let Some(iffparse) = sys.iffparse {
        iff::save(&sys, iffparse, GRABBED, &grabbed).map_err(|error| format!("save of the screen: {error}"))?;
        let loaded = iff::load(&sys, iffparse, GRABBED).map_err(|error| format!("reload of the screen: {error}"))?;
        ensure!(loaded.picture == grabbed, "the saved screen reloads differently");
        sys.dos.DeleteFile(GRABBED).map_err(|error| format!("delete: {error}"))?;
        test.ok(case.name, format_args!("screen bitmap {}x{} grabbed, saved and reloaded bit for bit", grabbed.header.width, grabbed.header.height));
    } else {
        test.ok(case.name, format_args!("screen bitmap {}x{} grabbed, equal to the picture", grabbed.header.width, grabbed.header.height));
    }

    // Input: the messages Intuition would send, through the same translation and handler.
    let key = |code: u32, qualifier: u32| display::translate(t::IDCMP_RAWKEY, code as u16, qualifier as u16, screen);
    ensure!(key(t::CURSORDOWN | t::IECODE_UP_PREFIX, 0) == Event::Ignore, "a key release is not ignored");
    ensure!(!shown.handle(Event::Ignore), "an ignored event quits");
    let limit = shown.layout.limit();
    if limit != (0, 0) {
        let corner = |shown: &Shown<'_>| shown.pixel(0, 0) == Some(picture.pixel(shown.layout.origin.0 as usize, shown.layout.origin.1 as usize) as u32);
        ensure!(!shown.handle(key(t::CURSORDOWN, 0)) && shown.layout.origin == (0, limit.1.min(16)) && corner(shown), "cursor down does not scroll");
        ensure!(!shown.handle(key(t::CURSORRIGHT, t::IEQUALIFIER_LSHIFT)) && shown.layout.origin.0 == limit.0 && corner(shown), "shift cursor right does not scroll to the edge");
        ensure!(!shown.handle(key(t::CURSORDOWN, t::IEQUALIFIER_RSHIFT)) && shown.layout.origin == limit && corner(shown), "shift cursor down does not scroll to the end");
        let last = shown.layout.on_screen(wide - 1, tall - 1);
        ensure!(last.is_some_and(|(x, y)| shown.pixel(x, y) == Some(picture.pixel(wide as usize - 1, tall as usize - 1) as u32)), "the last pixel is not shown after scrolling to the end");
        ensure!(!shown.handle(key(t::CURSORLEFT, 0)) && shown.layout.origin.0 == (limit.0 - 16).max(0) && corner(shown), "cursor left does not scroll");
        ensure!(!shown.handle(key(t::CURSORUP, t::IEQUALIFIER_LSHIFT)) && shown.layout.origin.1 == 0 && corner(shown), "shift cursor up does not scroll to the top");
        sys.dos.Delay(10);
        test.ok(case.name, format_args!("scrolled with cursor key events to ({}, {}) and back; the display followed", limit.0, limit.1));
    } else {
        ensure!(!shown.handle(key(t::CURSORDOWN, 0)) && shown.layout.origin == (0, 0), "a picture that fits its screen scrolls");
    }
    for (class, code) in [(t::IDCMP_VANILLAKEY, 27), (t::IDCMP_VANILLAKEY, b'q' as u32), (t::IDCMP_MOUSEBUTTONS, t::SELECTDOWN), (t::IDCMP_CLOSEWINDOW, 0)] {
        let event = display::translate(class, code as u16, 0, screen);
        ensure!(event == Event::Quit && shown.handle(event), "event {class:#x}/{code} does not quit");
    }
    ensure!(display::translate(t::IDCMP_MOUSEBUTTONS, t::SELECTUP as u16, 0, screen) == Event::Ignore, "a button release quits");
    // The real loop: Ctrl-C, raised for this task itself, ends it.
    sys.exec.SetSignal(t::SIGBREAKF_CTRL_C, t::SIGBREAKF_CTRL_C);
    ensure!(shown.run() == Ended::Break, "the event loop does not end on Ctrl-C");
    sys.exec.SetSignal(0, t::SIGBREAKF_CTRL_C);
    Ok(())
}

fn write_file(sys: &Sys<'_>, name: &CStr, bytes: &[u8]) -> Step {
    let file = sys.dos.Open(name, OpenMode::New).map_err(|error| format!("cannot create {name:?}: {error}"))?;
    let written = sys.dos.Write(&file, bytes).map_err(|error| format!("cannot write {name:?}: {error}"))?;
    ensure!(written == bytes.len(), "{name:?} took {written} of {} bytes", bytes.len());
    sys.dos.Close(file).map_err(|error| format!("cannot close {name:?}: {error}"))
}

/// Files built byte by byte, independently of iffparse.library's writer:
/// sound ones that must load, and broken ones that must be refused with the
/// right reason.
fn damaged_files(test: &mut Test<'_>, iffparse: &Iffparse) -> Step {
    let sys = test.sys;
    let picture = ilbm::test_picture(53, 19, 3, None).map_err(|error| error.to_string())?;
    let header = picture.header.to_bytes();
    let cmap = ilbm::cmap_from_palette(&picture.palette);
    let body = picture.encode_body().map_err(|error| error.to_string())?;
    let load = |bytes: &[u8]| {
        write_file(&sys, DAMAGED, bytes)?;
        Ok::<_, String>(iff::load(&sys, iffparse, DAMAGED).map(|loaded| loaded.picture))
    };

    let whole = ilbm::form(ILBM, &[(BMHD, &header), (CMAP, &cmap), (BODY, &body)]);
    ensure!(load(&whole)?.as_ref() == Ok(&picture), "a hand-built ILBM does not load as the picture it holds");
    test.ok("hand-built file", format_args!("{} bytes load as the picture they hold", whole.len()));

    // Not compressed, with a mask plane after the planes of every row.
    let masked = Header { masking: Masking::HasMask, compressed: false, ..picture.header };
    let mut rows = Vec::new();
    for y in 0..picture.header.height as usize {
        for plane in 0..picture.header.planes as usize {
            rows.extend_from_slice(picture.row(y, plane));
        }
        rows.extend_from_slice(&vec![0xA5; picture.header.row_bytes()]);
    }
    let loaded = load(&ilbm::form(ILBM, &[(BMHD, &masked.to_bytes()), (CMAP, &cmap), (BODY, &rows)]))?.map_err(|error| format!("masked file: {error}"))?;
    ensure!(loaded.same_pixels(&picture) && loaded.header.masking == Masking::None, "a mask plane is not skipped");
    test.ok("masked file", "uncompressed body with a mask plane loads without the mask");

    let refused = |test: &mut Test<'_>, what: &str, bytes: &[u8], expected: &dyn Fn(&iff::Error) -> bool| {
        match load(bytes)? {
            Ok(_) => Err(format!("{what}: loaded as a picture")),
            Err(error) if expected(&error) => {
                test.ok(what, format_args!("refused: {error}"));
                Ok(())
            }
            Err(error) => Err(format!("{what}: refused for the wrong reason: {error} ({error:?})")),
        }
    };
    let picture_error = |wanted: ilbm::Error| move |error: &iff::Error| *error == iff::Error::Picture(wanted.clone());
    // Cut inside the BODY: iffparse reads what is there, and the rows run out.
    refused(test, "truncated file", &whole[..whole.len() - body.len() / 2], &|error| matches!(error, iff::Error::Picture(ilbm::Error::BodyTruncated { .. }) | iff::Error::Iff(_)))?;
    // Cut inside the colour map, before any BODY.
    refused(test, "file cut before its BODY", &whole[..12 + 8 + header.len() + 8 + 5], &|error| matches!(error, iff::Error::Iff(_) | iff::Error::Picture(ilbm::Error::NoBody)))?;
    let mut bad = header;
    bad[8] = 0;
    refused(test, "BMHD with no planes", &ilbm::form(ILBM, &[(BMHD, &bad), (BODY, &body)]), &picture_error(ilbm::Error::Planes(0)))?;
    bad[8] = 24;
    refused(test, "BMHD with 24 planes", &ilbm::form(ILBM, &[(BMHD, &bad), (BODY, &body)]), &picture_error(ilbm::Error::Planes(24)))?;
    bad = header;
    bad[10] = 7;
    refused(test, "BMHD with unknown compression", &ilbm::form(ILBM, &[(BMHD, &bad), (BODY, &body)]), &picture_error(ilbm::Error::Compression(7)))?;
    refused(test, "short BMHD", &ilbm::form(ILBM, &[(BMHD, &header[..10]), (BODY, &body)]), &picture_error(ilbm::Error::ShortHeader(10)))?;
    refused(test, "missing BMHD", &ilbm::form(ILBM, &[(CMAP, &cmap), (BODY, &body)]), &picture_error(ilbm::Error::NoHeader))?;
    refused(test, "missing BODY", &ilbm::form(ILBM, &[(BMHD, &header), (CMAP, &cmap)]), &picture_error(ilbm::Error::NoBody))?;
    refused(test, "IFF sound file", &ilbm::form(ilbm::id(b"8SVX"), &[(ilbm::id(b"VHDR"), &[0; 20]), (BODY, &[0; 64])]), &|error| *error == iff::Error::NotIlbm)?;
    let text = b"This is a text file, not a picture.\nIt has two lines.\n";
    refused(test, "text file", text, &|error| *error == iff::Error::NotIlbm)?;
    refused(test, "empty file", &[], &|error| matches!(error, iff::Error::NotIlbm | iff::Error::Iff(_)))?;

    // The fallback for what is not an ILBM must refuse what is not a picture.
    if sys.datatypes.is_some() {
        write_file(&sys, DAMAGED, text)?;
        match datatype::load(&sys, DAMAGED) {
            Err(error @ datatype::Error::NotPicture(_)) => test.ok("text file", format_args!("datatypes.library: {error}")),
            Err(error) => return Err(format!("text file through datatypes.library: wrong reason: {error}")),
            Ok(_) => return Err("text file through datatypes.library: loaded as a picture".to_string()),
        }
    } else {
        test.skip("text file", "no datatypes.library 39: fallback not tried");
    }
    sys.dos.DeleteFile(DAMAGED).map_err(|error| format!("delete: {error}"))?;
    match iff::load(&sys, iffparse, DAMAGED) {
        Err(error @ iff::Error::Dos(..)) => test.ok("missing file", format_args!("refused: {error}")),
        Err(error) => return Err(format!("missing file: wrong reason: {error}")),
        Ok(_) => return Err("missing file: loaded as a picture".to_string()),
    }
    Ok(())
}
