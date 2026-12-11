//! The ReAction classes: every `X_GetClass` is a safe method and returns the
//! class while the library is open. The classes are files in `SYS:Classes`,
//! absent on a bare boot, where each is reported as skipped. Then a whole
//! ReAction window through the typed BOOPSI calls of `amiga_sys::intuition`.

use crate::Check;
use amiga_sys::types as t;
use std::ffi::CStr;
use std::ptr::NonNull;

/// A disk class held open apart from its handle, so that the handle's own
/// open and close show in the open count.
pub(super) struct Loaded(NonNull<t::Library>);

impl Loaded {
    /// How many times the class is open (`lib_OpenCnt`).
    pub(super) fn open_count(&self) -> u16 {
        // SAFETY: the base is open; the count is read, not written.
        unsafe { self.0.as_ref().lib_OpenCnt }
    }
}

impl Drop for Loaded {
    fn drop(&mut self) {
        // SAFETY: OpenLibrary returned this base and it is closed once.
        unsafe { amiga_sys::exec::CloseLibrary(amiga_sys::exec_base(), self.0.as_ptr()) };
    }
}

/// Loads the class at `path` below `LIBS:`, or prints that it is skipped.
pub(super) fn load(path: &CStr) -> Option<Loaded> {
    // SAFETY: ExecBase is valid and the name is NUL-terminated.
    let base = unsafe { amiga_sys::exec::OpenLibrary(amiga_sys::exec_base(), path.as_ptr().cast(), 0) };
    let loaded = NonNull::new(base).map(Loaded);
    if loaded.is_none() {
        println!("  {}: skipped", path.to_string_lossy());
    }
    loaded
}

/// Free memory of any kind, in bytes, with the spare nodes kept for owners
/// to come given back first, and counting as free the rectangles the
/// system keeps spare to use again. Each store grows to the most that one
/// change needed, which other tasks' windows also decide; a rectangle a
/// check lost is in neither.
///
/// - layers.library: `Layer_Info.FreeClipRects` on each screen
///   (`graphics/layers.h`, the `FreeClipRect` autodoc), freed when the
///   screen closes.
/// - graphics.library 42.2 and later: `GfxBase.Scratch`, the region
///   rectangles freed regions leave, `ScratchSize` of them
///   (`graphics/gfxbase.h`; graphics release notes 42.2, 42.5), freed
///   when memory runs low.
pub(super) fn free_memory() -> u32 {
    // What one rectangle takes from the free lists: exec hands out whole blocks.
    const fn block(size: usize) -> u32 {
        (size as u32 + t::MEM_BLOCKMASK) & !t::MEM_BLOCKMASK
    }
    amiga_sys::exit::release_spares();
    let base = amiga_sys::exec_base();
    let intuition = amiga_sys::Intuition::open(37).ok();
    let graphics = amiga_sys::Graphics::open(37).ok();
    // SAFETY: with task switching forbidden the screens and their spare
    // lists hold still while they are read, and the scratch count is one
    // long word; AvailMem only reads the free lists. GfxBase has the scratch
    // fields from 42.2.
    unsafe {
        amiga_sys::exec::Forbid(base);
        let mut free = amiga_sys::exec::AvailMem(base, t::MEMF_ANY);
        if let Some(intuition) = &intuition {
            let mut screen = (*(intuition.as_raw() as *const t::IntuitionBase)).FirstScreen as *const t::Screen;
            while !screen.is_null() {
                let mut spare = (*screen).LayerInfo.FreeClipRects as *const t::ClipRect;
                while !spare.is_null() {
                    free += block(size_of::<t::ClipRect>());
                    spare = (*spare).Next;
                }
                screen = (*screen).NextScreen;
            }
        }
        if let Some(graphics) = &graphics {
            let gfx = graphics.as_raw() as *const t::GfxBase;
            if ((*gfx).LibNode.lib_Version, (*gfx).LibNode.lib_Revision) >= (42, 2) {
                free += (*gfx).ScratchSize * block(size_of::<t::RegionRectangle>());
            }
        }
        amiga_sys::exec::Permit(base);
        free
    }
}

/// Runs `round` once, for what the system loads and keeps at first use, then
/// `count` times more, after which free memory must be what it was. Memory
/// another task frees late is waited for, up to four seconds.
pub(super) fn steady(dos: &amiga_sys::Dos, count: usize, mut round: impl FnMut() -> Check) -> Check {
    round()?;
    let before = free_memory();
    for _ in 0..count {
        round()?;
    }
    for _ in 0..100 {
        if free_memory() == before {
            return Ok(());
        }
        dos.Delay(2);
    }
    Err(format!("free memory changed by {} bytes over {count} rounds", i64::from(before) - i64::from(free_memory())))
}

macro_rules! class {
    ($module:ident, $path:literal, $get:ident) => {
        if let Some(loaded) = load($path) {
            let before = loaded.open_count();
            let library = amiga_sys::$module::Library::open(0).map_err(|error| error.to_string())?;
            ensure!(loaded.open_count() == before + 1);
            let class = library.$get();
            ensure!(class.is_some() && library.$get() == class);
            drop(library);
            ensure!(loaded.open_count() == before);
        }
    };
}

pub fn check() -> Check {
    class!(arexx, c"arexx.class", AREXX_GetClass);
    class!(bevel, c"images/bevel.image", BEVEL_GetClass);
    class!(bitmap, c"images/bitmap.image", BITMAP_GetClass);
    class!(button, c"gadgets/button.gadget", BUTTON_GetClass);
    class!(checkbox, c"gadgets/checkbox.gadget", CHECKBOX_GetClass);
    class!(chooser, c"gadgets/chooser.gadget", CHOOSER_GetClass);
    class!(clicktab, c"gadgets/clicktab.gadget", CLICKTAB_GetClass);
    class!(datebrowser, c"gadgets/datebrowser.gadget", DATEBROWSER_GetClass);
    class!(drawlist, c"images/drawlist.image", DRAWLIST_GetClass);
    class!(fuelgauge, c"gadgets/fuelgauge.gadget", FUELGAUGE_GetClass);
    class!(getcolor, c"gadgets/getcolor.gadget", GETCOLOR_GetClass);
    class!(getfile, c"gadgets/getfile.gadget", GETFILE_GetClass);
    class!(getfont, c"gadgets/getfont.gadget", GETFONT_GetClass);
    class!(getscreenmode, c"gadgets/getscreenmode.gadget", GETSCREENMODE_GetClass);
    class!(glyph, c"images/glyph.image", GLYPH_GetClass);
    class!(integer, c"gadgets/integer.gadget", INTEGER_GetClass);
    class!(label, c"images/label.image", LABEL_GetClass);
    class!(layout, c"gadgets/layout.gadget", LAYOUT_GetClass);
    class!(layout, c"gadgets/layout.gadget", PAGE_GetClass);
    class!(listbrowser, c"gadgets/listbrowser.gadget", LISTBROWSER_GetClass);
    class!(listview, c"gadgets/listview.gadget", LISTVIEW_GetClass);
    class!(palette, c"gadgets/palette.gadget", PALETTE_GetClass);
    class!(penmap, c"images/penmap.image", PENMAP_GetClass);
    class!(radiobutton, c"gadgets/radiobutton.gadget", RADIOBUTTON_GetClass);
    class!(requester, c"requester.class", REQUESTER_GetClass);
    class!(scroller, c"gadgets/scroller.gadget", SCROLLER_GetClass);
    class!(sketchboard, c"gadgets/sketchboard.gadget", SKETCHBOARD_GetClass);
    class!(slider, c"gadgets/slider.gadget", SLIDER_GetClass);
    class!(space, c"gadgets/space.gadget", SPACE_GetClass);
    class!(speedbar, c"gadgets/speedbar.gadget", SPEEDBAR_GetClass);
    class!(string, c"gadgets/string.gadget", STRING_GetClass);
    class!(texteditor, c"gadgets/texteditor.gadget", TEXTEDITOR_GetClass);
    class!(virtual_, c"gadgets/virtual.gadget", VIRTUAL_GetClass);
    class!(window, c"window.class", WINDOW_GetClass);
    if let Some(_loaded) = load(c"gadgets/layout.gadget") {
        let layout = amiga_sys::Layout::open(0).map_err(|error| error.to_string())?;
        // The page class lives in layout.gadget and is a class of its own.
        let (page, group) = (layout.PAGE_GetClass().ok_or("no page class")?, layout.LAYOUT_GetClass().ok_or("no layout class")?);
        ensure!(page.as_raw().is_some() && page.as_raw() != group.as_raw() && page.kind() != group.kind());
    }
    objects()
}

/// A ReAction window of every class with typed tags: made, opened, changed,
/// read, sorted, iconified, closed and disposed of, with nothing left behind.
/// It opens on the default public screen and needs no user.
fn objects() -> Check {
    use amiga_sys::intuition::{Attr, Bevel, BoxAttr, ClassKind, Labels, Method, ObjectTag, Orientation, Position, StringAttr, WindowTag};
    use amiga_sys::listbrowser::{ColumnTag, NodeTag};
    const NEEDED: [&CStr; 15] = [
        c"window.class", c"gadgets/layout.gadget", c"gadgets/button.gadget", c"gadgets/string.gadget", c"gadgets/integer.gadget",
        c"gadgets/checkbox.gadget", c"gadgets/chooser.gadget", c"gadgets/clicktab.gadget", c"gadgets/listbrowser.gadget", c"gadgets/slider.gadget",
        c"gadgets/scroller.gadget", c"gadgets/space.gadget", c"gadgets/getfile.gadget", c"images/label.image", c"images/bevel.image",
    ];
    let mut held = Vec::new();
    for path in NEEDED {
        let Some(loaded) = load(path) else {
            println!("  reaction window: skipped");
            return Ok(());
        };
        held.push(loaded);
    }
    let failed = |error: amiga_sys::OpenError| error.to_string();
    let (exec, dos, intuition, gadtools) = (amiga_sys::Exec::open(39).map_err(failed)?, amiga_sys::Dos::open(39).map_err(failed)?, amiga_sys::Intuition::open(39).map_err(failed)?, amiga_sys::Gadtools::open(39).map_err(failed)?);
    let (windows, layouts, buttons, strings, integers) = (amiga_sys::window::Library::open(44).map_err(failed)?, amiga_sys::layout::Library::open(44).map_err(failed)?, amiga_sys::button::Library::open(44).map_err(failed)?, amiga_sys::string::Library::open(44).map_err(failed)?, amiga_sys::integer::Library::open(44).map_err(failed)?);
    let (checkboxes, choosers, clicktabs, listbrowsers, sliders) = (amiga_sys::checkbox::Library::open(44).map_err(failed)?, amiga_sys::chooser::Library::open(44).map_err(failed)?, amiga_sys::clicktab::Library::open(44).map_err(failed)?, amiga_sys::listbrowser::Library::open(44).map_err(failed)?, amiga_sys::slider::Library::open(44).map_err(failed)?);
    let (scrollers, spaces, getfiles, labels, bevels) = (amiga_sys::scroller::Library::open(44).map_err(failed)?, amiga_sys::space::Library::open(44).map_err(failed)?, amiga_sys::getfile::Library::open(44).map_err(failed)?, amiga_sys::label::Library::open(44).map_err(failed)?, amiga_sys::bevel::Library::open(44).map_err(failed)?);
    let v39 = intuition.v39().ok_or("intuition is older than 39")?;
    let screen = intuition.LockPubScreen(None).ok_or("no public screen")?;
    let vi = gadtools.GetVisualInfoA(&screen).ok_or("no visual info")?;
    let class = "a class library gave no class";
    let (button_class, layout_class, chooser_class) = (buttons.BUTTON_GetClass().ok_or(class)?, layouts.LAYOUT_GetClass().ok_or(class)?, choosers.CHOOSER_GetClass().ok_or(class)?);
    let (string_class, integer_class, clicktab_class, listbrowser_class) = (strings.STRING_GetClass().ok_or(class)?, integers.INTEGER_GetClass().ok_or(class)?, clicktabs.CLICKTAB_GetClass().ok_or(class)?, listbrowsers.LISTBROWSER_GetClass().ok_or(class)?);
    println!("  reaction window: layout {} listbrowser {} window {}", layouts.version(), listbrowsers.version(), windows.version());
    let choices = |texts: &[&CStr]| {
        let mut list = choosers.NewList()?;
        for text in texts {
            list.AddTail(choosers.AllocChooserNodeA(text)?).ok()?;
        }
        Some(list)
    };
    let tabs = |numbers: &[i16]| {
        let mut list = clicktabs.NewList()?;
        for number in numbers {
            list.AddTail(clicktabs.AllocClickTabNodeA(&std::ffi::CString::new(format!("Tab {number}")).unwrap(), *number)?).ok()?;
        }
        Some(list)
    };
    let rows = |texts: &[(&CStr, u32)]| {
        let mut list = listbrowsers.NewList()?;
        for (text, data) in texts {
            let mut row = listbrowsers.AllocListBrowserNodeA(&[text, &std::ffi::CString::new(data.to_string()).unwrap()])?;
            listbrowsers.SetListBrowserNodeAttrsA(&mut row, &[NodeTag::LBNA_UserData(*data)]);
            list.AddTail(row).ok()?;
        }
        Some(list)
    };
    let columns = || {
        let sorted = listbrowsers.version() >= 47;
        let name = [ColumnTag::LBCIA_Title(c"Name"), ColumnTag::LBCIA_Weight(70), ColumnTag::LBCIA_Sortable(true), ColumnTag::LBCIA_SortArrow(true)];
        listbrowsers.v45()?.AllocLBColumnInfoA(&[&name[..if sorted { 4 } else { 2 }], &[ColumnTag::LBCIA_Title(c"Size"), ColumnTag::LBCIA_Weight(30)]])
    };
    let order = |list: Option<&Labels<'_>>| match list {
        Some(Labels::ListBrowser(list)) => (0..list.len()).filter_map(|row| list.user_data(row)).collect::<Vec<_>>(),
        _ => Vec::new(),
    };

    // The lists refuse what their gadgets could not show.
    let mut uneven = listbrowsers.NewList().ok_or("no list")?;
    ensure!(uneven.is_empty() && uneven.columns() == 0);
    ensure!(uneven.AddTail(listbrowsers.AllocListBrowserNodeA(&[c"one", c"two"]).ok_or("no node")?).is_ok());
    ensure!(uneven.AddTail(listbrowsers.AllocListBrowserNodeA(&[c"one"]).ok_or("no node")?).is_err() && uneven.len() == 1 && uneven.columns() == 2);
    ensure!(uneven.user_data(0) == Some(0) && uneven.user_data(1).is_none());
    drop(uneven);
    if let Some(v45) = listbrowsers.v45() {
        ensure!(v45.AllocLBColumnInfoA(&[]).is_none() && v45.AllocLBColumnInfoA(&[&[ColumnTag::LBCIA_Weight(101)]]).is_none());
        ensure!(listbrowsers.version() >= 47 || v45.AllocLBColumnInfoA(&[&[ColumnTag::LBCIA_SortArrow(true)]]).is_none());
        let info = v45.AllocLBColumnInfoA(&[&[ColumnTag::LBCIA_Title(c"One")], &[]]).ok_or("no column information")?;
        ensure!(info.columns() == 2);
        // SAFETY: the array is live; its first title is the guard's copy.
        ensure!(unsafe { CStr::from_ptr((*info.as_raw().as_ptr()).ci_Title.cast()) } == c"One");
        v45.FreeLBColumnInfo(info);
    }

    let mut first = true;
    steady(&dos, 4, || {
        let say = std::mem::take(&mut first);
        // Refused before the class sees it, and what the list carried is freed.
        let label = || intuition.NewObjectA(labels.LABEL_GetClass()?, [ObjectTag::LABEL_Text(c"_Label")]);
        let plain = || intuition.NewObjectA(button_class, [ObjectTag::GA_ID(99)]);
        ensure!(intuition.NewObjectA(button_class, [ObjectTag::WINDOW_Position(Position::TopLeft)]).is_none());
        ensure!(intuition.NewObjectA(layout_class, [ObjectTag::CHILD_WeightedWidth(0)]).is_none());
        ensure!(intuition.NewObjectA(layout_class, [ObjectTag::LAYOUT_AddChild(label().ok_or("no label")?)]).is_none());
        ensure!(intuition.NewObjectA(layout_class, [ObjectTag::LAYOUT_AddImage(plain().ok_or("no button")?)]).is_none());
        ensure!(intuition.NewObjectA(layout_class, [ObjectTag::LAYOUT_AddChild(plain().ok_or("no button")?), ObjectTag::CHILD_Label(plain().ok_or("no button")?)]).is_none());
        ensure!(intuition.NewObjectA(windows.WINDOW_GetClass().ok_or(class)?, [ObjectTag::WINDOW_Layout(plain().ok_or("no button")?)]).is_none());
        ensure!(intuition.NewObjectA(windows.WINDOW_GetClass().ok_or(class)?, [ObjectTag::WA(WindowTag::DetailPen(1))]).is_none());
        ensure!(intuition.NewObjectA(windows.WINDOW_GetClass().ok_or(class)?, [ObjectTag::WA(WindowTag::Width(0))]).is_none());
        for refused in [0, 1, 129, 255] {
            ensure!(intuition.NewObjectA(string_class, [ObjectTag::STRINGA_MaxChars(refused)]).is_none());
        }
        ensure!(intuition.NewObjectA(integer_class, [ObjectTag::INTEGER_MaxChars(12)]).is_none());
        ensure!(intuition.NewObjectA(integer_class, [ObjectTag::INTEGER_MaxChars(4), ObjectTag::INTEGER_Number(-1000)]).is_none());
        ensure!(intuition.NewObjectA(integer_class, [ObjectTag::INTEGER_Number(i32::MIN)]).is_none());
        ensure!(intuition.NewObjectA(chooser_class, [ObjectTag::CHOOSER_Selected(1)]).is_none());
        ensure!(intuition.NewObjectA(chooser_class, [ObjectTag::CHOOSER_Labels(choices(&[c"a", c"b"]).ok_or("no list")?), ObjectTag::CHOOSER_Selected(2)]).is_none());
        ensure!(intuition.NewObjectA(chooser_class, [ObjectTag::CHOOSER_Labels(choices(&[c"a"]).ok_or("no list")?), ObjectTag::CHOOSER_Labels(choices(&[c"b"]).ok_or("no list")?)]).is_none());
        ensure!(intuition.NewObjectA(clicktab_class, [ObjectTag::CLICKTAB_Labels(tabs(&[5, 6]).ok_or("no list")?), ObjectTag::CLICKTAB_Current(1)]).is_none());
        ensure!(intuition.NewObjectA(listbrowser_class, [ObjectTag::LISTBROWSER_ColumnTitles(true)]).is_none());
        ensure!(intuition.NewObjectA(listbrowser_class, [ObjectTag::LISTBROWSER_SortColumn(0)]).is_none());
        ensure!(intuition.NewObjectA(listbrowser_class, [ObjectTag::LISTBROWSER_Labels(rows(&[(c"a", 1)]).ok_or("no list")?), ObjectTag::LISTBROWSER_Selected(Some(1))]).is_none());
        if let Some(info) = columns() {
            let narrow = listbrowsers.NewList().and_then(|mut list| list.AddTail(listbrowsers.AllocListBrowserNodeA(&[c"one"])?).ok().map(|()| list)).ok_or("no list")?;
            ensure!(intuition.NewObjectA(listbrowser_class, [ObjectTag::LISTBROWSER_ColumnInfo(info), ObjectTag::LISTBROWSER_Labels(narrow)]).is_none());
            ensure!(intuition.NewObjectA(listbrowser_class, [ObjectTag::LISTBROWSER_ColumnInfo(columns().ok_or("no columns")?), ObjectTag::LISTBROWSER_SortColumn(2)]).is_none());
        }

        // The gadgets.
        let button = intuition.NewObjectA(button_class, [ObjectTag::GA_ID(1), ObjectTag::GA_RelVerify(true), ObjectTag::GA_Text(c"_Button")]).ok_or("no button")?;
        let string = intuition.NewObjectA(string_class, [ObjectTag::GA_ID(2), ObjectTag::GA_RelVerify(true), ObjectTag::GA_TabCycle(true), ObjectTag::STRINGA_MaxChars(16), ObjectTag::STRINGA_TextVal(c"a text of more than sixteen bytes")]).ok_or("no string")?;
        let integer = intuition.NewObjectA(integer_class, [ObjectTag::GA_ID(3), ObjectTag::INTEGER_MaxChars(4), ObjectTag::INTEGER_Minimum(0), ObjectTag::INTEGER_Maximum(999), ObjectTag::INTEGER_Number(42), ObjectTag::INTEGER_Arrows(true)]).ok_or("no integer")?;
        let checkbox = intuition.NewObjectA(checkboxes.CHECKBOX_GetClass().ok_or(class)?, [ObjectTag::GA_ID(4), ObjectTag::GA_Text(c"_Check"), ObjectTag::GA_Selected(true)]).ok_or("no checkbox")?;
        let chooser = intuition.NewObjectA(chooser_class, [ObjectTag::GA_ID(5), ObjectTag::CHOOSER_PopUp(true), ObjectTag::CHOOSER_Selected(1), ObjectTag::CHOOSER_Labels(choices(&[c"Coffee", c"Tea", c"Water"]).ok_or("no list")?)]).ok_or("no chooser")?;
        let clicktab = intuition.NewObjectA(clicktab_class, [ObjectTag::GA_ID(6), ObjectTag::CLICKTAB_Labels(tabs(&[0, 1, 2]).ok_or("no list")?), ObjectTag::CLICKTAB_Current(1)]).ok_or("no clicktab")?;
        let titled = columns();
        let has_columns = titled.is_some();
        let mut tags = vec![
            ObjectTag::GA_ID(7), ObjectTag::GA_RelVerify(true), ObjectTag::LISTBROWSER_ShowSelected(true), ObjectTag::LISTBROWSER_MinVisible(3),
            ObjectTag::LISTBROWSER_Labels(rows(&[(c"delta", 4), (c"alpha", 1), (c"charlie", 3), (c"bravo", 2), (c"echo", 5)]).ok_or("no list")?),
            ObjectTag::LISTBROWSER_Selected(Some(2)),
        ];
        if let Some(info) = titled {
            tags.extend([ObjectTag::LISTBROWSER_ColumnInfo(info), ObjectTag::LISTBROWSER_ColumnTitles(true), ObjectTag::LISTBROWSER_TitleClickable(true)]);
        }
        let listbrowser = intuition.NewObjectA(listbrowser_class, tags).ok_or("no listbrowser")?;
        let slider = intuition.NewObjectA(sliders.SLIDER_GetClass().ok_or(class)?, [ObjectTag::GA_ID(8), ObjectTag::SLIDER_Min(0), ObjectTag::SLIDER_Max(10), ObjectTag::SLIDER_Level(5), ObjectTag::SLIDER_Orientation(Orientation::Horizontal)]).ok_or("no slider")?;
        let scroller = intuition.NewObjectA(scrollers.SCROLLER_GetClass().ok_or(class)?, [ObjectTag::GA_ID(9), ObjectTag::SCROLLER_Total(10), ObjectTag::SCROLLER_Visible(2), ObjectTag::SCROLLER_Top(1), ObjectTag::SCROLLER_Orientation(Orientation::Horizontal)]).ok_or("no scroller")?;
        let space = intuition.NewObjectA(spaces.SPACE_GetClass().ok_or(class)?, [ObjectTag::GA_ID(10), ObjectTag::SPACE_MinWidth(40), ObjectTag::SPACE_MinHeight(10), ObjectTag::SPACE_BevelStyle(Bevel::Field)]).ok_or("no space")?;
        let getfile = intuition.NewObjectA(getfiles.GETFILE_GetClass().ok_or(class)?, [ObjectTag::GA_ID(11), ObjectTag::GETFILE_TitleText(c"Pick a file"), ObjectTag::GETFILE_FullFile(c"RAM:novus-check"), ObjectTag::GETFILE_ReadOnly(true)]).ok_or("no getfile")?;
        let bevel = intuition.NewObjectA(bevels.BEVEL_GetClass().ok_or(class)?, [ObjectTag::BEVEL_Style(Bevel::Group)]).ok_or("no bevel")?;
        let mut sheets = Vec::new();
        for id in [20, 21] {
            let inner = intuition.NewObjectA(button_class, [ObjectTag::GA_ID(id), ObjectTag::GA_Text(c"On a page")]).ok_or("no button")?;
            sheets.push(ObjectTag::PAGE_Add(intuition.NewObjectA(layout_class, [ObjectTag::LAYOUT_AddChild(inner)]).ok_or("no sheet")?));
        }
        sheets.push(ObjectTag::PAGE_Current(1));
        let page = intuition.NewObjectA(layouts.PAGE_GetClass().ok_or(class)?, sheets).ok_or("no page")?;
        let (button, string, integer, checkbox, chooser, clicktab) = (Some(button), Some(string), Some(integer), Some(checkbox), Some(chooser), Some(clicktab));
        let handles = [&button, &string, &integer, &checkbox, &chooser, &clicktab].map(|object| object.as_ref().map(|object| object.handle()));
        let [Some(pressed), Some(typed), Some(counted), Some(checked), Some(chosen), Some(tabbed)] = handles else { return Err("no handle".into()) };
        let (listed, slid, scrolled, spaced, filed, paged) = (listbrowser.handle(), slider.handle(), scroller.handle(), space.handle(), getfile.handle(), page.handle());
        ensure!(chosen.kind() == ClassKind::Chooser && listed.kind() == ClassKind::ListBrowser && pressed != typed);
        let group = intuition.NewObjectA(layout_class, [
            ObjectTag::LAYOUT_Orientation(Orientation::Vertical), ObjectTag::LAYOUT_SpaceOuter(true), ObjectTag::LAYOUT_SpaceInner(true), ObjectTag::LAYOUT_BevelStyle(Bevel::None),
            ObjectTag::LAYOUT_AddChild(button.ok_or("moved")?), ObjectTag::CHILD_WeightedHeight(0),
            ObjectTag::LAYOUT_AddChild(string.ok_or("moved")?),
            ObjectTag::LAYOUT_AddChild(integer.ok_or("moved")?), ObjectTag::CHILD_Label(label().ok_or("no label")?), ObjectTag::CHILD_MinWidth(60),
            ObjectTag::LAYOUT_AddChild(checkbox.ok_or("moved")?),
            ObjectTag::LAYOUT_AddChild(chooser.ok_or("moved")?),
            ObjectTag::LAYOUT_AddChild(clicktab.ok_or("moved")?),
            ObjectTag::LAYOUT_AddChild(page),
            ObjectTag::LAYOUT_AddChild(listbrowser), ObjectTag::CHILD_MinHeight(30),
            ObjectTag::LAYOUT_AddChild(slider),
            ObjectTag::LAYOUT_AddChild(scroller),
            ObjectTag::LAYOUT_AddChild(space),
            ObjectTag::LAYOUT_AddChild(getfile), ObjectTag::CHILD_NominalSize(true),
            ObjectTag::LAYOUT_AddImage(bevel), ObjectTag::CHILD_WeightedHeight(0),
        ]).ok_or("no group")?;
        let grouped = group.handle();

        // The window object owns the group, the port and through them all the rest.
        let port = exec.CreateMsgPort().ok_or("no port")?;
        let port_signal = port.signal_mask();
        let mut top = intuition.NewObjectA(windows.WINDOW_GetClass().ok_or(class)?, [
            ObjectTag::WA(WindowTag::Title(&std::ffi::CString::new("novus ndk check").unwrap())),
            ObjectTag::WA(WindowTag::Screen(&screen)),
            ObjectTag::WA(WindowTag::IDCMP(t::IDCMP_CLOSEWINDOW | t::IDCMP_GADGETUP | t::IDCMP_MENUPICK | t::IDCMP_INTUITICKS)),
            ObjectTag::WA(WindowTag::DragBar(true)), ObjectTag::WA(WindowTag::CloseGadget(true)), ObjectTag::WA(WindowTag::DepthGadget(true)),
            ObjectTag::WA(WindowTag::SizeGadget(true)), ObjectTag::WA(WindowTag::Activate(true)), ObjectTag::WA(WindowTag::NewLookMenus(true)),
            ObjectTag::WA(WindowTag::Zoom(&[0, 0, 200, 30])),
            ObjectTag::WINDOW_Position(Position::CenterScreen), ObjectTag::WINDOW_IconifyGadget(true), ObjectTag::WINDOW_IconTitle(c"novus"),
            ObjectTag::WINDOW_AppPort(port), ObjectTag::WINDOW_Layout(group),
        ]).ok_or("no window object")?;
        let window = top.handle();
        ensure!(top.kind() == ClassKind::Window && top.window().is_none() && top.app_port().is_some_and(|port| port.signal_mask() == port_signal));
        let closed = intuition.GetAttr(Attr::WINDOW_SigMask, &top, window);
        if say {
            println!("  reaction window: WINDOW_SigMask while closed {closed:x?}, the app port's signal {port_signal:x}");
        }
        ensure!(closed.is_some_and(|mask| mask & !port_signal == 0));
        // Closed: nothing that needs the window.
        ensure!(top.DoMethodA(window, Method::WM_RETHINK).is_none() && top.DoMethodA(filed, Method::GFILE_REQUEST).is_none());
        ensure!(top.DoMethodA(pressed, Method::WM_CLOSE).is_none() && top.DoMethodA(listed, Method::LBM_SORT { lbs_Column: 0, reverse: false }).is_none());
        ensure!(top.SetMenuStrip(gadtools.CreateMenusA(&MENU, &[]).map_err(|code| format!("CreateMenusA: {code}"))?).is_err() && top.ClearMenuStrip().is_none());
        // Set while closed: no window to redraw in.
        ensure!(intuition.SetGadgetAttrsA(&mut top, slid, [ObjectTag::SLIDER_Level(6)]).is_some() && intuition.GetAttr(Attr::SLIDER_Level, &top, slid) == Some(6));
        ensure!(intuition.SetAttrsA(&mut top, window, [ObjectTag::WINDOW_Position(Position::TopLeft), ObjectTag::WINDOW_LockHeight(false)]).is_some());

        let opened = top.WM_OPEN().ok_or("WM_OPEN failed")?.as_raw();
        ensure!(top.WM_OPEN().is_some_and(|again| again.as_raw() == opened) && top.window().is_some_and(|lent| lent.as_raw() == opened));
        // SAFETY: the window is open; its title is the object's copy.
        ensure!(unsafe { CStr::from_ptr((*opened.as_ptr()).Title.cast()) } == c"novus ndk check");
        let mask = intuition.GetAttr(Attr::WINDOW_SigMask, &top, window).ok_or("no signal mask")?;
        ensure!(mask != 0 && mask == top.window().map_or(0, |lent| lent.signal_mask()) | (mask & port_signal));
        if say {
            println!("  reaction window: WINDOW_SigMask {} the app port's signal", if mask & port_signal != 0 { "includes" } else { "does not include" });
        }
        // Menus through the object, on the window it lends.
        let mut menus = gadtools.CreateMenusA(&MENU, &[]).map_err(|code| format!("CreateMenusA: {code}"))?;
        ensure!(gadtools.LayoutMenusA(&mut menus, &vi, &[]));
        ensure!(top.SetMenuStrip(menus).is_ok() && top.window().is_some_and(|lent| lent.menu_strip().is_some()));
        // SAFETY: the window is open; one field is read.
        ensure!(unsafe { !(*opened.as_ptr()).MenuStrip.is_null() });
        let menus = top.ClearMenuStrip().ok_or("no menus back")?;
        ensure!(top.ResetMenuStrip(menus).is_ok());
        // Input: Intuition's timer reaches the active window, and window.class reports it.
        intuition.ActivateWindow(top.window().ok_or("no window")?);
        let mut seen = Vec::new();
        for _ in 0..250 {
            while let Some((result, _code)) = top.WM_HANDLEINPUT() {
                seen.push(result & t::WMHI_CLASSMASK);
            }
            if seen.contains(&t::WMHI_INTUITICK) {
                break;
            }
            dos.Delay(1);
        }
        if say {
            seen.dedup();
            println!("  reaction window: WMHI classes {:?}", seen.iter().map(|class| class >> 16).collect::<Vec<_>>());
        }
        ensure!(seen.contains(&t::WMHI_INTUITICK));

        // Open: what is for a closed window is refused, the rest is set.
        ensure!(intuition.SetAttrsA(&mut top, window, [ObjectTag::WINDOW_Position(Position::CenterScreen)]).is_none());
        ensure!(intuition.SetAttrsA(&mut top, window, [ObjectTag::WA(WindowTag::DragBar(false))]).is_none());
        ensure!(intuition.SetAttrsA(&mut top, window, [ObjectTag::WINDOW_Layout(plain().ok_or("no button")?)]).is_none());
        ensure!(intuition.SetGadgetAttrsA(&mut top, window, [ObjectTag::GA_ID(1)]).is_none());
        ensure!(intuition.SetAttrsA(&mut top, window, [ObjectTag::WA(WindowTag::Title(&std::ffi::CString::new("another title").unwrap()))]).is_some());
        // SAFETY: as above.
        ensure!(unsafe { CStr::from_ptr((*opened.as_ptr()).Title.cast()) } == c"another title");

        let mut buffer = [0u8; 64];
        ensure!(top.GetAttrString(StringAttr::STRINGA_TextVal, typed, &mut buffer) == Some(c"a text of more "));
        ensure!(intuition.SetGadgetAttrsA(&mut top, typed, [ObjectTag::STRINGA_TextVal(c"hello")]).is_some());
        ensure!(top.GetAttrString(StringAttr::STRINGA_TextVal, typed, &mut buffer) == Some(c"hello"));
        ensure!(top.GetAttrString(StringAttr::STRINGA_TextVal, typed, &mut buffer[..3]) == Some(c"he") && top.GetAttrString(StringAttr::STRINGA_TextVal, typed, &mut []).is_none());
        ensure!(top.GetAttrString(StringAttr::STRINGA_TextVal, pressed, &mut buffer).is_none());
        ensure!(intuition.SetGadgetAttrsA(&mut top, typed, [ObjectTag::STRINGA_MaxChars(32)]).is_none());
        ensure!(intuition.GetAttr(Attr::INTEGER_Number, &top, counted) == Some(42));
        ensure!(intuition.SetGadgetAttrsA(&mut top, counted, [ObjectTag::INTEGER_Number(7)]).is_some() && intuition.GetAttr(Attr::INTEGER_Number, &top, counted) == Some(7));
        ensure!(intuition.SetGadgetAttrsA(&mut top, counted, [ObjectTag::INTEGER_Number(12345)]).is_none() && intuition.GetAttr(Attr::INTEGER_Number, &top, counted) == Some(7));
        ensure!(intuition.SetGadgetAttrsA(&mut top, counted, [ObjectTag::INTEGER_Number(1000)]).is_some());
        let clamped = intuition.GetAttr(Attr::INTEGER_Number, &top, counted);
        if say {
            println!("  reaction window: INTEGER_Number 1000 with a maximum of 999 reads {clamped:?}");
        }
        ensure!(intuition.GetAttr(Attr::GA_Selected, &top, checked).is_some_and(|selected| selected != 0));
        ensure!(intuition.SetGadgetAttrsA(&mut top, checked, [ObjectTag::GA_Selected(false)]).is_some() && intuition.GetAttr(Attr::GA_Selected, &top, checked) == Some(0));
        ensure!(intuition.SetGadgetAttrsA(&mut top, pressed, [ObjectTag::GA_Disabled(true), ObjectTag::GA_Text(c"_Other")]).is_some());
        ensure!(intuition.SetGadgetAttrsA(&mut top, slid, [ObjectTag::SLIDER_Level(9)]).is_some() && intuition.GetAttr(Attr::SLIDER_Level, &top, slid) == Some(9));
        ensure!(intuition.SetGadgetAttrsA(&mut top, scrolled, [ObjectTag::SCROLLER_Top(3)]).is_some() && intuition.GetAttr(Attr::SCROLLER_Top, &top, scrolled) == Some(3));
        ensure!(intuition.GetAttr(Attr::PAGE_Current, &top, paged) == Some(1));
        ensure!(intuition.SetGadgetAttrsA(&mut top, paged, [ObjectTag::PAGE_Current(0)]).is_some() && intuition.SetGadgetAttrsA(&mut top, paged, [ObjectTag::PAGE_Current(2)]).is_none());
        ensure!(intuition.GetAttr(Attr::PAGE_Current, &top, paged) == Some(0));
        let area = top.GetAttrBox(BoxAttr::SPACE_AreaBox, spaced).ok_or("no area box")?;
        if say {
            println!("  reaction window: space area {} {} {} {}", area.Left, area.Top, area.Width, area.Height);
        }
        ensure!(area.Width > 0 && area.Height > 0 && top.GetAttrBox(BoxAttr::SPACE_AreaBox, pressed).is_none());
        ensure!(top.GetAttrString(StringAttr::GETFILE_FullFile, filed, &mut buffer) == Some(c"RAM:novus-check"));
        ensure!(intuition.SetGadgetAttrsA(&mut top, filed, [ObjectTag::GETFILE_FullFile(c"RAM:other")]).is_some());
        ensure!(top.GetAttrString(StringAttr::GETFILE_FullFile, filed, &mut buffer) == Some(c"RAM:other"));
        if say {
            let mut drawer = [0u8; 64];
            println!("  reaction window: getfile drawer {:?} file {:?}", top.GetAttrString(StringAttr::GETFILE_Drawer, filed, &mut drawer), top.GetAttrString(StringAttr::GETFILE_File, filed, &mut buffer));
        }

        // The label lists: read where they are, taken back to be changed, replaced.
        ensure!(intuition.GetAttr(Attr::CHOOSER_Selected, &top, chosen) == Some(1));
        ensure!(intuition.SetGadgetAttrsA(&mut top, chosen, [ObjectTag::CHOOSER_Selected(2)]).is_some() && intuition.SetGadgetAttrsA(&mut top, chosen, [ObjectTag::CHOOSER_Selected(3)]).is_none());
        ensure!(intuition.GetAttr(Attr::CHOOSER_Selected, &top, chosen) == Some(2));
        ensure!(matches!(top.labels(chosen), Some(Labels::Chooser(list)) if list.len() == 3) && top.labels(pressed).is_none());
        let Some(Labels::Chooser(mut list)) = top.take_labels(chosen) else { return Err("no list back".into()) };
        ensure!(top.labels(chosen).is_none() && top.take_labels(chosen).is_none());
        ensure!(intuition.SetGadgetAttrsA(&mut top, chosen, [ObjectTag::CHOOSER_Selected(1)]).is_none());
        ensure!(list.AddTail(choosers.AllocChooserNodeA(c"Juice").ok_or("no node")?).is_ok() && list.len() == 4);
        ensure!(intuition.SetGadgetAttrsA(&mut top, chosen, [ObjectTag::CHOOSER_Selected(3), ObjectTag::CHOOSER_Labels(list)]).is_some());
        ensure!(intuition.GetAttr(Attr::CHOOSER_Selected, &top, chosen) == Some(3));
        // A new list in place of one attached: the old one is detached and freed, the choice starts over.
        ensure!(intuition.SetGadgetAttrsA(&mut top, chosen, [ObjectTag::CHOOSER_Labels(choices(&[c"Only"]).ok_or("no list")?)]).is_some());
        ensure!(intuition.GetAttr(Attr::CHOOSER_Selected, &top, chosen) == Some(0) && matches!(top.labels(chosen), Some(Labels::Chooser(list)) if list.len() == 1));
        ensure!(intuition.SetGadgetAttrsA(&mut top, chosen, [ObjectTag::CLICKTAB_Labels(tabs(&[0]).ok_or("no list")?)]).is_none());
        ensure!(intuition.GetAttr(Attr::CLICKTAB_Current, &top, tabbed) == Some(1));
        ensure!(intuition.SetGadgetAttrsA(&mut top, tabbed, [ObjectTag::CLICKTAB_Current(2)]).is_some() && intuition.SetGadgetAttrsA(&mut top, tabbed, [ObjectTag::CLICKTAB_Current(3)]).is_none());
        ensure!(intuition.GetAttr(Attr::CLICKTAB_Current, &top, tabbed) == Some(2));
        ensure!(intuition.SetGadgetAttrsA(&mut top, tabbed, [ObjectTag::CLICKTAB_Labels(tabs(&[0, 1]).ok_or("no list")?)]).is_some() && intuition.GetAttr(Attr::CLICKTAB_Current, &top, tabbed) == Some(0));

        ensure!(intuition.GetAttr(Attr::LISTBROWSER_Selected, &top, listed) == Some(2));
        ensure!(intuition.SetGadgetAttrsA(&mut top, listed, [ObjectTag::LISTBROWSER_Selected(Some(4)), ObjectTag::LISTBROWSER_MakeVisible(4)]).is_some() && intuition.GetAttr(Attr::LISTBROWSER_Selected, &top, listed) == Some(4));
        ensure!(intuition.SetGadgetAttrsA(&mut top, listed, [ObjectTag::LISTBROWSER_Selected(Some(5))]).is_none() && intuition.SetGadgetAttrsA(&mut top, listed, [ObjectTag::LISTBROWSER_Top(5)]).is_none());
        ensure!(intuition.SetGadgetAttrsA(&mut top, listed, [ObjectTag::LISTBROWSER_Selected(None)]).is_some());
        let none = intuition.GetAttr(Attr::LISTBROWSER_Selected, &top, listed);
        ensure!(none.is_some_and(|none| none as i16 == -1));
        ensure!(order(top.labels(listed)) == [4, 1, 3, 2, 5]);
        ensure!(v39.DoGadgetMethodA(&mut top, pressed, Method::LBM_SORT { lbs_Column: 0, reverse: false }).is_none());
        ensure!(v39.DoGadgetMethodA(&mut top, listed, Method::WM_CLOSE).is_none() && top.window().is_some());
        if has_columns {
            ensure!(v39.DoGadgetMethodA(&mut top, listed, Method::LBM_SORT { lbs_Column: 2, reverse: false }).is_none());
            ensure!(v39.DoGadgetMethodA(&mut top, listed, Method::LBM_SORT { lbs_Column: 0, reverse: false }).is_some());
            ensure!(order(top.labels(listed)) == [1, 2, 3, 4, 5]);
            ensure!(v39.DoGadgetMethodA(&mut top, listed, Method::LBM_SORT { lbs_Column: 0, reverse: true }).is_some());
            ensure!(order(top.labels(listed)) == [5, 4, 3, 2, 1]);
            ensure!(intuition.SetGadgetAttrsA(&mut top, listed, [ObjectTag::LISTBROWSER_SortColumn(1)]).is_some() && intuition.SetGadgetAttrsA(&mut top, listed, [ObjectTag::LISTBROWSER_SortColumn(2)]).is_none());
            let narrow = listbrowsers.NewList().and_then(|mut list| list.AddTail(listbrowsers.AllocListBrowserNodeA(&[c"one"])?).ok().map(|()| list)).ok_or("no list")?;
            ensure!(intuition.SetGadgetAttrsA(&mut top, listed, [ObjectTag::LISTBROWSER_Labels(narrow)]).is_none() && order(top.labels(listed)).len() == 5);
        } else {
            ensure!(v39.DoGadgetMethodA(&mut top, listed, Method::LBM_SORT { lbs_Column: 0, reverse: false }).is_none());
        }
        ensure!(intuition.SetGadgetAttrsA(&mut top, listed, [ObjectTag::LISTBROWSER_Labels(rows(&[(c"x", 8), (c"y", 9)]).ok_or("no list")?)]).is_some() && order(top.labels(listed)) == [8, 9]);

        // A child added to the living group: layout.gadget 47, through SetGadgetAttrsA only.
        ensure!(intuition.SetAttrsA(&mut top, grouped, [ObjectTag::LAYOUT_AddChild(plain().ok_or("no button")?)]).is_none());
        let late = plain().ok_or("no button")?;
        let added = late.handle();
        let grown = intuition.SetGadgetAttrsA(&mut top, grouped, [ObjectTag::LAYOUT_AddChild(late), ObjectTag::CHILD_WeightedHeight(0)]);
        ensure!(grown.is_some() == (layouts.version() >= 47));
        if grown.is_some() {
            ensure!(top.DoMethodA(window, Method::WM_RETHINK).is_some());
            ensure!(intuition.SetGadgetAttrsA(&mut top, added, [ObjectTag::GA_Text(c"Added")]).is_some() && intuition.GetAttr(Attr::GA_ID, &top, added) == Some(99));
        } else {
            ensure!(intuition.GetAttr(Attr::GA_ID, &top, added).is_none());
        }
        while top.WM_HANDLEINPUT().is_some() {}

        // Iconified and back, closed and open again: the lent window goes and returns.
        let iconified = top.DoMethodA(window, Method::WM_ICONIFY);
        let gone = top.window().is_none();
        if say {
            println!("  reaction window: WM_ICONIFY gave {iconified:?}, window {}", if gone { "closed" } else { "still open" });
        }
        ensure!(iconified.is_some() && gone == (intuition.GetAttr(Attr::WINDOW_SigMask, &top, window).map(|mask| mask & !port_signal) == Some(0)));
        for _ in 0..10 {
            while top.WM_HANDLEINPUT().is_some() {}
            dos.Delay(1);
        }
        let back = top.WM_OPEN().ok_or("WM_OPEN after WM_ICONIFY failed")?.as_raw();
        // SAFETY: the window is open; the strip went with the first window's guard.
        ensure!(!gone || unsafe { (*back.as_ptr()).MenuStrip.is_null() });
        ensure!(top.DoMethodA(window, Method::WM_CLOSE).is_some() && top.window().is_none());
        ensure!(intuition.GetAttr(Attr::WINDOW_SigMask, &top, window).is_some_and(|mask| mask & !port_signal == 0) && top.WM_HANDLEINPUT().is_none());
        ensure!(intuition.SetAttrsA(&mut top, window, [ObjectTag::WINDOW_Position(Position::TopLeft)]).is_some());
        ensure!(top.WM_OPEN().is_some());
        let mut menus = gadtools.CreateMenusA(&MENU, &[]).map_err(|code| format!("CreateMenusA: {code}"))?;
        ensure!(gadtools.LayoutMenusA(&mut menus, &vi, &[]) && top.SetMenuStrip(menus).is_ok());
        // Disposed of while open, with its menus on: the window closes, the
        // objects go, then the lists, the texts and the port.
        intuition.DisposeObject(top);
        // A handle outlives its object harmlessly: no object takes it.
        let other = intuition.NewObjectA(button_class, []).ok_or("no button")?;
        ensure!(intuition.GetAttr(Attr::GA_ID, &other, pressed).is_none() && intuition.GetAttr(Attr::GA_ID, &other, window).is_none());
        Ok(())
    })
}

/// A menu for the window object.
static MENU: [amiga_sys::gadtools::NewMenu<'static>; 3] = [
    amiga_sys::gadtools::NewMenu::new(t::NM_TITLE as u8, c"Project", None, 0, 0, 1),
    amiga_sys::gadtools::NewMenu::new(t::NM_ITEM as u8, c"Quit", Some(c"Q"), 0, 0, 2),
    amiga_sys::gadtools::NewMenu::END,
];
