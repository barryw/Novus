//! A picture on a screen of its own: the display mode from the display
//! database, the screen and its backdrop window from Intuition, the picture
//! blitted in, and the events that scroll it and end the show.

use crate::chip::{self, Canvas, Planar};
use crate::ilbm::{self, EXTRA_HALFBRITE, HAM, HIRES, Header, LACE, Picture, Rgb};
use crate::layout::Layout;
use crate::sys::Sys;
use amiga_sys::Tags;
use amiga_sys::intuition::{Overscan, Screen, ScreenTag, WindowTag};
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
    Ignore,
}

/// Why the show ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// A click, Esc, Q or the close gadget.
    Quit,
    /// Ctrl-C.
    Break,
}

/// Pixels a cursor key scrolls by.
const STEP: i32 = 16;

/// What an IDCMP message means: a click, Esc or Q, or a close request quits;
/// the cursor keys scroll, a screenful at a time with Shift.
pub fn translate(class: u32, code: u16, qualifier: u16, page: (i32, i32)) -> Event {
    let shifted = qualifier as u32 & (t::IEQUALIFIER_LSHIFT | t::IEQUALIFIER_RSHIFT) != 0;
    let (across, down) = if shifted { page } else { (STEP, STEP) };
    match (class, code as u32) {
        (t::IDCMP_CLOSEWINDOW, _) | (t::IDCMP_MOUSEBUTTONS, t::SELECTDOWN) => Event::Quit,
        (t::IDCMP_VANILLAKEY, 27 | 113 | 81) => Event::Quit,
        (t::IDCMP_RAWKEY, t::CURSORUP) => Event::Scroll(0, -down),
        (t::IDCMP_RAWKEY, t::CURSORDOWN) => Event::Scroll(0, down),
        (t::IDCMP_RAWKEY, t::CURSORLEFT) => Event::Scroll(-across, 0),
        (t::IDCMP_RAWKEY, t::CURSORRIGHT) => Event::Scroll(across, 0),
        _ => Event::Ignore,
    }
}

/// A picture being shown: its screen, its window, and where it is scrolled to.
pub struct Shown<'a> {
    sys: Sys<'a>,
    picture: &'a Picture,
    bitmap: &'a Planar<'a>,
    screen: &'a Screen<'a>,
    canvas: Canvas<'a>,
    pub layout: Layout,
    pub mode: &'a Mode,
    /// How many colour registers were loaded.
    pub colours: usize,
}

/// Shows a picture and hands it to `body`; the window, the screen and the
/// bitmap are gone again when this returns.
pub fn show<R>(sys: Sys<'_>, picture: &Picture, body: impl FnOnce(&mut Shown<'_>) -> R) -> Result<R, Error> {
    let header = &picture.header;
    let mode = choose_mode(&sys, picture)?;
    let mut bitmap = Planar::new(sys.gfx, sys.gfx39, header.width, header.height, header.planes).ok_or(Error::NoBitMap)?;
    write_rows(picture, &mut bitmap);

    let screen = sys
        .intuition
        .OpenScreenTagList(&[
            ScreenTag::DisplayID(mode.id),
            ScreenTag::Depth(header.planes),
            ScreenTag::Width(t::STDSCREENWIDTH as i16),
            ScreenTag::Height(t::STDSCREENHEIGHT as i16),
            ScreenTag::Overscan(Overscan::Text),
            ScreenTag::Title(c"iffview"),
            ScreenTag::Quiet(true),
            ScreenTag::ShowTitle(false),
        ])
        .map_err(Error::NoScreen)?;
    let colours = chip::load_palette(sys.gfx, sys.gfx39, &screen, &picture.palette[..picture.registers()]);
    let (width, height) = (screen.width(), screen.height());
    let window = sys
        .intuition
        .OpenWindowTagList(&[
            WindowTag::Screen(&screen),
            WindowTag::Left(0),
            WindowTag::Top(0),
            WindowTag::Width(width.max(1) as u16),
            WindowTag::Height(height.max(1) as u16),
            WindowTag::Backdrop(true),
            WindowTag::Borderless(true),
            WindowTag::Activate(true),
            WindowTag::RMBTrap(true),
            WindowTag::SmartRefresh(true),
            WindowTag::NoCareRefresh(true),
            WindowTag::IDCMP(t::IDCMP_MOUSEBUTTONS | t::IDCMP_VANILLAKEY | t::IDCMP_RAWKEY | t::IDCMP_CLOSEWINDOW),
        ])
        .ok_or(Error::NoWindow)?;
    let mut shown = Shown {
        sys,
        picture,
        bitmap: &bitmap,
        screen: &screen,
        canvas: Canvas::new(sys.gfx, window),
        layout: Layout::new((width as i32, height as i32), (header.width as i32, header.height as i32)),
        mode: &mode,
        colours,
    };
    if !shown.redraw() {
        return Err(Error::Blit);
    }
    Ok(body(&mut shown))
}

impl Shown<'_> {
    /// Copies the visible part of the picture into the window.
    fn redraw(&self) -> bool {
        let rect = self.layout.visible();
        self.bitmap.draw(self.canvas.port(), rect.source, rect.target, rect.size)
    }

    /// Acts on an event. True when it asks to quit.
    pub fn handle(&mut self, event: Event) -> bool {
        match event {
            Event::Quit => true,
            Event::Scroll(dx, dy) => {
                if self.layout.scroll(dx, dy) {
                    self.redraw();
                }
                false
            }
            Event::Ignore => false,
        }
    }

    /// Waits for the user: scrolls on cursor keys, returns on a click, Esc,
    /// Q, a close request or Ctrl-C.
    pub fn run(&mut self) -> Ended {
        loop {
            let signals = self.sys.exec.Wait(self.canvas.window().signal_mask() | t::SIGBREAKF_CTRL_C);
            if signals & t::SIGBREAKF_CTRL_C != 0 {
                return Ended::Break;
            }
            // Each message goes back to Intuition before it is acted on.
            while let Some(event) = self.next_event() {
                if self.handle(event) {
                    return Ended::Quit;
                }
            }
        }
    }

    fn next_event(&self) -> Option<Event> {
        let message = self.canvas.window().get_msg()?;
        Some(translate(message.class(), message.code(), message.qualifier(), self.layout.screen))
    }

    /// The pen number of a pixel of the window, as the display has it.
    pub fn pixel(&self, x: i32, y: i32) -> Option<u32> {
        self.sys.gfx.ReadPixel(self.canvas.port(), i16::try_from(x).ok()?, i16::try_from(y).ok()?)
    }

    /// The colours the screen shows, read back from its colour map.
    pub fn palette(&self, count: usize) -> Vec<Rgb> {
        chip::screen_palette(self.sys.gfx, self.sys.gfx39, self.screen, count)
    }

    /// The size of the screen.
    pub fn screen_size(&self) -> (i32, i32) {
        self.layout.screen
    }

    /// The part of the screen's bitmap that shows the picture, as a picture
    /// of its own: the pixels the display has, the colours of the screen's
    /// colour map, and the screen's mode as `CAMG`.
    pub fn grab(&self) -> Result<Picture, Error> {
        let rect = self.layout.visible();
        let (width, height) = (rect.size.0 as u16, rect.size.1 as u16);
        let depth = self.picture.header.planes;
        let displayed = chip::screen_bitmap(self.sys.gfx, self.screen).ok_or(Error::NotPlanar)?;
        let mut copy = Planar::new(self.sys.gfx, self.sys.gfx39, width, height, depth).ok_or(Error::NoBitMap)?;
        if !copy.copy_from(&displayed, rect.target.0 as i16, rect.target.1 as i16, width as i16, height as i16) {
            return Err(Error::Blit);
        }
        let source = &self.picture.header;
        let header = Header { x_aspect: source.x_aspect, y_aspect: source.y_aspect, page_width: self.layout.screen.0 as i16, page_height: self.layout.screen.1 as i16, ..Header::new(width, height, depth) };
        let mut picture = Picture::new(header).map_err(Error::Picture)?;
        read_rows(&copy, &mut picture);
        picture.palette = self.palette(self.colours);
        picture.camg = Some(self.mode.id);
        Ok(picture)
    }
}
