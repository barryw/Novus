//! The `--screen` front end: a screen of the program's own, 40 or 80
//! columns by 25 rows of the ROM's topaz 8 in the Z-machine's colours, keys
//! from its window, and time limits from `timer.device`. For version 6 it
//! is the [`Surface`] that shows the model's frame of pens, 320 or 640 by
//! 200, with the mouse.

use super::encode;
use crate::host::{
    Area, Attr, BLACK, BOLD, Device, Face, ITALIC, Input, Key, REVERSE, Surface, Terminal, WHITE,
};
use crate::view::font3::GLYPHS;
use crate::view::v6::planar;
use amiga_sys::exec::DeviceRequest;
use amiga_sys::gadtools::{NewMenu, VisualInfo};
use amiga_sys::graphics::BitMap;
use amiga_sys::intuition::{ITEMNUM, MENUNUM, Screen, ScreenTag, Window, WindowTag};
use amiga_sys::timer::{Command, Unit};
use amiga_sys::types as t;
use amiga_sys::{Diskfont, Exec, Gadtools, Graphics, Intuition};
use std::collections::VecDeque;
use std::ffi::CString;
use std::time::{Duration, Instant};

/// Rows of text: 200 lines of an 8-line font.
const ROWS: usize = 25;

/// The Z-machine's colours 2 (black) to 12 (dark grey) as the standard
/// gives them: five bits each of red (lowest), green and blue. Pen `n - 2`
/// shows colour `n`.
const COLOURS: [u16; 11] = [
    0x0000, 0x001D, 0x0340, 0x03BD, 0x59A0, 0x7C1F, 0x77A0, 0x7FFF, 0x5AD6, 0x4631, 0x2D6B,
];

/// Red, green and blue of a colour, eight bits each.
fn rgb(colour: u16) -> [u8; 3] {
    [0, 5, 10].map(|shift| ((colour >> shift & 31) * 255 / 31) as u8)
}

/// The pen that shows a Z-machine colour.
fn pen(colour: u8) -> u8 {
    colour.clamp(2, 12) - 2
}

struct Display<'a, 'w> {
    exec: &'a Exec,
    gfx: &'a Graphics,
    intuition: &'a Intuition,
    screen: &'a Screen<'a>,
    window: &'a mut Window<'w>,
    /// GadTools and the screen's drawing information, for menus; `None`
    /// before version 6 or without GadTools.
    menus: Option<(&'w Gadtools, &'w VisualInfo<'w>)>,
    /// Menu choices not yet read, and the last one read: the menu and the
    /// item, both from 0.
    picks: VecDeque<(usize, usize)>,
    picked: (usize, usize),
    timer: DeviceRequest<'a, Unit>,
    columns: usize,
    /// The first line of text. A display taller than 200 lines has a
    /// border above and below.
    top: i16,
    /// Lines from the top of a row to the font's baseline.
    baseline: i16,
    colours: bool,
    cursor: (usize, usize),
    attr: Attr,
    /// What each cell shows once `flush` has drawn it.
    cells: Vec<Vec<(u8, Attr)>>,
    /// Rows changed since `flush` last drew them.
    dirty: Vec<bool>,
    /// The first row of the scrolling region, and how many rows it has
    /// scrolled since `flush`. A scroll moves most of the screen through
    /// the blitter, so a burst of output is drawn with one, not one a line.
    scrolled: (usize, usize),
    /// Version 6: the planes `show` converts the frame into, to be blitted.
    planes: Option<BitMap<'a>>,
    /// A row of font 3's pictures as planes, to be blitted; `None` without
    /// colours (versions 1 to 4, which cannot ask for the font) or the chip
    /// memory.
    graphics: Option<BitMap<'a>>,
    /// Clicks are keys: version 6, or a story of version 5 or later that
    /// asks for the mouse.
    mouse: bool,
    /// Where the last click was, in frame pixels, and whether the left
    /// button is down.
    click: (usize, usize),
    button: bool,
    /// When the last single click was, for a double click (ZSCII 253).
    clicked: Option<(u32, u32)>,
    /// Keys typed before the window opened, to be read first.
    typed: VecDeque<Key>,
    /// When text was last drawn: a long burst of output shows a tenth of a
    /// second at a time rather than all at the next input.
    drawn: Instant,
}

/// Opens a screen `columns` (40 or 80) wide, in the Z-machine's colours or
/// in white on black, and runs `body` with it; all is closed again when
/// `body` returns. With `mouse` the pointer shows and clicks are keys;
/// `version6` adds menus and leaves font 3 to the version 6 model. `typed`
/// gives the keys typed before the window opened, which are read first.
/// The error says what could not be opened.
pub fn screen<R>(
    columns: usize,
    colours: bool,
    mouse: bool,
    version6: bool,
    typed: &mut dyn FnMut() -> Vec<Key>,
    body: impl FnOnce(Box<dyn Device + '_>) -> R,
) -> Result<R, String> {
    // The work is in `open`, compiled once rather than for each body.
    let (mut body, mut result) = (Some(body), None);
    open(columns, colours, mouse, version6, typed, &mut |device| {
        if let Some(body) = body.take() {
            result = Some(body(device));
        }
    })?;
    result.ok_or_else(|| "the screen ran nothing".into())
}

fn open(
    columns: usize,
    colours: bool,
    mouse: bool,
    version6: bool,
    typed: &mut dyn FnMut() -> Vec<Key>,
    body: &mut dyn FnMut(Box<dyn Device + '_>),
) -> Result<(), String> {
    let exec = Exec::open(37).map_err(|error| error.to_string())?;
    let gfx = Graphics::open(37).map_err(|error| error.to_string())?;
    let intuition = Intuition::open(37).map_err(|error| error.to_string())?;
    // The ROM's topaz 8, whatever the user's font preferences.
    let font = gfx
        .OpenFont(c"topaz.font", 8, 0, t::FPF_ROMFONT as u8)
        .ok_or("cannot open topaz 8")?;
    // White on black needs one bitplane, which draws and scrolls four
    // times as fast as four. Its pen 1 is white: pen 7 on one plane.
    let (palette, depth) = if colours {
        (&COLOURS[..], 4)
    } else {
        (&[COLOURS[0], COLOURS[7]][..], 1)
    };
    // Four bits a component before Intuition 39, eight from it.
    let colours4: Vec<t::ColorSpec> = (0..)
        .zip(palette)
        .map(|(index, &colour)| {
            let [red, green, blue] = rgb(colour).map(|part| u16::from(part >> 4));
            t::ColorSpec {
                ColorIndex: index,
                Red: red,
                Green: green,
                Blue: blue,
            }
        })
        .collect();
    let colours32: Vec<[u32; 3]> = palette
        .iter()
        .map(|&colour| rgb(colour).map(|part| u32::from_be_bytes([part; 4])))
        .collect();
    let width = columns as i16 * 8;
    let screen = intuition
        .OpenScreenTagList(&[
            ScreenTag::DisplayID(if columns == 40 {
                t::LORES_KEY
            } else {
                t::HIRES_KEY
            }),
            ScreenTag::Width(width),
            // The display's full height, so that no other screen shows below.
            ScreenTag::Height(t::STDSCREENHEIGHT as i16),
            ScreenTag::Depth(depth),
            ScreenTag::ShowTitle(false),
            ScreenTag::Quiet(true),
            // Requesters on the screen use it too.
            ScreenTag::Topaz8(),
            ScreenTag::Colors(&colours4),
            ScreenTag::Colors32(&colours32),
        ])
        .map_err(|code| {
            let why = match code {
                t::OSERR_NOMEM => "not enough memory",
                t::OSERR_NOCHIPMEM => "not enough chip memory",
                t::OSERR_NOMONITOR | t::OSERR_UNKNOWNMODE => "the display mode is not available",
                t::OSERR_NOCHIPS => "it needs newer custom chips",
                t::OSERR_TOODEEP => "the display cannot show 16 colours",
                _ => "Intuition gave no reason",
            };
            format!("cannot open a screen {columns} columns wide: {why}")
        })?;
    let height = screen.height();
    if height < 200 {
        return Err(format!("the screen is {height} lines high; 200 are needed"));
    }
    // Version 6's menus, made by GadTools for the screen; none without it.
    let gadtools = if version6 { Gadtools::open(37).ok() } else { None };
    let visual = gadtools.as_ref().and_then(|gadtools| gadtools.GetVisualInfoA(&screen));
    let mut window = intuition
        .OpenWindowTagList(&[
            WindowTag::Screen(&screen),
            WindowTag::Left(0),
            WindowTag::Top(0),
            WindowTag::Width(width as u16),
            WindowTag::Height(height as u16),
            WindowTag::Backdrop(true),
            WindowTag::Borderless(true),
            WindowTag::Activate(true),
            // The right button shows the menus where there can be some.
            WindowTag::RMBTrap(visual.is_none()),
            WindowTag::NoCareRefresh(true),
            WindowTag::IDCMP(
                t::IDCMP_VANILLAKEY
                    | t::IDCMP_RAWKEY
                    | if mouse { t::IDCMP_MOUSEBUTTONS } else { 0 }
                    | if visual.is_some() { t::IDCMP_MENUPICK } else { 0 },
            ),
        ])
        .ok_or("cannot open a window on the screen")?;
    window.set_font(font);
    // No mouse pointer over the text. Without the chip memory for a clear
    // one, the usual pointer stays.
    if !mouse {
        intuition.SetPointer(&window, &[[0, 0]], 16, 0, 0);
    }
    let extent = gfx
        .TextExtent(&window.rport(&gfx), b"M")
        .filter(|extent| (extent.te_Width, extent.te_Height) == (8, 8))
        .ok_or("topaz 8 is not 8 by 8 pixels")?;
    let timer = exec
        .CreateMsgPort()
        .and_then(|port| exec.CreateIORequest(port))
        .and_then(|request| exec.OpenDevice(Unit::MicroHz, request).ok())
        .ok_or("cannot open timer.device")?;
    let attr = Attr {
        style: 0,
        foreground: WHITE,
        background: BLACK,
        graphics: false,
    };
    // Keys typed while the program loaded went to the Shell's window until
    // this one opened, active.
    let typed = typed().into();
    // DOS requesters, such as one for a disk to save to, open on this
    // screen, not behind it on Workbench's.
    amiga_sys::dos::requesters_on(&mut window, |window| {
        body(Box::new(Display {
            exec: &exec,
            gfx: &gfx,
            intuition: &intuition,
            screen: &screen,
            window,
            menus: gadtools.as_ref().zip(visual.as_ref()),
            picks: VecDeque::new(),
            picked: (0, 0),
            timer,
            columns,
            colours,
            top: (height - 200) / 2,
            baseline: -extent.te_Extent.MinY,
            cursor: (0, 0),
            attr,
            cells: vec![vec![(b' ', attr); columns]; ROWS],
            dirty: vec![false; ROWS],
            scrolled: (0, 0),
            planes: None,
            graphics: (colours && !version6)
                .then(|| gfx.InitBitMap(4, width as u16, 8))
                .flatten(),
            mouse,
            click: (0, 0),
            button: false,
            clicked: None,
            typed,
            drawn: Instant::now(),
        }))
    });
    Ok(())
}

impl Display<'_, '_> {
    /// The top left pixel of a cell.
    fn position(&self, row: usize, column: usize) -> (i16, i16) {
        (column as i16 * 8, self.top + row as i16 * 8)
    }

    /// An empty cell in the current colours.
    fn blank(&self) -> (u8, Attr) {
        (
            b' ',
            Attr {
                style: 0,
                ..self.attr
            },
        )
    }

    /// Draws a row from its cells, a run of one look at a time. Topaz
    /// slanted by graphics.library leans into the next cell: where a row has
    /// italic, every background is filled before any text is drawn over it,
    /// so that no run cuts off the top of the one before.
    fn draw(&mut self, row: usize) {
        let slanted = self.cells[row].iter().any(|cell| cell.1.style & ITALIC != 0);
        if slanted {
            self.draw_pass(row, true, true);
        }
        self.draw_pass(row, false, slanted);
    }

    /// One pass of [`Display::draw`]: with `fill`, the backgrounds and font
    /// 3's pictures; else the text, over what is there if `slanted`.
    fn draw_pass(&mut self, row: usize, fill: bool, slanted: bool) {
        let rp = self.window.rport(self.gfx);
        let mut column = 0;
        for run in self.cells[row].chunk_by(|a, b| a.1 == b.1) {
            let Attr {
                style,
                foreground,
                background,
                graphics,
            } = run[0].1;
            let bytes: Vec<u8> = run.iter().map(|cell| cell.0).collect();
            let (front, back) = if style & REVERSE != 0 {
                (background, foreground)
            } else {
                (foreground, background)
            };
            let (x, y) = self.position(row, column);
            column += run.len();
            let size = bytes.len() as i16 * 8;
            // ponytail: font 3 shows reverse, not bold or italic, which
            // would change its pictures.
            if graphics && let Some(bitmap) = &mut self.graphics {
                if fill || !slanted {
                    pictures(bitmap, &bytes, pen(front), pen(back));
                    self.gfx
                        .BltBitMapRastPort(bitmap, 0, 0, &rp, x, y, size, 8, 0xC0);
                }
                continue;
            }
            if fill {
                self.gfx.SetAPen(&rp, pen(back));
                self.gfx.RectFill(&rp, x, y, x + size - 1, y + 7);
                continue;
            }
            self.gfx.SetAPen(&rp, pen(front));
            self.gfx.SetBPen(&rp, pen(back));
            self.gfx
                .SetDrMd(&rp, if slanted { t::JAM1 } else { t::JAM2 } as u8);
            let italic = if style & ITALIC != 0 { t::FSF_ITALIC } else { 0 };
            self.gfx.SetSoftStyle(&rp, italic, t::FSF_ITALIC);
            self.gfx.Move(&rp, x, y + self.baseline);
            self.gfx.Text(&rp, &bytes);
            if style & BOLD != 0 {
                // The text again, one pixel to the right: bold that keeps
                // each character in its cell.
                self.gfx.SetDrMd(&rp, t::JAM1 as u8);
                self.gfx.Move(&rp, x + 1, y + self.baseline);
                self.gfx.Text(&rp, &bytes);
            }
        }
    }

    /// The next key the window reports, if one is waiting.
    fn next_key(&mut self) -> Option<Key> {
        if let Some(key) = self.typed.pop_front() {
            return Some(key);
        }
        loop {
            if let Some(pick) = self.picks.pop_front() {
                self.picked = pick;
                return Some(Key::Mouse(252));
            }
            let Some(message) = self.window.get_msg() else {
                return None;
            };
            let (class, code, x, y, seconds, micros) = (
                message.class(),
                message.code(),
                message.mouse_x(),
                message.mouse_y(),
                message.seconds(),
                message.micros(),
            );
            drop(message);
            match class {
                // A click is ZSCII 254; a second one soon after, as the
                // user's Preferences time it, is a double click (253).
                t::IDCMP_MOUSEBUTTONS if code == t::SELECTDOWN as u16 => {
                    self.button = true;
                    self.click = self.in_frame(x, y);
                    let double = self.clicked.take().is_some_and(|(first, micro)| {
                        self.intuition.DoubleClick(first, micro, seconds, micros)
                    });
                    if !double {
                        self.clicked = Some((seconds, micros));
                    }
                    return Some(Key::Mouse(if double { 253 } else { 254 }));
                }
                t::IDCMP_MOUSEBUTTONS if code == t::SELECTUP as u16 => self.button = false,
                t::IDCMP_VANILLAKEY => {
                    return Some(match code {
                        // Ctrl-C ends the input, which quits.
                        3 => Key::Eof,
                        127 => Key::Char(8),
                        _ => Key::Char(code),
                    });
                }
                // The cursor keys and F1 to F10. Help, and keys let go of,
                // mean nothing to a story.
                t::IDCMP_RAWKEY => match code {
                    0x4c => return Some(Key::Char(129)),
                    0x4d => return Some(Key::Char(130)),
                    0x4f => return Some(Key::Char(131)),
                    0x4e => return Some(Key::Char(132)),
                    0x50..=0x59 => return Some(Key::Char(133 + code - 0x50)),
                    _ => {}
                },
                // Each item chosen while the button was down is a choice
                // (ZSCII 252); a title alone is none.
                t::IDCMP_MENUPICK => {
                    let mut number = code;
                    while number != t::MENUNULL as u16 {
                        if ITEMNUM(number) as u32 != t::NOITEM {
                            self.picks.push_back((MENUNUM(number).into(), ITEMNUM(number).into()));
                        }
                        let strip = self.window.menu_strip();
                        number = strip
                            .and_then(|strip| self.intuition.ItemAddress(strip, number))
                            .map_or(t::MENUNULL as u16, |item| item.next_select());
                    }
                }
                _ => {}
            }
        }
    }

    fn wait_key(&mut self, tenths: u16) -> Key {
        let mut timing = false;
        let key = loop {
            if let Some(key) = self.next_key() {
                break key;
            }
            if tenths != 0 && !timing {
                let tenths = u32::from(tenths);
                let time = t::timeval {
                    tv_secs: tenths / 10,
                    tv_micro: tenths % 10 * 100_000,
                };
                timing = self.exec.SendIO(&mut self.timer, Command::AddRequest(time));
            }
            let signals = self
                .exec
                .Wait(self.window.signal_mask() | self.timer.signal_mask() | t::SIGBREAKF_CTRL_C);
            // A break from the Shell ends the input too.
            if signals & t::SIGBREAKF_CTRL_C != 0 {
                break Key::Eof;
            }
            if self.exec.CheckIO(&self.timer) {
                break Key::Timeout;
            }
        };
        // Takes the timer request back, done or not.
        self.exec.AbortIO(&self.timer);
        self.exec.WaitIO(&mut self.timer);
        // The output a key brings on is a new burst.
        self.drawn = Instant::now();
        key
    }
}

/// Font 3's pictures of `codes`, side by side in the top eight rows of a
/// four-plane `bitmap`, in pen `front` on `back`. A code with no picture is
/// blank.
fn pictures(bitmap: &mut BitMap<'_>, codes: &[u8], front: u8, back: u8) {
    let stride = bitmap.bytes_per_row();
    let Some(planes) = bitmap.planes_mut() else {
        return;
    };
    for (plane, bytes) in planes.into_iter().take(4).enumerate() {
        let mask = |pen: u8| if pen >> plane & 1 != 0 { 0xff } else { 0 };
        let (ink, paper) = (mask(front), mask(back));
        for (index, &code) in codes.iter().enumerate() {
            let picture = GLYPHS.get(code.wrapping_sub(32) as usize);
            let rows = picture.copied().unwrap_or(0).to_be_bytes();
            for (row, bits) in rows.into_iter().enumerate() {
                bytes[row * stride + index] = bits & ink | !bits & paper;
            }
        }
    }
}

impl Display<'_, '_> {
    /// Topaz 8's 256 characters as rows of bits, the leftmost pixel in the
    /// top bit, drawn into a bitmap and read back. `None` without the chip
    /// memory.
    fn topaz(&self) -> Option<Vec<[u8; 8]>> {
        let mut bitmap = self.gfx.InitBitMap(1, 128, 128)?;
        {
            let rp = self.gfx.InitRastPort(&bitmap)?;
            self.gfx.SetFont(&rp, self.window.font()?);
            self.gfx.SetAPen(&rp, 1);
            self.gfx.SetDrMd(&rp, t::JAM1 as u8);
            for code in 0..=255u8 {
                let (x, y) = (code as i16 % 16 * 8, code as i16 / 16 * 8);
                self.gfx.Move(&rp, x, y + self.baseline);
                self.gfx.Text(&rp, &[code]);
            }
        }
        let stride = bitmap.bytes_per_row();
        let [plane, ..] = bitmap.planes_mut()?;
        Some(
            (0..256)
                .map(|code| {
                    core::array::from_fn(|row| plane[(code / 16 * 8 + row) * stride + code % 16])
                })
                .collect(),
        )
    }

    /// A position in the window as a pixel of the frame, kept inside it.
    fn in_frame(&self, x: i16, y: i16) -> (usize, usize) {
        (
            x.clamp(0, self.columns as i16 * 8 - 1) as usize,
            (y - self.top).clamp(0, 199) as usize,
        )
    }
}

impl Input for Display<'_, '_> {
    fn timed(&self) -> bool {
        true
    }

    fn read_key(&mut self, tenths: u16) -> Key {
        self.wait_key(tenths)
    }

    fn mouse(&self) -> (usize, usize, u16) {
        let (x, y) = self.in_frame(self.window.mouse_x(), self.window.mouse_y());
        (x, y, self.button as u16)
    }

    fn click(&self) -> (usize, usize) {
        self.click
    }

    fn picked(&self) -> (usize, usize) {
        self.picked
    }
}

impl Surface for Display<'_, '_> {
    fn font(&self) -> Result<Vec<[u8; 8]>, String> {
        self.topaz().ok_or_else(|| "not enough chip memory".into())
    }

    /// Draws each character of the font alone, its origin 8 pixels in, and
    /// keeps 32 pixels of each row from the leftmost the font inks.
    fn face(&self, name: &str, size: u16) -> Result<Face, String> {
        let diskfont = Diskfont::open(37).map_err(|error| error.to_string())?;
        let path = CString::new(name).map_err(|_| format!("no font {name}"))?;
        let font = diskfont
            .OpenDiskFont(&path, size, 0, 0)
            .ok_or_else(|| format!("cannot open {name} {size}"))?
            .into_text_font(self.gfx)
            .ok_or_else(|| format!("cannot open {name} {size}"))?;
        let whole = self.gfx.FontExtent(&font);
        let (height, baseline) = (whole.te_Height as usize, -whole.te_Extent.MinY);
        // Ink up to 8 pixels left of a character's origin (helvetica's
        // and times' reach 1), and 32 pixels wide in all.
        let bearing = (-whole.te_Extent.MinX).max(0);
        if !(8..=64).contains(&height) {
            return Err(format!("{name} {size} is {height} pixels high, not 8 to 64"));
        }
        if bearing > 8 || whole.te_Extent.MaxX + bearing >= 32 {
            return Err(format!("{name} {size} is too wide"));
        }
        let mut bitmap = self.gfx.InitBitMap(1, 144, height as u16).ok_or("not enough chip memory")?;
        let mut glyphs = Vec::with_capacity(256);
        for code in 0..=255u8 {
            let advance = {
                let rp = self.gfx.InitRastPort(&bitmap).ok_or("not enough memory")?;
                self.gfx.SetFont(&rp, &font);
                self.gfx.SetRast(&rp, 0);
                self.gfx.SetAPen(&rp, 1);
                self.gfx.SetDrMd(&rp, t::JAM1 as u8);
                self.gfx.Move(&rp, 8, baseline);
                self.gfx.Text(&rp, &[code]);
                self.gfx.TextLength(&rp, &[code]).unwrap_or(0).max(0) as u16
            };
            let stride = bitmap.bytes_per_row();
            let [plane, ..] = bitmap.planes_mut().ok_or("not enough chip memory")?;
            // Pixels 0 to 39 of the row, then the 32 from `bearing` left
            // of the origin at 8.
            let rows = (0..height).map(|row| {
                let bytes = &plane[row * stride..][..5];
                let pixels = bytes.iter().fold(0u64, |pixels, &byte| pixels << 8 | u64::from(byte));
                (pixels << (24 + 8 - bearing) >> 32) as u32
            });
            glyphs.push((advance, rows.collect()));
        }
        // Topaz's characters sit on the font's baseline.
        let drop = (baseline - self.baseline).clamp(0, height as i16 - 8) as usize;
        Ok(Face { height, drop, bearing: bearing as usize, glyphs })
    }

    /// Converts the area, widened to whole bytes, into planes and blits it.
    fn show(&mut self, frame: &[u8], width: usize, area: Area) {
        if self.planes.is_none() {
            self.planes = self.gfx.InitBitMap(4, width as u16, 200);
        }
        let Some(bitmap) = &mut self.planes else {
            return;
        };
        let stride = bitmap.bytes_per_row();
        let Some([plane0, plane1, plane2, plane3, ..]) = bitmap.planes_mut() else {
            return;
        };
        let (first, last) = (area.x / 8, (area.x + area.width).div_ceil(8));
        for y in area.y..area.y + area.height {
            let pens = &frame[y * width + first * 8..y * width + last * 8];
            let at = y * stride + first..y * stride + last;
            for ((((eight, byte0), byte1), byte2), byte3) in pens
                .as_chunks::<8>()
                .0
                .iter()
                .zip(&mut plane0[at.clone()])
                .zip(&mut plane1[at.clone()])
                .zip(&mut plane2[at.clone()])
                .zip(&mut plane3[at])
            {
                let bytes = planar(eight).to_le_bytes();
                (*byte0, *byte1, *byte2, *byte3) = (bytes[0], bytes[1], bytes[2], bytes[3]);
            }
        }
        let (x, size) = (first as i16 * 8, (last - first) as i16 * 8);
        let rp = self.window.rport(self.gfx);
        self.gfx.BltBitMapRastPort(
            bitmap,
            x,
            area.y as i16,
            &rp,
            x,
            self.top + area.y as i16,
            size,
            area.height as i16,
            0xC0,
        );
    }

    fn scroll(&mut self, area: Area, distance: usize, pen: u8) -> bool {
        let rp = self.window.rport(self.gfx);
        // ScrollRaster fills what it leaves behind with the background pen.
        self.gfx.SetBPen(&rp, pen);
        let (left, top) = (area.x as i16, self.top + area.y as i16);
        self.gfx.ScrollRaster(
            &rp,
            0,
            distance as i16,
            left,
            top,
            left + area.width as i16 - 1,
            top + area.height as i16 - 1,
        )
    }

    fn palette(&mut self, colours: &[u16; 16]) {
        self.gfx.LoadRGB4(self.screen, colours);
    }

    /// A GadTools strip in the screen's title bar, which the right button
    /// shows.
    fn set_menus(&mut self, menus: &[Vec<String>]) -> bool {
        let Some((gadtools, visual)) = self.menus else {
            return false;
        };
        // The strip shown before is freed as it is dropped.
        drop(self.intuition.ClearMenuStrip(self.window));
        if menus.is_empty() {
            return true;
        }
        let labels: Vec<Vec<CString>> = menus
            .iter()
            .map(|menu| {
                menu.iter()
                    .map(|text| {
                        let mut bytes = Vec::new();
                        for character in text.chars() {
                            encode(character, &mut bytes);
                        }
                        bytes.retain(|&byte| byte != 0);
                        CString::new(bytes).unwrap_or_default()
                    })
                    .collect()
            })
            .collect();
        let mut entries: Vec<NewMenu<'_>> = labels
            .iter()
            .flat_map(|menu| {
                menu.iter().enumerate().map(|(index, label)| {
                    let kind = if index == 0 { t::NM_TITLE } else { t::NM_ITEM };
                    NewMenu::new(kind as u8, label, None, 0, 0, 0)
                })
            })
            .collect();
        entries.push(NewMenu::END);
        let Ok(mut strip) = gadtools.CreateMenusA(&entries, &[]) else {
            return false;
        };
        gadtools.LayoutMenusA(&mut strip, visual, &[])
            && self.intuition.SetMenuStrip(self.window, strip).is_ok()
    }
}

impl Terminal for Display<'_, '_> {
    fn size(&self) -> (usize, usize) {
        (ROWS, self.columns)
    }

    fn colours(&self) -> bool {
        self.colours
    }

    fn graphics(&self) -> bool {
        self.graphics.is_some()
    }

    fn set_attr(&mut self, attr: Attr) {
        self.attr = attr;
    }

    fn write(&mut self, text: &str) {
        let (row, column) = self.cursor;
        let mut bytes = Vec::new();
        for character in text.chars() {
            encode(character, &mut bytes);
        }
        if let Some(cells) = self.cells.get_mut(row) {
            for (cell, byte) in cells.iter_mut().skip(column).zip(&bytes) {
                *cell = (*byte, self.attr);
            }
            self.dirty[row] = true;
        }
        self.cursor.1 += bytes.len();
    }

    fn goto(&mut self, row: usize, column: usize) {
        self.cursor = (row, column);
    }

    fn new_line(&mut self, top: usize, row: usize) {
        let top = top.min(ROWS - 1);
        if row + 1 < ROWS {
            if self.drawn.elapsed() >= Duration::from_millis(100) {
                self.flush();
            }
            self.cursor = (row + 1, 0);
            return;
        }
        if self.scrolled.1 > 0 && self.scrolled.0 != top
            || self.drawn.elapsed() >= Duration::from_millis(100)
        {
            self.flush();
        }
        let blank = self.blank();
        self.cells[top..].rotate_left(1);
        self.dirty[top..].rotate_left(1);
        self.cells[ROWS - 1].fill(blank);
        self.dirty[ROWS - 1] = true;
        self.scrolled = (top, self.scrolled.1 + 1);
        self.cursor = (ROWS - 1, 0);
    }

    fn erase_line(&mut self) {
        let ((row, column), blank) = (self.cursor, self.blank());
        if let Some(cells) = self.cells.get_mut(row) {
            cells[column.min(self.columns)..].fill(blank);
            self.dirty[row] = true;
        }
    }

    fn clicks(&self) -> bool {
        self.mouse
    }

    fn clear(&mut self) {
        let blank = self.blank();
        for cells in &mut self.cells {
            cells.fill(blank);
        }
        self.dirty.fill(true);
        self.scrolled = (0, 0);
    }

    /// A block shows where the next character goes; the row is drawn
    /// again to take it away.
    fn show_cursor(&mut self, shown: bool) {
        let (row, column) = self.cursor;
        let on_screen = row < ROWS && column < self.columns;
        if shown {
            self.flush();
            if on_screen {
                let rp = self.window.rport(self.gfx);
                let (x, y) = self.position(row, column);
                self.gfx.SetAPen(&rp, pen(self.attr.foreground));
                self.gfx.RectFill(&rp, x, y, x + 7, y + 7);
            }
        } else if on_screen {
            self.dirty[row] = true;
            self.flush();
        }
    }

    fn flush(&mut self) {
        self.drawn = Instant::now();
        let (top, count) = std::mem::take(&mut self.scrolled);
        // Rows that scrolled in are redrawn below; a region that scrolled
        // by all its height is redrawn whole.
        if count > 0 && count < ROWS - top {
            let rp = self.window.rport(self.gfx);
            let (_, from) = self.position(top, 0);
            let (_, to) = self.position(ROWS, 0);
            let right = self.columns as i16 * 8 - 1;
            self.gfx
                .ScrollRaster(&rp, 0, count as i16 * 8, 0, from, right, to - 1);
        }
        for row in 0..ROWS {
            if std::mem::take(&mut self.dirty[row]) {
                self.draw(row);
            }
        }
    }
}
