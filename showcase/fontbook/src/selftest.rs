//! `--selftest`: runs every part of the program on the machine it is on,
//! one line a step, and ends with `PASS selftest` or `FAIL selftest: why`.

use crate::fonts::{self, AFF_DISK, Family};
use crate::boopsi::{Event, Shown};
use crate::gui::{self, App, Bar, Flow, Gui, Unavailable, command};
use crate::ilbm::Picture;
use crate::render::{self, Look, MARGIN, Tab, View};
use crate::sys::{self, AppIcon, Libs};
use amiga_sys::intuition::FULLMENUNUM;
use amiga_sys::types as t;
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
/// outline engine, and the window with its gadgets and menus, built, used,
/// updated and freed.
fn cycle(libs: &Libs, families: &[Family], look: &Look) -> Result<(), String> {
    for (tab, family) in [(Tab::Specimen, families.first()), (Tab::CharMap, families.last()), (Tab::Details, families.iter().find(|family| family.is_outline()))] {
        render::page(libs, &View { tab, ..View::new(family.cloned()) }, 320, 120, look)?;
    }
    match gui::with_gui(libs, families, |app| {
        let shown = app.window.open().ok_or(gui::CANNOT_OPEN)?;
        let mut bar = app.gui.attach(&shown, &mut app.menus, false)?;
        for tab in (0..3).rev() {
            app.gui.drive(gui::GID_TABS, tab, &bar);
            gui::settle!(app.gui, &shown, &mut app.menus, bar);
        }
        app.gui.drive(gui::GID_LIST, 1, &bar);
        pick(&mut app.gui, &bar, command::STYLE)?;
        gui::settle!(app.gui, &shown, &mut app.menus, bar);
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

/// The menu number of a command's item.
fn number(gui: &Gui<'_>, command: u32) -> Result<u16, String> {
    gui.number(command).ok_or_else(|| format!("command {command} has no menu item"))
}

/// True if the item of a command has a flag (`CHECKED`, `ITEMENABLED`) in the attached strip.
fn has(gui: &Gui<'_>, bar: &Bar<'_, '_>, command: u32, flag: u32) -> Result<bool, String> {
    let item = bar.item(number(gui, command)?).ok_or_else(|| format!("ItemAddress does not find the item of command {command}"))?;
    Ok(item.flags() & flag as u16 != 0)
}

/// Picks a command's item: the event a `WMHI_MENUPICK` with its menu number makes.
fn pick(gui: &mut Gui<'_>, bar: &Bar<'_, '_>, command: u32) -> Result<Flow, String> {
    let number = number(gui, command)?;
    Ok(gui.handle(Event::Menu(number), bar))
}

/// Handles everything the window has waiting; true if a new size was among it.
fn drain(gui: &mut Gui<'_>, shown: &Shown<'_, '_>, bar: &Bar<'_, '_>) -> Result<bool, String> {
    let mut resized = false;
    while let Some(event) = shown.next_event() {
        resized |= event == Event::Resized;
        check(gui.handle(event, bar) == Flow::Stay, || format!("the window reported {event:?}, which nobody caused"))?;
    }
    Ok(resized)
}

/// Which of the commands from `first` on have their item checked.
fn checked(gui: &Gui<'_>, bar: &Bar<'_, '_>, first: u32, count: u32) -> Result<Vec<u32>, String> {
    let mut found = Vec::new();
    for offset in 0..count {
        if has(gui, bar, first + offset, t::CHECKED)? {
            found.push(offset);
        }
    }
    Ok(found)
}

/// Drives the real window and its menus as a user would.
fn window(libs: &Libs, app: &mut App<'_>, families: &[Family]) -> Result<(), String> {
    let no_fault = |gui: &Gui<'_>, what: &str| check(gui.fault.is_none(), || format!("{what}: {}", gui.fault.clone().unwrap_or_default()));
    app.gui.unattended = true;
    libs.break_self();
    app.run()?;
    check(!app.window.is_open(), || "the event loop left the window open".into())?;
    step("input", "the event loop opened the window, attached the menus, ended on Ctrl-C and closed both");

    // Intuition links the items of a pick; nobody has picked anything yet.
    for index in 0..command::COUNT as u32 * 3 {
        if let Some(number) = app.gui.number(index) {
            check(sys::chain_picks(libs, &mut app.menus, &[number]), || "an item cannot be found to end its pick".into())?;
        }
    }
    let mut shown = app.window.open().ok_or(gui::CANNOT_OPEN)?;
    let mut bar = app.gui.attach(&shown, &mut app.menus, false)?;
    macro_rules! settle {
        () => {
            gui::settle!(app.gui, &shown, &mut app.menus, bar)
        };
    }
    app.gui.refresh(&bar);
    check(app.gui.ink_in_window(&bar) > 0, || "the window shows a blank page".into())?;
    no_fault(&app.gui, "first page")?;
    step("window", format!("ReAction window open at {}, specimen drawn", app.gui.window_box(&bar).format()));

    check(app.gui.commands() == command::COUNT, || format!("{} menu items have a command, not {}", app.gui.commands(), command::COUNT))?;
    let commands: Vec<u32> = (0..64).filter(|&command| app.gui.number(command).is_some()).collect();
    check(commands.len() == command::COUNT, || "two menu items have the same command".into())?;
    for &command in &commands {
        let item = bar.item(number(&app.gui, command)?).ok_or_else(|| format!("ItemAddress does not find the item of command {command}"))?;
        check(item.user_data() == command, || format!("the item of command {command} holds command {}", item.user_data()))?;
    }
    let none = t::NOSUB as u16;
    let places = [(command::SAVE_AS, FULLMENUNUM(0, 0, none)), (command::QUIT, FULLMENUNUM(0, 6, none)), (command::TAB + 2, FULLMENUNUM(1, 2, none)), (command::REVERSED, FULLMENUNUM(1, 8, 5)), (command::ICONIFY, FULLMENUNUM(1, 10, none)), (command::SAVE_SETTINGS, FULLMENUNUM(2, 0, none))];
    for (command, place) in places {
        check(app.gui.number(command) == Some(place), || format!("command {command} is at menu number {:?}, not {place:#06x}", app.gui.number(command)))?;
    }
    check(!app.gui.follow(&bar), || "the new strip does not show the program's state".into())?;
    check(checked(&app.gui, &bar, command::TAB, 3)? == [0] && checked(&app.gui, &bar, command::SORT, 4)? == [0] && checked(&app.gui, &bar, command::STYLE, 3)?.is_empty(), || "the new strip has the wrong checkmarks".into())?;
    let new_look = shown.flags() & t::WFLG_NEWLOOKMENUS != 0;
    step("menus", format!("SetMenuStrip attached Project, View and Settings; ItemAddress finds all {} commands at their menu numbers; {} menus", commands.len(), if new_look { "new-look" } else { "old-look" }));

    check(!drain(&mut app.gui, &shown, &bar)?, || "the new window reported a new size".into())?;

    for (number, tab) in [(1, Tab::CharMap), (2, Tab::Details), (0, Tab::Specimen)] {
        app.gui.drive(gui::GID_TABS, number, &bar);
        check(app.gui.view.tab == tab, || format!("the tab gadget did not switch to {tab:?}"))?;
        check(app.gui.ink_in_window(&bar) > 0, || format!("the {tab:?} tab shows a blank page"))?;
        no_fault(&app.gui, "tab")?;
        settle!();
        check(checked(&app.gui, &bar, command::TAB, 3)? == [number], || format!("the View menu does not check {tab:?} alone after the tab gadget chose it"))?;
    }
    step("tabs", "clicktab switched to Character map, Details and Specimen; each drew, and the View menu's checkmark followed");
    for (number, tab) in [(2, Tab::Details), (1, Tab::CharMap), (0, Tab::Specimen)] {
        check(pick(&mut app.gui, &bar, command::TAB + number)? == Flow::Stay, || "a View item ended the program".into())?;
        check(app.gui.view.tab == tab && app.gui.shown(gui::GID_TABS) == Some(number), || format!("the View menu did not switch the tab gadget to {tab:?}"))?;
        settle!();
        check(checked(&app.gui, &bar, command::TAB, 3)? == [number], || format!("the View menu does not check {tab:?} alone after it was picked"))?;
    }
    step("menu tabs", "View picked Details, Character Map and Specimen; the clicktab and the checkmark followed");

    // A pick as window.class sees it: the message at the window's port, WM_HANDLEINPUT, the event loop's handler.
    let details = number(&app.gui, command::TAB + 2)?;
    let taken = sys::with_menu_pick(libs, &shown, details, || drain(&mut app.gui, &shown, &bar));
    taken.ok_or("window.class did not reply the IDCMP_MENUPICK message")??;
    check(shown.idcmp_flags() & t::IDCMP_MENUPICK != 0 && app.gui.view.tab == Tab::Details, || "an IDCMP_MENUPICK at the window's port did not reach the menu handler".into())?;
    settle!();
    check(checked(&app.gui, &bar, command::TAB, 3)? == [2], || "the View menu does not check Details after the MENUPICK message".into())?;
    pick(&mut app.gui, &bar, command::TAB)?;
    settle!();
    step("menupick", "an IDCMP_MENUPICK message at the window's port came out of WM_HANDLEINPUT as WMHI_MENUPICK with its menu number and ran the command");

    let topaz = families.iter().position(|family| family.name == "topaz").unwrap_or(0);
    let picks = [if topaz == 0 { families.len() - 1 } else { 0 }, topaz];
    for family in picks {
        let row = app.gui.row_of(family).ok_or("a family has no row in the list")?;
        app.gui.drive(gui::GID_LIST, row, &bar);
        check(app.gui.view.family.as_ref() == Some(&families[family]), || format!("selecting row {row} did not select {}", families[family].name))?;
        no_fault(&app.gui, "selection")?;
    }
    step("list", format!("listbrowser selected {} and topaz", families[picks[0]].name));

    let enabled = |gui: &Gui<'_>, bar: &Bar<'_, '_>| Ok::<_, String>((has(gui, bar, command::SAVE_AS, t::ITEMENABLED)?, has(gui, bar, command::PRINT, t::ITEMENABLED)?));
    let can_export = libs.iffparse.is_some();
    check(enabled(&app.gui, &bar)? == (can_export, true), || "Save As... and Print are not selectable with a font selected".into())?;
    app.gui.drive(gui::GID_LIST, u32::MAX, &bar);
    check(app.gui.view.family.is_none(), || "taking the selection away left a font selected".into())?;
    settle!();
    check(enabled(&app.gui, &bar)? == (false, false), || "Save As... and Print are not ghosted with no font selected".into())?;
    let _ = std::fs::remove_file(LIST);
    check(pick(&mut app.gui, &bar, command::PRINT)? == Flow::Stay && std::fs::metadata(LIST).is_err(), || "the ghosted Print still wrote the list".into())?;
    app.gui.drive(gui::GID_LIST, app.gui.row_of(topaz).ok_or("topaz has no row in the list")?, &bar);
    settle!();
    check(enabled(&app.gui, &bar)? == (can_export, true), || "Save As... and Print stayed ghosted when a font was selected again".into())?;
    no_fault(&app.gui, "selection")?;
    step("ghosting", "OffMenu ghosted Save As... and Print with no font selected (ITEMENABLED clear, Print did nothing); OnMenu brought them back");

    app.gui.drive(gui::GID_SIZE, 9, &bar);
    check(app.gui.view.size == 9 && app.gui.shown(gui::GID_SIZE) == Some(9), || "the integer gadget did not set size 9".into())?;
    app.gui.drive(gui::GID_SLIDER, 8, &bar);
    check(app.gui.view.size == 8 && app.gui.shown(gui::GID_SIZE) == Some(8), || "the slider did not set size 8".into())?;
    app.gui.drive(gui::GID_SIZES, 1, &bar);
    check(app.gui.view.size == families[topaz].sizes.get(1).copied().unwrap_or(8), || "the chooser did not choose the second size".into())?;
    app.gui.set_text("Sphinx of black quartz", &bar);
    check(app.gui.view.text == "Sphinx of black quartz", || "the string gadget did not keep the sample text".into())?;
    no_fault(&app.gui, "controls")?;
    step("controls", "integer, slider, chooser and string gadget each changed the view");

    app.gui.drive(gui::GID_BOLD, 1, &bar);
    app.gui.drive(gui::GID_ITALIC, 1, &bar);
    check(app.gui.view.style == fonts::FSF_BOLD | fonts::FSF_ITALIC, || "the checkboxes did not set bold italic".into())?;
    settle!();
    check(checked(&app.gui, &bar, command::STYLE, 3)? == [0, 1], || "the View menu does not check Bold and Italic after the checkboxes".into())?;
    app.gui.drive(gui::GID_BOLD, 0, &bar);
    settle!();
    check(checked(&app.gui, &bar, command::STYLE, 3)? == [1], || "the View menu kept Bold checked after its checkbox was cleared".into())?;
    pick(&mut app.gui, &bar, command::STYLE + 2)?;
    pick(&mut app.gui, &bar, command::STYLE + 1)?;
    check(app.gui.view.style == fonts::FSF_UNDERLINED && app.gui.shown(gui::GID_UNDERLINE) == Some(1) && app.gui.shown(gui::GID_ITALIC) == Some(0), || "picking Underline and Italic did not set the checkboxes".into())?;
    settle!();
    check(checked(&app.gui, &bar, command::STYLE, 3)? == [2], || "the View menu does not check Underline alone after the picks".into())?;
    no_fault(&app.gui, "styles")?;
    step("toggles", "Bold, Italic and Underline: CHECKED followed the checkboxes both ways (ClearMenuStrip, set_flags, ResetMenuStrip), and the checkboxes followed the menu");

    // What Intuition does when the user picks two items before letting go.
    let (bold, italic) = (number(&app.gui, command::STYLE)?, number(&app.gui, command::STYLE + 1)?);
    drop(bar);
    check(sys::chain_picks(libs, &mut app.menus, &[bold, italic]), || "the two items cannot be chained".into())?;
    bar = app.gui.attach(&shown, &mut app.menus, true)?;
    check(app.gui.handle(Event::Menu(bold), &bar) == Flow::Stay, || "a chained pick ended the program".into())?;
    check(app.gui.view.style == fonts::FSF_BOLD | fonts::FSF_ITALIC | fonts::FSF_UNDERLINED, || format!("a pick of Bold chained to Italic left style {:#04x}", app.gui.view.style))?;
    drop(bar);
    check(sys::chain_picks(libs, &mut app.menus, &[bold]), || "the chain cannot be ended".into())?;
    bar = app.gui.attach(&shown, &mut app.menus, true)?;
    check(checked(&app.gui, &bar, command::STYLE, 3)? == [0, 1, 2], || "the View menu does not check all three styles after the chained pick".into())?;
    for style in 0..3 {
        pick(&mut app.gui, &bar, command::STYLE + style)?;
    }
    settle!();
    check(app.gui.view.style == 0 && checked(&app.gui, &bar, command::STYLE, 3)?.is_empty(), || "the styles could not be picked off again".into())?;
    step("chained pick", "one MENUPICK of Bold with NextSelect naming Italic ran both commands");

    let first = app.gui.first_row();
    pick(&mut app.gui, &bar, command::REVERSED)?;
    let last = app.gui.first_row();
    check(families.len() < 2 || first != last, || "Reversed did not change the list's first row".into())?;
    settle!();
    check(has(&app.gui, &bar, command::REVERSED, t::CHECKED)?, || "Reversed is not checked after it was picked".into())?;
    pick(&mut app.gui, &bar, command::SORT + 2)?;
    settle!();
    check(checked(&app.gui, &bar, command::SORT, 4)? == [2] && has(&app.gui, &bar, command::REVERSED, t::CHECKED)?, || "Sort By does not check Kind alone".into())?;
    pick(&mut app.gui, &bar, command::SORT)?;
    pick(&mut app.gui, &bar, command::REVERSED)?;
    settle!();
    check(app.gui.first_row() == first && checked(&app.gui, &bar, command::SORT, 4)? == [0] && !has(&app.gui, &bar, command::REVERSED, t::CHECKED)?, || "Sort By Family, not reversed, did not bring the first order back".into())?;
    step("sort", "Sort By: Reversed, Kind and Family sorted the list (LBM_SORT) and moved the checkmarks");

    app.gui.drive(gui::GID_TABS, 1, &bar);
    let (x, y) = app.gui.cell_centre(b'Z').ok_or("the preview has no area")?;
    app.gui.click(x, y, &bar);
    check(app.gui.view.glyph == b'Z', || "a click on the cell of Z did not pick it".into())?;
    settle!();
    step("character map", "a click in the grid picked 'Z'");

    let saved = gui::saved_prefs(libs);
    let at = app.gui.window_box(&bar);
    pick(&mut app.gui, &bar, command::SAVE_SETTINGS)?;
    let restored = gui::saved_snapshot(libs);
    gui::save_prefs(libs, saved.as_deref())?;
    no_fault(&app.gui, "Save Settings")?;
    check(restored == Some(at), || format!("the snapshot read back is {restored:?}, not {at:?}"))?;
    step("save settings", format!("Settings/Save Settings saved {} to ENV: and it was read back", at.format()));

    check(pick(&mut app.gui, &bar, command::ABOUT)? == Flow::Stay && gui::ABOUT_TEXT.to_string_lossy().contains(env!("CARGO_PKG_VERSION")), || "About... does not show the version".into())?;
    no_fault(&app.gui, "About")?;
    check(pick(&mut app.gui, &bar, command::QUIT)? == Flow::Quit && app.gui.handle(Event::Close, &bar) == Flow::Quit, || "Quit Fontbook... and the close gadget do not end the event loop".into())?;
    let iconify = pick(&mut app.gui, &bar, command::ICONIFY)?;
    check(has(&app.gui, &bar, command::ICONIFY, t::ITEMENABLED)? == app.gui.enabled(command::ICONIFY) && (iconify == Flow::Iconify) == app.gui.enabled(command::ICONIFY), || "Iconify is not ghosted exactly when it cannot be used".into())?;
    step("project", format!("About... gave name and version, Quit Fontbook... ended the loop, Iconify {}", if iconify == Flow::Iconify { "asked for the icon" } else { "is ghosted: no workbench.library or icon.library" }));

    libs.intuition.SizeWindow(&shown, -24, -12);
    let mut resized = false;
    for _ in 0..50 {
        libs.dos.Delay(2);
        resized |= drain(&mut app.gui, &shown, &bar)?;
        if resized {
            break;
        }
    }
    let smaller = app.gui.window_box(&bar);
    check(resized && (smaller.width, smaller.height) != (at.width, at.height), || format!("SizeWindow did not change the window: {} then {}", at.format(), smaller.format()))?;
    check(app.gui.ink_in_window(&bar) > 0 && !app.gui.follow(&bar), || "the page or the menus did not survive the new size".into())?;
    check(pick(&mut app.gui, &bar, command::TAB)? == Flow::Stay && app.gui.view.tab == Tab::Specimen, || "the menus do not work after the new size".into())?;
    settle!();
    step("resize", format!("window resized to {}; layout redone, page redrawn, strip still attached and working", smaller.format()));

    // What Iconify does: the strip cleared, the window closed and opened again, the strip set.
    let icon = AppIcon::add(libs, "Fontbook");
    drop(bar);
    drop(shown);
    check(!app.window.is_open(), || "the window stayed open".into())?;
    let with_icon = icon.is_ok();
    drop(icon);
    shown = app.window.open().ok_or(gui::CANNOT_OPEN)?;
    bar = app.gui.attach(&shown, &mut app.menus, false)?;
    app.gui.refresh(&bar);
    check(app.gui.ink_in_window(&bar) > 0, || "the window did not come back".into())?;
    check(!app.gui.follow(&bar) && checked(&app.gui, &bar, command::TAB, 3)? == [0], || "the menus of the reopened window do not show the program's state".into())?;
    pick(&mut app.gui, &bar, command::TAB + 1)?;
    settle!();
    check(app.gui.view.tab == Tab::CharMap && checked(&app.gui, &bar, command::TAB, 3)? == [1], || "the menus do not work in the reopened window".into())?;
    step("reopen", format!("window closed {} and reopened; the same menus attached again with their state", if with_icon { "behind an AppIcon" } else { "(no AppIcon: Workbench is not running)" }));

    if !can_export {
        skip("export", "there is no iffparse.library");
        return Ok(());
    }
    app.gui.set_export_path(PICTURE, &bar);
    pick(&mut app.gui, &bar, command::SAVE_AS)?;
    no_fault(&app.gui, "Save As")?;
    check_picture(libs, render::EXPORT_SIZE, app.gui.depth())?;
    let _ = std::fs::remove_file(PICTURE);
    app.gui.drive(gui::GID_EXPORT, 0, &bar);
    no_fault(&app.gui, "export")?;
    check(std::fs::metadata(PICTURE).is_ok(), || "the Export button wrote no picture".into())?;
    pick(&mut app.gui, &bar, command::PRINT)?;
    no_fault(&app.gui, "Print")?;
    check(app.gui.list_path() == LIST && std::fs::read(LIST).is_ok_and(|listed| listed == fonts::to_latin1(&fonts::catalogue(families))), || "Print did not write the font list".into())?;
    step("print", format!("Project/Print wrote the font list to {LIST}"));
    Ok(())
}
