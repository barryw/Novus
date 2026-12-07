//! gadtools.library: a window on the Workbench screen with one gadget of
//! every kind and a menu strip, built, changed, swapped and torn down by the
//! reviewed methods alone. Nothing is clicked: values are set and read back.

use crate::Check;
use amiga_sys::gadtools::{BevelTag, Frame, Freedom, Gadget, GadgetList, GadgetTag, GetTag, Kind, MenuTag, NewGadget, NewMenu, Place, VisualInfo};
use amiga_sys::intuition::{FULLMENUNUM, ITEMNUM, MENUNUM, SUBNUM, Screen, TextAttr, Window, WindowTag};
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Gadtools, Intuition};

const NOITEM: u16 = t::NOITEM as u16;
const NOSUB: u16 = t::NOSUB as u16;
const CHECKED: u16 = t::CHECKED as u16;
const ENABLED: u16 = t::ITEMENABLED as u16;
const ITEM: u8 = t::NM_ITEM as u8;
const SUB: u8 = t::NM_SUB as u8;
const TITLE: u8 = t::NM_TITLE as u8;

/// Style Guide menus: command keys, an ellipsis, bars, a sub-menu, a toggle,
/// three mutually exclusive items, a disabled item and a disabled menu.
const MENU: [NewMenu<'static>; 17] = [
    NewMenu::new(TITLE, c"Project", None, 0, 0, 100),
    NewMenu::new(ITEM, c"New", Some(c"N"), 0, 0, 1),
    NewMenu::new(ITEM, c"Open...", Some(c"O"), 0, 0, 2),
    NewMenu::new(ITEM, c"Save", Some(c"S"), t::NM_ITEMDISABLED as u16, 0, 3),
    NewMenu::barlabel(ITEM),
    NewMenu::new(ITEM, c"Print", None, 0, 0, 4),
    NewMenu::new(SUB, c"Draft", Some(c"P"), 0, 0, 41),
    NewMenu::barlabel(SUB),
    NewMenu::new(SUB, c"Letter quality", None, 0, 0, 42),
    NewMenu::new(ITEM, c"Quit", Some(c"Q"), 0, 0, 5),
    NewMenu::new(TITLE, c"Settings", None, 0, 0, 200),
    NewMenu::new(ITEM, c"Create icons?", None, (t::CHECKIT | t::MENUTOGGLE | t::CHECKED) as u16, 0, 6),
    NewMenu::new(ITEM, c"Small", None, (t::CHECKIT | t::CHECKED) as u16, !0b0010, 7),
    NewMenu::new(ITEM, c"Medium", None, t::CHECKIT as u16, !0b0100, 8),
    NewMenu::new(ITEM, c"Large", None, t::CHECKIT as u16, !0b1000, 9),
    NewMenu::new(TITLE, c"Off", None, t::NM_MENUDISABLED as u16, 0, 300),
    NewMenu::new(ITEM, c"Never", None, 0, 0, 10),
];

/// The gadgets of one list, one of every kind.
struct Set<'l> {
    button: Gadget<'l>,
    checkbox: Gadget<'l>,
    integer: Gadget<'l>,
    listview: Gadget<'l>,
    mx: Gadget<'l>,
    number: Gadget<'l>,
    cycle: Gadget<'l>,
    palette: Gadget<'l>,
    scroller: Gadget<'l>,
    slider: Gadget<'l>,
    string: Gadget<'l>,
    text: Gadget<'l>,
}

/// One gadget of every kind, in two columns of rows `row` pixels apart,
/// `width` wide.
fn build<'l, 'v>(gadtools: &Gadtools, list: &'l GadgetList<'v>, vi: &'v VisualInfo<'v>, font: TextAttr<'_>, window: &Window<'_>, width: i16) -> Option<Set<'l>> {
    let row = font.ta_YSize as i16 + 6;
    let place = |column: i16, line: i16, id: u16, text: Option<&'static core::ffi::CStr>| NewGadget {
        ng_LeftEdge: i16::from(window.border_left()) + 70 + column * (width + 80),
        ng_TopEdge: i16::from(window.border_top()) + 4 + line * (row + 2),
        ng_Width: width,
        ng_Height: row,
        ng_GadgetText: text,
        ng_TextAttr: font,
        ng_GadgetID: id,
        ng_Flags: 0,
        ng_VisualInfo: vi,
        ng_UserData: u32::from(id) * 1000,
    };
    let rows = [c"one", c"two", c"three", c"four", c"five"];
    let choices = [c"First", c"Second", c"Third"];
    let button = gadtools.CreateGadgetA(Kind::Button, list, &NewGadget { ng_Flags: t::PLACETEXT_IN, ..place(0, 0, 1, Some(c"_Button")) }, &[GadgetTag::GT_Underscore(b'_')])?;
    let checkbox = gadtools.CreateGadgetA(Kind::Checkbox, list, &place(0, 1, 2, Some(c"Check")), &[GadgetTag::GTCB_Checked(true), GadgetTag::GTCB_Scaled(true)])?;
    let integer = gadtools.CreateGadgetA(Kind::Integer, list, &place(0, 2, 3, Some(c"Integer")), &[GadgetTag::GTIN_Number(-12), GadgetTag::GTIN_MaxChars(8), GadgetTag::GA_TabCycle(true)])?;
    let string = gadtools.CreateGadgetA(Kind::String, list, &place(0, 3, 12, Some(c"String")), &[GadgetTag::GTST_String(c"0123456789abcdef"), GadgetTag::GTST_MaxChars(10), GadgetTag::GA_Immediate(true)])?;
    let cycle = gadtools.CreateGadgetA(Kind::Cycle, list, &place(0, 4, 7, Some(c"Cycle")), &[GadgetTag::GTCY_Labels(&choices), GadgetTag::GTCY_Active(1)])?;
    let number = gadtools.CreateGadgetA(Kind::Number, list, &place(0, 5, 6, Some(c"Number")), &[GadgetTag::GTNM_Number(1234), GadgetTag::GTNM_Border(true)])?;
    let text = gadtools.CreateGadgetA(Kind::Text, list, &place(0, 6, 13, Some(c"Text")), &[GadgetTag::GTTX_Text(c"shown"), GadgetTag::GTTX_Border(true)])?;
    let slider = gadtools.CreateGadgetA(Kind::Slider, list, &place(0, 7, 11, Some(c"Slider")), &[GadgetTag::GTSL_Min(-5), GadgetTag::GTSL_Max(20), GadgetTag::GTSL_Level(99), GadgetTag::GA_RelVerify(true), GadgetTag::PGA_Freedom(Freedom::Horizontal)])?;
    let scroller = gadtools.CreateGadgetA(Kind::Scroller, list, &place(0, 8, 9, Some(c"Scroller")), &[GadgetTag::GTSC_Top(3), GadgetTag::GTSC_Total(50), GadgetTag::GTSC_Visible(10), GadgetTag::GTSC_Arrows(16), GadgetTag::GA_Immediate(true)])?;
    let palette = gadtools.CreateGadgetA(Kind::Palette, list, &place(0, 9, 8, Some(c"Palette")), &[GadgetTag::GTPA_Depth(1), GadgetTag::GTPA_Color(1), GadgetTag::GTPA_IndicatorWidth(20)])?;
    let listview = gadtools.CreateGadgetA(
        Kind::ListView,
        list,
        &NewGadget { ng_Height: row * 5, ..place(1, 0, 4, None) },
        &[GadgetTag::GTLV_Labels(&rows), GadgetTag::GTLV_Selected(Some(4)), GadgetTag::GTLV_ShowSelected(), GadgetTag::GTLV_Top(1), GadgetTag::GTLV_ScrollWidth(18), GadgetTag::GTLV_ReadOnly(false), GadgetTag::LAYOUTA_Spacing(1), GadgetTag::GA_Disabled(false)],
    )?;
    let mx = gadtools.CreateGadgetA(
        Kind::Mx,
        list,
        &NewGadget { ng_Flags: t::PLACETEXT_RIGHT, ..place(1, 6, 5, Some(c"Mx")) },
        &[GadgetTag::GTMX_Labels(&choices), GadgetTag::GTMX_Active(2), GadgetTag::GTMX_Spacing(2), GadgetTag::GTMX_Scaled(false), GadgetTag::GTMX_TitlePlace(Place::Above)],
    )?;
    Some(Set { button, checkbox, integer, listview, mx, number, cycle, palette, scroller, slider, string, text })
}

/// A whole life of a GadTools window: gadgets of every kind and menus, their
/// values set and read back, the gadget set and the strip swapped once.
fn round(exec: &Exec, intuition: &Intuition, gadtools: &Gadtools, screen: &Screen<'_>, first: bool) -> Check {
    let vi = gadtools.GetVisualInfoA(screen).ok_or("no visual info")?;
    let font = screen.font().ok_or("the screen has no font")?;
    let idcmp = t::IDCMP_CLOSEWINDOW | t::IDCMP_REFRESHWINDOW | t::IDCMP_MENUPICK | t::BUTTONIDCMP | t::CHECKBOXIDCMP | t::INTEGERIDCMP
        | t::LISTVIEWIDCMP | t::MXIDCMP | t::CYCLEIDCMP | t::PALETTEIDCMP | t::SCROLLERIDCMP | t::SLIDERIDCMP | t::STRINGIDCMP;
    let height = (font.ta_YSize + 8) * 11;
    let window = intuition
        .OpenWindowTagList(&[
            WindowTag::Screen(screen), WindowTag::Title(c"novus gadtools check"), WindowTag::Left(20), WindowTag::Top(12),
            WindowTag::InnerWidth(520), WindowTag::InnerHeight(height), WindowTag::IDCMP(idcmp), WindowTag::DragBar(true),
            WindowTag::DepthGadget(true), WindowTag::CloseGadget(true), WindowTag::SizeGadget(true), WindowTag::SmartRefresh(true),
            WindowTag::NewLookMenus(true),
        ])
        .ok_or("no window")?;
    ensure!(window.inner_width() == 520 && window.inner_height() == height as i16);
    ensure!(window.border_top() > 0 && window.border_left() > 0 && window.border_right() > 0 && window.border_bottom() > 0);
    ensure!(window.width() == 520 + i16::from(window.border_left()) + i16::from(window.border_right()));
    ensure!(screen.bar_height() > 0 && screen.wbor_top() > 0 && screen.wbor_left() > 0 && screen.wbor_right() > 0 && screen.wbor_bottom() > 0);
    let _: (i16, i16) = (window.mouse_x(), window.mouse_y());
    // SAFETY: the window is open; fields of it are read.
    let raw = |read: fn(&t::Window) -> usize| read(unsafe { window.as_raw().as_ref() });

    // Menus: what a malformed array gets, then the real ones.
    let bad: [&[NewMenu<'_>]; 6] = [
        &[],
        &[NewMenu::END],
        &[NewMenu::new(TITLE, c"No end", None, 0, 0, 0), NewMenu::new(ITEM, c"Item", None, 0, 0, 0)],
        &[NewMenu::new(ITEM, c"No title", None, 0, 0, 0), NewMenu::END],
        &[NewMenu::new(TITLE, c"Empty", None, 0, 0, 0), NewMenu::END],
        &[NewMenu::new(TITLE, c"Sub first", None, 0, 0, 0), NewMenu::new(SUB, c"Sub", None, 0, 0, 0), NewMenu::END],
    ];
    for array in bad {
        ensure!(gadtools.CreateMenusA(array, &[]).err() == Some(t::GTMENU_INVALID));
    }
    ensure!(gadtools.CreateMenusA(&[NewMenu::new(TITLE, c"T", None, 0, 0, 0), NewMenu::new(ITEM, c"I", Some(c""), 0, 0, 0), NewMenu::END], &[]).is_err());
    let mut array = MENU.to_vec();
    array.push(NewMenu::END);
    let mut menus = gadtools.CreateMenusA(&array, &[MenuTag::GTMN_FrontPen(1)]).map_err(|code| format!("CreateMenusA: {code}"))?;
    // Not laid out: no strip.
    ensure!(intuition.SetMenuStrip(&window, &menus).is_none() && raw(|window| window.MenuStrip as usize) == 0);
    ensure!(gadtools.LayoutMenusA(&mut menus, &vi, &[MenuTag::GTMN_NewLookMenus(true)]));
    // Never set: not to be reset.
    ensure!(intuition.ResetMenuStrip(&window, &menus).is_none());
    let (small, medium, large, icons) = (FULLMENUNUM(1, 1, NOSUB), FULLMENUNUM(1, 2, NOSUB), FULLMENUNUM(1, 3, NOSUB), FULLMENUNUM(1, 0, NOSUB));
    {
        let strip = intuition.SetMenuStrip(&window, &menus).ok_or("no strip")?;
        ensure!(raw(|window| window.MenuStrip as usize) == menus.as_raw().as_ptr() as usize);
        ensure!(intuition.SetMenuStrip(&window, &menus).is_none());
        // The items are where the array put them, with their user data and flags.
        let save = FULLMENUNUM(0, 2, NOSUB);
        ensure!((MENUNUM(save), ITEMNUM(save), SUBNUM(save)) == (0, 2, NOSUB));
        let item = |number| intuition.ItemAddress(&menus, number);
        ensure!(item(FULLMENUNUM(0, 0, NOSUB)).map(|item| item.user_data()) == Some(1));
        ensure!(item(save).map(|item| (item.user_data(), item.flags() & ENABLED)) == Some((3, 0)));
        ensure!(item(FULLMENUNUM(0, 4, 0)).map(|item| item.user_data()) == Some(41) && item(FULLMENUNUM(0, 4, 2)).map(|item| item.user_data()) == Some(42));
        ensure!(item(icons).map(|item| item.flags() & (CHECKED | t::MENUTOGGLE as u16 | t::CHECKIT as u16)) == Some(CHECKED | t::MENUTOGGLE as u16 | t::CHECKIT as u16));
        ensure!(item(small).map(|item| (item.flags() & CHECKED, item.mutual_exclude())) == Some((CHECKED, !0b0010)));
        ensure!(item(medium).map(|item| item.flags() & CHECKED) == Some(0));
        if first {
            // The Autodoc does not say what NextSelect holds before the user picks anything.
            println!("ndk: gadtools: NextSelect of an item never picked: {:#06x}", item(large).map_or(0, |item| item.next_select()));
        }
        ensure!(menus.menu_user_data(0) == Some(100) && menus.menu_user_data(2) == Some(300) && menus.menu_user_data(3).is_none() && menus.menu_user_data(32).is_none());
        // What the strip does not have: a clean refusal.
        for missing in [t::MENUNULL as u16, FULLMENUNUM(3, 0, NOSUB), FULLMENUNUM(0, 6, NOSUB), FULLMENUNUM(0, 4, 3), FULLMENUNUM(0, 0, 0), FULLMENUNUM(0, NOITEM, 0)] {
            ensure!(item(missing).is_none() && !intuition.OnMenu(&strip, missing) && !intuition.OffMenu(&strip, missing));
        }
        ensure!(item(FULLMENUNUM(0, NOITEM, NOSUB)).is_none());
        // OnMenu and OffMenu: an item, a sub-item and a whole menu.
        ensure!(intuition.OnMenu(&strip, save) && item(save).map(|item| item.flags() & ENABLED) == Some(ENABLED));
        ensure!(intuition.OffMenu(&strip, save) && item(save).map(|item| item.flags() & ENABLED) == Some(0));
        ensure!(intuition.OffMenu(&strip, FULLMENUNUM(0, 4, 0)) && item(FULLMENUNUM(0, 4, 0)).map(|item| item.flags() & ENABLED) == Some(0));
        ensure!(intuition.OnMenu(&strip, FULLMENUNUM(0, 4, 0)) && item(FULLMENUNUM(0, 4, 0)).map(|item| item.flags() & ENABLED) == Some(ENABLED));
        // SAFETY: the menus are alive; the flags of their third `Menu` are read.
        let third = || unsafe { (*(*(*menus.as_raw().as_ptr()).NextMenu).NextMenu).Flags } & t::MENUENABLED as u16;
        ensure!(third() == 0 && intuition.OnMenu(&strip, FULLMENUNUM(2, NOITEM, NOSUB)) && third() != 0);
        ensure!(intuition.OffMenu(&strip, FULLMENUNUM(2, NOITEM, NOSUB)) && third() == 0);
        intuition.ClearMenuStrip(strip);
    }
    ensure!(raw(|window| window.MenuStrip as usize) == 0);
    // The C procedure: clear, change CHECKED, reset. "Large" excludes the other two sizes.
    let excluded = menus.item_mut(large).ok_or("no item")?.mutual_exclude();
    for (ordinal, number) in [(1, small), (2, medium), (3, large)] {
        let mut item = menus.item_mut(number).ok_or("no item")?;
        let flags = item.flags();
        item.set_flags(if number == large { flags | CHECKED } else if excluded & (1 << ordinal) != 0 { flags & !CHECKED } else { flags });
    }
    let mut toggle = menus.item_mut(icons).ok_or("no item")?;
    // Only CHECKED and ITEMENABLED change: the rest of the word given is ignored.
    toggle.set_flags(!CHECKED);
    ensure!(toggle.flags() & (CHECKED | t::CHECKIT as u16 | t::MENUTOGGLE as u16 | t::HIGHFLAGS as u16) == t::CHECKIT as u16 | t::MENUTOGGLE as u16 | t::HIGHCOMP as u16);
    ensure!(menus.item_mut(FULLMENUNUM(1, 4, NOSUB)).is_none() && menus.item_mut(FULLMENUNUM(1, NOITEM, NOSUB)).is_none());
    let strip = intuition.ResetMenuStrip(&window, &menus).ok_or("strip not reset")?;
    // SAFETY: the items are alive; their real flags are read.
    let checked = |number| intuition.ItemAddress(&menus, number).map(|item| unsafe { item.as_raw().as_ref().Flags } & CHECKED != 0);
    ensure!((checked(small), checked(medium), checked(large), checked(icons)) == (Some(false), Some(false), Some(true), Some(false)));
    ensure!(raw(|window| window.MenuStrip as usize) == menus.as_raw().as_ptr() as usize);
    // Replace the strip: clear, attach the new one, free the old one.
    let renamed = [NewMenu::new(TITLE, c"Recent", None, 0, 0, 0), NewMenu::new(ITEM, c"RAM:one", Some(c"1"), 0, 0, 11), NewMenu::END];
    let mut recent = gadtools.CreateMenusA(&renamed, &[]).map_err(|code| format!("CreateMenusA: {code}"))?;
    ensure!(gadtools.LayoutMenusA(&mut recent, &vi, &[]));
    intuition.ClearMenuStrip(strip);
    let strip = intuition.SetMenuStrip(&window, &recent).ok_or("no second strip")?;
    gadtools.FreeMenus(menus);
    ensure!(raw(|window| window.MenuStrip as usize) == recent.as_raw().as_ptr() as usize);
    ensure!(intuition.ItemAddress(&recent, FULLMENUNUM(0, 0, NOSUB)).map(|item| item.user_data()) == Some(11));
    ensure!(intuition.OffMenu(&strip, FULLMENUNUM(0, 0, NOSUB)) && !intuition.OffMenu(&strip, FULLMENUNUM(0, 1, NOSUB)));

    // Gadgets. A tag of another kind, a value out of range and a size of zero are refused and leave the list usable.
    let list = gadtools.CreateContext().ok_or("no context")?;
    let plain = NewGadget { ng_LeftEdge: 300, ng_TopEdge: 150, ng_Width: 60, ng_Height: 12, ng_GadgetText: None, ng_TextAttr: font, ng_GadgetID: 99, ng_Flags: 0, ng_VisualInfo: &vi, ng_UserData: 0 };
    ensure!(gadtools.CreateGadgetA(Kind::Button, &list, &plain, &[GadgetTag::GTCB_Checked(true)]).is_none());
    ensure!(gadtools.CreateGadgetA(Kind::Cycle, &list, &plain, &[]).is_none());
    ensure!(gadtools.CreateGadgetA(Kind::Cycle, &list, &plain, &[GadgetTag::GTCY_Labels(&[])]).is_none());
    ensure!(gadtools.CreateGadgetA(Kind::Cycle, &list, &plain, &[GadgetTag::GTCY_Labels(&[c"a"]), GadgetTag::GTCY_Active(1)]).is_none());
    ensure!(gadtools.CreateGadgetA(Kind::Mx, &list, &plain, &[GadgetTag::GTMX_Labels(&[c"a"]), GadgetTag::GTMX_Active(1)]).is_none());
    ensure!(gadtools.CreateGadgetA(Kind::ListView, &list, &plain, &[GadgetTag::GTLV_Labels(&[c"a"]), GadgetTag::GTLV_Selected(Some(1))]).is_none());
    ensure!(gadtools.CreateGadgetA(Kind::Slider, &list, &plain, &[GadgetTag::GTSL_Min(5), GadgetTag::GTSL_Max(5)]).is_none());
    ensure!(gadtools.CreateGadgetA(Kind::Scroller, &list, &plain, &[GadgetTag::GTSC_Visible(0)]).is_none());
    ensure!(gadtools.CreateGadgetA(Kind::Scroller, &list, &plain, &[GadgetTag::GTSC_Top(-1)]).is_none());
    ensure!(gadtools.CreateGadgetA(Kind::Palette, &list, &plain, &[GadgetTag::GTPA_Depth(9)]).is_none());
    ensure!(gadtools.CreateGadgetA(Kind::Palette, &list, &plain, &[GadgetTag::GTPA_Depth(2), GadgetTag::GTPA_Color(4)]).is_none());
    ensure!(gadtools.CreateGadgetA(Kind::String, &list, &plain, &[GadgetTag::GTST_MaxChars(0)]).is_none());
    ensure!(gadtools.CreateGadgetA(Kind::Button, &list, &NewGadget { ng_Width: 0, ..plain }, &[]).is_none());
    ensure!(gadtools.CreateGadgetA(Kind::Text, &list, &plain, &[GadgetTag::GTTX_Text(c"x"); 25]).is_none());
    let set = build(gadtools, &list, &vi, font, &window, 120).ok_or("a gadget was not created")?;
    for (gadget, kind, id) in [
        (&set.button, Kind::Button, 1), (&set.checkbox, Kind::Checkbox, 2), (&set.integer, Kind::Integer, 3), (&set.listview, Kind::ListView, 4),
        (&set.mx, Kind::Mx, 5), (&set.number, Kind::Number, 6), (&set.cycle, Kind::Cycle, 7), (&set.palette, Kind::Palette, 8),
        (&set.scroller, Kind::Scroller, 9), (&set.slider, Kind::Slider, 11), (&set.string, Kind::String, 12), (&set.text, Kind::Text, 13),
    ] {
        ensure!(gadget.kind() == kind && gadget.gadget_id() == id && gadget.user_data() == u32::from(id) * 1000);
    }
    let row = font.ta_YSize as i16 + 6;
    ensure!((set.button.left_edge(), set.button.top_edge(), set.button.width(), set.button.height()) == (i16::from(window.border_left()) + 70, i16::from(window.border_top()) + 4, 120, row));
    ensure!(set.text.top_edge() == i16::from(window.border_top()) + 4 + 6 * (row + 2) && set.text.width() == 120);
    // The string was cut to its ten characters; a short buffer cuts the copy.
    let mut buffer = [0u8; 32];
    ensure!(set.string.string(&mut buffer) == Some(c"0123456789") && set.string.string(&mut buffer[..4]) == Some(c"012"));
    ensure!(set.integer.string(&mut buffer) == Some(c"-12") && set.button.string(&mut buffer).is_none() && set.string.string(&mut []).is_none());

    // A window that asks for no refresh events cannot have GadTools gadgets.
    {
        let careless = intuition.OpenWindowTagList(&[WindowTag::Screen(screen), WindowTag::Width(60), WindowTag::Height(30), WindowTag::NoCareRefresh(true)]).ok_or("no window")?;
        ensure!(intuition.AddGList(&careless, &list, !0).is_none());
    }
    let first_gadget = raw(|window| window.FirstGadget as usize);
    let mut gadgets = intuition.AddGList(&window, &list, !0).ok_or("the gadgets were not added")?;
    // In a window: no second list, no more gadgets, no plain GetMsg; nothing GadTools before GT_RefreshWindow.
    ensure!(intuition.AddGList(&window, &list, !0).is_none() && gadtools.CreateGadgetA(Kind::Button, &list, &plain, &[]).is_none());
    ensure!(window.get_msg().is_none() && gadtools.GT_GetIMsg(&gadgets).is_none());
    ensure!(!gadtools.GT_SetGadgetAttrsA(&set.checkbox, &gadgets, &[GadgetTag::GTCB_Checked(false)]));
    intuition.RefreshGList(&gadgets);
    gadtools.GT_RefreshWindow(&gadgets);
    ensure!(gadtools.DrawBevelBoxA(&window, 300, 150, 100, 20, &[BevelTag::GT_VisualInfo(&vi), BevelTag::GTBB_Recessed(), BevelTag::GTBB_FrameType(Frame::Ridge)]));
    ensure!(gadtools.DrawBevelBoxA(&window, 410, 150, 1, 1, &[BevelTag::GT_VisualInfo(&vi)]));
    ensure!(!gadtools.DrawBevelBoxA(&window, 300, 150, 100, 20, &[BevelTag::GTBB_Recessed()]) && !gadtools.DrawBevelBoxA(&window, 300, 150, 0, 20, &[BevelTag::GT_VisualInfo(&vi)]));
    // The refresh every IDCMP_REFRESHWINDOW asks for; drawing is all that happens inside.
    {
        let refresh = gadtools.GT_BeginRefresh(&mut gadgets);
        ensure!(window.flags() & t::WFLG_WINDOWREFRESH != 0);
        intuition.RefreshWindowFrame(&window);
        ensure!(intuition.SetMenuStrip(&window, &recent).is_none() && !intuition.OnMenu(&strip, FULLMENUNUM(0, 0, NOSUB)));
        ensure!(gadtools.DrawBevelBoxA(&window, 300, 150, 100, 20, &[BevelTag::GT_VisualInfo(&vi)]));
        gadtools.GT_EndRefresh(refresh);
    }
    ensure!(window.flags() & t::WFLG_WINDOWREFRESH == 0);
    // A refresh whose guard is forgotten is ended by the next call on the gadgets.
    std::mem::forget(gadtools.GT_BeginRefresh(&mut gadgets));
    ensure!(window.flags() & t::WFLG_WINDOWREFRESH != 0);
    intuition.RefreshGList(&gadgets);
    ensure!(window.flags() & t::WFLG_WINDOWREFRESH == 0);

    // Attributes: set each, then read back where GadTools can be asked.
    let v39 = gadtools.v39();
    let set_to = |gadget: &Gadget<'_>, tags: &[GadgetTag<'_>]| gadtools.GT_SetGadgetAttrsA(gadget, &gadgets, tags);
    // One attribute read back; `None` before V39 and when GadTools gives none.
    macro_rules! read {
        ($gadget:expr, $tag:ident) => {
            v39.as_ref().and_then(|v39| {
                let mut value = 0xDEAD_BEEF;
                (v39.GT_GetGadgetAttrsA($gadget, &gadgets, &mut [GetTag::$tag(&mut value)]) == 1).then_some(value)
            })
        };
    }
    let is = |value: Option<u32>, wanted: u32| v39.is_none() || value == Some(wanted);
    // As created.
    ensure!(is(read!(&set.checkbox, GTCB_Checked).map(|value| u32::from(value != 0)), 1) && is(read!(&set.cycle, GTCY_Active), 1));
    ensure!(is(read!(&set.mx, GTMX_Active), 2) && is(read!(&set.integer, GTIN_Number), -12i32 as u32) && is(read!(&set.number, GTNM_Number), 1234));
    ensure!(is(read!(&set.slider, GTSL_Level).map(|value| value as u16 as u32), 20) && is(read!(&set.slider, GTSL_Min).map(|value| value as i16 as u32), -5i32 as u32));
    ensure!(is(read!(&set.scroller, GTSC_Top), 3) && is(read!(&set.scroller, GTSC_Total), 50) && is(read!(&set.scroller, GTSC_Visible), 10));
    ensure!(is(read!(&set.listview, GTLV_Selected).map(|value| value as u16 as u32), 4) && is(read!(&set.palette, GTPA_Color), 1));
    // Changed.
    ensure!(set_to(&set.button, &[GadgetTag::GA_Disabled(true)]) && is(read!(&set.button, GA_Disabled).map(|value| u32::from(value != 0)), 1));
    ensure!(set_to(&set.button, &[GadgetTag::GA_Disabled(false)]) && is(read!(&set.button, GA_Disabled), 0));
    ensure!(set_to(&set.checkbox, &[GadgetTag::GTCB_Checked(false)]) && is(read!(&set.checkbox, GTCB_Checked), 0));
    ensure!(set_to(&set.cycle, &[GadgetTag::GTCY_Active(2)]) && is(read!(&set.cycle, GTCY_Active), 2) && !set_to(&set.cycle, &[GadgetTag::GTCY_Active(3)]));
    ensure!(set_to(&set.cycle, &[GadgetTag::GTCY_Labels(&[c"Only", c"Two"])]) && is(read!(&set.cycle, GTCY_Active), 0) && !set_to(&set.cycle, &[GadgetTag::GTCY_Active(2)]));
    ensure!(set_to(&set.mx, &[GadgetTag::GTMX_Active(0)]) && is(read!(&set.mx, GTMX_Active), 0) && !set_to(&set.mx, &[GadgetTag::GTMX_Active(3)]));
    ensure!(set_to(&set.integer, &[GadgetTag::GTIN_Number(4711)]) && is(read!(&set.integer, GTIN_Number), 4711) && set.integer.string(&mut buffer) == Some(c"4711"));
    ensure!(set_to(&set.number, &[GadgetTag::GTNM_Number(-7)]) && is(read!(&set.number, GTNM_Number), -7i32 as u32));
    ensure!(set_to(&set.slider, &[GadgetTag::GTSL_Level(-100)]) && is(read!(&set.slider, GTSL_Level).map(|value| value as i16 as u32), -5i32 as u32));
    ensure!(set_to(&set.slider, &[GadgetTag::GTSL_Level(7)]) && is(read!(&set.slider, GTSL_Level), 7));
    ensure!(set_to(&set.scroller, &[GadgetTag::GTSC_Top(20), GadgetTag::GTSC_Total(100), GadgetTag::GTSC_Visible(25)]));
    ensure!(is(read!(&set.scroller, GTSC_Top), 20) && is(read!(&set.scroller, GTSC_Total), 100) && is(read!(&set.scroller, GTSC_Visible), 25));
    ensure!(!set_to(&set.scroller, &[GadgetTag::GTSC_Visible(0)]) && !set_to(&set.scroller, &[GadgetTag::GTSC_Total(-3)]));
    ensure!(!set_to(&set.palette, &[GadgetTag::GTPA_Color(2)]) && set_to(&set.palette, &[GadgetTag::GTPA_Color(0)]) && is(read!(&set.palette, GTPA_Color), 0));
    ensure!(set_to(&set.string, &[GadgetTag::GTST_String(c"a longer text than fits")]) && set.string.string(&mut buffer) == Some(c"a longer t"));
    ensure!(set_to(&set.string, &[GadgetTag::GTST_String(c"")]) && set.string.string(&mut buffer) == Some(c""));
    // A text that is gone once the call returns: the list owns the copy shown.
    for round in 0..3 {
        let text = std::ffi::CString::new(format!("text number {round}")).map_err(|error| error.to_string())?;
        ensure!(set_to(&set.text, &[GadgetTag::GTTX_Text(&text)]));
        let mut bytes = text.into_bytes_with_nul();
        bytes.fill(b'#');
        std::hint::black_box(&mut bytes);
    }
    // SAFETY: a text gadget of this list; the pointer GadTools shows is read on V39.
    if let Some(v39) = &v39 {
        let mut shown = 0u32;
        let tags = amiga_sys::Tags::new().tag(t::GTTX_Text, &mut shown);
        ensure!(unsafe { amiga_sys::gadtools::GT_GetGadgetAttrsA(v39.as_raw(), set.text.as_raw().as_ptr(), window.as_raw().as_ptr(), std::ptr::null_mut(), tags.as_ptr()) } == 1);
        ensure!(unsafe { std::ffi::CStr::from_ptr(shown as *const _) } == c"text number 2");
    }
    // Rows: fewer than the selected one, none, many. The selection is kept only while its row exists.
    ensure!(set_to(&set.listview, &[GadgetTag::GTLV_Selected(Some(3)), GadgetTag::GTLV_Top(2)]) && is(read!(&set.listview, GTLV_Selected).map(|value| value as u16 as u32), 3));
    ensure!(!set_to(&set.listview, &[GadgetTag::GTLV_Selected(Some(5))]));
    ensure!(set_to(&set.listview, &[GadgetTag::GTLV_Labels(&[c"alpha", c"beta"])]) && is(read!(&set.listview, GTLV_Selected).map(|value| value as u16 as u32), 0xFFFF));
    ensure!(!set_to(&set.listview, &[GadgetTag::GTLV_Selected(Some(2))]) && set_to(&set.listview, &[GadgetTag::GTLV_Selected(Some(1))]));
    ensure!(set_to(&set.listview, &[GadgetTag::GTLV_Labels(&[])]) && !set_to(&set.listview, &[GadgetTag::GTLV_Selected(Some(0))]));
    let names: Vec<std::ffi::CString> = (0..40).map(|row| std::ffi::CString::new(format!("row {row}")).unwrap_or_default()).collect();
    let many: Vec<&std::ffi::CStr> = names.iter().map(|name| name.as_c_str()).collect();
    ensure!(set_to(&set.listview, &[GadgetTag::GTLV_Labels(&many), GadgetTag::GTLV_Selected(Some(39)), GadgetTag::GTLV_Top(30), GadgetTag::GTLV_MakeVisible(39)]));
    ensure!(is(read!(&set.listview, GTLV_Selected).map(|value| value as u16 as u32), 39));
    ensure!(set_to(&set.listview, &[GadgetTag::GTLV_Selected(None)]) == v39.is_some());
    ensure!(set_to(&set.listview, &[GadgetTag::GA_Disabled(true)]) && set_to(&set.mx, &[GadgetTag::GA_Disabled(true)]));
    // Tags that are not the kind's, or not for setting, change nothing.
    ensure!(!set_to(&set.button, &[GadgetTag::GTCB_Checked(true)]) && !set_to(&set.string, &[GadgetTag::GTST_MaxChars(5)]) && !set_to(&set.text, &[GadgetTag::GA_Disabled(true)]));
    ensure!(!set_to(&set.slider, &[GadgetTag::GTSL_Max(3)]) && !set_to(&set.mx, &[GadgetTag::GTMX_Labels(&[c"x"])]));
    if let Some(v39) = &v39 {
        let (mut top, mut total) = (0, 0);
        ensure!(v39.GT_GetGadgetAttrsA(&set.scroller, &gadgets, &mut [GetTag::GTSC_Top(&mut top), GetTag::GTSC_Total(&mut total)]) == 2 && (top, total) == (20, 100));
        ensure!(v39.GT_GetGadgetAttrsA(&set.button, &gadgets, &mut [GetTag::GTSC_Top(&mut top)]) == 0 && v39.GT_GetGadgetAttrsA(&set.text, &gadgets, &mut [GetTag::GA_Disabled(&mut top)]) == 0);
    }
    // Messages go through GadTools; whatever waits is taken and given back.
    let mut seen = 0;
    while let Some(message) = gadtools.GT_GetIMsg(&gadgets) {
        let _ = (message.class(), message.code(), message.qualifier(), message.mouse_x(), message.mouse_y(), message.seconds(), message.micros());
        ensure!(message.gadget().is_none() || message.class() & (t::IDCMP_GADGETUP | t::IDCMP_GADGETDOWN | t::IDCMP_MOUSEMOVE) != 0);
        gadtools.GT_ReplyIMsg(message);
        seen += 1;
        ensure!(seen < 1000);
    }
    ensure!(exec.SetSignal(0, 0) & window.signal_mask() == 0 || window.user_port().is_some());

    // The gadget set is swapped as after a change of size: remove, add the new list, free the old.
    let wider = gadtools.CreateContext().ok_or("no context")?;
    let second = build(gadtools, &wider, &vi, font, &window, 140).ok_or("a gadget was not created")?;
    // A gadget of a list that is not the one in the window is refused.
    ensure!(!set_to(&second.checkbox, &[GadgetTag::GTCB_Checked(false)]));
    intuition.RemoveGList(gadgets);
    ensure!(raw(|window| window.FirstGadget as usize) == first_gadget && window.get_msg().is_none());
    let gadgets = intuition.AddGList(&window, &wider, !0).ok_or("the second list was not added")?;
    gadtools.FreeGadgets(list);
    intuition.RefreshGList(&gadgets);
    gadtools.GT_RefreshWindow(&gadgets);
    ensure!(second.button.width() == 140 && gadtools.GT_SetGadgetAttrsA(&second.text, &gadgets, &[GadgetTag::GTTX_Text(c"second set")]));
    ensure!(gadtools.GT_SetGadgetAttrsA(&second.listview, &gadgets, &[GadgetTag::GTLV_Labels(&[c"only"])]));
    while let Some(message) = gadtools.GT_GetIMsg(&gadgets) {
        gadtools.GT_ReplyIMsg(message);
    }
    if first {
        // The smallest gadgets: the Autodoc names no least size. A list for each, since one GadTools refuses takes no more gadgets.
        intuition.RemoveGList(gadgets);
        let indicator: &[GadgetTag<'_>] = &[GadgetTag::GTPA_Depth(8), GadgetTag::GTPA_IndicatorWidth(20), GadgetTag::GTPA_IndicatorHeight(10)];
        let kinds: [(Kind, i16, i16, &[GadgetTag<'_>]); 19] = [
            (Kind::Button, 1, 1, &[]), (Kind::Checkbox, 1, 1, &[]), (Kind::Integer, 1, 1, &[]), (Kind::ListView, 1, 1, &[GadgetTag::GTLV_ShowSelected()]),
            (Kind::Mx, 1, 1, &[GadgetTag::GTMX_Labels(&[c"a"])]), (Kind::Number, 1, 1, &[]), (Kind::Cycle, 1, 1, &[GadgetTag::GTCY_Labels(&[c"a"])]),
            (Kind::Scroller, 1, 1, &[GadgetTag::GTSC_Arrows(1)]), (Kind::Scroller, 1, 1, &[]), (Kind::Slider, 1, 1, &[]), (Kind::String, 1, 1, &[]), (Kind::Text, 1, 1, &[]),
            (Kind::Palette, 8, 8, &[GadgetTag::GTPA_Depth(1)]), (Kind::Palette, 8, 8, &[GadgetTag::GTPA_Depth(2)]), (Kind::Palette, 32, 16, &[GadgetTag::GTPA_Depth(5)]),
            (Kind::Palette, 64, 64, &[GadgetTag::GTPA_Depth(8)]), (Kind::Palette, 512, 8, &[GadgetTag::GTPA_Depth(8)]), (Kind::Palette, 8, 512, &[GadgetTag::GTPA_Depth(8)]),
            (Kind::Palette, 84, 74, indicator),
        ];
        let mut made = Vec::new();
        for (kind, width, height, tags) in kinds {
            let tiny = gadtools.CreateContext().ok_or("no context")?;
            let small = NewGadget { ng_LeftEdge: 4, ng_TopEdge: 14, ng_Width: width, ng_Height: height, ..plain };
            if kind == Kind::Palette {
                // A palette with less room than 16 pixels a colour is refused, and the list stays usable.
                ensure!(gadtools.CreateGadgetA(kind, &tiny, &NewGadget { ng_Width: width - 1, ..small }, tags).is_none());
                ensure!(gadtools.CreateGadgetA(kind, &tiny, &NewGadget { ng_Height: height - 1, ..small }, tags).is_none());
            }
            let gadget = gadtools.CreateGadgetA(kind, &tiny, &small, tags);
            made.push(gadget.is_some());
            // A list GadTools left incomplete goes into no window.
            let added = intuition.AddGList(&window, &tiny, !0);
            ensure!(added.is_some() == gadget.is_some());
            if let (Some(gadgets), Some(gadget)) = (added, gadget) {
                intuition.RefreshGList(&gadgets);
                gadtools.GT_RefreshWindow(&gadgets);
                ensure!(kind == Kind::Number || kind == Kind::Text || gadtools.GT_SetGadgetAttrsA(&gadget, &gadgets, &[GadgetTag::GA_Disabled(true)]));
                gadtools.GT_SetGadgetAttrsA(&gadget, &gadgets, &[GadgetTag::GA_Disabled(false)]);
            }
        }
        println!("ndk: gadtools: smallest gadgets created: {made:?}");
    }
    Ok(())
}

fn rounds() -> Check {
    let (Ok(gadtools), Ok(intuition)) = (Gadtools::open(37), Intuition::open(37)) else {
        println!("skipped");
        return Ok(());
    };
    let failed = |error: amiga_sys::OpenError| error.to_string();
    let exec = Exec::open(37).map_err(failed)?;
    let dos = Dos::open(37).map_err(failed)?;
    let screen = intuition.LockPubScreen(None).ok_or("no public screen")?;
    let font = screen.font().ok_or("the screen has no font")?;
    ensure!(!font.ta_Name.is_empty() && font.ta_YSize > 0 && screen.width() > 0);
    println!("ndk: gadtools: V{}, font {:?} {}", gadtools.version(), font.ta_Name, font.ta_YSize);
    // Twice to let the system load and cache what it needs, then twenty times with free memory watched.
    round(&exec, &intuition, &gadtools, &screen, true)?;
    round(&exec, &intuition, &gadtools, &screen, false)?;
    dos.Delay(10);
    let mut free = [0u32; 20];
    for free in &mut free {
        round(&exec, &intuition, &gadtools, &screen, false)?;
        dos.Delay(5);
        *free = exec.AvailMem(t::MEMF_ANY);
    }
    println!("ndk: gadtools: free after each round: {free:?}");
    ensure!(free[10..].iter().all(|after| after.abs_diff(free[9]) < 2048));
    ensure!(free[19] + 4096 > free[0]);
    Ok(())
}

pub fn check() -> Check {
    rounds()?;
    // GadTools is closed. A ROM library first opened here keeps its base until memory runs short; an allocation
    // that cannot succeed makes Exec ask for it back, so that the checks after this one measure their own memory.
    let exec = Exec::open(37).map_err(|error| error.to_string())?;
    let before = exec.AvailMem(t::MEMF_ANY);
    ensure!(exec.AllocMem(0x7FFF_FFF0, t::MEMF_ANY).is_none());
    println!("ndk: gadtools: {} bytes came back when memory was asked for after the library was closed", exec.AvailMem(t::MEMF_ANY).wrapping_sub(before) as i32);
    Ok(())
}
