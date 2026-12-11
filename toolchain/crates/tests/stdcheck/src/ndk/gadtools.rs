//! gadtools.library: a window on the Workbench screen with one gadget of
//! every kind and a menu strip, built, changed, swapped and torn down by the
//! reviewed methods alone, from one `App` value that owns the window and
//! what is attached to it. Nothing is clicked: values are set and read back.

use crate::Check;
use amiga_sys::gadtools::{BevelTag, Frame, Freedom, Gadget, GadgetList, GadgetTag, GetTag, Kind, MenuTag, NewGadget, NewMenu, Place, VisualInfo};
use amiga_sys::intuition::{FULLMENUNUM, ITEMNUM, MENUNUM, SUBNUM, Screen, TextAttr, Window, WindowTag};
use amiga_sys::types as t;
use amiga_sys::{Dos, Exec, Gadtools, Graphics, Intuition};
use std::ffi::{CStr, CString};

const NOITEM: u16 = t::NOITEM as u16;
const NOSUB: u16 = t::NOSUB as u16;
const CHECKED: u16 = t::CHECKED as u16;
const ENABLED: u16 = t::ITEMENABLED as u16;
const ITEM: u8 = t::NM_ITEM as u8;
const SUB: u8 = t::NM_SUB as u8;
const TITLE: u8 = t::NM_TITLE as u8;

/// Style Guide menus: command keys, an ellipsis, bars, a sub-menu, a toggle,
/// three mutually exclusive items, a disabled item and a disabled menu.
static MENU: [NewMenu<'static>; 18] = [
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
    NewMenu::END,
];

/// The gadgets of one list, one of every kind.
struct Set {
    button: Gadget,
    checkbox: Gadget,
    integer: Gadget,
    listview: Gadget,
    mx: Gadget,
    number: Gadget,
    cycle: Gadget,
    palette: Gadget,
    scroller: Gadget,
    slider: Gadget,
    string: Gadget,
    text: Gadget,
}

/// One gadget of every kind, in two columns of rows `row` pixels apart,
/// `width` wide.
fn build<'v>(gadtools: &Gadtools, list: &mut GadgetList<'v>, vi: &'v VisualInfo<'v>, font: TextAttr<'_>, window: &Window<'_>, width: i16) -> Option<Set> {
    let row = font.ta_YSize as i16 + 6;
    let place = |column: i16, line: i16, id: u16, text: Option<&'static CStr>| NewGadget {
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

/// One field of the raw window.
fn raw(window: &Window<'_>, read: fn(&t::Window) -> usize) -> usize {
    // SAFETY: the window is open; a field of it is read.
    read(unsafe { window.as_raw().as_ref() })
}

/// A GadTools program's whole state: one value with one lifetime, that of
/// the screen and its VisualInfo, which the caller holds. The window owns
/// its gadget list and its menus.
struct App<'v> {
    dos: &'v Dos,
    intuition: &'v Intuition,
    gadtools: &'v Gadtools,
    gfx: &'v Graphics,
    screen: &'v Screen<'v>,
    vi: &'v VisualInfo<'v>,
    font: TextAttr<'v>,
    window: Window<'v>,
}

impl<'v> App<'v> {
    fn open(dos: &'v Dos, intuition: &'v Intuition, gadtools: &'v Gadtools, gfx: &'v Graphics, screen: &'v Screen<'v>, vi: &'v VisualInfo<'v>) -> Result<Self, String> {
        let font = screen.font().ok_or("the screen has no font")?;
        let idcmp = t::IDCMP_CLOSEWINDOW | t::IDCMP_REFRESHWINDOW | t::IDCMP_NEWSIZE | t::IDCMP_MENUPICK | t::BUTTONIDCMP | t::CHECKBOXIDCMP | t::INTEGERIDCMP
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
        Ok(Self { dos, intuition, gadtools, gfx, screen, vi, font, window })
    }

    /// Builds the gadget set anew, `width` wide, in place of the one in the window: what a change of size asks for.
    fn gadgets(&mut self, width: i16) -> Check {
        drop(self.intuition.RemoveGList(&mut self.window));
        let mut list = self.gadtools.CreateContext().ok_or("no context")?;
        build(self.gadtools, &mut list, self.vi, self.font, &self.window, width).ok_or("a gadget was not created")?;
        self.intuition.AddGList(&mut self.window, list, !0).map_err(|_| "the gadgets were not added")?;
        self.intuition.RefreshGList(&self.window);
        self.gadtools.GT_RefreshWindow(&self.window);
        Ok(())
    }

    /// A gadget of the set in the window, by its id.
    fn gadget(&self, id: u16) -> Result<Gadget, String> {
        self.window.gadgets().and_then(|list| list.gadget(id)).ok_or_else(|| format!("no gadget {id} in the window"))
    }

    fn set(&self, id: u16, tags: &[GadgetTag<'_>]) -> bool {
        self.gadget(id).is_ok_and(|gadget| self.gadtools.GT_SetGadgetAttrsA(&gadget, &self.window, tags))
    }

    /// Replaces the whole menu strip.
    fn menus(&mut self, array: &[NewMenu<'_>]) -> Check {
        let mut menus = self.gadtools.CreateMenusA(array, &[]).map_err(|code| format!("CreateMenusA: {code}"))?;
        ensure!(self.gadtools.LayoutMenusA(&mut menus, self.vi, &[MenuTag::GTMN_NewLookMenus(true)]));
        drop(self.intuition.ClearMenuStrip(&mut self.window));
        self.intuition.SetMenuStrip(&mut self.window, menus).map_err(|_| "no strip".to_string())
    }

    /// The C procedure for a checkmark: clear the strip, change the flag, reset the strip.
    fn check(&mut self, number: u16, checked: bool) -> Check {
        let mut menus = self.intuition.ClearMenuStrip(&mut self.window).ok_or("no strip to clear")?;
        menus.item_mut(number).ok_or("no item")?.set_checked(checked);
        self.intuition.ResetMenuStrip(&mut self.window, menus).map_err(|_| "strip not reset".to_string())
    }

    fn checked(&self, number: u16) -> Option<bool> {
        Some(self.intuition.ItemAddress(self.window.menu_strip()?, number)?.flags() & CHECKED != 0)
    }

    /// The message loop: every waiting message is taken and given back, a
    /// refresh answered. Returns the class of each and the ids of the gadgets named.
    fn pump(&mut self) -> Result<(Vec<u32>, Vec<u16>), String> {
        let (mut classes, mut ids) = (Vec::new(), Vec::new());
        loop {
            let Some(message) = self.gadtools.GT_GetIMsg(&self.window) else { break };
            let class = message.class();
            let _ = (message.code(), message.qualifier(), message.mouse_x(), message.mouse_y(), message.seconds(), message.micros());
            let gadget = message.gadget();
            self.gadtools.GT_ReplyIMsg(message);
            ensure!(gadget.is_none() || class & (t::IDCMP_GADGETUP | t::IDCMP_GADGETDOWN | t::IDCMP_MOUSEMOVE) != 0);
            ids.extend(gadget.map(|gadget| gadget.gadget_id()));
            if class == t::IDCMP_REFRESHWINDOW {
                let refresh = self.gadtools.GT_BeginRefresh(&mut self.window);
                ensure!(self.gadtools.DrawBevelBoxA(&refresh.rport(self.gfx), 300, 150, 100, 20, &[BevelTag::GT_VisualInfo(self.vi)]));
            }
            classes.push(class);
            ensure!(classes.len() < 1000);
        }
        Ok((classes, ids))
    }

    /// Changes the window's width and waits for Intuition to do it, so that an `IDCMP_NEWSIZE` is queued.
    fn resize(&self, by: i16) {
        self.intuition.SizeWindow(&self.window, by, 0);
        self.dos.Delay(15);
    }

    /// A whole life of a GadTools window: gadgets of every kind and menus,
    /// their values set and read back, the gadget set and the strip swapped.
    fn life(&mut self, first: bool) -> Check {
        let (intuition, gadtools, gfx, vi, font) = (self.intuition, self.gadtools, self.gfx, self.vi, self.font);
        ensure!(self.window.border_top() > 0 && self.window.border_left() > 0 && self.window.border_right() > 0 && self.window.border_bottom() > 0);
        ensure!(self.window.width() == 520 + i16::from(self.window.border_left()) + i16::from(self.window.border_right()));
        ensure!(self.screen.bar_height() > 0 && self.screen.wbor_top() > 0 && self.screen.wbor_left() > 0 && self.screen.wbor_right() > 0 && self.screen.wbor_bottom() > 0);
        let _: (i16, i16) = (self.window.mouse_x(), self.window.mouse_y());
        let strip = |window: &Window<'_>| raw(window, |window| window.MenuStrip as usize);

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
        let menus = gadtools.CreateMenusA(&MENU, &[MenuTag::GTMN_FrontPen(1)]).map_err(|code| format!("CreateMenusA: {code}"))?;
        // Menus from strings that are gone once the call returns: the menus own copies.
        let mut recent = {
            let (title, item) = (CString::new("Recent").unwrap_or_default(), CString::new("RAM:one").unwrap_or_default());
            let created = gadtools.CreateMenusA(&[NewMenu::new(TITLE, &title, None, 0, 0, 0), NewMenu::new(ITEM, &item, Some(c"1"), 0, 0, 11), NewMenu::END], &[]);
            for text in [title, item] {
                let mut bytes = text.into_bytes_with_nul();
                bytes.fill(b'#');
                std::hint::black_box(&mut bytes);
            }
            created.map_err(|code| format!("CreateMenusA: {code}"))?
        };
        // SAFETY: the menus are alive; the name of their first `Menu` is read.
        ensure!(unsafe { CStr::from_ptr(recent.as_raw().as_ref().MenuName.cast()) } == c"Recent");
        ensure!(intuition.ItemAddress(&recent, FULLMENUNUM(0, 0, NOSUB)).and_then(|item| item.text()) == Some(c"RAM:one"));
        // The pen of an item's text: `GTMN_FrontPen` when the menus are made, and again when they are laid out from V39 on.
        {
            let array = [NewMenu::new(TITLE, c"Pens", None, 0, 0, 0), NewMenu::new(ITEM, c"Item", None, 0, 0, 0), NewMenu::new(SUB, c"Sub", None, 0, 0, 0), NewMenu::END];
            let mut pens = gadtools.CreateMenusA(&array, &[MenuTag::GTMN_FrontPen(3)]).map_err(|code| format!("CreateMenusA: {code}"))?;
            let pen = |menus: &amiga_sys::gadtools::Menus<'_>, number| intuition.ItemAddress(menus, number).and_then(|item| item.text_pen());
            ensure!(pen(&pens, FULLMENUNUM(0, 0, NOSUB)) == Some(3) && pen(&pens, FULLMENUNUM(0, 0, 0)) == Some(3));
            ensure!(gadtools.LayoutMenusA(&mut pens, vi, &[MenuTag::GTMN_FrontPen(2)]));
            let laid_out = if gadtools.version() >= 39 { 2 } else { 3 };
            ensure!(pen(&pens, FULLMENUNUM(0, 0, NOSUB)) == Some(laid_out) && pen(&pens, FULLMENUNUM(0, 0, 0)) == Some(laid_out));
            // A chain of selections as only the user makes it otherwise, written while the menus are detached.
            pens.item_mut(FULLMENUNUM(0, 0, NOSUB)).ok_or("no item")?.set_next_select(FULLMENUNUM(0, 0, 0));
            pens.item_mut(FULLMENUNUM(0, 0, 0)).ok_or("no sub-item")?.set_next_select(t::MENUNULL as u16);
            let first = intuition.ItemAddress(&pens, FULLMENUNUM(0, 0, NOSUB)).ok_or("no item")?;
            ensure!(first.next_select() == FULLMENUNUM(0, 0, 0) && intuition.ItemAddress(&pens, first.next_select()).map(|next| next.next_select()) == Some(t::MENUNULL as u16));
        }
        // Not laid out: no strip, and the menus come back.
        let Err(mut menus) = intuition.SetMenuStrip(&mut self.window, menus) else {
            return Err("menus that were not laid out became a strip".into());
        };
        ensure!(strip(&self.window) == 0 && self.window.menu_strip().is_none());
        ensure!(gadtools.LayoutMenusA(&mut menus, vi, &[MenuTag::GTMN_NewLookMenus(true)]) && gadtools.LayoutMenusA(&mut recent, vi, &[]));
        let first_menu = menus.as_raw().as_ptr() as usize;
        // Never set: ResetMenuStrip sets them. A window has one strip.
        ensure!(intuition.ResetMenuStrip(&mut self.window, menus).is_ok() && strip(&self.window) == first_menu);
        let Err(recent) = intuition.SetMenuStrip(&mut self.window, recent) else {
            return Err("a window took a second strip".into());
        };
        ensure!(strip(&self.window) == first_menu && self.window.menu_strip().map(|menus| menus.as_raw().as_ptr() as usize) == Some(first_menu));
        let (small, medium, large, icons) = (FULLMENUNUM(1, 1, NOSUB), FULLMENUNUM(1, 2, NOSUB), FULLMENUNUM(1, 3, NOSUB), FULLMENUNUM(1, 0, NOSUB));
        let save = FULLMENUNUM(0, 2, NOSUB);
        {
            let window = &self.window;
            let menus = window.menu_strip().ok_or("no strip")?;
            // The items are where the array put them, with their user data and flags.
            ensure!((MENUNUM(save), ITEMNUM(save), SUBNUM(save)) == (0, 2, NOSUB));
            let item = |number| intuition.ItemAddress(menus, number);
            ensure!(item(FULLMENUNUM(0, 0, NOSUB)).map(|item| item.user_data()) == Some(1));
            // An item's text is the menus' copy of its label; a separator bar is an image and has neither text nor pen.
            ensure!(item(FULLMENUNUM(0, 0, NOSUB)).and_then(|item| item.text()) == Some(c"New") && item(FULLMENUNUM(0, 4, 2)).and_then(|item| item.text()) == Some(c"Letter quality"));
            ensure!(item(FULLMENUNUM(0, 0, NOSUB)).is_some_and(|item| item.text_pen().is_some()));
            ensure!(item(FULLMENUNUM(0, 3, NOSUB)).is_some_and(|bar| bar.text().is_none() && bar.text_pen().is_none()));
            ensure!(item(FULLMENUNUM(0, 4, 1)).is_some_and(|bar| bar.text().is_none() && bar.text_pen().is_none()));
            ensure!(item(save).map(|item| (item.user_data(), item.flags() & ENABLED)) == Some((3, 0)));
            ensure!(item(FULLMENUNUM(0, 4, 0)).map(|item| item.user_data()) == Some(41) && item(FULLMENUNUM(0, 4, 2)).map(|item| item.user_data()) == Some(42));
            ensure!(item(icons).map(|item| item.flags() & (CHECKED | t::MENUTOGGLE as u16 | t::CHECKIT as u16)) == Some(CHECKED | t::MENUTOGGLE as u16 | t::CHECKIT as u16));
            ensure!(item(small).map(|item| (item.flags() & CHECKED, item.mutual_exclude())) == Some((CHECKED, !0b0010)));
            ensure!(item(medium).map(|item| item.flags() & CHECKED) == Some(0));
            // Only Intuition writes NextSelect; in an item never picked it was seen to be 0.
            if first {
                println!("ndk: gadtools: NextSelect of an item never picked: {:#06x}", item(large).map_or(0, |item| item.next_select()));
            }
            ensure!(menus.menu_user_data(0) == Some(100) && menus.menu_user_data(2) == Some(300) && menus.menu_user_data(3).is_none() && menus.menu_user_data(32).is_none());
            // What the strip does not have: a clean refusal.
            for missing in [t::MENUNULL as u16, FULLMENUNUM(3, 0, NOSUB), FULLMENUNUM(0, 6, NOSUB), FULLMENUNUM(0, 4, 3), FULLMENUNUM(0, 0, 0), FULLMENUNUM(0, NOITEM, 0)] {
                ensure!(item(missing).is_none() && !intuition.OnMenu(window, missing) && !intuition.OffMenu(window, missing));
            }
            ensure!(item(FULLMENUNUM(0, NOITEM, NOSUB)).is_none());
            // OnMenu and OffMenu: an item, a sub-item and a whole menu.
            ensure!(intuition.OnMenu(window, save) && item(save).map(|item| item.flags() & ENABLED) == Some(ENABLED));
            ensure!(intuition.OffMenu(window, save) && item(save).map(|item| item.flags() & ENABLED) == Some(0));
            ensure!(intuition.OffMenu(window, FULLMENUNUM(0, 4, 0)) && item(FULLMENUNUM(0, 4, 0)).map(|item| item.flags() & ENABLED) == Some(0));
            ensure!(intuition.OnMenu(window, FULLMENUNUM(0, 4, 0)) && item(FULLMENUNUM(0, 4, 0)).map(|item| item.flags() & ENABLED) == Some(ENABLED));
            // SAFETY: the menus are alive; the flags of their third `Menu` are read.
            let third = || unsafe { (*(*(*menus.as_raw().as_ptr()).NextMenu).NextMenu).Flags } & t::MENUENABLED as u16;
            ensure!(third() == 0 && intuition.OnMenu(window, FULLMENUNUM(2, NOITEM, NOSUB)) && third() != 0);
            ensure!(intuition.OffMenu(window, FULLMENUNUM(2, NOITEM, NOSUB)) && third() == 0);
        }
        // The C procedure: clear, change CHECKED, reset. "Large" excludes the other two sizes.
        let mut menus = intuition.ClearMenuStrip(&mut self.window).ok_or("no strip to clear")?;
        ensure!(strip(&self.window) == 0 && intuition.ClearMenuStrip(&mut self.window).is_none() && self.window.menu_strip().is_none() && !intuition.OnMenu(&self.window, save));
        let excluded = menus.item_mut(large).ok_or("no item")?.mutual_exclude();
        for (ordinal, number) in [(1, small), (2, medium), (3, large)] {
            let mut item = menus.item_mut(number).ok_or("no item")?;
            if number == large {
                item.set_checked(true);
            } else if excluded & (1 << ordinal) != 0 {
                item.set_checked(false);
            }
        }
        // One flag at a time: the other, and the rest of the word, stay.
        let mut toggle = menus.item_mut(icons).ok_or("no item")?;
        let before = toggle.flags();
        ensure!(before & (CHECKED | ENABLED) == CHECKED | ENABLED);
        toggle.set_checked(false);
        ensure!(toggle.flags() == before & !CHECKED);
        toggle.set_enabled(false);
        ensure!(toggle.flags() == before & !CHECKED & !ENABLED);
        toggle.set_enabled(true);
        ensure!(toggle.flags() == before & !CHECKED);
        ensure!(menus.item_mut(FULLMENUNUM(1, 4, NOSUB)).is_none() && menus.item_mut(FULLMENUNUM(1, NOITEM, NOSUB)).is_none());
        ensure!(intuition.ResetMenuStrip(&mut self.window, menus).is_ok() && strip(&self.window) == first_menu);
        ensure!((self.checked(small), self.checked(medium), self.checked(large), self.checked(icons)) == (Some(false), Some(false), Some(true), Some(false)));
        self.check(icons, true)?;
        ensure!(self.checked(icons) == Some(true) && self.checked(large) == Some(true) && strip(&self.window) == first_menu);
        // Replace the strip: clear, attach the new one, free the old one.
        let old = intuition.ClearMenuStrip(&mut self.window).ok_or("no strip to clear")?;
        let second_menu = recent.as_raw().as_ptr() as usize;
        ensure!(intuition.SetMenuStrip(&mut self.window, recent).is_ok() && strip(&self.window) == second_menu);
        gadtools.FreeMenus(old);
        ensure!(self.window.menu_strip().and_then(|menus| intuition.ItemAddress(menus, FULLMENUNUM(0, 0, NOSUB))).map(|item| item.user_data()) == Some(11));
        ensure!(intuition.OffMenu(&self.window, FULLMENUNUM(0, 0, NOSUB)) && !intuition.OffMenu(&self.window, FULLMENUNUM(0, 1, NOSUB)));
        // And once more, by the method a program would have.
        self.menus(&MENU)?;
        ensure!(strip(&self.window) != 0 && self.checked(small) == Some(true) && self.checked(large) == Some(false));

        // Gadgets. A tag of another kind, a value out of range and a size of zero are refused and leave the list usable.
        let mut list = gadtools.CreateContext().ok_or("no context")?;
        let plain = NewGadget { ng_LeftEdge: 300, ng_TopEdge: 150, ng_Width: 60, ng_Height: 12, ng_GadgetText: None, ng_TextAttr: font, ng_GadgetID: 99, ng_Flags: 0, ng_VisualInfo: vi, ng_UserData: 0 };
        ensure!(gadtools.CreateGadgetA(Kind::Button, &mut list, &plain, &[GadgetTag::GTCB_Checked(true)]).is_none());
        ensure!(gadtools.CreateGadgetA(Kind::Cycle, &mut list, &plain, &[]).is_none());
        ensure!(gadtools.CreateGadgetA(Kind::Cycle, &mut list, &plain, &[GadgetTag::GTCY_Labels(&[])]).is_none());
        ensure!(gadtools.CreateGadgetA(Kind::Cycle, &mut list, &plain, &[GadgetTag::GTCY_Labels(&[c"a"]), GadgetTag::GTCY_Active(1)]).is_none());
        ensure!(gadtools.CreateGadgetA(Kind::Mx, &mut list, &plain, &[GadgetTag::GTMX_Labels(&[c"a"]), GadgetTag::GTMX_Active(1)]).is_none());
        ensure!(gadtools.CreateGadgetA(Kind::ListView, &mut list, &plain, &[GadgetTag::GTLV_Labels(&[c"a"]), GadgetTag::GTLV_Selected(Some(1))]).is_none());
        ensure!(gadtools.CreateGadgetA(Kind::Slider, &mut list, &plain, &[GadgetTag::GTSL_Min(5), GadgetTag::GTSL_Max(5)]).is_none());
        ensure!(gadtools.CreateGadgetA(Kind::Scroller, &mut list, &plain, &[GadgetTag::GTSC_Visible(0)]).is_none());
        ensure!(gadtools.CreateGadgetA(Kind::Scroller, &mut list, &plain, &[GadgetTag::GTSC_Top(-1)]).is_none());
        ensure!(gadtools.CreateGadgetA(Kind::Palette, &mut list, &plain, &[GadgetTag::GTPA_Depth(9)]).is_none());
        ensure!(gadtools.CreateGadgetA(Kind::Palette, &mut list, &plain, &[GadgetTag::GTPA_Depth(2), GadgetTag::GTPA_Color(4)]).is_none());
        ensure!(gadtools.CreateGadgetA(Kind::String, &mut list, &plain, &[GadgetTag::GTST_MaxChars(0)]).is_none());
        ensure!(gadtools.CreateGadgetA(Kind::Button, &mut list, &NewGadget { ng_Width: 0, ..plain }, &[]).is_none());
        ensure!(gadtools.CreateGadgetA(Kind::Text, &mut list, &plain, &[GadgetTag::GTTX_Text(c"x"); 25]).is_none());
        let set = build(gadtools, &mut list, vi, font, &self.window, 120).ok_or("a gadget was not created")?;
        for (gadget, kind, id) in [
            (&set.button, Kind::Button, 1), (&set.checkbox, Kind::Checkbox, 2), (&set.integer, Kind::Integer, 3), (&set.listview, Kind::ListView, 4),
            (&set.mx, Kind::Mx, 5), (&set.number, Kind::Number, 6), (&set.cycle, Kind::Cycle, 7), (&set.palette, Kind::Palette, 8),
            (&set.scroller, Kind::Scroller, 9), (&set.slider, Kind::Slider, 11), (&set.string, Kind::String, 12), (&set.text, Kind::Text, 13),
        ] {
            ensure!(gadget.kind() == kind && gadget.gadget_id() == id && gadget.user_data() == u32::from(id) * 1000);
            // A gadget is found again by its id.
            ensure!(list.gadget(id).map(|found| (found.as_raw(), found.kind() == kind)) == Some((gadget.as_raw(), true)));
        }
        ensure!(list.gadget(10).is_none() && list.gadget(99).is_none());
        let row = font.ta_YSize as i16 + 6;
        ensure!((set.button.left_edge(), set.button.top_edge(), set.button.width(), set.button.height()) == (i16::from(self.window.border_left()) + 70, i16::from(self.window.border_top()) + 4, 120, row));
        ensure!(set.text.top_edge() == i16::from(self.window.border_top()) + 4 + 6 * (row + 2) && set.text.width() == 120);
        let mut buffer = [0u8; 32];
        // In no window yet: nothing to read, to set or to activate.
        ensure!(set.string.string(&self.window, &mut buffer).is_none() && !gadtools.GT_SetGadgetAttrsA(&set.checkbox, &self.window, &[GadgetTag::GTCB_Checked(false)]));
        ensure!(!intuition.ActivateGadget(&set.string, &self.window));

        // A window that asks for no refresh events cannot have GadTools gadgets: the list comes back.
        let list = {
            let mut careless = intuition.OpenWindowTagList(&[WindowTag::Screen(self.screen), WindowTag::Width(60), WindowTag::Height(30), WindowTag::NoCareRefresh(true)]).ok_or("no window")?;
            let Err(list) = intuition.AddGList(&mut careless, list, !0) else {
                return Err("a window that does not care for refreshes took gadgets".into());
            };
            ensure!(careless.gadgets().is_none());
            list
        };
        let first_gadget = raw(&self.window, |window| window.FirstGadget as usize);
        ensure!(intuition.AddGList(&mut self.window, list, !0).is_ok());
        // In a window: no second list, no plain GetMsg; nothing GadTools before GT_RefreshWindow. The handles are still the gadgets'.
        ensure!(intuition.AddGList(&mut self.window, gadtools.CreateContext().ok_or("no context")?, !0).is_err());
        ensure!(self.gadget(2)?.as_raw() == set.checkbox.as_raw());
        ensure!(self.window.get_msg().is_none() && gadtools.GT_GetIMsg(&self.window).is_none());
        ensure!(!gadtools.GT_SetGadgetAttrsA(&set.checkbox, &self.window, &[GadgetTag::GTCB_Checked(false)]));
        intuition.RefreshGList(&self.window);
        gadtools.GT_RefreshWindow(&self.window);
        // Drawing into the window: through a guard of its RastPort, which gives the window its own font back.
        // SAFETY: the window is open; the font of its RastPort is read.
        let port = self.window.rast_port();
        let font_now = || unsafe { port.as_ref().Font } as usize;
        let own = font_now();
        {
            let topaz = gfx.OpenFont(c"topaz.font", 8, 0, 0).ok_or("no topaz 8")?;
            let rp = self.window.rport(gfx);
            ensure!(gadtools.DrawBevelBoxA(&rp, 300, 150, 100, 20, &[BevelTag::GT_VisualInfo(vi), BevelTag::GTBB_Recessed(), BevelTag::GTBB_FrameType(Frame::Ridge)]));
            ensure!(gadtools.DrawBevelBoxA(&rp, 410, 150, 1, 1, &[BevelTag::GT_VisualInfo(vi)]));
            ensure!(!gadtools.DrawBevelBoxA(&rp, 300, 150, 100, 20, &[BevelTag::GTBB_Recessed()]) && !gadtools.DrawBevelBoxA(&rp, 300, 150, 0, 20, &[BevelTag::GT_VisualInfo(vi)]));
            ensure!(!gadtools.DrawBevelBoxA(&rp, 9000, 150, 10, 10, &[BevelTag::GT_VisualInfo(vi)]) && !gadtools.DrawBevelBoxA(&rp, 300, 150, 10, 10, &[BevelTag::GT_VisualInfo(vi); 9]));
            ensure!(gfx.SetFont(&rp, &topaz) && font_now() == topaz.as_raw().as_ptr() as usize);
            gfx.SetAPen(&rp, 1);
            gfx.Move(&rp, 420, 160);
            ensure!(gfx.Text(&rp, b"text") && gfx.RectFill(&rp, 420, 165, 440, 170) && gfx.EraseRect(&rp, 420, 165, 440, 170));
            drop(rp);
            ensure!(font_now() == own);
            // A guard that is forgotten leaves its font; the next guard takes it out.
            let rp = self.window.rport(gfx);
            ensure!(gfx.SetFont(&rp, &topaz));
            std::mem::forget(rp);
            ensure!(font_now() == topaz.as_raw().as_ptr() as usize);
            drop(self.window.rport(gfx));
            ensure!(font_now() == own);
        }
        // The refresh every IDCMP_REFRESHWINDOW asks for; the window can only be drawn into meanwhile.
        let window = self.window.as_raw();
        // SAFETY: the window is open; its flags are read.
        let refreshing = || unsafe { window.as_ref().Flags } & t::WFLG_WINDOWREFRESH != 0;
        {
            let refresh = gadtools.GT_BeginRefresh(&mut self.window);
            ensure!(refreshing() && gadtools.DrawBevelBoxA(&refresh.rport(gfx), 300, 150, 100, 20, &[BevelTag::GT_VisualInfo(vi)]));
            gadtools.GT_EndRefresh(refresh);
        }
        ensure!(!refreshing());
        // A refresh whose guard is forgotten is ended by the next call on the window.
        std::mem::forget(gadtools.GT_BeginRefresh(&mut self.window));
        ensure!(refreshing());
        intuition.RefreshGList(&self.window);
        ensure!(!refreshing());

        self.attributes(&set, first)?;

        // Activation: only an enabled string or integer gadget of the window's list is passed on.
        intuition.ActivateWindow(&self.window);
        self.dos.Delay(10);
        ensure!(!intuition.ActivateGadget(&set.button, &self.window));
        ensure!(self.set(3, &[GadgetTag::GA_Disabled(true)]) && !intuition.ActivateGadget(&set.integer, &self.window) && self.set(3, &[GadgetTag::GA_Disabled(false)]));
        let activated = intuition.ActivateGadget(&set.string, &self.window);
        let typing = set.string.is_active(&self.window);
        if first {
            println!("ndk: gadtools: ActivateGadget {activated}, the string gadget active {typing:?}");
        }
        ensure!(typing == Some(activated) && set.integer.is_active(&self.window) == Some(false));
        self.dos.Delay(5);
        // Messages go through GadTools; whatever waits is taken and given back.
        let (classes, ids) = self.pump()?;
        if first {
            println!("ndk: gadtools: ActivateGadget on a string gadget: {activated}; messages {classes:x?}, gadgets {ids:?}");
        }
        ensure!(ids.iter().all(|id| *id == 12));

        // The gadget set is rebuilt as after a change of size. A message queued before is delivered after.
        ensure!(intuition.WindowLimits(&self.window, 100, 50, !0, !0));
        self.resize(-8);
        self.gadgets(140)?;
        ensure!(self.pump()?.0.contains(&t::IDCMP_NEWSIZE) && self.window.inner_width() == 512);
        // The handles of the set that is gone are refused; the new gadgets are found by id.
        ensure!(!gadtools.GT_SetGadgetAttrsA(&set.checkbox, &self.window, &[GadgetTag::GTCB_Checked(false)]) && set.string.string(&self.window, &mut buffer).is_none());
        ensure!(!intuition.ActivateGadget(&set.string, &self.window));
        if let Some(v39) = gadtools.v39() {
            let mut value = 0;
            ensure!(v39.GT_GetGadgetAttrsA(&set.checkbox, &self.window, &mut [GetTag::GTCB_Checked(&mut value)]) == 0);
        }
        ensure!(self.gadget(1)?.width() == 140 && self.gadget(12)?.string(&self.window, &mut buffer) == Some(c"0123456789"));
        ensure!(self.set(13, &[GadgetTag::GTTX_Text(c"second set")]) && self.set(4, &[GadgetTag::GTLV_Labels(&[c"only"])]) && !self.set(10, &[]));

        // Without a list the window's messages are its own: GT_GetIMsg is GetMsg, and so is get_msg.
        self.resize(8);
        let list = intuition.RemoveGList(&mut self.window).ok_or("no list to remove")?;
        ensure!(raw(&self.window, |window| window.FirstGadget as usize) == first_gadget && intuition.RemoveGList(&mut self.window).is_none() && self.window.gadgets().is_none());
        ensure!(self.pump()?.0.contains(&t::IDCMP_NEWSIZE));
        {
            let _refresh = gadtools.GT_BeginRefresh(&mut self.window);
            ensure!(refreshing());
        }
        ensure!(!refreshing());
        std::mem::forget(gadtools.GT_BeginRefresh(&mut self.window));
        ensure!(refreshing() && gadtools.GT_GetIMsg(&self.window).is_none() && !refreshing());
        self.resize(-8);
        let mut sized = false;
        while let Some(message) = self.window.get_msg() {
            sized |= message.class() == t::IDCMP_NEWSIZE;
        }
        ensure!(sized);
        // The list goes back in. Until GT_RefreshWindow no call gives a message, and none is lost.
        self.resize(8);
        ensure!(intuition.AddGList(&mut self.window, list, !0).is_ok());
        intuition.RefreshGList(&self.window);
        ensure!(gadtools.GT_GetIMsg(&self.window).is_none() && self.window.get_msg().is_none());
        gadtools.GT_RefreshWindow(&self.window);
        ensure!(self.pump()?.0.contains(&t::IDCMP_NEWSIZE) && self.set(13, &[GadgetTag::GTTX_Text(c"back again")]));

        // A window someone else closes: a guard that takes out what was attached through it and leaves the window open.
        {
            let owner = intuition.OpenWindowTagList(&[WindowTag::Screen(self.screen), WindowTag::Width(120), WindowTag::Height(40), WindowTag::IDCMP(t::IDCMP_MENUPICK | t::IDCMP_REFRESHWINDOW)]).ok_or("no window")?;
            let gadget_before = raw(&owner, |window| window.FirstGadget as usize);
            {
                // SAFETY: `owner` stays open and is not used while this guard lives.
                let mut borrowed = unsafe { Window::borrow_raw(intuition, owner.as_raw()) }.ok_or("no memory")?;
                let mut menus = gadtools.CreateMenusA(&MENU, &[]).map_err(|code| format!("CreateMenusA: {code}"))?;
                ensure!(gadtools.LayoutMenusA(&mut menus, vi, &[]) && intuition.SetMenuStrip(&mut borrowed, menus).is_ok() && strip(&borrowed) != 0);
                let mut list = gadtools.CreateContext().ok_or("no context")?;
                let button = gadtools.CreateGadgetA(Kind::Button, &mut list, &NewGadget { ng_LeftEdge: 10, ng_TopEdge: 20, ..plain }, &[]).ok_or("no gadget")?;
                ensure!(intuition.AddGList(&mut borrowed, list, !0).is_ok());
                intuition.RefreshGList(&borrowed);
                gadtools.GT_RefreshWindow(&borrowed);
                ensure!(gadtools.GT_SetGadgetAttrsA(&button, &borrowed, &[GadgetTag::GA_Disabled(true)]) && intuition.OffMenu(&borrowed, save) && gadtools.GT_GetIMsg(&borrowed).is_none());
            }
            ensure!(strip(&owner) == 0 && raw(&owner, |window| window.FirstGadget as usize) == gadget_before && owner.width() == 120 && owner.get_msg().is_none());
        }

        if first {
            // The smallest gadgets: the Autodoc names no least size. A list for each, since one GadTools refuses takes no more gadgets.
            gadtools.FreeGadgets(intuition.RemoveGList(&mut self.window).ok_or("no list to remove")?);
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
                let mut tiny = gadtools.CreateContext().ok_or("no context")?;
                let small = NewGadget { ng_LeftEdge: 4, ng_TopEdge: 14, ng_Width: width, ng_Height: height, ..plain };
                if kind == Kind::Palette {
                    // A palette with less room than 16 pixels a colour is refused, and the list stays usable.
                    ensure!(gadtools.CreateGadgetA(kind, &mut tiny, &NewGadget { ng_Width: width - 1, ..small }, tags).is_none());
                    ensure!(gadtools.CreateGadgetA(kind, &mut tiny, &NewGadget { ng_Height: height - 1, ..small }, tags).is_none());
                }
                let gadget = gadtools.CreateGadgetA(kind, &mut tiny, &small, tags);
                made.push(gadget.is_some());
                // A list GadTools left incomplete goes into no window.
                let added = intuition.AddGList(&mut self.window, tiny, !0);
                ensure!(added.is_ok() == gadget.is_some());
                if let (Ok(()), Some(gadget)) = (added, gadget) {
                    intuition.RefreshGList(&self.window);
                    gadtools.GT_RefreshWindow(&self.window);
                    ensure!(kind == Kind::Number || kind == Kind::Text || gadtools.GT_SetGadgetAttrsA(&gadget, &self.window, &[GadgetTag::GA_Disabled(true)]));
                    gadtools.GT_SetGadgetAttrsA(&gadget, &self.window, &[GadgetTag::GA_Disabled(false)]);
                    gadtools.FreeGadgets(intuition.RemoveGList(&mut self.window).ok_or("no list to remove")?);
                }
            }
            println!("ndk: gadtools: smallest gadgets created: {made:?}");
            // The window closes with a list and a strip in it.
            self.gadgets(120)?;
        }
        Ok(())
    }

    /// Attributes of the first gadget set: each is set, then read back where GadTools can be asked.
    fn attributes(&self, set: &Set, first: bool) -> Check {
        let (gadtools, window) = (self.gadtools, &self.window);
        let mut buffer = [0u8; 32];
        // The string was cut to its ten characters; a short buffer cuts the copy.
        ensure!(set.string.string(window, &mut buffer) == Some(c"0123456789") && set.string.string(window, &mut buffer[..4]) == Some(c"012"));
        ensure!(set.integer.string(window, &mut buffer) == Some(c"-12") && set.button.string(window, &mut buffer).is_none() && set.string.string(window, &mut []).is_none());
        let v39 = gadtools.v39();
        let set_to = |gadget: &Gadget, tags: &[GadgetTag<'_>]| gadtools.GT_SetGadgetAttrsA(gadget, window, tags);
        // One attribute read back; `None` before V39 and when GadTools gives none.
        macro_rules! read {
            ($gadget:expr, $tag:ident) => {
                v39.as_ref().and_then(|v39| {
                    let mut value = 0xDEAD_BEEF;
                    (v39.GT_GetGadgetAttrsA($gadget, window, &mut [GetTag::$tag(&mut value)]) == 1).then_some(value)
                })
            };
        }
        let is = |value: Option<u32>, wanted: u32| v39.is_none() || value == Some(wanted);
        // The texts the gadgets show, as the list holds them: in every version, with no GadTools call.
        let label = |gadget: &Gadget, index: usize| {
            let mut text = [0xFFu8; 16];
            gadget.label(window, index, &mut text).map(|length| String::from_utf8_lossy(&text[..length]).into_owned())
        };
        ensure!(set.listview.label_count(window) == Some(5) && label(&set.listview, 0).as_deref() == Some("one") && label(&set.listview, 4).as_deref() == Some("five") && label(&set.listview, 5).is_none());
        ensure!(set.cycle.label_count(window) == Some(3) && label(&set.cycle, 1).as_deref() == Some("Second") && label(&set.cycle, 3).is_none());
        ensure!(set.mx.label_count(window) == Some(3) && label(&set.mx, 2).as_deref() == Some("Third") && label(&set.mx, usize::MAX).is_none());
        ensure!(label(&set.text, 0).as_deref() == Some("shown") && label(&set.text, 1).is_none() && label(&set.button, 0).is_none() && label(&set.string, 0).is_none());
        ensure!(set.button.label_count(window).is_none() && set.text.label_count(window).is_none());
        // A short buffer cuts the copy and still ends it; an empty one takes nothing.
        let mut short = [0xFFu8; 3];
        ensure!(set.listview.label(window, 2, &mut short) == Some(2) && short == *b"th\0" && set.listview.label(window, 2, &mut []).is_none());
        // A string gadget's text with its length, the buffer left to the caller.
        let mut typed = [0xFFu8; 32];
        ensure!(set.string.string_into(window, &mut typed) == Some(10) && typed[..12] == *b"0123456789\0\xFF" && set.string.string_into(window, &mut typed[..4]) == Some(3));
        ensure!(set.button.string_into(window, &mut typed).is_none() && set.string.string_into(window, &mut []).is_none());
        // Nobody types in the gadgets; only string and integer gadgets can be asked.
        ensure!(set.string.is_active(window) == Some(false) && set.integer.is_active(window) == Some(false) && set.button.is_active(window).is_none() && set.listview.is_active(window).is_none());
        if let Some(v39) = &v39 {
            // The attributes that are addresses name the list's own copies.
            let (mut rows, mut choices, mut shown, mut buffer_at, mut table) = (0u32, 0u32, 0u32, 0u32, 0xDEAD_BEEFu32);
            ensure!(v39.GT_GetGadgetAttrsA(&set.listview, window, &mut [GetTag::GTLV_Labels(&mut rows)]) == 1 && rows != 0);
            ensure!(v39.GT_GetGadgetAttrsA(&set.cycle, window, &mut [GetTag::GTCY_Labels(&mut choices)]) == 1 && choices != 0);
            ensure!(v39.GT_GetGadgetAttrsA(&set.text, window, &mut [GetTag::GTTX_Text(&mut shown)]) == 1 && shown != 0);
            ensure!(v39.GT_GetGadgetAttrsA(&set.string, window, &mut [GetTag::GTST_String(&mut buffer_at)]) == 1 && buffer_at != 0);
            // SAFETY: the addresses are those of the Exec list, the label array and the two texts of gadgets
            // in this window, which nothing changes before they are read here.
            unsafe {
                ensure!(CStr::from_ptr((*(*(rows as *const t::List)).lh_Head).ln_Name.cast()) == c"one");
                ensure!(CStr::from_ptr((choices as *const *const std::ffi::c_char).read()) == c"First");
                ensure!(CStr::from_ptr(shown as *const _) == c"shown" && CStr::from_ptr(buffer_at as *const _) == c"0123456789");
            }
            let colours = v39.GT_GetGadgetAttrsA(&set.palette, window, &mut [GetTag::GTPA_ColorTable(&mut table)]);
            // A tag of another kind reads nothing.
            ensure!(v39.GT_GetGadgetAttrsA(&set.button, window, &mut [GetTag::GTLV_Labels(&mut rows)]) == 0 && v39.GT_GetGadgetAttrsA(&set.listview, window, &mut [GetTag::GTST_String(&mut rows)]) == 0);
            let (mut total, mut visible) = (0xDEAD_BEEFu32, 0xDEAD_BEEFu32);
            let counted = v39.GT_GetGadgetAttrsA(&set.listview, window, &mut [GetTag::GTLV_Total(&mut total), GetTag::GTLV_Visible(&mut visible)]);
            if first {
                println!("ndk: gadtools: GTPA_ColorTable read {colours}: {table:#x}; GTLV_Total and GTLV_Visible read {counted}: {} {}", total as i32, visible as i32);
            }
            ensure!(colours == 1 && table == 0);
            if gadtools.version() >= 47 {
                ensure!(counted == 2 && total as u16 == 5 && visible as u16 >= 1);
            } else {
                ensure!(counted == 0 && (total, visible) == (0xDEAD_BEEF, 0xDEAD_BEEF));
            }
        }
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
        ensure!(set_to(&set.integer, &[GadgetTag::GTIN_Number(4711)]) && is(read!(&set.integer, GTIN_Number), 4711) && set.integer.string(window, &mut buffer) == Some(c"4711"));
        ensure!(set_to(&set.number, &[GadgetTag::GTNM_Number(-7)]) && is(read!(&set.number, GTNM_Number), -7i32 as u32));
        ensure!(set_to(&set.slider, &[GadgetTag::GTSL_Level(-100)]) && is(read!(&set.slider, GTSL_Level).map(|value| value as i16 as u32), -5i32 as u32));
        ensure!(set_to(&set.slider, &[GadgetTag::GTSL_Level(7)]) && is(read!(&set.slider, GTSL_Level), 7));
        ensure!(set_to(&set.scroller, &[GadgetTag::GTSC_Top(20), GadgetTag::GTSC_Total(100), GadgetTag::GTSC_Visible(25)]));
        ensure!(is(read!(&set.scroller, GTSC_Top), 20) && is(read!(&set.scroller, GTSC_Total), 100) && is(read!(&set.scroller, GTSC_Visible), 25));
        ensure!(!set_to(&set.scroller, &[GadgetTag::GTSC_Visible(0)]) && !set_to(&set.scroller, &[GadgetTag::GTSC_Total(-3)]));
        ensure!(!set_to(&set.palette, &[GadgetTag::GTPA_Color(2)]) && set_to(&set.palette, &[GadgetTag::GTPA_Color(0)]) && is(read!(&set.palette, GTPA_Color), 0));
        ensure!(set_to(&set.string, &[GadgetTag::GTST_String(c"a longer text than fits")]) && set.string.string(window, &mut buffer) == Some(c"a longer t"));
        ensure!(set_to(&set.string, &[GadgetTag::GTST_String(c"")]) && set.string.string(window, &mut buffer) == Some(c""));
        // A text that is gone once the call returns: the list owns the copy shown.
        for round in 0..3 {
            let text = CString::new(format!("text number {round}")).map_err(|error| error.to_string())?;
            ensure!(set_to(&set.text, &[GadgetTag::GTTX_Text(&text)]));
            let mut bytes = text.into_bytes_with_nul();
            bytes.fill(b'#');
            std::hint::black_box(&mut bytes);
        }
        // SAFETY: a text gadget of the list in this window; the pointer GadTools shows is read on V39.
        if let Some(v39) = &v39 {
            let mut shown = 0u32;
            let tags = amiga_sys::Tags::new().tag(t::GTTX_Text, &mut shown);
            ensure!(unsafe { amiga_sys::gadtools::GT_GetGadgetAttrsA(v39.as_raw(), set.text.as_raw().as_ptr(), window.as_raw().as_ptr(), std::ptr::null_mut(), tags.as_ptr()) } == 1);
            ensure!(unsafe { CStr::from_ptr(shown as *const _) } == c"text number 2");
        }
        // Rows: fewer than the selected one, none, many. The selection is kept only while its row exists.
        ensure!(set_to(&set.listview, &[GadgetTag::GTLV_Selected(Some(3)), GadgetTag::GTLV_Top(2)]) && is(read!(&set.listview, GTLV_Selected).map(|value| value as u16 as u32), 3));
        ensure!(!set_to(&set.listview, &[GadgetTag::GTLV_Selected(Some(5))]));
        ensure!(set_to(&set.listview, &[GadgetTag::GTLV_Labels(&[c"alpha", c"beta"])]) && is(read!(&set.listview, GTLV_Selected).map(|value| value as u16 as u32), 0xFFFF));
        ensure!(!set_to(&set.listview, &[GadgetTag::GTLV_Selected(Some(2))]) && set_to(&set.listview, &[GadgetTag::GTLV_Selected(Some(1))]));
        ensure!(set_to(&set.listview, &[GadgetTag::GTLV_Labels(&[])]) && !set_to(&set.listview, &[GadgetTag::GTLV_Selected(Some(0))]));
        let names: Vec<CString> = (0..40).map(|row| CString::new(format!("row {row}")).unwrap_or_default()).collect();
        let many: Vec<&CStr> = names.iter().map(|name| name.as_c_str()).collect();
        ensure!(set_to(&set.listview, &[GadgetTag::GTLV_Labels(&many), GadgetTag::GTLV_Selected(Some(39)), GadgetTag::GTLV_Top(30), GadgetTag::GTLV_MakeVisible(39)]));
        ensure!(is(read!(&set.listview, GTLV_Selected).map(|value| value as u16 as u32), 39));
        // The first row shown is set as a UWORD and read as a longword.
        ensure!(set_to(&set.listview, &[GadgetTag::GTLV_Top(7)]) && is(read!(&set.listview, GTLV_Top), 7));
        // No selection: set from V39 on; before, the tag is left out and the call still does the rest.
        ensure!(set_to(&set.listview, &[GadgetTag::GTLV_Selected(None), GadgetTag::GTLV_Top(9)]) && is(read!(&set.listview, GTLV_Top), 9));
        ensure!(is(read!(&set.listview, GTLV_Selected).map(|value| value as u16 as u32), 0xFFFF));
        ensure!(set_to(&set.listview, &[GadgetTag::GA_Disabled(true)]) && set_to(&set.mx, &[GadgetTag::GA_Disabled(true)]));
        // Tags that are not the kind's, or not for setting, change nothing.
        ensure!(!set_to(&set.button, &[GadgetTag::GTCB_Checked(true)]) && !set_to(&set.string, &[GadgetTag::GTST_MaxChars(5)]) && !set_to(&set.text, &[GadgetTag::GA_Disabled(true)]));
        ensure!(!set_to(&set.slider, &[GadgetTag::GTSL_Max(3)]) && !set_to(&set.mx, &[GadgetTag::GTMX_Labels(&[c"x"])]));
        if let Some(v39) = &v39 {
            let (mut top, mut total) = (0, 0);
            ensure!(v39.GT_GetGadgetAttrsA(&set.scroller, window, &mut [GetTag::GTSC_Top(&mut top), GetTag::GTSC_Total(&mut total)]) == 2 && (top, total) == (20, 100));
            ensure!(v39.GT_GetGadgetAttrsA(&set.button, window, &mut [GetTag::GTSC_Top(&mut top)]) == 0 && v39.GT_GetGadgetAttrsA(&set.text, window, &mut [GetTag::GA_Disabled(&mut top)]) == 0);
        }
        Ok(())
    }
}

fn rounds() -> Check {
    let (Ok(gadtools), Ok(intuition)) = (Gadtools::open(37), Intuition::open(37)) else {
        println!("skipped");
        return Ok(());
    };
    let failed = |error: amiga_sys::OpenError| error.to_string();
    let exec = Exec::open(37).map_err(failed)?;
    let dos = Dos::open(37).map_err(failed)?;
    let gfx = Graphics::open(37).map_err(failed)?;
    let screen = intuition.LockPubScreen(None).ok_or("no public screen")?;
    let font = screen.font().ok_or("the screen has no font")?;
    ensure!(!font.ta_Name.is_empty() && font.ta_YSize > 0 && screen.width() > 0);
    // The font of the screen's RastPort, with a name of its own: no buffer to size.
    let fixed = screen.rast_port_font().ok_or("the screen's RastPort has no font")?;
    ensure!(!fixed.ta_Name().is_empty() && fixed.ta_Name().to_bytes().len() < amiga_sys::graphics::MAXFONTNAME && fixed.ta_YSize > 0);
    let as_attr: TextAttr<'_> = (&fixed).into();
    ensure!(as_attr.ta_Name == fixed.ta_Name() && (as_attr.ta_YSize, as_attr.ta_Style, as_attr.ta_Flags) == (fixed.ta_YSize, fixed.ta_Style, fixed.ta_Flags));
    ensure!(gfx.OpenFont(fixed.ta_Name(), fixed.ta_YSize, fixed.ta_Style, fixed.ta_Flags).is_some());
    println!("ndk: gadtools: V{}, font {:?} {}, RastPort font {:?} {}", gadtools.version(), font.ta_Name, font.ta_YSize, fixed.ta_Name(), fixed.ta_YSize);
    let vi = gadtools.GetVisualInfoA(&screen).ok_or("no visual info")?;
    let round = |first: bool| App::open(&dos, &intuition, &gadtools, &gfx, &screen, &vi)?.life(first);
    // Twice to let the system load and cache what it needs, then twenty times with free memory watched.
    round(true)?;
    round(false)?;
    dos.Delay(10);
    let mut free = [0u32; 20];
    for free in &mut free {
        round(false)?;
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
