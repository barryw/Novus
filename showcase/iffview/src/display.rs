//! A picture on a screen of its own: the display mode from the display
//! database, the screen and its backdrop window from Intuition, the picture
//! blitted in, the menu strip from GadTools in pens chosen from the picture's
//! colours, and the events that scroll the picture. A screen without a picture is what is left when one cannot be
//! shown.

use crate::chip::{self, Planar};
use crate::ilbm::{self, EXTRA_HALFBRITE, HAM, HIRES, Header, LACE, Picture, Rgb};
use crate::layout::Layout;
use crate::legible;
use crate::menu::{Command, MENU};
use crate::sys::Sys;
use amiga_sys::Tags;
use amiga_sys::gadtools::{MenuItem, MenuTag, Menus};
use amiga_sys::intuition::{Overscan, Screen, ScreenTag, Window, WindowTag};
use amiga_sys::types as t;
use std::fmt;

/// Why a picture could not be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The display database has no mode for the picture.
    NoMode(u32),
    /// The mode shows fewer planes than the picture has.
    TooDeep { planes: u8, most: u16, mode: String },
    /// No chip memory for the picture's bitmap, or a size the blitter refuses.
    NoBitMap,
    /// `OpenScreenTagList` failed with this `OSERR_` code.
    NoScreen(u32),
    NoWindow,
    /// The screen's bitmap is not one of bitplanes.
    NotPlanar,
    /// A blit was refused.
    Blit,
    /// GadTools made no menus, or Intuition did not take them.
    NoMenus(&'static str),
    /// There is no picture on the screen to save or copy.
    NoPicture,
    Picture(ilbm::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NoMode(mode) => write!(f, "no display mode for the picture (it asks for {mode:#x})"),
            Error::TooDeep { planes, most, mode } => write!(f, "the picture has {planes} bitplanes and {mode} shows at most {most}"),
            Error::NoBitMap => f.write_str("not enough chip memory for the picture"),
            Error::NoScreen(code) => {
                let why = match *code {
                    t::OSERR_NOMONITOR => "the monitor is not available",
                    t::OSERR_NOCHIPS => "it needs newer custom chips",
                    t::OSERR_NOMEM => "not enough memory",
                    t::OSERR_NOCHIPMEM => "not enough chip memory",
                    t::OSERR_UNKNOWNMODE => "the display mode is unknown",
                    t::OSERR_TOODEEP => "too many bitplanes for this hardware",
                    _ => "Intuition gave no reason",
                };
                write!(f, "cannot open a screen: {why}")
            }
            Error::NoWindow => f.write_str("cannot open a window on the screen"),
            Error::NotPlanar => f.write_str("the screen's bitmap is not made of bitplanes"),
            Error::Blit => f.write_str("the picture could not be copied"),
            Error::NoMenus(step) => write!(f, "cannot make the menus: {step} failed"),
            Error::NoPicture => f.write_str("there is no picture on the screen"),
            Error::Picture(error) => write!(f, "{error}"),
        }
    }
}

/// A display mode chosen for a picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mode {
    pub id: u32,
    /// Its name in the display database, if it has one, and its number.
    pub name: String,
    /// Where the choice came from.
    pub source: &'static str,
}

/// A mode by the name the display database has for it, which comes with its
/// monitor's file, and by its number.
fn mode_name(sys: &Sys<'_>, id: u32) -> String {
    let name = sys.gfx.GetDisplayInfoData::<t::NameInfo>(id).map(|info| info.Name);
    let name = name.as_ref().and_then(|name| core::ffi::CStr::from_bytes_until_nul(name).ok()).map(|name| name.to_string_lossy());
    match name {
        Some(name) if !name.is_empty() => format!("{name} ({id:#010x})"),
        _ => format!("mode {id:#010x}"),
    }
}

/// Picks the display mode for a picture: the one its `CAMG` chunk names when
/// this system has it and it is deep enough; otherwise what `BestModeIDA`
/// finds for its size, depth and kind (graphics.library 39); otherwise the
/// old mode bits its size suggests.
pub fn choose_mode(sys: &Sys<'_>, picture: &Picture) -> Result<Mode, Error> {
    let header = &picture.header;
    let wanted = picture.view_mode();
    let usable = |id: u32| !sys.gfx.FindDisplayInfo(id).is_null() && sys.gfx.ModeNotAvailable(id) == 0;
    let most = |id: u32| sys.gfx.GetDisplayInfoData::<t::DimensionInfo>(id).map(|info| info.MaxDepth);
    let deep_enough = |id: u32| most(id).is_none_or(|most| header.planes as u16 <= most);
    let chosen = |id: u32, source: &'static str| Mode { id, name: mode_name(sys, id), source };

    if picture.camg.is_some() && usable(wanted) && deep_enough(wanted) {
        return Ok(chosen(wanted, "CAMG"));
    }
    if let Some(v39) = sys.gfx39 {
        let kind = if wanted & HAM != 0 {
            t::DIPF_IS_HAM
        } else if wanted & EXTRA_HALFBRITE != 0 {
            t::DIPF_IS_EXTRAHALFBRITE
        } else {
            0
        };
        let special = t::DIPF_IS_DUALPF | t::DIPF_IS_PF2PRI | t::DIPF_IS_HAM | t::DIPF_IS_EXTRAHALFBRITE;
        let tags = Tags::new()
            .tag(t::BIDTAG_NominalWidth, header.width as u32)
            .tag(t::BIDTAG_NominalHeight, header.height as u32)
            .tag(t::BIDTAG_Depth, header.planes as u32)
            .tag(t::BIDTAG_DIPFMustHave, kind)
            .tag(t::BIDTAG_DIPFMustNotHave, special & !kind);
        let best = v39.BestModeIDA(&tags);
        if best != t::INVALID_ID as u32 && usable(best) && deep_enough(best) {
            return Ok(chosen(best, "BestModeIDA"));
        }
    }
    // The mode bits of the original chip set, on the default monitor.
    let old = if picture.camg.is_some() { ilbm::guess_camg(header, picture.palette.len()) } else { wanted } & (HIRES | LACE | HAM | EXTRA_HALFBRITE);
    for id in [wanted, old] {
        if usable(id) {
            return match most(id) {
                Some(most) if (header.planes as u16) > most => Err(Error::TooDeep { planes: header.planes, most, mode: mode_name(sys, id) }),
                _ => Ok(chosen(id, "the picture's size")),
            };
        }
    }
    Err(Error::NoMode(wanted))
}

/// Copies a picture's rows into a bitmap of the same size.
fn write_rows(picture: &Picture, planar: &mut Planar<'_>) {
    for y in 0..picture.header.height as usize {
        for plane in 0..picture.header.planes as usize {
            planar.row_mut(plane, y).copy_from_slice(picture.row(y, plane));
        }
    }
}

/// Copies a bitmap's rows into a picture of the same size.
pub fn read_rows(planar: &Planar<'_>, picture: &mut Picture) {
    for y in 0..picture.header.height as usize {
        for plane in 0..picture.header.planes as usize {
            picture.row_mut(y, plane).copy_from_slice(planar.row(plane, y));
        }
    }
}

/// What the user asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Quit,
    /// Scroll by this many pixels.
    Scroll(i32, i32),
    /// Switch the screen's title bar on or off.
    TitleBar,
    /// A menu selection: the menu number of the first item picked, or
    /// `MENUNULL` when the menus were left without picking.
    Menu(u16),
    Ignore,
}

/// Pixels a cursor key scrolls by.
const STEP: i32 = 16;

/// What an IDCMP message means: a click of the left button, Esc or Q, or a
/// close request quits; T switches the title bar; the cursor keys scroll, a
/// screenful at a time with Shift; a menu selection is passed on. The right
/// button belongs to the menus and never quits.
pub fn translate(class: u32, code: u16, qualifier: u16, page: (i32, i32)) -> Event {
    let shifted = qualifier as u32 & (t::IEQUALIFIER_LSHIFT | t::IEQUALIFIER_RSHIFT) != 0;
    let (across, down) = if shifted { page } else { (STEP, STEP) };
    match (class, code as u32) {
        (t::IDCMP_MENUPICK, _) => Event::Menu(code),
        (t::IDCMP_CLOSEWINDOW, _) | (t::IDCMP_MOUSEBUTTONS, t::SELECTDOWN) => Event::Quit,
        (t::IDCMP_VANILLAKEY, 27 | 113 | 81) => Event::Quit,
        (t::IDCMP_VANILLAKEY, 116 | 84) => Event::TitleBar,
        (t::IDCMP_RAWKEY, t::CURSORUP) => Event::Scroll(0, -down),
        (t::IDCMP_RAWKEY, t::CURSORDOWN) => Event::Scroll(0, down),
        (t::IDCMP_RAWKEY, t::CURSORLEFT) => Event::Scroll(-across, 0),
        (t::IDCMP_RAWKEY, t::CURSORRIGHT) => Event::Scroll(across, 0),
        _ => Event::Ignore,
    }
}

/// The pens of a screen's menus, as the open screen has them, and what
/// they mean for reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pens {
    /// The pen of the menus' bar and panels: the screen's `BARBLOCKPEN`
    /// where menus have the new look (Intuition 39), its `BLOCKPEN` before.
    pub bar: usize,
    /// The pen of the bar's titles: `BARDETAILPEN`, or `DETAILPEN` before.
    pub bar_text: usize,
    /// The pen GadTools is asked to write the items in (`GTMN_FrontPen`):
    /// the one this program chose for the bar's titles. `None` leaves the
    /// choice to GadTools, on a screen with the system's own colours.
    pub text: Option<u8>,
    /// How far `bar_text` is from `bar` in brightness, of 255, in the
    /// colours the screen shows.
    pub contrast: u32,
    /// Whether a requester's text can be read on this screen. Where it
    /// cannot, requesters go to the default public screen.
    pub readable: bool,
}

/// Chooses a screen's pens from the colours of the picture it will show:
/// among the registers the picture sets, which in hold-and-modify are the
/// 16 or 64 base colours, the only ones a pen shows as they are.
fn choose_pens(picture: &Picture) -> Option<legible::Choice> {
    let (mode, base) = (picture.view_mode(), picture.registers());
    let palette = &picture.palette[..base];
    if mode & HAM != 0 {
        // The complement of a base pen modifies the colour beside it: not a colour to choose by.
        legible::choose(palette, base, false)
    } else if mode & EXTRA_HALFBRITE != 0 {
        // Pens 32 to 63 show the first 32 colours at half their brightness.
        let both: Vec<Rgb> = palette.iter().copied().chain(palette.iter().map(|colour| colour.map(|part| part / 2))).collect();
        legible::choose(&both, base, base == 32)
    } else {
        legible::choose(palette, base, base == 1 << picture.header.planes)
    }
}

/// The screen's pen array (`SA_Pens`), in the order of `DETAILPEN` to
/// `BARCONTOURPEN`: dark on light for the menus, old look and new; the
/// requester's text against pen 0, which every window is cleared to.
fn pen_table(chosen: &legible::Choice) -> [u16; 13] {
    let (dark, light, text) = (chosen.dark as u16, chosen.light as u16, chosen.text as u16);
    [dark, light, text, light, dark, chosen.fill as u16, chosen.fill_text as u16, 0, text, dark, light, dark, dark]
}

/// Reads back the pens of an open screen. `registers` is how many colours
/// a picture set, `None` on a screen with the system's own.
fn pens(sys: &Sys<'_>, screen: &Screen<'_>, registers: Option<usize>, chosen: Option<&legible::Choice>) -> Pens {
    let info = sys.intuition.GetScreenDrawInfo(screen);
    let pen = |index: u32, default: usize| info.as_ref().and_then(|info| info.pen(index as usize)).map_or(default, usize::from);
    // Intuition 39 draws menus in the bar pens for a window that asks for it.
    let (bar, bar_text) = if sys.intuition.version() >= 39 { (pen(t::BARBLOCKPEN, 1), pen(t::BARDETAILPEN, 0)) } else { (pen(t::BLOCKPEN, 1), pen(t::DETAILPEN, 0)) };
    let palette = chip::screen_palette(sys.gfx, sys.gfx39, screen, registers.unwrap_or(1 << PLAIN_DEPTH));
    let readable = registers.is_none() || legible::contrast(&palette, pen(t::TEXTPEN, 1), pen(t::BACKGROUNDPEN, 0)) >= legible::READABLE;
    Pens { bar, bar_text, text: chosen.map(|chosen| chosen.dark), contrast: legible::contrast(&palette, bar_text, bar), readable }
}

/// A screen on show with its window, which owns the menu strip, the picture
/// on it if there is one, and the user's view of it.
pub struct Shown<'a> {
    pub sys: Sys<'a>,
    picture: Option<&'a Picture>,
    bitmap: Option<&'a Planar<'a>>,
    screen: &'a Screen<'a>,
    window: Window<'a>,
    pub mode: &'a Mode,
    /// How many colour registers were loaded.
    pub colours: usize,
    pub pens: Pens,
    /// Whether the clipboard could be opened when the screen was.
    pub clipboard: bool,
    pub layout: Layout,
    /// Whether the screen's title bar lies over the top of the picture.
    pub title_bar: bool,
    /// When the window last became the active one: the seconds and
    /// microseconds of Intuition's message.
    activated: Option<(u32, u32)>,
}

const NO_PICTURE: Mode = Mode { id: t::HIRES_KEY, name: String::new(), source: "no picture" };
/// The planes of a screen without a picture.
const PLAIN_DEPTH: u8 = 2;

/// Opens a screen for a picture, or a plain one without, attaches the menus
/// and hands it to `body`; the window with its menus, the screen and the
/// bitmap are gone again when this returns.
pub fn show<R>(sys: Sys<'_>, picture: Option<&Picture>, title_bar: bool, body: impl FnOnce(&mut Shown<'_>) -> R) -> Result<R, Error> {
    let (mode, depth, size) = match picture {
        Some(picture) => (choose_mode(&sys, picture)?, picture.header.planes, (picture.header.width, picture.header.height)),
        None => (Mode { name: mode_name(&sys, NO_PICTURE.id), ..NO_PICTURE }, PLAIN_DEPTH, (0, 0)),
    };
    let bitmap = match picture {
        Some(picture) => {
            let mut bitmap = Planar::new(sys.gfx, sys.gfx39, size.0, size.1, depth).ok_or(Error::NoBitMap)?;
            write_rows(picture, &mut bitmap);
            Some(bitmap)
        }
        None => None,
    };

    // The title bar lies behind the backdrop window unless the user wants it,
    // and says what to do when there is no picture.
    let title = if picture.is_some() { c"iffview" } else { c"iffview: no picture. Project menu, Open..." };
    // Pens are a screen's from its opening: they are chosen from the colours it is about to get.
    let chosen = picture.and_then(choose_pens);
    let table = chosen.as_ref().map(pen_table);
    let mut tags = vec![
        ScreenTag::DisplayID(mode.id),
        ScreenTag::Depth(depth),
        ScreenTag::Width(t::STDSCREENWIDTH as i16),
        ScreenTag::Height(t::STDSCREENHEIGHT as i16),
        ScreenTag::Overscan(Overscan::Text),
        ScreenTag::Title(title),
        ScreenTag::ShowTitle(title_bar || picture.is_none()),
    ];
    if let (Some(chosen), Some(table)) = (&chosen, &table) {
        tags.extend([ScreenTag::Pens(table), ScreenTag::DetailPen(chosen.dark), ScreenTag::BlockPen(chosen.light)]);
    }
    // The screen opens in the picture's colours: all 24 bits from Intuition 39,
    // which prefers them, four bits a component before, which knows only those.
    let palette = picture.map_or(&[][..], |picture| &picture.palette[..picture.registers()]);
    let colours32: Vec<[u32; 3]> = palette.iter().map(|colour| colour.map(|part| u32::from_be_bytes([part; 4]))).collect();
    let colours4: Vec<t::ColorSpec> = (0..).zip(palette).map(|(index, [red, green, blue])| t::ColorSpec { ColorIndex: index, Red: (red >> 4).into(), Green: (green >> 4).into(), Blue: (blue >> 4).into() }).collect();
    if !palette.is_empty() {
        tags.extend([ScreenTag::Colors(&colours4), ScreenTag::Colors32(&colours32)]);
    }
    let screen = sys.intuition.OpenScreenTagList(&tags).map_err(Error::NoScreen)?;
    let colours = palette.len();
    let pens = pens(&sys, &screen, picture.map(|_| colours), chosen.as_ref());

    // The menus, as a C program makes them: the screen's VisualInfo, the
    // array, the layout, and the window they are attached to.
    let visual = sys.gadtools.GetVisualInfoA(&screen).ok_or(Error::NoMenus("GetVisualInfoA"))?;
    let front = pens.text.map(MenuTag::GTMN_FrontPen);
    let mut menus = sys.gadtools.CreateMenusA(&MENU, front.as_slice()).map_err(|_| Error::NoMenus("CreateMenusA"))?;
    // GadTools 37 knows neither tag here and is given none; its items have the pen from `CreateMenusA`.
    let looks = [Some(MenuTag::GTMN_NewLookMenus(true)), front];
    let looks: Vec<MenuTag> = looks.into_iter().flatten().collect();
    if !sys.gadtools.LayoutMenusA(&mut menus, &visual, &looks) {
        return Err(Error::NoMenus("LayoutMenusA"));
    }
    // The checkmark starts as the title bar does, which the last screen's is carried over to.
    menus.item_mut(Command::TitleBar.number()).ok_or(Error::NoMenus("the Title Bar item"))?.set_checked(title_bar);

    let (width, height) = (screen.width(), screen.height());
    let mut tags = vec![
        WindowTag::Screen(&screen),
        WindowTag::Left(0),
        WindowTag::Top(0),
        WindowTag::Width(width.max(1) as u16),
        WindowTag::Height(height.max(1) as u16),
        WindowTag::Backdrop(true),
        WindowTag::Borderless(true),
        WindowTag::Activate(true),
        WindowTag::NewLookMenus(true),
        WindowTag::SmartRefresh(true),
        WindowTag::NoCareRefresh(true),
        WindowTag::IDCMP(t::IDCMP_MOUSEBUTTONS | t::IDCMP_VANILLAKEY | t::IDCMP_RAWKEY | t::IDCMP_CLOSEWINDOW | t::IDCMP_MENUPICK | t::IDCMP_ACTIVEWINDOW),
    ];
    if let Some(chosen) = &chosen {
        // Intuition 37 draws a window's menus in the window's own two pens.
        tags.extend([WindowTag::DetailPen(chosen.dark), WindowTag::BlockPen(chosen.light)]);
    }
    let mut window = sys.intuition.OpenWindowTagList(&tags).ok_or(Error::NoWindow)?;
    sys.intuition.SetMenuStrip(&mut window, menus).map_err(|_| Error::NoMenus("SetMenuStrip"))?;
    let clipboard = sys.iffparse.is_some_and(|iffparse| iffparse.OpenClipboard(t::PRIMARY_CLIP as u8).is_some());
    let layout = Layout::new((width as i32, height as i32), (size.0 as i32, size.1 as i32));
    let mut shown = Shown { sys, picture, bitmap: bitmap.as_ref(), screen: &screen, window, mode: &mode, colours, pens, clipboard, layout, title_bar, activated: None };
    if !shown.sync() {
        return Err(Error::NoMenus("OnMenu or OffMenu"));
    }
    if !shown.redraw() {
        return Err(Error::Blit);
    }
    Ok(body(&mut shown))
}

impl<'a> Shown<'a> {
    /// Copies the visible part of the picture into the window.
    fn redraw(&self) -> bool {
        let rect = self.layout.visible();
        self.bitmap.is_none_or(|bitmap| bitmap.draw(&self.window.rport(self.sys.gfx), rect.source, rect.target, rect.size))
    }

    pub fn window(&self) -> &Window<'a> {
        &self.window
    }

    pub fn screen(&self) -> &Screen<'a> {
        self.screen
    }

    pub fn has_picture(&self) -> bool {
        self.picture.is_some()
    }

    /// The pen number of a pixel of the window, as the display has it.
    pub fn pixel(&self, x: i32, y: i32) -> Option<u32> {
        self.sys.gfx.ReadPixel(&self.window.rport(self.sys.gfx), i16::try_from(x).ok()?, i16::try_from(y).ok()?)
    }

    /// The colours the screen shows, read back from its colour map.
    pub fn palette(&self, count: usize) -> Vec<Rgb> {
        chip::screen_palette(self.sys.gfx, self.sys.gfx39, self.screen, count)
    }

    /// A copy of a rectangle of the bitmap the screen displays, with
    /// whatever lies in front of the window there.
    fn displayed(&self, left: i16, top: i16, width: u16, height: u16, planes: u8) -> Result<Planar<'a>, Error> {
        let mut copy = Planar::new(self.sys.gfx, self.sys.gfx39, width, height, planes).ok_or(Error::NoBitMap)?;
        let displayed = self.screen.bitmap(self.sys.gfx).ok_or(Error::NotPlanar)?;
        if copy.copy_from(&displayed, left, top, width as i16, height as i16) { Ok(copy) } else { Err(Error::Blit) }
    }

    /// The part of the screen's bitmap that shows the picture, as a picture
    /// of its own: the pixels the display has, the colours of the screen's
    /// colour map, and the screen's mode as `CAMG`. The title bar, if it is
    /// shown, is put behind the window for the copy.
    pub fn grab(&self) -> Result<Picture, Error> {
        let source = &self.picture.ok_or(Error::NoPicture)?.header;
        let rect = self.layout.visible();
        let (width, height) = (rect.size.0 as u16, rect.size.1 as u16);
        if self.title_bar {
            self.sys.intuition.ShowTitle(self.screen, false);
        }
        let copy = self.displayed(rect.target.0 as i16, rect.target.1 as i16, width, height, source.planes);
        if self.title_bar {
            self.sys.intuition.ShowTitle(self.screen, true);
        }
        let header = Header { x_aspect: source.x_aspect, y_aspect: source.y_aspect, page_width: self.layout.screen.0 as i16, page_height: self.layout.screen.1 as i16, ..Header::new(width, height, source.planes) };
        let mut picture = Picture::new(header).map_err(Error::Picture)?;
        read_rows(&copy?, &mut picture);
        picture.palette = self.palette(self.colours);
        picture.camg = Some(self.mode.id);
        Ok(picture)
    }

    /// How many pixels of each pen the screen's title bar has in its left
    /// half, where no gadget is: what Intuition drew it with. The self test
    /// reads it while the bar is shown.
    pub fn bar_pixels(&self) -> Result<Vec<usize>, Error> {
        let planes = self.picture.map_or(PLAIN_DEPTH, |picture| picture.header.planes);
        let (width, height) = ((self.layout.screen.0 / 2) as u16, self.screen.bar_height() as u16 + 1);
        let copy = self.displayed(0, 0, width, height, planes)?;
        let mut counts = vec![0; 1 << planes];
        for y in 0..height as usize {
            let rows: Vec<&[u8]> = (0..planes as usize).map(|plane| copy.row(plane, y)).collect();
            for x in 0..width as usize {
                let pen = rows.iter().enumerate().fold(0, |pen, (plane, row)| pen | ((row[x / 8] >> (7 - x % 8) & 1) as usize) << plane);
                counts[pen] += 1;
            }
        }
        Ok(counts)
    }

    /// The item of a menu number (`ItemAddress`); `None` for `MENUNULL` and
    /// for a number the menus have no item for.
    pub fn item(&self, number: u16) -> Option<MenuItem<'_>> {
        self.sys.intuition.ItemAddress(self.window.menu_strip()?, number)
    }

    /// The flags of a command's item, as Intuition has them now.
    pub fn flags(&self, command: Command) -> Option<u16> {
        self.item(command.number()).map(|item| item.flags())
    }

    /// Whether a command can be carried out now. Its item is ghosted when
    /// it cannot.
    pub fn available(&self, command: Command) -> bool {
        let (sys, picture, layout) = (&self.sys, self.has_picture(), &self.layout);
        match command {
            // Without asl.library there is no way to name a file.
            Command::Open => sys.asl.is_some(),
            Command::SaveAs => picture && sys.asl.is_some() && sys.iffparse.is_some(),
            // It needs iffparse.library 39 and clipboard.device.
            Command::Copy => picture && self.clipboard,
            // Both are where a picture that fits its screen already is.
            Command::TopLeft => layout.origin != (0, 0),
            Command::Centre => layout.origin != layout.centre(),
            Command::Information | Command::TitleBar => picture,
            Command::About | Command::Quit => true,
        }
    }

    /// Ghosts each item whose command cannot be used now (`OffMenu`) and
    /// wakes each whose command can (`OnMenu`), where the strip differs.
    /// False if Intuition's methods refuse.
    pub fn sync(&self) -> bool {
        let intuition = self.sys.intuition;
        Command::ALL.into_iter().all(|command| {
            let (number, wanted) = (command.number(), self.available(command));
            match self.flags(command).map(|flags| flags & t::ITEMENABLED as u16 != 0) {
                Some(enabled) if enabled == wanted => true,
                Some(_) if wanted => intuition.OnMenu(&self.window, number),
                Some(_) => intuition.OffMenu(&self.window, number),
                None => false,
            }
        })
    }

    /// Takes the strip off the window, changes the menus, and puts it back,
    /// as Intuition demands (`ClearMenuStrip`, `ResetMenuStrip`). False if
    /// there is no strip or `change` says so.
    fn change_menus(&mut self, change: impl FnOnce(&mut Menus<'a>) -> bool) -> bool {
        let intuition = self.sys.intuition;
        let Some(mut menus) = intuition.ClearMenuStrip(&mut self.window) else { return false };
        let changed = change(&mut menus);
        intuition.ResetMenuStrip(&mut self.window, menus).is_ok() && changed
    }

    /// Makes the item of `first` name that of `next` as the next of a
    /// multiple selection, as Intuition does while a user picks several
    /// items; `None` ends the chain. The self test has no user to do it.
    pub fn chain(&mut self, first: Command, next: Option<Command>) -> bool {
        let next = next.map_or(t::MENUNULL as u16, Command::number);
        self.change_menus(|menus| menus.item_mut(first.number()).map(|mut item| item.set_next_select(next)).is_some())
    }

    /// Scrolls by this many pixels, as far as the picture goes.
    pub fn scroll(&mut self, dx: i32, dy: i32) {
        let origin = self.layout.origin;
        self.scroll_to((origin.0.saturating_add(dx), origin.1.saturating_add(dy)));
    }

    /// Scrolls to this origin, as far as the picture goes; the scroll items
    /// of the menu follow.
    pub fn scroll_to(&mut self, origin: (i32, i32)) {
        if self.layout.scroll_to(origin) {
            self.redraw();
            self.sync();
        }
    }

    /// Puts the screen's title bar in front of the picture or behind it,
    /// and the checkmark of `Title Bar?` where Intuition has not: a pick of
    /// the item has switched it already, the T key has not.
    pub fn set_title_bar(&mut self, on: bool) {
        self.title_bar = on;
        self.sys.intuition.ShowTitle(self.screen, on);
        if self.flags(Command::TitleBar).is_some_and(|flags| (flags & t::CHECKED as u16 != 0) != on) {
            self.change_menus(|menus| menus.item_mut(Command::TitleBar.number()).map(|mut item| item.set_checked(on)).is_some());
        }
    }

    /// A text broken into lines that fit a requester on this screen, as the
    /// screen's font measures them; `None` if it cannot be made to fit.
    pub fn fit(&self, text: &str) -> Option<String> {
        let gfx = self.sys.gfx;
        let attr = self.screen.rast_port_font()?;
        let font = gfx.OpenFont(attr.ta_Name(), attr.ta_YSize, attr.ta_Style, attr.ta_Flags)?;
        let ruler = gfx.InitRastPort(None)?;
        gfx.SetFont(&ruler, &font);
        // What Intuition puts round the text, measured with topaz 9 on Kickstart
        // 2.04, 3.0 and 3.2 alike: 42 pixels across on a lores screen and 66 on
        // a hires one; 49 down, of which title bar and button grow with the
        // font, and each line two more than the font.
        // ponytail: the hires margin everywhere; a superhires screen has more
        // room than any text a requester takes.
        let room = (self.screen.width() as i32 - 66).max(0) as u32;
        let height = attr.ta_YSize as i32;
        let rows = (self.screen.height() as i32 - 31 - 2 * height) / (height + 2);
        legible::fit(text, room, rows.max(0) as usize, |line| gfx.TextLength(&ruler, line.as_bytes()).map_or(u32::MAX, |width| width.max(0) as u32))
    }

    /// The signals that say the window has messages.
    pub fn signal_mask(&self) -> u32 {
        self.window.signal_mask()
    }

    /// What a message of the window means, given what came before it. The
    /// click that makes the window active again is for the window, not for
    /// the picture: it comes with the time of the activation and is
    /// ignored, so that a user who comes back to the screen can reach the
    /// menus, which only the active window has, without quitting.
    pub fn received(&mut self, class: u32, code: u16, qualifier: u16, time: (u32, u32)) -> Event {
        if class == t::IDCMP_ACTIVEWINDOW {
            self.activated = Some(time);
            return Event::Ignore;
        }
        if class == t::IDCMP_MOUSEBUTTONS && self.activated == Some(time) {
            return Event::Ignore;
        }
        translate(class, code, qualifier, self.layout.screen)
    }

    /// The next message of the window, translated. It has gone back to
    /// Intuition when this returns.
    pub fn next_event(&mut self) -> Option<Event> {
        let message = self.window.get_msg()?;
        let (class, code, qualifier, time) = (message.class(), message.code(), message.qualifier(), (message.seconds(), message.micros()));
        drop(message);
        Some(self.received(class, code, qualifier, time))
    }
}
