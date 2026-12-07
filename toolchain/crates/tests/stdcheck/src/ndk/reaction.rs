//! The ReAction classes: every `X_GetClass` is a safe method and returns the
//! class while the library is open. The classes are files in `SYS:Classes`,
//! absent on a bare boot, where each is reported as skipped.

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

/// Free memory of any kind, in bytes.
pub(super) fn free_memory() -> u32 {
    // SAFETY: AvailMem takes any requirements and only reads the free lists.
    unsafe { amiga_sys::exec::AvailMem(amiga_sys::exec_base(), t::MEMF_ANY) }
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
        ensure!(layout.PAGE_GetClass() != layout.LAYOUT_GetClass());
    }
    Ok(())
}
