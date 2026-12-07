//! `--selftest`: runs every part of the program on the machine it is on,
//! one line a step, and ends with `PASS selftest` or `FAIL selftest: why`.

use crate::fonts::{self, AFF_DISK, Family};
use crate::gui::{self, Gui, Unavailable};
use crate::ilbm::Picture;
use crate::render::{self, Look, MARGIN, Tab, View};
use crate::sys::{self, Libs};
use std::ffi::CString;

const PICTURE: &str = "RAM:fontbook-selftest.iff";
const LIST: &str = "RAM:fontbook-selftest.txt";

fn step(name: &str, detail: impl std::fmt::Display) {
    println!("ok   {name}: {detail}");
}

fn skip(name: &str, why: impl std::fmt::Display) {
    println!("skip {name}: {why}");
}

fn check(condition: bool, fault: impl FnOnce() -> String) -> Result<(), String> {
    if condition { Ok(()) } else { Err(fault()) }
}

pub fn run(libs: &Libs) -> Result<(), String> {
    let result = steps(libs);
    let _ = std::fs::remove_file(PICTURE);
    let _ = std::fs::remove_file(LIST);
    match &result {
        Ok(()) => println!("PASS selftest"),
        Err(fault) => println!("FAIL selftest: {fault}"),
    }
    result.map_err(|_| "the self-test failed".into())
}

/// Who has each font in memory open: the key is name, size and style.
fn accessors(libs: &Libs) -> Vec<((String, u16, u8), u16)> {
    sys::memory_fonts(libs).into_iter().map(|loaded| ((loaded.entry.name, loaded.entry.size, loaded.entry.style), loaded.accessors)).collect()
}

fn steps(libs: &Libs) -> Result<(), String> {
    // Asking for the default public screen opens the Workbench screen if it is
    // not open, and it stays open: that is done before anything is counted.
    let look = Look::of_default_screen(libs);
    let memory_before = libs.free_memory_flushed();
    let accessors_before = accessors(libs);

    let entries = sys::enumerate(libs)?;
    let families = fonts::families(&entries);
    for size in [8, 9] {
        check(entries.iter().any(|entry| entry.name == "topaz.font" && entry.size == size), || format!("topaz {size} of the ROM is not in the list"))?;
    }
    let on_disk = entries.iter().filter(|entry| entry.kind & AFF_DISK != 0).count();
    match &libs.diskfont {
        Some(_) => check(on_disk > 0, || "diskfont.library found no fonts in FONTS:".into())?,
        None => skip("disk fonts", "there is no diskfont.library, so only the fonts in memory are listed"),
    }
    step("enumerate", format!("{} fonts in {} families, {on_disk} on disk, topaz 8 and 9 present", entries.len(), families.len()));

    let (mut opened, mut defective) = (0, 0);
    for family in &families {
        check(!libs.interrupted(), || "interrupted by Ctrl-C".into())?;
        let view = View::new(Some(family.clone()));
        let font = view.open(libs, view.size).ok_or_else(|| format!("cannot open {} at size {}", family.file_name(), view.size))?;
        // A font from disk can be wrong in itself, and what its tables say past
        // their end changes from run to run: that is reported, not failed.
        if let Err(fault) = sys::metrics(&font).validate() {
            check(family.kind & AFF_DISK != 0, || format!("{} {} in memory: {fault}", family.file_name(), view.size))?;
            println!("note {} {} is a defective font file: {fault}", family.file_name(), view.size);
            defective += 1;
        }
        opened += 1;
    }
    step("metrics", format!("opened {opened} families at one size each and checked their metric tables; {defective} defective font files"));

    let topaz = families.iter().find(|family| family.name == "topaz").ok_or("topaz has no family")?;
    let disk_family = families.iter().find(|family| family.kind & AFF_DISK != 0 && !family.is_outline());
    let outline = families.iter().find(|family| family.is_outline());
    for (family, tab) in [(Some(topaz), Tab::Specimen), (disk_family, Tab::Specimen), (outline, Tab::Specimen), (Some(topaz), Tab::CharMap), (outline.or(Some(topaz)), Tab::Details)] {
        let Some(family) = family else { continue };
        let view = View { tab, ..View::new(Some(family.clone())) };
        let page = render::page(libs, &view, 400, 150, &look)?;
        let picture = sys::picture(libs, &page.bitmap, page.width, page.height, look.palette.clone()).ok_or("cannot read a page back from its bitmap")?;
        let ink = picture.count_not(look.pens.background);
        check(ink > 0, || format!("the {tab:?} page of {} is blank", family.name))?;
        check(margin_is_clear(&picture, look.pens.background), || format!("the {tab:?} page of {} is drawn outside its bounds", family.name))?;
        step("render", format!("{tab:?} page of {} {}: {ink} pixels drawn, margin untouched", family.name, view.size));
    }
    if let Some(family) = outline {
        let glyph = sys::engine_glyph(&family.name, b'A', 24)?;
        check(glyph.black.2 > 0 && glyph.black.3 > 0 && glyph.bits.iter().any(|&byte| byte != 0), || "the outline engine made an empty glyph".into())?;
        step("bullet", format!("{} 'A' at 24 points is {} x {} pixels from the engine", family.name, glyph.black.2, glyph.black.3));
    } else {
        skip("bullet", "no outline font is installed");
    }

    match gui::with_gui(libs, &families, |gui| window(libs, gui, &families)) {
        Ok(result) => result?,
        Err(Unavailable::Classes(error)) => {
            skip("window", format!("the ReAction classes of AmigaOS 3.2 are not here ({error})"));
            export_without_window(libs, topaz, &look)?;
        }
        Err(Unavailable::Failed(fault)) => return Err(fault),
    }

    render::write_catalogue(libs, &families, Some(LIST))?;
    let listed = std::fs::read(LIST).map_err(|error| format!("cannot read {LIST} back: {error}"))?;
    check(listed == fonts::to_latin1(&fonts::catalogue(&families)), || "the list read back differs from the list written".into())?;
    step("print list", format!("{} bytes written through dos.library and read back", listed.len()));
    let _ = std::fs::remove_file(PICTURE);
    let _ = std::fs::remove_file(LIST);

    // The flush expunges the class libraries, which keep fonts open while they are in memory.
    let memory_after = libs.free_memory_flushed();
    for (font, count) in accessors(libs) {
        let before = accessors_before.iter().find(|(key, _)| *key == font).map_or(0, |(_, count)| *count);
        check(count == before, || format!("{} {} is open {count} times, {before} before the test", font.0, font.1))?;
    }
    step("accessors", "every font in memory has the accessor count it started with");
    // std's heap takes memory from Exec 32K at a time and this test's own lists
    // are still alive, so the whole run is not expected to give back every
    // byte. A leak shows as memory that goes down each time the same work is repeated.
    let mut free = [0; 4];
    for free in &mut free {
        cycle(libs, &families, &look)?;
        *free = libs.free_memory_flushed();
    }
    check(free[3] >= free[1], || format!("memory leaks: {free:?} bytes free after each of four identical rounds"))?;
    step("memory", format!("{memory_before} bytes free at the start, {memory_after} at the end; {} after each repeated round of pages and window", free[3]));
    Ok(())
}

/// One round of everything that allocates from the system: the pages, the
/// outline engine and the window with its gadgets.
fn cycle(libs: &Libs, families: &[Family], look: &Look) -> Result<(), String> {
    for (tab, family) in [(Tab::Specimen, families.first()), (Tab::CharMap, families.last()), (Tab::Details, families.iter().find(|family| family.is_outline()))] {
        render::page(libs, &View { tab, ..View::new(family.cloned()) }, 320, 120, look)?;
    }
    match gui::with_gui(libs, families, |gui| {
        gui.open()?;
        (0..3).rev().for_each(|tab| gui.drive(gui::GID_TABS, tab));
        gui.drive(gui::GID_LIST, 1);
        Ok(())
    }) {
        Ok(result) => result,
        Err(Unavailable::Classes(_)) => Ok(()),
        Err(Unavailable::Failed(fault)) => Err(fault),
    }
}

fn margin_is_clear(picture: &Picture, background: u8) -> bool {
    let margin = MARGIN as u16;
    (0..picture.height).all(|y| (0..picture.width).filter(|&x| x < margin || y < margin || x >= picture.width - margin || y >= picture.height - margin).all(|x| picture.pixel(x, y) == Some(background)))
}

fn check_picture(libs: &Libs, expected: (u16, u16), depth: u8) -> Result<(), String> {
    let iffparse = libs.iffparse.as_ref().ok_or("iffparse.library is not open")?;
    let header = crate::ilbm::read_header(&libs.dos, iffparse, &CString::new(PICTURE).unwrap_or_default())?;
    check((header.width, header.height, header.planes, header.compression) == (expected.0, expected.1, depth, 1), || format!("the BMHD read back is wrong: {header:?}"))?;
    step("export", format!("{PICTURE} is an ILBM of {} x {} in {} planes", header.width, header.height, header.planes));
    Ok(())
}

fn export_without_window(libs: &Libs, family: &Family, look: &Look) -> Result<(), String> {
    if libs.iffparse.is_none() {
        skip("export", "there is no iffparse.library");
        return Ok(());
    }
    render::export(libs, &View::new(Some(family.clone())), PICTURE, look)?;
    check_picture(libs, render::EXPORT_SIZE, look.depth)
}

/// Drives the real window as a user would.
fn window(libs: &Libs, gui: &mut Gui<'_>, families: &[Family]) -> Result<(), String> {
    let no_fault = |gui: &Gui<'_>, what: &str| check(gui.fault.is_none(), || format!("{what}: {}", gui.fault.clone().unwrap_or_default()));
    gui.open()?;
    check(gui.ink_in_window() > 0, || "the window shows a blank page".into())?;
    no_fault(gui, "first page")?;
    step("window", format!("ReAction window open at {}, specimen drawn", gui.window_box().map(|at| at.format()).unwrap_or_default()));

    check(!gui.drain(), || "the new window asked to be closed".into())?;
    libs.break_self();
    gui.run()?;
    step("input", "WM_HANDLEINPUT emptied the window's queue; the event loop ended on Ctrl-C");

    for (number, tab) in [(1, Tab::CharMap), (2, Tab::Details), (0, Tab::Specimen)] {
        gui.drive(gui::GID_TABS, number);
        check(gui.view.tab == tab, || format!("the tab gadget did not switch to {tab:?}"))?;
        check(gui.ink_in_window() > 0, || format!("the {tab:?} tab shows a blank page"))?;
        no_fault(gui, "tab")?;
    }
    step("tabs", "clicktab switched to Character map, Details and Specimen; each drew");

    let topaz = families.iter().position(|family| family.name == "topaz").unwrap_or(0);
    let picks = [if topaz == 0 { families.len() - 1 } else { 0 }, topaz];
    for pick in picks {
        let row = gui.row_of(pick).ok_or("a family has no row in the list")?;
        gui.drive(gui::GID_LIST, row);
        check(gui.view.family.as_ref() == Some(&families[pick]), || format!("selecting row {row} did not select {}", families[pick].name))?;
        no_fault(gui, "selection")?;
    }
    step("list", format!("listbrowser selected {} and topaz", families[picks[0]].name));

    gui.drive(gui::GID_SIZE, 9);
    check(gui.view.size == 9 && gui.shown_size() == 9, || "the integer gadget did not set size 9".into())?;
    gui.drive(gui::GID_SLIDER, 8);
    check(gui.view.size == 8 && gui.shown_size() == 8, || "the slider did not set size 8".into())?;
    gui.drive(gui::GID_SIZES, 1);
    check(gui.view.size == families[picks[1]].sizes.get(1).copied().unwrap_or(8), || "the chooser did not choose the second size".into())?;
    gui.drive(gui::GID_BOLD, 1);
    gui.drive(gui::GID_ITALIC, 1);
    check(gui.view.style == fonts::FSF_BOLD | fonts::FSF_ITALIC, || "the checkboxes did not set bold italic".into())?;
    gui.set_text("Sphinx of black quartz");
    check(gui.view.text == "Sphinx of black quartz", || "the string gadget did not keep the sample text".into())?;
    no_fault(gui, "controls")?;
    step("controls", "integer, slider, chooser, checkboxes and string gadget each changed the view");

    let first = gui.sort(0, false);
    let last = gui.sort(0, true);
    check(families.len() < 2 || first != last, || "sorting the list in reverse did not change its first row".into())?;
    step("sort", "LBM_SORT reversed the list");

    gui.drive(gui::GID_TABS, 1);
    let (x, y) = gui.cell_centre(b'Z').ok_or("the preview has no area")?;
    gui.click(x, y);
    check(gui.view.glyph == b'Z', || "a click on the cell of Z did not pick it".into())?;
    step("character map", "a click in the grid picked 'Z'");

    let saved = gui::saved_prefs(libs);
    let at = gui.window_box().ok_or("the window is not open")?;
    gui.snapshot()?;
    let restored = gui::saved_snapshot(libs);
    gui::save_prefs(libs, saved.as_deref())?;
    check(restored == Some(at), || format!("the snapshot read back is {restored:?}, not {at:?}"))?;
    step("snapshot", format!("{} saved to ENV: and read back", at.format()));

    match gui.iconify() {
        Ok(()) => {
            check(!gui.is_open(), || "the window stayed open when iconified".into())?;
            gui.uniconify()?;
            check(gui.is_open() && gui.ink_in_window() > 0, || "the window did not come back from its icon".into())?;
            step("iconify", "window closed behind an AppIcon and reopened");
        }
        Err(fault) => skip("iconify", fault),
    }

    if libs.iffparse.is_none() {
        skip("export", "there is no iffparse.library");
        return Ok(());
    }
    gui.set_export_path(PICTURE);
    gui.drive(gui::GID_EXPORT, 0);
    no_fault(gui, "export")?;
    check_picture(libs, render::EXPORT_SIZE, gui.depth())
}
