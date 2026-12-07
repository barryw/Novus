//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Exec, Gadtools, Intuition};
use amiga_sys::gadtools::{BevelTag, Frame, Freedom, Gadget, GadgetList, GadgetTag, GetTag, IMsg, Kind, MenuItem, MenuTag, Menus, NewGadget, NewMenu, Place, Refresh, VisualInfo, NM_BARLABEL};
use amiga_sys::intuition::{FULLMENUNUM, ITEMNUM, MENUNUM, SHIFTITEM, SHIFTMENU, SHIFTSUB, SUBNUM, MenuStrip, Screen, TextAttr, Window, WindowGadgets, WindowTag};
use core::ptr::NonNull;

const MENU: [NewMenu<'static>; 5] = [
    NewMenu::new(t::NM_TITLE as u8, c"Project", None, 0, 0, 0),
    NewMenu::new(t::NM_ITEM as u8, c"Beep", Some(c"B"), 0, 0, 1),
    NewMenu::barlabel(t::NM_ITEM as u8),
    NewMenu::new(t::NM_ITEM as u8, c"Quit", Some(c"Q"), 0, 0, 2),
    NewMenu::END,
];

/// A GadTools window with a button and a menu, and its event loop.
fn example(exec: &Exec, intuition: &Intuition, gadtools: &Gadtools) -> Option<()> {
    let screen = intuition.LockPubScreen(None)?;
    let vi = gadtools.GetVisualInfoA(&screen)?;
    let mut menus = gadtools.CreateMenusA(&MENU, &[]).ok()?;
    gadtools.LayoutMenusA(&mut menus, &vi, &[MenuTag::GTMN_NewLookMenus(true)]).then_some(())?;
    let idcmp = t::IDCMP_CLOSEWINDOW | t::IDCMP_REFRESHWINDOW | t::IDCMP_MENUPICK | t::BUTTONIDCMP;
    let window = intuition.OpenWindowTagList(&[WindowTag::Screen(&screen), WindowTag::InnerWidth(200), WindowTag::InnerHeight(40), WindowTag::CloseGadget(true), WindowTag::NewLookMenus(true), WindowTag::IDCMP(idcmp)])?;
    let list = gadtools.CreateContext()?;
    let ng = NewGadget { ng_LeftEdge: window.border_left() as i16 + 10, ng_TopEdge: window.border_top() as i16 + 10, ng_Width: 100, ng_Height: 14, ng_GadgetText: Some(c"_Beep"), ng_TextAttr: screen.font()?, ng_GadgetID: 1, ng_Flags: t::PLACETEXT_IN, ng_VisualInfo: &vi, ng_UserData: 0 };
    gadtools.CreateGadgetA(Kind::Button, &list, &ng, &[GadgetTag::GT_Underscore(b'_')])?;
    let mut gadgets = intuition.AddGList(&window, &list, !0)?;
    intuition.RefreshGList(&gadgets);
    gadtools.GT_RefreshWindow(&gadgets);
    let _strip = intuition.SetMenuStrip(&window, &menus)?;
    loop {
        exec.Wait(window.signal_mask());
        while let Some((class, code, id)) = gadtools.GT_GetIMsg(&gadgets).map(|message| (message.class(), message.code(), message.gadget().map(|gadget| gadget.gadget_id()))) {
            match (class, id, intuition.ItemAddress(&menus, code).map(|item| item.user_data())) {
                (t::IDCMP_CLOSEWINDOW, _, _) | (t::IDCMP_MENUPICK, _, Some(2)) => return Some(()),
                (t::IDCMP_REFRESHWINDOW, _, _) => drop(gadtools.GT_BeginRefresh(&mut gadgets)),
                (t::IDCMP_GADGETUP, Some(1), _) | (t::IDCMP_MENUPICK, _, Some(1)) => intuition.DisplayBeep(&screen),
                _ => {}
            }
        }
    }
}

/// The same loop taking each message whole, and every item of a multiple menu selection.
fn messages(intuition: &Intuition, gadtools: &Gadtools, menus: &Menus<'_>, gadgets: &mut WindowGadgets<'_>) -> u32 {
    let mut picked = 0;
    loop {
        let Some(message) = gadtools.GT_GetIMsg(gadgets) else { break };
        let (class, mut code) = (message.class(), message.code());
        gadtools.GT_ReplyIMsg(message);
        match class {
            t::IDCMP_REFRESHWINDOW => drop(gadtools.GT_BeginRefresh(gadgets)),
            t::IDCMP_MENUPICK => while let Some(item) = intuition.ItemAddress(menus, code) {
                picked += item.user_data();
                code = item.next_select();
            },
            _ => {}
        }
    }
    picked
}

fn gadgets<'v>(intuition: &Intuition, gadtools: &'v Gadtools, screen: &Screen<'_>, vi: &'v VisualInfo<'v>, window: &Window<'_>) -> Option<()> {
    let _: NonNull<core::ffi::c_void> = vi.as_raw();
    let font: TextAttr<'_> = screen.font()?;
    let _: (i16, i8, i8, i8, i8) = (screen.bar_height().into(), screen.wbor_top(), screen.wbor_left(), screen.wbor_right(), screen.wbor_bottom());
    let _: (i8, i8, i8, i8, i16, i16, i16, i16) = (window.border_left(), window.border_top(), window.border_right(), window.border_bottom(), window.inner_width(), window.inner_height(), window.mouse_x(), window.mouse_y());
    let list: GadgetList<'v> = gadtools.CreateContext()?;
    let _: NonNull<t::Gadget> = list.as_raw();
    let ng = NewGadget { ng_LeftEdge: 10, ng_TopEdge: 20, ng_Width: 100, ng_Height: 14, ng_GadgetText: Some(c"Label"), ng_TextAttr: font, ng_GadgetID: 1, ng_Flags: t::PLACETEXT_LEFT | t::NG_HIGHLABEL, ng_VisualInfo: vi, ng_UserData: 7 };
    let labels = [c"One", c"Two"];
    // The texts and labels may go once the call returns: the list keeps copies.
    let string = {
        let text = *b"temporary\0";
        gadtools.CreateGadgetA(Kind::String, &list, &ng, &[GadgetTag::GTST_String(core::ffi::CStr::from_bytes_with_nul(&text).ok()?), GadgetTag::GTST_MaxChars(40), GadgetTag::GA_TabCycle(true), GadgetTag::GA_Immediate(true), GadgetTag::GA_Disabled(false)])?
    };
    let button = gadtools.CreateGadgetA(Kind::Button, &list, &ng, &[GadgetTag::GT_Underscore(b'_')])?;
    let checkbox = gadtools.CreateGadgetA(Kind::Checkbox, &list, &ng, &[GadgetTag::GTCB_Checked(true), GadgetTag::GTCB_Scaled(true)])?;
    let integer = gadtools.CreateGadgetA(Kind::Integer, &list, &ng, &[GadgetTag::GTIN_Number(-1), GadgetTag::GTIN_MaxChars(8)])?;
    let cycle = gadtools.CreateGadgetA(Kind::Cycle, &list, &ng, &[GadgetTag::GTCY_Labels(&labels), GadgetTag::GTCY_Active(1)])?;
    let listview = gadtools.CreateGadgetA(Kind::ListView, &list, &ng, &[GadgetTag::GTLV_Labels(&labels), GadgetTag::GTLV_Top(0), GadgetTag::GTLV_Selected(Some(1)), GadgetTag::GTLV_ShowSelected(), GadgetTag::GTLV_ReadOnly(false), GadgetTag::GTLV_ScrollWidth(16), GadgetTag::GTLV_MakeVisible(1), GadgetTag::LAYOUTA_Spacing(1)])?;
    let text = gadtools.CreateGadgetA(Kind::Text, &list, &ng, &[GadgetTag::GTTX_Text(c"shown"), GadgetTag::GTTX_Border(true)])?;
    let number = gadtools.CreateGadgetA(Kind::Number, &list, &ng, &[GadgetTag::GTNM_Number(5), GadgetTag::GTNM_Border(true)])?;
    let slider = gadtools.CreateGadgetA(Kind::Slider, &list, &ng, &[GadgetTag::GTSL_Min(0), GadgetTag::GTSL_Max(10), GadgetTag::GTSL_Level(5), GadgetTag::PGA_Freedom(Freedom::Vertical), GadgetTag::GA_RelVerify(true)])?;
    let scroller = gadtools.CreateGadgetA(Kind::Scroller, &list, &ng, &[GadgetTag::GTSC_Top(0), GadgetTag::GTSC_Total(10), GadgetTag::GTSC_Visible(2), GadgetTag::GTSC_Arrows(16), GadgetTag::PGA_Freedom(Freedom::Horizontal)])?;
    let mx = gadtools.CreateGadgetA(Kind::Mx, &list, &ng, &[GadgetTag::GTMX_Labels(&labels), GadgetTag::GTMX_Active(0), GadgetTag::GTMX_Spacing(1), GadgetTag::GTMX_Scaled(true), GadgetTag::GTMX_TitlePlace(Place::Above)])?;
    let palette: Gadget<'_> = gadtools.CreateGadgetA(Kind::Palette, &list, &ng, &[GadgetTag::GTPA_Depth(2), GadgetTag::GTPA_Color(1), GadgetTag::GTPA_ColorOffset(0), GadgetTag::GTPA_IndicatorWidth(20), GadgetTag::GTPA_IndicatorHeight(10)])?;
    let _: (Kind, u16, u32, i16, i16, i16, i16, NonNull<t::Gadget>) = (button.kind(), button.gadget_id(), button.user_data(), button.left_edge(), button.top_edge(), button.width(), button.height(), button.as_raw());
    let mut buffer = [0u8; 41];
    let _: Option<&core::ffi::CStr> = string.string(&mut buffer);

    let mut attached: WindowGadgets<'_> = intuition.AddGList(window, &list, !0)?;
    let _: &Window<'_> = attached.window();
    intuition.RefreshGList(&attached);
    gadtools.GT_RefreshWindow(&attached);
    let _: bool = gadtools.GT_SetGadgetAttrsA(&listview, &attached, &[GadgetTag::GTLV_Labels(&[c"New", c"Rows"]), GadgetTag::GTLV_Selected(None)]);
    let _: bool = gadtools.GT_SetGadgetAttrsA(&cycle, &attached, &[GadgetTag::GTCY_Labels(&[c"Other"]), GadgetTag::GTCY_Active(0)]);
    let _: bool = gadtools.GT_SetGadgetAttrsA(&text, &attached, &[GadgetTag::GTTX_Text(c"changed")]);
    if let Some(v39) = gadtools.v39() {
        let (mut checked, mut level) = (0, 0);
        let _: i32 = v39.GT_GetGadgetAttrsA(&checkbox, &attached, &mut [GetTag::GTCB_Checked(&mut checked)]);
        let _: i32 = v39.GT_GetGadgetAttrsA(&slider, &attached, &mut [GetTag::GTSL_Level(&mut level), GetTag::GA_Disabled(&mut checked)]);
    }
    let _: bool = gadtools.DrawBevelBoxA(window, 0, 0, 10, 10, &[BevelTag::GT_VisualInfo(vi), BevelTag::GTBB_Recessed(), BevelTag::GTBB_FrameType(Frame::Button)]);
    if let Some(message) = gadtools.GT_GetIMsg(&attached) {
        let message: IMsg<'_> = message;
        let _: (u32, u16, u16, i16, i16, u32, u32, NonNull<t::IntuiMessage>) = (message.class(), message.code(), message.qualifier(), message.mouse_x(), message.mouse_y(), message.seconds(), message.micros(), message.as_raw());
        let _: Option<u16> = message.gadget().map(|gadget| gadget.gadget_id());
    }
    let refresh: Refresh<'_> = gadtools.GT_BeginRefresh(&mut attached);
    gadtools.GT_EndRefresh(refresh);

    // A new set of gadgets: remove the old list, add the new one, free the old.
    let second = gadtools.CreateContext()?;
    let again = gadtools.CreateGadgetA(Kind::Button, &second, &ng, &[])?;
    intuition.RemoveGList(attached);
    let attached = intuition.AddGList(window, &second, !0)?;
    gadtools.FreeGadgets(list);
    intuition.RefreshGList(&attached);
    gadtools.GT_RefreshWindow(&attached);
    let _: bool = gadtools.GT_SetGadgetAttrsA(&again, &attached, &[GadgetTag::GA_Disabled(true)]);
    // Without gadgets the window's messages are its own again.
    drop(attached);
    drop(window.get_msg());
    Some(())
}

fn menus<'a>(intuition: &Intuition, gadtools: &'a Gadtools, vi: &'a VisualInfo<'a>, window: &Window<'_>, title: &'a core::ffi::CStr) -> Option<()> {
    let _: *const u8 = NM_BARLABEL;
    let checkit = t::CHECKIT as u16;
    // Style Guide: command keys, an ellipsis, bars, sub-items, a toggle, exclusive items, disabled items.
    let array = [
        NewMenu::new(t::NM_TITLE as u8, title, None, 0, 0, 0),
        NewMenu::new(t::NM_ITEM as u8, c"Open...", Some(c"O"), 0, 0, 1),
        NewMenu::new(t::NM_ITEM as u8, c"Save", Some(c"S"), t::NM_ITEMDISABLED as u16, 0, 2),
        NewMenu::barlabel(t::NM_ITEM as u8),
        NewMenu::new(t::NM_ITEM as u8, c"Print", None, 0, 0, 3),
        NewMenu::new(t::NM_SUB as u8, c"Draft", Some(c"shift P"), t::NM_COMMANDSTRING as u16, 0, 4),
        NewMenu::barlabel(t::NM_SUB as u8),
        NewMenu::new(t::NM_SUB as u8, c"Final", None, 0, 0, 5),
        NewMenu::new(t::NM_TITLE as u8, c"Settings", None, t::NM_MENUDISABLED as u16, 0, 0),
        NewMenu::new(t::NM_ITEM as u8, c"Create icons?", None, checkit | (t::MENUTOGGLE | t::CHECKED) as u16, 0, 6),
        NewMenu::new(t::NM_ITEM as u8, c"Small", None, checkit | t::CHECKED as u16, !0b010, 7),
        NewMenu::new(t::NM_ITEM as u8, c"Large", None, checkit, !0b100, 8),
        NewMenu::END,
    ];
    let mut menus: Menus<'_> = match gadtools.CreateMenusA(&array, &[MenuTag::GTMN_FrontPen(1)]) {
        Ok(menus) => menus,
        Err(code) => return (code == t::GTMENU_INVALID || code == t::GTMENU_NOMEM || code == t::GTMENU_TRIMMED).then_some(()),
    };
    let _: bool = gadtools.LayoutMenusA(&mut menus, vi, &[MenuTag::GTMN_NewLookMenus(true)]);
    let _: (NonNull<t::Menu>, Option<u32>) = (menus.as_raw(), menus.menu_user_data(1));
    let large = FULLMENUNUM(1, 2, t::NOSUB as u16);
    let _: (u16, u16, u16, u16) = (MENUNUM(large), ITEMNUM(large), SUBNUM(large), SHIFTMENU(1) | SHIFTITEM(2) | SHIFTSUB(t::NOSUB as u16));
    let strip: MenuStrip<'_> = intuition.SetMenuStrip(window, &menus)?;
    // Enable and disable an item, a sub-item and a whole menu while attached.
    let _: bool = intuition.OnMenu(&strip, FULLMENUNUM(0, 1, t::NOSUB as u16));
    let _: bool = intuition.OffMenu(&strip, FULLMENUNUM(0, 3, 0));
    let _: bool = intuition.OnMenu(&strip, FULLMENUNUM(1, t::NOITEM as u16, t::NOSUB as u16));
    // Read an item: CHECKED as the user left it, and the next selection.
    let item: MenuItem<'_> = intuition.ItemAddress(&menus, large)?;
    let _: (u16, u16, i32, u32, NonNull<t::MenuItem>) = (item.flags(), item.next_select(), item.mutual_exclude(), item.user_data(), item.as_raw());
    // Check "Large" and uncheck "Small": clear the strip, change the flags, reset it.
    intuition.ClearMenuStrip(strip);
    let mut item = menus.item_mut(large)?;
    let (flags, _excluded): (u16, i32) = (item.flags(), item.mutual_exclude());
    item.set_flags(flags | t::CHECKED as u16);
    let mut small = menus.item_mut(FULLMENUNUM(1, 1, t::NOSUB as u16))?;
    let flags = small.flags();
    small.set_flags(flags & !(t::CHECKED as u16));
    let strip = intuition.ResetMenuStrip(window, &menus)?;
    // Replace the strip: clear it, attach other menus, free the old ones.
    let other = [NewMenu::new(t::NM_TITLE as u8, c"Other", None, 0, 0, 0), NewMenu::new(t::NM_ITEM as u8, c"Item", None, 0, 0, 0), NewMenu::END];
    let mut replacement = gadtools.CreateMenusA(&other, &[]).ok()?;
    let _: bool = gadtools.LayoutMenusA(&mut replacement, vi, &[]);
    intuition.ClearMenuStrip(strip);
    let strip = intuition.SetMenuStrip(window, &replacement)?;
    gadtools.FreeMenus(menus);
    drop(strip);
    gadtools.FreeMenus(replacement);
    Some(())
}

fn visual(intuition: &Intuition, gadtools: &Gadtools) -> Option<()> {
    let screen = intuition.LockPubScreen(None)?;
    let vi = gadtools.GetVisualInfoA(&screen)?;
    gadtools.FreeVisualInfo(vi);
    intuition.UnlockPubScreen(screen);
    Some(())
}
fn main() {}
