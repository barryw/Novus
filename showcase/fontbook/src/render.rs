//! Draws the three pages (specimen, character map, details) into an
//! off-screen bitmap with graphics.library. The window shows a page by
//! copying it, and "Export specimen" writes one to a file, so both come from
//! the same drawing code. Everything here goes through safe methods.

use crate::fonts::{self, Family, Metrics};
use crate::sys::{self, EngineGlyph, Libs};
use amiga_sys::graphics::{BitMap, RastPort, TextFont};
use amiga_sys::types as t;

/// Nothing is drawn in the outermost pixels of a page.
pub const MARGIN: i16 = 2;
const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ abcdefghijklmnopqrstuvwxyz 0123456789 .,;:!?&@";

/// The screen's pens for the parts of a page.
#[derive(Clone, Copy)]
pub struct Pens {
    pub background: u8,
    pub text: u8,
    pub shine: u8,
    pub shadow: u8,
    pub fill: u8,
    pub fill_text: u8,
}

impl Pens {
    /// The pens of a Workbench with its default four colours.
    pub const DEFAULT: Self = Self { background: 0, text: 1, shine: 2, shadow: 1, fill: 3, fill_text: 1 };

    /// The pens a screen's `DrawInfo` assigns, for a bitmap of `depth` planes.
    pub fn of(info: &amiga_sys::intuition::DrawInfo<'_>, depth: u8) -> Self {
        let pen = |index: u32, default: u8| info.pen(index as usize).map_or(default, |pen| pen as u8) & ((1u16 << depth.min(8)) - 1) as u8;
        Self {
            background: pen(t::BACKGROUNDPEN, 0),
            text: pen(t::TEXTPEN, 1),
            shine: pen(t::SHINEPEN, 2),
            shadow: pen(t::SHADOWPEN, 1),
            fill: pen(t::FILLPEN, 3),
            fill_text: pen(t::FILLTEXTPEN, 1),
        }
    }
}

/// How pages are drawn for a screen: its depth, pens and colours.
pub struct Look {
    pub depth: u8,
    pub pens: Pens,
    pub palette: Vec<[u8; 3]>,
}

impl Look {
    /// The look of a screen.
    pub fn of(libs: &Libs, screen: &amiga_sys::intuition::Screen<'_>) -> Self {
        match libs.intuition.GetScreenDrawInfo(screen) {
            Some(info) => {
                let depth = info.depth().clamp(1, 8) as u8;
                Self { depth, pens: Pens::of(&info, depth), palette: sys::palette(libs, screen, 1 << depth) }
            }
            None => Self::plain(),
        }
    }

    /// The look of the default public screen, or four greys without one.
    pub fn of_default_screen(libs: &Libs) -> Self {
        libs.intuition.LockPubScreen(None).map_or_else(Self::plain, |screen| Self::of(libs, &screen))
    }

    fn plain() -> Self {
        Self { depth: 2, pens: Pens::DEFAULT, palette: vec![[170, 170, 170], [0, 0, 0], [255, 255, 255], [102, 136, 187]] }
    }
}

/// The size of an exported specimen.
pub const EXPORT_SIZE: (u16, u16) = (640, 256);

/// Draws the specimen page of `view` off screen and writes it to `path` as
/// an IFF ILBM picture.
pub fn export(libs: &Libs, view: &View, path: &str, look: &Look) -> Result<(), String> {
    let iffparse = libs.iffparse.as_ref().ok_or("iffparse.library is needed to write a picture")?;
    let view = View { tab: Tab::Specimen, ..view.clone() };
    let page = page(libs, &view, EXPORT_SIZE.0, EXPORT_SIZE.1, look)?;
    let picture = sys::picture(libs, &page.bitmap, page.width, page.height, look.palette.clone()).ok_or("cannot read the page back from its bitmap")?;
    let path = std::ffi::CString::new(fonts::to_latin1(path)).map_err(|_| "the file name contains a NUL")?;
    crate::ilbm::write(&libs.dos, iffparse, &path, &picture)
}

/// Writes the text catalogue of `families` to `path`, or to the shell
/// without one, through dos.library.
pub fn write_catalogue(libs: &Libs, families: &[Family], path: Option<&str>) -> Result<(), String> {
    let text = fonts::to_latin1(&fonts::catalogue(families));
    let fault = |error: amiga_sys::dos::Error| format!("cannot write {}: {error}", path.unwrap_or("the list"));
    let file = match path {
        Some(path) => {
            let name = std::ffi::CString::new(fonts::to_latin1(path)).map_err(|_| "the file name contains a NUL")?;
            libs.dos.Open(&name, amiga_sys::dos::OpenMode::New).map_err(fault)?
        }
        None => libs.dos.Output().ok_or("there is no output stream")?,
    };
    let written = libs.dos.Write(&file, &text).map_err(fault)?;
    libs.dos.Close(file).map_err(fault)?;
    if written == text.len() { Ok(()) } else { Err(format!("only {written} of {} bytes were written", text.len())) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Specimen,
    CharMap,
    Details,
}

impl Tab {
    pub const NAMES: [&'static str; 3] = ["Specimen", "Character map", "Details"];

    pub fn from_number(number: u32) -> Self {
        [Self::Specimen, Self::CharMap, Self::Details][number.min(2) as usize]
    }
}

/// What the user has chosen to look at.
#[derive(Clone, Debug)]
pub struct View {
    pub family: Option<Family>,
    pub size: u16,
    /// `FSF_BOLD`, `FSF_ITALIC` and `FSF_UNDERLINED` bits to apply.
    pub style: u8,
    pub text: String,
    pub tab: Tab,
    /// The character the map shows enlarged.
    pub glyph: u8,
}

impl View {
    pub fn new(family: Option<Family>) -> Self {
        let size = family.as_ref().map_or(8, |family| family.nearest_size(11));
        Self { family, size, style: 0, text: "The quick brown fox jumps over the lazy dog".into(), tab: Tab::Specimen, glyph: b'A' }
    }

    /// Opens the family at `size`: the bitmap that exists if there is one,
    /// one made by diskfont.library otherwise.
    pub fn open<'l>(&self, libs: &'l Libs, size: u16) -> Option<TextFont<'l>> {
        let family = self.family.as_ref()?;
        let designed = !family.is_outline() && family.sizes.contains(&size);
        sys::open_font(libs, &family.file_name(), size, designed)
    }
}

/// A finished page.
pub struct Page<'l> {
    pub bitmap: BitMap<'l>,
    pub width: u16,
    pub height: u16,
}

/// A RastPort with the size of its bitmap: drawing that keeps inside it.
struct Canvas<'r, 'p> {
    libs: &'r Libs,
    port: &'r RastPort<'p>,
    width: i16,
    height: i16,
    pens: Pens,
}

impl Canvas<'_, '_> {
    /// Draws as much of `text` as fits between the margins, with its
    /// baseline at `y`, and returns the width drawn. The RastPort has no
    /// layer to clip for it, and the `Text` method refuses what would not fit.
    fn text(&self, x: i16, y: i16, text: &[u8]) -> i16 {
        let gfx = &self.libs.gfx;
        gfx.Move(self.port, x, y);
        let fits = |count: usize| {
            gfx.TextExtent(self.port, &text[..count]).is_some_and(|extent| {
                // A pixel to spare each side: before V47 the extent of a proportional font is one off.
                let area = extent.te_Extent;
                x + area.MinX > MARGIN && x as i32 + area.MaxX as i32 + 1 < (self.width - MARGIN) as i32 && y + area.MinY >= MARGIN && y as i32 + area.MaxY as i32 <= (self.height - MARGIN - 1) as i32
            })
        };
        // The longest prefix that fits: the extent only grows with the text.
        let (mut low, mut high) = (0, text.len());
        while low < high {
            let middle = (low + high).div_ceil(2);
            if fits(middle) { low = middle } else { high = middle - 1 }
        }
        if low == 0 || !gfx.Text(self.port, &text[..low]) {
            return 0;
        }
        self.port.position().0 - x
    }

    /// Text in the page's own small font, set by the caller.
    fn caption(&self, x: i16, y: i16, text: &str) -> i16 {
        self.libs.gfx.SetAPen(self.port, self.pens.text);
        self.text(x, y, &fonts::to_latin1(text))
    }

    fn fill(&self, pen: u8, left: i16, top: i16, right: i16, bottom: i16) {
        let (left, top, right, bottom) = (left.max(MARGIN), top.max(MARGIN), right.min(self.width - MARGIN - 1), bottom.min(self.height - MARGIN - 1));
        if left <= right && top <= bottom {
            self.libs.gfx.SetAPen(self.port, pen);
            self.libs.gfx.RectFill(self.port, left, top, right, bottom);
        }
    }

    /// A recessed frame around a rectangle.
    fn frame(&self, left: i16, top: i16, right: i16, bottom: i16) {
        self.fill(self.pens.shadow, left, top, right, top);
        self.fill(self.pens.shadow, left, top, left, bottom);
        self.fill(self.pens.shine, left, bottom, right, bottom);
        self.fill(self.pens.shine, right, top, right, bottom);
    }
}

/// Where the character map puts its 16 by 16 cells on a page: the left and
/// top of the grid and the size of a cell.
pub fn map_grid(width: u16, height: u16) -> (i16, i16, i16, i16) {
    let cell_width = ((width as i16 * 3 / 5 - 8) / 16).max(4);
    let cell_height = ((height as i16 - 8) / 16).max(4);
    (4, 4, cell_width, cell_height)
}

/// The character whose cell holds a point of the page.
pub fn map_cell_at(width: u16, height: u16, x: i16, y: i16) -> Option<u8> {
    let (left, top, cell_width, cell_height) = map_grid(width, height);
    let (column, row) = ((x - left).div_euclid(cell_width), (y - top).div_euclid(cell_height));
    ((0..16).contains(&column) && (0..16).contains(&row)).then(|| (row * 16 + column) as u8)
}

/// Draws the page `view` asks for.
pub fn page<'l>(libs: &'l Libs, view: &View, width: u16, height: u16, look: &Look) -> Result<Page<'l>, String> {
    let (depth, pens) = (look.depth, look.pens);
    if width < 32 || height < 24 {
        return Err("the page is too small to draw on".into());
    }
    let bitmap = sys::new_bitmap(libs, width, height, depth).ok_or("not enough chip memory for the page")?;
    let caption = libs.gfx.OpenFont(c"topaz.font", 8, 0, 0).ok_or("topaz.font is not in memory")?;
    match view.tab {
        Tab::Specimen => specimen(libs, &bitmap, &caption, view, width, height, pens)?,
        Tab::CharMap => char_map(libs, &bitmap, &caption, view, width, height, depth, pens)?,
        Tab::Details => {
            let (lines, glyph) = describe(libs, view);
            details(libs, &bitmap, &caption, &lines, glyph.as_ref(), width, height, pens)?;
        }
    }
    Ok(Page { bitmap, width, height })
}

/// A RastPort for the page, cleared to the background, with the caption font.
fn canvas<'r, 'p>(libs: &'r Libs, port: &'r RastPort<'p>, caption: &'p TextFont<'_>, width: u16, height: u16, pens: Pens) -> Canvas<'r, 'p> {
    let gfx = &libs.gfx;
    gfx.SetRast(port, pens.background);
    gfx.SetFont(port, caption);
    gfx.SetBPen(port, pens.background);
    gfx.SetDrMd(port, t::JAM1 as u8);
    Canvas { libs, port, width: width as i16, height: height as i16, pens }
}

/// The sample text at the chosen size and at up to three of the family's
/// other sizes, in the chosen soft styles, and the alphabet.
fn specimen(libs: &Libs, bitmap: &BitMap<'_>, caption: &TextFont<'_>, view: &View, width: u16, height: u16, pens: Pens) -> Result<(), String> {
    let family = view.family.as_ref().ok_or("no font is selected")?;
    let mut sizes = vec![view.size];
    sizes.extend(family.sizes.iter().copied().filter(|&size| size != view.size).take(3));
    // The fonts are opened before the RastPort, which keeps pointers to them.
    let opened: Vec<(u16, TextFont<'_>)> = sizes.iter().filter_map(|&size| view.open(libs, size).map(|font| (size, font))).collect();
    if opened.first().is_none_or(|(size, _)| *size != view.size) {
        return Err(format!("cannot open {} at size {}", family.file_name(), view.size));
    }
    let port = libs.gfx.InitRastPort(bitmap).ok_or("no memory for a RastPort")?;
    let canvas = canvas(libs, &port, caption, width, height, pens);
    let gfx = &libs.gfx;
    let title = format!("{} {}, {}", family.name, view.size, fonts::style_text(view.style));
    canvas.caption(6, 11, &title);
    canvas.fill(pens.shadow, 4, 14, width as i16 - 5, 14);
    let sample = fonts::to_latin1(&view.text);
    let mut y = 18;
    for (index, (size, font)) in opened.iter().enumerate() {
        let extent = gfx.FontExtent(font);
        let (baseline, tall) = (-extent.te_Extent.MinY, extent.te_Height as i16);
        if y + tall > height as i16 - MARGIN {
            break;
        }
        if index > 0 {
            gfx.SetFont(&port, caption);
            canvas.caption(6, y + 7, &size.to_string());
        }
        gfx.SetFont(&port, font);
        // Only the styles the font does not have built in can be added.
        gfx.SetSoftStyle(&port, view.style as u32, gfx.AskSoftStyle(&port));
        gfx.SetAPen(&port, pens.text);
        canvas.text(if index > 0 { 30 } else { 6 }, y + baseline, &sample);
        y += tall + 3;
        if index == 0 && y + tall <= height as i16 - MARGIN {
            canvas.text(6, y + baseline, ALPHABET);
            y += tall + 5;
        }
    }
    Ok(())
}

/// All 256 characters in a grid, and the chosen one enlarged beside it with
/// what the font's tables say about it.
#[allow(clippy::too_many_arguments)]
fn char_map(libs: &Libs, bitmap: &BitMap<'_>, caption: &TextFont<'_>, view: &View, width: u16, height: u16, depth: u8, pens: Pens) -> Result<(), String> {
    let family = view.family.as_ref().ok_or("no font is selected")?;
    let (left, top, cell_width, cell_height) = map_grid(width, height);
    // The grid uses a size that fits a cell; the enlarged glyph the chosen size.
    let grid_size = view.size.min((cell_height - 1).max(5) as u16);
    let font = view.open(libs, view.size).ok_or_else(|| format!("cannot open {} at size {}", family.file_name(), view.size))?;
    let small = if grid_size == view.size { None } else { view.open(libs, family.nearest_size(grid_size).min(grid_size)) };
    let grid_font = small.as_ref().unwrap_or(&font);
    let metrics = sys::metrics(&font);
    let grid_metrics = sys::metrics(grid_font);
    let enlarged = enlarge(libs, &font, view.glyph, depth, pens, width as i16 - (left + 16 * cell_width + 12) - 6, height as i16 - 56);

    let port = libs.gfx.InitRastPort(bitmap).ok_or("no memory for a RastPort")?;
    let canvas = canvas(libs, &port, caption, width, height, pens);
    let gfx = &libs.gfx;
    let (right, bottom) = (left + 16 * cell_width, top + 16 * cell_height);
    canvas.frame(left - 1, top - 1, right, bottom);
    let (column, row) = ((view.glyph % 16) as i16, (view.glyph / 16) as i16);
    canvas.fill(pens.fill, left + column * cell_width, top + row * cell_height, left + (column + 1) * cell_width - 1, top + (row + 1) * cell_height - 1);
    gfx.SetFont(&port, grid_font);
    for code in grid_metrics.lo_char..=grid_metrics.hi_char {
        let (column, row) = ((code % 16) as i16, (code / 16) as i16);
        let glyph_width = grid_metrics.glyph(code).map_or(0, |glyph| glyph.width as i16);
        gfx.SetAPen(&port, if code == view.glyph { pens.fill_text } else { pens.text });
        canvas.text(left + column * cell_width + ((cell_width - glyph_width) / 2).max(0), top + row * cell_height + grid_metrics.baseline as i16, &[code]);
    }

    gfx.SetFont(&port, caption);
    let x = right + 12;
    let shown = if view.glyph.is_ascii_graphic() { format!(" '{}'", view.glyph as char) } else { String::new() };
    canvas.caption(x, 11, &format!("Character {} ${:02X}{shown}", view.glyph, view.glyph));
    let in_font = (metrics.lo_char..=metrics.hi_char).contains(&view.glyph);
    match metrics.glyph(view.glyph) {
        Some(glyph) => {
            canvas.caption(x, 21, &format!("{} at bit {}, {} wide", if in_font { "glyph" } else { "default glyph" }, glyph.offset, glyph.width));
            canvas.caption(x, 31, &format!("space {}  kern {}", glyph.space, glyph.kern));
        }
        None => drop(canvas.caption(x, 21, "the font has no tf_CharLoc table")),
    }
    canvas.caption(x, 41, &format!("font has {}-{}", metrics.lo_char, metrics.hi_char));
    if let Some((big, big_width, big_height)) = enlarged {
        canvas.frame(x - 1, 47, x + big_width, 48 + big_height);
        gfx.BltBitMap(&big, 0, 0, bitmap, x, 48, big_width, big_height, 0xC0, 0xFF);
    }
    Ok(())
}

/// One character drawn at the font's size and enlarged with `BitMapScale`
/// by the largest whole factor that fits `room_x` by `room_y` pixels.
fn enlarge<'l>(libs: &'l Libs, font: &TextFont<'_>, code: u8, depth: u8, pens: Pens, room_x: i16, room_y: i16) -> Option<(BitMap<'l>, i16, i16)> {
    let gfx = &libs.gfx;
    let extent = gfx.FontExtent(font);
    let (width, height) = (extent.te_Extent.MaxX - extent.te_Extent.MinX + 3, extent.te_Height as i16);
    if width < 1 || height < 1 || room_x < width || room_y < height {
        return None;
    }
    let factor = (room_x / width).min(room_y / height).min(16) as u16;
    let small = sys::new_bitmap(libs, width as u16, height as u16, depth)?;
    {
        let port = gfx.InitRastPort(&small)?;
        gfx.SetRast(&port, pens.background);
        gfx.SetFont(&port, font);
        gfx.SetAPen(&port, pens.text);
        gfx.SetDrMd(&port, t::JAM1 as u8);
        // A glyph may reach left of the pen position: start where the widest does not leave the bitmap.
        gfx.Move(&port, 1 - extent.te_Extent.MinX, -extent.te_Extent.MinY);
        gfx.Text(&port, &[code]);
    }
    let (big_width, big_height) = (width * factor as i16, height * factor as i16);
    let big = sys::new_bitmap(libs, big_width as u16, big_height as u16, depth)?;
    sys::scale(libs, &small, width as u16, height as u16, &big, factor).then_some((big, big_width, big_height))
}

/// A page that only says what went wrong.
pub fn message_page<'l>(libs: &'l Libs, message: &str, width: u16, height: u16, look: &Look) -> Option<Page<'l>> {
    let bitmap = sys::new_bitmap(libs, width, height, look.depth)?;
    let caption = libs.gfx.OpenFont(c"topaz.font", 8, 0, 0)?;
    details(libs, &bitmap, &caption, &[message.to_string()], None, width, height, look.pens).ok()?;
    Some(Page { bitmap, width, height })
}

/// Lines of text in columns, and beside them the glyph an outline engine made.
#[allow(clippy::too_many_arguments)]
fn details(libs: &Libs, bitmap: &BitMap<'_>, caption: &TextFont<'_>, lines: &[String], glyph: Option<&EngineGlyph>, width: u16, height: u16, pens: Pens) -> Result<(), String> {
    let port = libs.gfx.InitRastPort(bitmap).ok_or("no memory for a RastPort")?;
    let canvas = canvas(libs, &port, caption, width, height, pens);
    let rows = ((height as i16 - 8) / 9).max(1) as usize;
    for (index, line) in lines.iter().enumerate() {
        canvas.caption(6 + (index / rows) as i16 * 316, 11 + (index % rows) as i16 * 9, line);
    }
    if let Some(glyph) = glyph {
        // The engine's bitmap, one bit a pixel, at the right edge.
        let (black_left, black_top, black_width, black_height) = glyph.black;
        let left = width as i16 - black_width as i16 - 8;
        for y in 0..black_height.min(height.saturating_sub(12)) {
            let row = glyph.bits.get((black_top + y) as usize * glyph.modulo as usize..).unwrap_or(&[]);
            let ink = |x: u16| row.get(((black_left + x) / 8) as usize).is_some_and(|byte| byte >> (7 - (black_left + x) % 8) & 1 != 0);
            let mut x = 0;
            while x < black_width {
                let run = (x..black_width).take_while(|&at| ink(at) == ink(x)).count() as u16;
                if ink(x) {
                    canvas.fill(pens.text, left + x as i16, 6 + y as i16, left + (x + run) as i16 - 1, 6 + y as i16);
                }
                x += run;
            }
        }
    }
    Ok(())
}

/// Everything known about the chosen font at the chosen size: the fields of
/// its `TextFont`, its `.font` file, and for an outline its `.otag` tags and
/// what the engine makes of the chosen character.
pub fn describe(libs: &Libs, view: &View) -> (Vec<String>, Option<EngineGlyph>) {
    let Some(family) = &view.family else { return (vec!["No font is selected.".into()], None) };
    let mut lines = vec![format!("{} ({})", family.file_name(), family.kind_text()), format!("sizes: {}", family.sizes_text())];
    match view.open(libs, view.size) {
        Some(font) => {
            let metrics: Metrics = sys::metrics(&font);
            lines.push(format!("asked for {}, opened {} high, {} wide", view.size, metrics.y_size, metrics.x_size));
            lines.push(format!("baseline {}, bold smear {}", metrics.baseline, metrics.bold_smear));
            lines.push(format!("style: {}", fonts::style_text(metrics.style)));
            lines.push(format!("flags: {}", fonts::flags_text(metrics.flags)));
            lines.push(format!("characters {} to {}, {} bytes a row", metrics.lo_char, metrics.hi_char, metrics.modulo));
            let table = |present: bool| if present { "yes" } else { "no" };
            lines.push(format!("tables: space {}, kern {}", table(metrics.char_space.is_some()), table(metrics.char_kern.is_some())));
            lines.push(format!("opened by {} program(s)", metrics.accessors));
            lines.push(match metrics.validate() {
                Ok(()) => "metric tables are consistent".into(),
                Err(fault) => format!("metric tables: {fault}"),
            });
        }
        None => lines.push(format!("cannot be opened at size {}", view.size)),
    }
    if let Some((id, entries)) = sys::font_contents(libs, &family.file_name()) {
        let kind = match id as u32 {
            t::FCH_ID => "bitmap sizes",
            t::TFCH_ID => "bitmap sizes with tags",
            t::OFCH_ID => "outline",
            _ => "unknown kind",
        };
        lines.push(format!(".font file: ${id:04X} ({kind}), {} entries", entries.len()));
        lines.extend(entries.iter().take(6).map(|(file, size, style, flags)| format!("  {file}: {size}, {}, {}", fonts::style_text(*style), fonts::flags_text(*flags))));
    }
    let mut glyph = None;
    if let Ok(bytes) = std::fs::read(format!("FONTS:{}.otag", family.name)) {
        match fonts::parse_otag(&bytes) {
            Ok(tags) => lines.extend(tags.iter().map(|tag| format!("{}: {}", tag.name(), tag.value_text()))),
            Err(fault) => lines.push(format!(".otag file: {fault}")),
        }
        match sys::engine_glyph(&family.name, view.glyph, view.size) {
            Ok(made) => {
                lines.push(format!("engine: char {} at {} pt is {} x {} pixels", view.glyph, view.size, made.black.2, made.black.3));
                lines.push(format!("engine: advance {}/1000 em", made.advance as i64 * 1000 / 65536));
                glyph = Some(made);
            }
            Err(fault) => lines.push(format!("engine: {fault}")),
        }
    }
    (lines, glyph)
}
