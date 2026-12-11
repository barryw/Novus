//! A screen of a game's own that shows pictures, sprites, and Copper lists.

use super::{CopperList, CopperOp, Picture, Sprite};
use crate::Library;
use crate::display::{AmigaError, Event, Resource, track, untrack};
use alloc::{boxed::Box, vec::Vec};
use amiga_sys::{self as sys, exec, graphics, intuition, types as t};
use core::ffi::CStr;
use core::ptr::{null, null_mut};

const VERSION: u32 = 37;

/// A library opened for a [`Screen`] and closed at exit if it leaks.
struct Tracked(Library);

impl Tracked {
    fn open(name: &'static CStr) -> Result<Self, AmigaError> {
        let library = Library::open(name, VERSION).ok_or(AmigaError::LibraryUnavailable {
            name: name.to_str().unwrap_or("library"),
            version: VERSION,
        })?;
        track(Resource::Library(library.raw()));
        Ok(Self(library))
    }
}

impl Drop for Tracked {
    fn drop(&mut self) {
        let raw = self.0.raw();
        untrack(|resource| matches!(resource, Resource::Library(open) if *open == raw));
    }
}

fn tag(id: u32, data: u32) -> t::TagItem {
    t::TagItem { ti_Tag: id, ti_Data: data }
}

/// A screen of the program's own, with a borderless backdrop window that
/// receives the keyboard and mouse.
///
/// It coexists with Intuition: other screens stay open, and the user can
/// switch to them. Dropping it closes the window and the screen, which also
/// frees its Copper list; both close at exit if the value leaks.
pub struct Screen {
    graphics: graphics::Base,
    intuition: intuition::Base,
    screen: *mut t::Screen,
    window: *mut t::Window,
    _libraries: [Tracked; 2],
}

impl Screen {
    /// Opens a screen with `picture`'s size, depth, colours, and display
    /// mode, and draws the picture on it.
    ///
    /// A mode on a monitor this system lacks falls back to the same mode on
    /// the default monitor. Returns [`AmigaError::ScreenOpenFailed`] if
    /// Intuition still cannot open it, for example an AGA mode on an older
    /// chip set.
    pub fn open(picture: &Picture) -> Result<Self, AmigaError> {
        let graphics_library = Tracked::open(graphics::NAME)?;
        let intuition_library = Tracked::open(intuition::NAME)?;
        let graphics: graphics::Base = graphics_library.0.raw().cast();
        let intuition: intuition::Base = intuition_library.0.raw().cast();

        let mut mode = picture.mode();
        // SAFETY: graphics.library is open.
        if unsafe { graphics::ModeNotAvailable(graphics, mode) } != 0 {
            mode &= !t::MONITOR_ID_MASK;
        }

        let colours = picture.palette();
        // SAFETY: the library base stays valid while it is open.
        let v39 = unsafe { (*intuition).LibNode.lib_Version } >= 39;
        let mut table: Vec<u32> = Vec::new();
        let mut specs: Vec<t::ColorSpec> = Vec::new();
        let colour_tag = if v39 {
            table.push((colours.len() as u32) << 16);
            for &rgb in colours {
                table.extend([rgb >> 16, rgb >> 8, rgb].map(|c| (c & 0xFF) * 0x0101_0101));
            }
            table.push(0);
            tag(t::SA_Colors32, table.as_ptr() as u32)
        } else {
            for (index, &rgb) in colours.iter().enumerate() {
                let [red, green, blue] = [rgb >> 20, rgb >> 12, rgb >> 4].map(|c| (c & 0xF) as u16);
                specs.push(t::ColorSpec { ColorIndex: index as i16, Red: red, Green: green, Blue: blue });
            }
            specs.push(t::ColorSpec { ColorIndex: -1, Red: 0, Green: 0, Blue: 0 });
            tag(t::SA_Colors, specs.as_ptr() as u32)
        };
        let screen_tags = [
            tag(t::SA_Width, picture.width() as u32),
            tag(t::SA_Height, picture.height() as u32),
            tag(t::SA_Depth, picture.depth() as u32),
            tag(t::SA_DisplayID, mode),
            tag(t::SA_Type, t::CUSTOMSCREEN),
            tag(t::SA_Quiet, 1),
            tag(t::SA_ShowTitle, 0),
            colour_tag,
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: the tags are terminated, and the colour table outlives the call.
        let screen = unsafe { sys::OpenScreenTagList(intuition, null(), screen_tags.as_ptr()) };
        if screen.is_null() {
            return Err(AmigaError::ScreenOpenFailed);
        }
        track(Resource::Screen { base: intuition, raw: screen });

        // SAFETY: the screen is open.
        let (width, height) = unsafe { ((*screen).Width as u32, (*screen).Height as u32) };
        let window_tags = [
            tag(t::WA_CustomScreen, screen as u32),
            tag(t::WA_Left, 0),
            tag(t::WA_Top, 0),
            tag(t::WA_Width, width),
            tag(t::WA_Height, height),
            tag(t::WA_Backdrop, 1),
            tag(t::WA_Borderless, 1),
            tag(t::WA_Activate, 1),
            tag(t::WA_RMBTrap, 1),
            tag(t::WA_IDCMP, t::IDCMP_VANILLAKEY | t::IDCMP_MOUSEBUTTONS),
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: the tags are terminated, and the screen stays open longer than the window.
        let window = unsafe { sys::OpenWindowTagList(intuition, null(), window_tags.as_ptr()) };
        if window.is_null() {
            untrack(|resource| matches!(resource, Resource::Screen { raw, .. } if *raw == screen));
            // SAFETY: the screen has no window.
            unsafe { intuition::CloseScreen(intuition, screen) };
            return Err(AmigaError::WindowOpenFailed);
        }
        track(Resource::Window { base: intuition, raw: window });

        let this = Self { graphics, intuition, screen, window, _libraries: [graphics_library, intuition_library] };
        this.draw(picture, 0, 0);
        Ok(this)
    }

    /// Width in pixels.
    pub fn width(&self) -> u16 {
        // SAFETY: the screen is open.
        unsafe { (*self.screen).Width as u16 }
    }

    /// Height in pixels.
    pub fn height(&self) -> u16 {
        // SAFETY: the screen is open.
        unsafe { (*self.screen).Height as u16 }
    }

    fn rastport(&self) -> *mut t::RastPort {
        // SAFETY: the window is open.
        unsafe { (*self.window).RPort }
    }

    fn viewport(&self) -> *mut t::ViewPort {
        // SAFETY: the screen is open; its ViewPort is part of it.
        unsafe { &raw mut (*self.screen).ViewPort }
    }

    fn v39(&self) -> bool {
        // SAFETY: the library base stays valid while it is open.
        unsafe { (*self.graphics).LibNode.lib_Version >= 39 }
    }

    /// Draws `picture` with its top left corner at `(x, y)`, clipped to the
    /// screen. Where a picture has a mask, the screen shows through. A picture
    /// with fewer planes than the screen draws colours from 0 up: the
    /// screen's extra planes are cleared where it draws.
    pub fn draw(&self, picture: &Picture, x: i16, y: i16) {
        let (width, height, depth) = (picture.width() as i16, picture.height() as i16, picture.depth());
        let base = picture.data().as_ptr().cast::<u8>();
        let plane = picture.row_bytes() * picture.height() as usize;
        // SAFETY: zero is a valid BitMap; InitBitMap and the plane pointers
        // describe the picture's chip data, which the blitter only reads.
        // Planes past the picture's stay null, which BltBitMap reads as
        // zeros (V36).
        unsafe {
            let mut bitmap: t::BitMap = core::mem::zeroed();
            graphics::InitBitMap(self.graphics, &mut bitmap, 8, width, height);
            for (index, pointer) in bitmap.Planes.iter_mut().take(depth as usize).enumerate() {
                *pointer = base.add(index * plane);
            }
            if picture.has_mask() {
                // ABC | ABNC | ANBC: the source where the mask is set, else the screen.
                let mask = base.add(depth as usize * plane);
                graphics::BltMaskBitMapRastPort(self.graphics, &bitmap, 0, 0, self.rastport(), x, y, width, height, 0xE0, mask);
            } else {
                graphics::BltBitMapRastPort(self.graphics, &bitmap, 0, 0, self.rastport(), x, y, width, height, 0xC0);
            }
        }
    }

    /// The colour index of the pixel at `(x, y)`, or `None` outside the screen.
    pub fn pixel(&self, x: i16, y: i16) -> Option<u8> {
        // SAFETY: the window's RastPort is valid while it is open.
        let pen = unsafe { graphics::ReadPixel(self.graphics, self.rastport(), x, y) };
        u8::try_from(pen).ok()
    }

    /// The colour in register `index` as `0xRRGGBB`, or `None` past the
    /// screen's colours. Before graphics.library 39 each component has
    /// 4 bits, repeated.
    pub fn color(&self, index: u8) -> Option<u32> {
        // SAFETY: the screen's ColorMap is valid while it is open.
        unsafe {
            let map = (*self.viewport()).ColorMap;
            if index as u16 >= (*map).Count {
                return None;
            }
            if self.v39() {
                let mut rgb = [0u32; 3];
                graphics::GetRGB32(self.graphics, map, index as u32, 1, rgb.as_mut_ptr());
                return Some(rgb.iter().fold(0, |colour, c| colour << 8 | c >> 24));
            }
            let rgb4 = graphics::GetRGB4(self.graphics, map, index as i32);
            Some([8, 4, 0].iter().fold(0, |colour, shift| colour << 8 | (rgb4 >> shift & 0xF) * 0x11))
        }
    }

    /// Sets colour register `index` to `rgb` (`0xRRGGBB`). Before
    /// graphics.library 39 each component keeps its top 4 bits.
    pub fn set_color(&self, index: u8, rgb: u32) {
        let [red, green, blue] = [rgb >> 16, rgb >> 8, rgb].map(|c| c & 0xFF);
        // SAFETY: the screen's ViewPort is valid while it is open.
        unsafe {
            if self.v39() {
                graphics::SetRGB32(self.graphics, self.viewport(), index as u32, red * 0x0101_0101, green * 0x0101_0101, blue * 0x0101_0101);
            } else {
                graphics::SetRGB4(self.graphics, self.viewport(), index as i16, (red >> 4) as u8, (green >> 4) as u8, (blue >> 4) as u8);
            }
        }
    }

    /// Merges `list` into this screen's part of the display, replacing any
    /// list set before. Its waits count lines from the top of the screen, and
    /// it is clipped to the screen.
    pub fn set_copper(&self, list: &CopperList<'_>) -> Result<(), AmigaError> {
        let ops = list.ops();
        let exec_base = sys::exec_base();
        // SAFETY: the UCopList is allocated as graphics.library requires, so
        // that CloseScreen can free it; it holds every instruction and the end.
        unsafe {
            let size = core::mem::size_of::<t::UCopList>() as u32;
            let user = exec::AllocMem(exec_base, size, t::MEMF_PUBLIC | t::MEMF_CLEAR).cast::<t::UCopList>();
            if user.is_null() {
                return Err(AmigaError::NoMemory);
            }
            if graphics::UCopperListInit(self.graphics, user, (ops.len() + 1) as i16).is_null() {
                exec::FreeMem(exec_base, user.cast(), size);
                return Err(AmigaError::NoMemory);
            }
            for op in ops {
                match *op {
                    CopperOp::Wait { line, x } => graphics::CWait(self.graphics, user, line as i16, x as i16),
                    CopperOp::Move { register, value } => {
                        let address = (0xDFF000 + register as u32) as t::APTR;
                        graphics::CMove(self.graphics, user, address, value as i16)
                    }
                };
                graphics::CBump(self.graphics, user);
            }
            // CEND
            graphics::CWait(self.graphics, user, 10000, 255);
            graphics::CBump(self.graphics, user);
            self.install(user);
        }
        Ok(())
    }

    /// Removes the Copper list set with [`set_copper`](Screen::set_copper).
    pub fn clear_copper(&self) {
        // SAFETY: a null list removes the screen's list.
        unsafe { self.install(null_mut()) };
    }

    /// Makes `user` the screen's user Copper list and frees the one before.
    ///
    /// # Safety
    ///
    /// `user` is null or a complete list allocated as in `set_copper`.
    unsafe fn install(&self, user: *mut t::UCopList) {
        let exec_base = sys::exec_base();
        let viewport = self.viewport();
        // SAFETY: Forbid keeps Intuition from rebuilding the display while
        // the pointer changes; RethinkDisplay copies the new list into the
        // display, so the old one is unused once it returns.
        unsafe {
            exec::Forbid(exec_base);
            let old = (*viewport).UCopIns;
            (*viewport).UCopIns = user;
            exec::Permit(exec_base);
            if !user.is_null() {
                let mut tags = [tag(t::VTAG_USERCLIP_SET, 0), tag(t::VTAG_END_CM, 0)];
                graphics::VideoControl(self.graphics, (*viewport).ColorMap, tags.as_mut_ptr());
            }
            intuition::RethinkDisplay(self.intuition);
            if !old.is_null() {
                graphics::FreeCopList(self.graphics, (*old).FirstCopList);
                exec::FreeMem(exec_base, old.cast(), core::mem::size_of::<t::UCopList>() as u32);
            }
        }
    }

    /// Shows `sprite` as the mouse pointer while it is over this screen. The
    /// hot spot, the pixel that points, is `(hot_x, hot_y)` in the sprite.
    pub fn set_pointer(&self, sprite: &Sprite, hot_x: i16, hot_y: i16) {
        let data = sprite.data().as_ptr().cast::<u16>();
        // SAFETY: the sprite data is in chip RAM for the life of the program,
        // longer than the window that uses it.
        unsafe { intuition::SetPointer(self.intuition, self.window, data, sprite.height() as i16, 16, -hot_x, -hot_y) };
    }

    /// Restores the normal mouse pointer.
    pub fn clear_pointer(&self) {
        // SAFETY: the window is open.
        unsafe { intuition::ClearPointer(self.intuition, self.window) };
    }

    /// Shows `sprite` on a free hardware sprite with its top left corner at
    /// `(x, y)` on this screen, until the returned value is dropped.
    ///
    /// Sprites 2 to 7 come first, since sprite 1 shares its colours with the
    /// mouse pointer. Its colours 1 to 3 are the screen's colour registers
    /// from [`HardwareSprite::first_color`]. Returns
    /// [`AmigaError::NoFreeSprite`] if other programs use every sprite.
    pub fn show_sprite(&self, sprite: &Sprite, x: i16, y: i16) -> Result<HardwareSprite<'_>, AmigaError> {
        // SAFETY: zero is a valid SimpleSprite. It stays at one heap address
        // until FreeSprite, as GetSprite requires.
        unsafe {
            let raw = Box::into_raw(Box::new(core::mem::zeroed::<t::SimpleSprite>()));
            if ![2, 3, 4, 5, 6, 7, 1].into_iter().any(|number| graphics::GetSprite(self.graphics, raw, number) >= 0) {
                drop(Box::from_raw(raw));
                return Err(AmigaError::NoFreeSprite);
            }
            track(Resource::Sprite { base: self.graphics, raw });
            (*raw).height = sprite.height();
            graphics::ChangeSprite(self.graphics, self.viewport(), raw, sprite.data().as_ptr().cast::<u16>());
            graphics::MoveSprite(self.graphics, self.viewport(), raw, x, y);
            Ok(HardwareSprite { screen: self, raw })
        }
    }

    /// Waits for the end of the current video frame.
    pub fn wait_frame(&self) {
        // SAFETY: graphics.library is open.
        unsafe { graphics::WaitTOF(self.graphics) };
    }

    /// Waits for a key, a click, or Ctrl-C, which is
    /// [`Event::CloseRequested`].
    pub fn wait_event(&self) -> Event {
        loop {
            if let Some(event) = self.next_event(true) {
                return event;
            }
        }
    }

    /// Returns a waiting event, if any, without waiting.
    pub fn poll_event(&self) -> Option<Event> {
        self.next_event(false)
    }

    fn next_event(&self, wait: bool) -> Option<Event> {
        let exec_base = sys::exec_base();
        // SAFETY: WA_IDCMP gives the open window a UserPort.
        unsafe {
            let port = (*self.window).UserPort;
            loop {
                let message = exec::GetMsg(exec_base, port).cast::<t::IntuiMessage>();
                if message.is_null() {
                    break;
                }
                let (class, code, x, y) = ((*message).Class, (*message).Code, (*message).MouseX, (*message).MouseY);
                exec::ReplyMsg(exec_base, message.cast());
                if class == t::IDCMP_VANILLAKEY {
                    return Some(Event::Key(code as u8));
                }
                if class == t::IDCMP_MOUSEBUTTONS && code == t::SELECTDOWN as u16 {
                    return Some(Event::MouseDown { x, y });
                }
            }
            let signals = if wait {
                exec::Wait(exec_base, 1u32 << (*port).mp_SigBit | t::SIGBREAKF_CTRL_C)
            } else {
                exec::SetSignal(exec_base, 0, t::SIGBREAKF_CTRL_C)
            };
            (signals & t::SIGBREAKF_CTRL_C != 0).then_some(Event::CloseRequested)
        }
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let (window, screen) = (self.window, self.screen);
        untrack(|resource| matches!(resource, Resource::Window { raw, .. } if *raw == window));
        sys::dos::forget_window(window.cast());
        // SAFETY: opened in `open`, closed once; the screen's last window
        // closes first, and CloseScreen frees the user Copper list.
        unsafe { intuition::CloseWindow(self.intuition, window) };
        untrack(|resource| matches!(resource, Resource::Screen { raw, .. } if *raw == screen));
        unsafe { intuition::CloseScreen(self.intuition, screen) };
    }
}

/// A sprite shown on a hardware sprite by [`Screen::show_sprite`]. Dropping
/// it hides the sprite and gives the hardware sprite back.
pub struct HardwareSprite<'s> {
    screen: &'s Screen,
    raw: *mut t::SimpleSprite,
}

impl HardwareSprite<'_> {
    /// Moves the sprite's top left corner to `(x, y)` on the screen.
    pub fn move_to(&mut self, x: i16, y: i16) {
        // SAFETY: the sprite is ours until drop, on the open screen.
        unsafe { graphics::MoveSprite(self.screen.graphics, self.screen.viewport(), self.raw, x, y) };
    }

    /// The hardware sprite's number, 0 to 7.
    pub fn number(&self) -> u8 {
        // SAFETY: GetSprite filled in the number.
        unsafe { (*self.raw).num as u8 }
    }

    /// The colour register of the sprite's colour 1; colours 2 and 3 follow.
    /// Sprites 0 and 1 share registers 17 to 19, 2 and 3 share 21 to 23, and
    /// so on.
    pub fn first_color(&self) -> u8 {
        17 + (self.number() & 6) * 2
    }
}

impl Drop for HardwareSprite<'_> {
    fn drop(&mut self) {
        let raw = self.raw;
        untrack(|resource| matches!(resource, Resource::Sprite { raw: open, .. } if *open == raw));
        // SAFETY: the sprite is ours and the screen is open; nothing uses the
        // SimpleSprite after FreeSprite.
        unsafe {
            release_sprite(self.screen.graphics, raw);
            drop(Box::from_raw(raw));
        }
    }
}

/// Hides a sprite from `show_sprite` and frees its hardware sprite.
///
/// Zero position words end the sprite before its first line. The display
/// stops reading the data when the screen closes, before the program is
/// unloaded (seen on Kickstart 2.04, 3.0, and 3.2).
///
/// # Safety
///
/// `raw` came from `show_sprite` on a screen that is still open, and is
/// released once.
pub(crate) unsafe fn release_sprite(base: graphics::Base, raw: *mut t::SimpleSprite) {
    // SAFETY: the caller guarantees `raw` and its sprite data are valid.
    unsafe {
        (*raw).posctldata.write_volatile(0);
        (*raw).posctldata.add(1).write_volatile(0);
        graphics::FreeSprite(base, (*raw).num as i16);
    }
}
