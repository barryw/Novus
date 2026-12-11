//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Exec, Gadtools, Graphics, Intuition};
use amiga_sys::gadtools::{BevelTag, Frame, Freedom, Gadget, GadgetList, GadgetTag, GetTag, IMsg, Kind, MenuItem, MenuTag, Menus, NewGadget, NewMenu, Place, Refresh, VisualInfo, NM_BARLABEL};
use amiga_sys::intuition::{FULLMENUNUM, ITEMNUM, MENUNUM, SHIFTITEM, SHIFTMENU, SHIFTSUB, SUBNUM, Screen, TextAttr, Window, WindowTag};
use core::ptr::NonNull;

/// A `static` array, as in C.
static MENU: [NewMenu<'static>; 7] = [
    NewMenu::new(t::NM_TITLE as u8, c"Project", None, 0, 0, 0),
    NewMenu::new(t::NM_ITEM as u8, c"Beep", Some(c"B"), 0, 0, 1),
    NewMenu::new(t::NM_ITEM as u8, c"Loud?", None, (t::CHECKIT | t::MENUTOGGLE) as u16, 0, 2),
    NewMenu::new(t::NM_ITEM as u8, c"Fewer menus", None, 0, 0, 3),
    NewMenu::barlabel(t::NM_ITEM as u8),
    NewMenu::new(t::NM_ITEM as u8, c"Quit", Some(c"Q"), 0, 0, 4),
    NewMenu::END,
];
const LOUD: u16 = FULLMENUNUM(0, 1, t::NOSUB as u16);

/// A program's whole GadTools state in one value with one lifetime: that of
/// the screen and its VisualInfo, which an outer frame holds.
struct App<'v> {
    exec: &'v Exec,
    intuition: &'v Intuition,
    gadtools: &'v Gadtools,
    gfx: &'v Graphics,
    screen: &'v Screen<'v>,
    vi: &'v VisualInfo<'v>,
    window: Window<'v>,
}

impl<'v> App<'v> {
    fn open(exec: &'v Exec, intuition: &'v Intuition, gadtools: &'v Gadtools, gfx: &'v Graphics, screen: &'v Screen<'v>, vi: &'v VisualInfo<'v>) -> Option<Self> {
        let idcmp = t::IDCMP_CLOSEWINDOW | t::IDCMP_REFRESHWINDOW | t::IDCMP_NEWSIZE | t::IDCMP_MENUPICK | t::BUTTONIDCMP;
        let window = intuition.OpenWindowTagList(&[WindowTag::Screen(screen), WindowTag::InnerWidth(200), WindowTag::InnerHeight(40), WindowTag::SizeGadget(true), WindowTag::CloseGadget(true), WindowTag::NewLookMenus(true), WindowTag::IDCMP(idcmp)])?;
        let mut app = Self { exec, intuition, gadtools, gfx, screen, vi, window };
        app.gadgets()?;
        app.menus(&MENU)?;
        Some(app)
    }

    /// Builds the gadget set for the window's size now, in place of the one before.
    fn gadgets(&mut self) -> Option<()> {
        drop(self.intuition.RemoveGList(&mut self.window));
        let mut list = self.gadtools.CreateContext()?;
        let ng = NewGadget { ng_LeftEdge: self.window.border_left() as i16 + 10, ng_TopEdge: self.window.border_top() as i16 + 10, ng_Width: self.window.inner_width() - 20, ng_Height: 14, ng_GadgetText: Some(c"_Beep"), ng_TextAttr: self.screen.font()?, ng_GadgetID: 1, ng_Flags: t::PLACETEXT_IN, ng_VisualInfo: self.vi, ng_UserData: 0 };
        self.gadtools.CreateGadgetA(Kind::Button, &mut list, &ng, &[GadgetTag::GT_Underscore(b'_')])?;
        self.intuition.AddGList(&mut self.window, list, !0).ok()?;
        self.intuition.RefreshGList(&self.window);
        self.gadtools.GT_RefreshWindow(&self.window);
        Some(())
    }

    /// Replaces the whole menu strip.
    fn menus(&mut self, array: &[NewMenu<'_>]) -> Option<()> {
        let mut menus = self.gadtools.CreateMenusA(array, &[]).ok()?;
        self.gadtools.LayoutMenusA(&mut menus, self.vi, &[MenuTag::GTMN_NewLookMenus(true)]).then_some(())?;
        drop(self.intuition.ClearMenuStrip(&mut self.window));
        self.intuition.SetMenuStrip(&mut self.window, menus).ok()
    }

    /// Sets an item's checkmark: clear the strip, change the flag, reset the strip.
    fn check(&mut self, number: u16, checked: bool) -> Option<()> {
        let mut menus = self.intuition.ClearMenuStrip(&mut self.window)?;
        menus.item_mut(number)?.set_checked(checked);
        self.intuition.ResetMenuStrip(&mut self.window, menus).ok()
    }

    /// The event loop; returns when the window is to close.
    fn run(&mut self) -> Option<()> {
        loop {
            self.exec.Wait(self.window.signal_mask());
            loop {
                let Some(message) = self.gadtools.GT_GetIMsg(&self.window) else { break };
                let (class, mut code, id) = (message.class(), message.code(), message.gadget().map(|gadget| gadget.gadget_id()));
                self.gadtools.GT_ReplyIMsg(message);
                match (class, id) {
                    (t::IDCMP_CLOSEWINDOW, _) => return Some(()),
                    (t::IDCMP_NEWSIZE, _) => self.gadgets()?,
                    (t::IDCMP_GADGETUP, Some(1)) => self.intuition.DisplayBeep(self.screen),
                    (t::IDCMP_REFRESHWINDOW, _) => {
                        let refresh = self.gadtools.GT_BeginRefresh(&mut self.window);
                        self.gadtools.DrawBevelBoxA(&refresh.rport(self.gfx), 4, 30, 60, 8, &[BevelTag::GT_VisualInfo(self.vi), BevelTag::GTBB_Recessed()]);
                    }
                    (t::IDCMP_MENUPICK, _) => while let Some(picked) = self.intuition.ItemAddress(self.window.menu_strip()?, code).map(|item| (item.user_data(), item.flags(), item.next_select())) {
                        match picked.0 {
                            1 => self.intuition.DisplayBeep(self.screen),
                            2 => self.check(LOUD, picked.1 & t::CHECKED as u16 == 0)?,
                            3 => self.menus(&[NewMenu::new(t::NM_TITLE as u8, c"Project", None, 0, 0, 0), NewMenu::new(t::NM_ITEM as u8, c"Quit", Some(c"Q"), 0, 0, 4), NewMenu::END])?,
                            _ => return Some(()),
                        }
                        code = picked.2;
                    },
                    _ => {}
                }
            }
        }
    }
}

fn main_like(exec: &Exec, intuition: &Intuition, gadtools: &Gadtools, gfx: &Graphics) -> Option<()> {
    let screen = intuition.LockPubScreen(None)?;
    let vi = gadtools.GetVisualInfoA(&screen)?;
    App::open(exec, intuition, gadtools, gfx, &screen, &vi)?.run()
}

fn gadgets<'v>(intuition: &'v Intuition, gadtools: &'v Gadtools, gfx: &Graphics, screen: &'v Screen<'_>, vi: &'v VisualInfo<'v>, window: &mut Window<'v>) -> Option<()> {
    let _: NonNull<core::ffi::c_void> = vi.as_raw();
    let font: TextAttr<'_> = screen.font()?;
    let attr: amiga_sys::graphics::FontAttr = screen.rast_port_font()?;
    let fixed: TextAttr<'_> = (&attr).into();
    let _: (i16, i8, i8, i8, i8) = (screen.bar_height().into(), screen.wbor_top(), screen.wbor_left(), screen.wbor_right(), screen.wbor_bottom());
    let _: (i8, i8, i8, i8, i16, i16, i16, i16) = (window.border_left(), window.border_top(), window.border_right(), window.border_bottom(), window.inner_width(), window.inner_height(), window.mouse_x(), window.mouse_y());
    let mut list: GadgetList<'v> = gadtools.CreateContext()?;
    let _: NonNull<t::Gadget> = list.as_raw();
    let ng = NewGadget { ng_LeftEdge: 10, ng_TopEdge: 20, ng_Width: 100, ng_Height: 14, ng_GadgetText: Some(c"Label"), ng_TextAttr: font, ng_GadgetID: 1, ng_Flags: t::PLACETEXT_LEFT | t::NG_HIGHLABEL, ng_VisualInfo: vi, ng_UserData: 7 };
    let labels = [c"One", c"Two"];
    // The texts and labels may go once the call returns: the list keeps copies.
    let string = {
        let text = *b"temporary\0";
        gadtools.CreateGadgetA(Kind::String, &mut list, &NewGadget { ng_GadgetID: 2, ..ng }, &[GadgetTag::GTST_String(core::ffi::CStr::from_bytes_with_nul(&text).ok()?), GadgetTag::GTST_MaxChars(40), GadgetTag::GA_TabCycle(true), GadgetTag::GA_Immediate(true), GadgetTag::GA_Disabled(false)])?
    };
    let button = gadtools.CreateGadgetA(Kind::Button, &mut list, &ng, &[GadgetTag::GT_Underscore(b'_')])?;
    let checkbox = gadtools.CreateGadgetA(Kind::Checkbox, &mut list, &ng, &[GadgetTag::GTCB_Checked(true), GadgetTag::GTCB_Scaled(true)])?;
    let integer = gadtools.CreateGadgetA(Kind::Integer, &mut list, &ng, &[GadgetTag::GTIN_Number(-1), GadgetTag::GTIN_MaxChars(8)])?;
    let cycle = gadtools.CreateGadgetA(Kind::Cycle, &mut list, &ng, &[GadgetTag::GTCY_Labels(&labels), GadgetTag::GTCY_Active(1)])?;
    let listview = gadtools.CreateGadgetA(Kind::ListView, &mut list, &ng, &[GadgetTag::GTLV_Labels(&labels), GadgetTag::GTLV_Top(0), GadgetTag::GTLV_Selected(Some(1)), GadgetTag::GTLV_ShowSelected(), GadgetTag::GTLV_ReadOnly(false), GadgetTag::GTLV_ScrollWidth(16), GadgetTag::GTLV_MakeVisible(1), GadgetTag::LAYOUTA_Spacing(1)])?;
    let text = gadtools.CreateGadgetA(Kind::Text, &mut list, &ng, &[GadgetTag::GTTX_Text(c"shown"), GadgetTag::GTTX_Border(true)])?;
    let number = gadtools.CreateGadgetA(Kind::Number, &mut list, &ng, &[GadgetTag::GTNM_Number(5), GadgetTag::GTNM_Border(true)])?;
    let slider = gadtools.CreateGadgetA(Kind::Slider, &mut list, &ng, &[GadgetTag::GTSL_Min(0), GadgetTag::GTSL_Max(10), GadgetTag::GTSL_Level(5), GadgetTag::PGA_Freedom(Freedom::Vertical), GadgetTag::GA_RelVerify(true)])?;
    let scroller = gadtools.CreateGadgetA(Kind::Scroller, &mut list, &ng, &[GadgetTag::GTSC_Top(0), GadgetTag::GTSC_Total(10), GadgetTag::GTSC_Visible(2), GadgetTag::GTSC_Arrows(16), GadgetTag::PGA_Freedom(Freedom::Horizontal)])?;
    let mx = gadtools.CreateGadgetA(Kind::Mx, &mut list, &ng, &[GadgetTag::GTMX_Labels(&labels), GadgetTag::GTMX_Active(0), GadgetTag::GTMX_Spacing(1), GadgetTag::GTMX_Scaled(true), GadgetTag::GTMX_TitlePlace(Place::Above)])?;
    let palette: Gadget = gadtools.CreateGadgetA(Kind::Palette, &mut list, &ng, &[GadgetTag::GTPA_Depth(2), GadgetTag::GTPA_Color(1), GadgetTag::GTPA_ColorOffset(0), GadgetTag::GTPA_IndicatorWidth(20), GadgetTag::GTPA_IndicatorHeight(10)])?;
    let _: (Kind, u16, u32, i16, i16, i16, i16, NonNull<t::Gadget>) = (button.kind(), button.gadget_id(), button.user_data(), button.left_edge(), button.top_edge(), button.width(), button.height(), button.as_raw());
    // A gadget is found again by its id, in the list or in the window that has it.
    let _: Option<Gadget> = list.gadget(2);

    intuition.AddGList(window, list, !0).ok()?;
    intuition.RefreshGList(window);
    gadtools.GT_RefreshWindow(window);
    let string: Gadget = window.gadgets()?.gadget(2)?;
    let mut buffer = [0u8; 41];
    let _: Option<&core::ffi::CStr> = string.string(window, &mut buffer);
    // The length, with the buffer left to the caller; whether the user is typing in it; the texts of the other kinds.
    let _: Option<&[u8]> = string.string_into(window, &mut buffer).map(|length| &buffer[..length]);
    let _: Option<bool> = string.is_active(window);
    let _: (Option<usize>, Option<usize>, Option<usize>) = (listview.label_count(window), listview.label(window, 0, &mut buffer), text.label(window, 0, &mut buffer));
    intuition.ActivateWindow(window);
    let _: bool = intuition.ActivateGadget(&string, window);
    let _: bool = gadtools.GT_SetGadgetAttrsA(&listview, window, &[GadgetTag::GTLV_Labels(&[c"New", c"Rows"]), GadgetTag::GTLV_Selected(None)]);
    let _: bool = gadtools.GT_SetGadgetAttrsA(&cycle, window, &[GadgetTag::GTCY_Labels(&[c"Other"]), GadgetTag::GTCY_Active(0)]);
    let _: bool = gadtools.GT_SetGadgetAttrsA(&text, window, &[GadgetTag::GTTX_Text(c"changed")]);
    if let Some(v39) = gadtools.v39() {
        let (mut checked, mut level) = (0, 0);
        let _: i32 = v39.GT_GetGadgetAttrsA(&checkbox, window, &mut [GetTag::GTCB_Checked(&mut checked)]);
        let _: i32 = v39.GT_GetGadgetAttrsA(&slider, window, &mut [GetTag::GTSL_Level(&mut level), GetTag::GA_Disabled(&mut checked)]);
        let (mut rows, mut total, mut visible, mut address) = (0, 0, 0, 0);
        let _: i32 = v39.GT_GetGadgetAttrsA(&listview, window, &mut [GetTag::GTLV_Labels(&mut rows), GetTag::GTLV_Total(&mut total), GetTag::GTLV_Visible(&mut visible)]);
        let _: i32 = v39.GT_GetGadgetAttrsA(&cycle, window, &mut [GetTag::GTCY_Labels(&mut address)]) + v39.GT_GetGadgetAttrsA(&string, window, &mut [GetTag::GTST_String(&mut address)]);
        let _: i32 = v39.GT_GetGadgetAttrsA(&text, window, &mut [GetTag::GTTX_Text(&mut address)]) + v39.GT_GetGadgetAttrsA(&palette, window, &mut [GetTag::GTPA_ColorTable(&mut address)]);
    }
    // Drawing: the window's RastPort is a guard of the graphics handle's; a font lasts as long as the guard.
    {
        let topaz = gfx.OpenFont(fixed.ta_Name, fixed.ta_YSize, fixed.ta_Style, fixed.ta_Flags)?;
        let rp = window.rport(gfx);
        let _: bool = gfx.SetFont(&rp, &topaz);
        gfx.Move(&rp, 10, 60);
        let _: (bool, bool, bool) = (gfx.Text(&rp, b"text"), gfx.RectFill(&rp, 10, 70, 20, 80), gfx.EraseRect(&rp, 10, 70, 20, 80));
        let _: bool = gadtools.DrawBevelBoxA(&rp, 0, 0, 10, 10, &[BevelTag::GT_VisualInfo(vi), BevelTag::GTBB_Recessed(), BevelTag::GTBB_FrameType(Frame::Button)]);
    }
    if let Some(message) = gadtools.GT_GetIMsg(window) {
        let message: IMsg<'_> = message;
        let _: (u32, u16, u16, i16, i16, u32, u32, NonNull<t::IntuiMessage>) = (message.class(), message.code(), message.qualifier(), message.mouse_x(), message.mouse_y(), message.seconds(), message.micros(), message.as_raw());
        let _: Option<u16> = message.gadget().map(|gadget| gadget.gadget_id());
    }
    let refresh: Refresh<'_> = gadtools.GT_BeginRefresh(window);
    gfx.SetAPen(&refresh.rport(gfx), 1);
    gadtools.GT_EndRefresh(refresh);
    // The list comes back out of the window; without it the window's messages are its own again.
    let list: GadgetList<'v> = intuition.RemoveGList(window)?;
    gadtools.FreeGadgets(list);
    drop(window.get_msg());
    // A handle whose list is gone is refused.
    let _: bool = gadtools.GT_SetGadgetAttrsA(&button, window, &[GadgetTag::GA_Disabled(true)]);
    Some(())
}

fn menus<'a>(intuition: &Intuition, gadtools: &'a Gadtools, vi: &'a VisualInfo<'a>, window: &mut Window<'a>) -> Option<()> {
    let _: *const u8 = NM_BARLABEL;
    let checkit = t::CHECKIT as u16;
    // The array and its strings are only read during the call: the menus keep copies.
    let mut menus: Menus<'a> = {
        let title = *b"Project\0";
        // Style Guide: command keys, an ellipsis, bars, sub-items, a toggle, exclusive items, disabled items.
        let array = [
            NewMenu::new(t::NM_TITLE as u8, core::ffi::CStr::from_bytes_with_nul(&title).ok()?, None, 0, 0, 0),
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
        match gadtools.CreateMenusA(&array, &[MenuTag::GTMN_FrontPen(1)]) {
            Ok(menus) => menus,
            Err(code) => return (code == t::GTMENU_INVALID || code == t::GTMENU_NOMEM || code == t::GTMENU_TRIMMED).then_some(()),
        }
    };
    let _: bool = gadtools.LayoutMenusA(&mut menus, vi, &[MenuTag::GTMN_NewLookMenus(true)]);
    let _: (NonNull<t::Menu>, Option<u32>) = (menus.as_raw(), menus.menu_user_data(1));
    let large = FULLMENUNUM(1, 2, t::NOSUB as u16);
    let _: (u16, u16, u16, u16) = (MENUNUM(large), ITEMNUM(large), SUBNUM(large), SHIFTMENU(1) | SHIFTITEM(2) | SHIFTSUB(t::NOSUB as u16));
    let menus = match intuition.SetMenuStrip(window, menus) {
        Ok(()) => None,
        Err(menus) => Some(menus),
    };
    let _: Option<&Menus<'a>> = window.menu_strip();
    // Enable and disable an item, a sub-item and a whole menu while attached.
    let _: bool = intuition.OnMenu(window, FULLMENUNUM(0, 1, t::NOSUB as u16));
    let _: bool = intuition.OffMenu(window, FULLMENUNUM(0, 3, 0));
    let _: bool = intuition.OnMenu(window, FULLMENUNUM(1, t::NOITEM as u16, t::NOSUB as u16));
    // Read an item: CHECKED as the user left it, and the next selection.
    let item: MenuItem<'_> = intuition.ItemAddress(window.menu_strip()?, large)?;
    let _: (u16, u16, i32, u32, NonNull<t::MenuItem>) = (item.flags(), item.next_select(), item.mutual_exclude(), item.user_data(), item.as_raw());
    // Its label and the pen it is written in; neither for a separator bar.
    let _: (Option<&core::ffi::CStr>, Option<u8>) = (item.text(), item.text_pen());
    // Check "Large" and uncheck "Small": clear the strip, change the flags, reset it.
    let mut menus: Menus<'a> = intuition.ClearMenuStrip(window)?;
    let mut item = menus.item_mut(large)?;
    let (_flags, _excluded): (u16, i32) = (item.flags(), item.mutual_exclude());
    item.set_checked(true);
    item.set_enabled(true);
    item.set_next_select(t::MENUNULL as u16);
    menus.item_mut(FULLMENUNUM(1, 1, t::NOSUB as u16))?.set_checked(false);
    intuition.ResetMenuStrip(window, menus).ok()?;
    // Replace the strip: clear it and free the old menus, attach others.
    let mut replacement = gadtools.CreateMenusA(&[NewMenu::new(t::NM_TITLE as u8, c"Other", None, 0, 0, 0), NewMenu::new(t::NM_ITEM as u8, c"Item", None, 0, 0, 0), NewMenu::END], &[]).ok()?;
    let _: bool = gadtools.LayoutMenusA(&mut replacement, vi, &[]);
    gadtools.FreeMenus(intuition.ClearMenuStrip(window)?);
    intuition.SetMenuStrip(window, replacement).ok()
}

/// A window someone else closes, such as a window.class object's.
unsafe fn borrowed(intuition: &Intuition, gadtools: &Gadtools, vi: &VisualInfo<'_>, raw: NonNull<t::Window>) -> Option<()> {
    // SAFETY: the caller's.
    let mut window = unsafe { Window::borrow_raw(intuition, raw) }?;
    let mut menus = gadtools.CreateMenusA(&MENU, &[]).ok()?;
    gadtools.LayoutMenusA(&mut menus, vi, &[]).then_some(())?;
    intuition.SetMenuStrip(&mut window, menus).ok()?;
    drop(window.get_msg());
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
