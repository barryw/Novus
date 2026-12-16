//! BOOPSI class libraries: the entry points behind [`export_class!`] and
//! `#[amiga_class]`, and the safe class runtime of the attribute.
//!
//! A class made with `#[amiga_class]` keeps its Rust instance data in each
//! object's instance area, after a state word. OM_NEW builds it with
//! [`Class::new`] and applies the initial attributes; OM_DISPOSE drops it.
//! OM_SET, OM_UPDATE and OM_GET apply the declared attributes, the
//! [`Image`] and [`Gadget`] handlers receive typed contexts, and every other
//! method goes to the superclass.
//!
//! A handler holds the instance data mutably. A method that reaches the same
//! object while a handler runs (for example from a superclass the handler
//! called with `forward`) goes to the superclass without the instance data.
//! Redraws a gadget asks for run after its handler returns.
//!
//! Methods run on the caller's task, often `input.device` for gadgets, on its
//! stack. Handlers must not wait, do DOS I/O, or allocate in `render`, `draw`,
//! or the input handlers; keep their stack use small.
//!
//! [`export_class!`]: crate::export_class!

use super::guard::set_broken;
use super::{ClassContext, ClassHooks, broken, catch, super_method};
use amiga_sys::{alib, exec, exec_base, graphics, intuition, types as t};
use core::cell::Cell;
use core::ffi::CStr;
use core::marker::PhantomData;
use core::mem::{MaybeUninit, align_of, size_of};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicPtr, Ordering};

unsafe extern "C" {
    // Hook entry in crates/resident/class-llvm.s; calls rust_class_dispatch,
    // and rust_class_failed after a panic.
    fn class_dispatch_entry() -> u32;
}

/// Callbacks of one class library, in the order
/// `crates/resident/class-macro-glue.s` reads them.
#[doc(hidden)]
#[repr(C)]
pub struct ClassEntry {
    init: unsafe extern "C" fn(*mut ClassContext) -> i32,
    open: unsafe extern "C" fn(*mut ClassContext) -> i32,
    close: unsafe extern "C" fn(*mut ClassContext),
    expunge: unsafe extern "C" fn(*mut ClassContext) -> i32,
    value: unsafe extern "C" fn(*mut ClassContext) -> u32,
    dispatch: unsafe extern "C" fn(*mut t::IClass, t::APTR, t::Msg, *const Undo) -> u32,
    failed: unsafe extern "C" fn(*mut t::IClass, t::APTR, t::Msg, *const Undo) -> u32,
}

impl ClassEntry {
    /// The callbacks of class `H`.
    pub const fn of<H: ClassHooks>() -> Self {
        Self {
            init: init::<H>,
            open: open::<H>,
            close: close::<H>,
            expunge: expunge::<H>,
            value: value::<H>,
            dispatch: dispatch_hook::<H>,
            failed: failed_hook::<H>,
        }
    }
}

/// Opens Intuition and [`ClassHooks::DEPENDENCY`], makes the class, installs
/// the dispatcher, runs [`ClassHooks::initialize`], and adds a public class.
/// Returns 0 to reject the library.
///
/// # Safety
/// `base` must be the cleared class library base shared assembly passes.
#[doc(hidden)]
pub unsafe extern "C" fn init<H: ClassHooks>(base: *mut ClassContext) -> i32 {
    let exec = exec_base();
    // SAFETY: library names are NUL-terminated; every opened base is closed
    // on each failure path or kept in `base` until expunge.
    unsafe {
        let intuition = exec::OpenLibrary(exec, c"intuition.library".as_ptr().cast(), 37);
        if intuition.is_null() {
            return 0;
        }
        let dependency = match H::DEPENDENCY {
            Some(name) => {
                let library = exec::OpenLibrary(exec, name.as_ptr().cast(), 37);
                if library.is_null() {
                    exec::CloseLibrary(exec, intuition);
                    return 0;
                }
                library
            }
            None => null_mut(),
        };
        let close = || {
            if !dependency.is_null() {
                exec::CloseLibrary(exec, dependency);
            }
            exec::CloseLibrary(exec, intuition);
        };
        let class = intuition::MakeClass(
            intuition.cast(),
            H::CLASS_ID.map_or(core::ptr::null(), |name| name.as_ptr().cast()),
            H::SUPERCLASS.as_ptr().cast(),
            core::ptr::null(),
            H::INSTANCE_SIZE,
            0,
        );
        if class.is_null() {
            close();
            return 0;
        }
        (*class).cl_Dispatcher.h_Entry = Some(class_dispatch_entry);
        (*class).cl_UserData = 0;
        (*base).class = class;
        (*base).dependency = dependency;
        (*base).intuition = intuition;
        if catch(|| H::initialize(class)) != Some(true) {
            let user_data = (*class).cl_UserData;
            if intuition::FreeClass(intuition.cast(), class) == 0 {
                // The hook made objects of the class, which use this code:
                // keep it loaded, refusing opens, until expunge frees it.
                set_broken();
                return 1;
            }
            catch(|| H::expunge(user_data));
            close();
            return 0;
        }
        if H::CLASS_ID.is_some() {
            intuition::AddClass(intuition.cast(), class);
        }
    }
    1
}

/// Runs [`ClassHooks::open`]; 0 rejects the `OpenLibrary`, as does a panic,
/// and every open once the class is broken.
///
/// # Safety
/// `base` must be a class library base [`init`] accepted.
#[doc(hidden)]
pub unsafe extern "C" fn open<H: ClassHooks>(base: *mut ClassContext) -> i32 {
    // SAFETY: the caller passes a live base.
    let class = unsafe { (*base).class };
    i32::from(!broken() && catch(|| H::open(class)) == Some(true))
}

/// Runs [`ClassHooks::close`], broken or not.
///
/// # Safety
/// `base` must be a class library base [`init`] accepted.
#[doc(hidden)]
pub unsafe extern "C" fn close<H: ClassHooks>(base: *mut ClassContext) {
    // SAFETY: the caller passes a live base.
    let class = unsafe { (*base).class };
    catch(|| H::close(class));
}

/// Frees the class and closes its libraries; 0 while objects or subclasses
/// still use the class, which keeps the library loaded.
///
/// # Safety
/// `base` must be an unopened class library base [`init`] accepted.
#[doc(hidden)]
pub unsafe extern "C" fn expunge<H: ClassHooks>(base: *mut ClassContext) -> i32 {
    // SAFETY: base holds the class and the libraries init opened.
    unsafe {
        let class = (*base).class;
        let intuition = (*base).intuition as intuition::Base;
        let user_data = (*class).cl_UserData;
        let public = (*class).cl_Flags & t::CLF_INLIST != 0;
        // FreeClass takes a public class off the public list whether or not
        // it frees it (intuition.doc, FreeClass). A class still in use stays
        // loaded, so a public one goes back on the list for new objects.
        if intuition::FreeClass(intuition, class) == 0 {
            if public {
                intuition::AddClass(intuition, class);
            }
            return 0;
        }
        catch(|| H::expunge(user_data));
        if !(*base).dependency.is_null() {
            exec::CloseLibrary(exec_base(), (*base).dependency);
        }
        exec::CloseLibrary(exec_base(), intuition.cast());
    }
    1
}

/// The class pointer, returned at LVO -30.
///
/// # Safety
/// `base` must be a class library base [`init`] accepted.
#[doc(hidden)]
pub unsafe extern "C" fn value<H: ClassHooks>(base: *mut ClassContext) -> u32 {
    // SAFETY: the caller passes a live base.
    unsafe { (*base).class as u32 }
}

/// Dispatcher bridge: [`ClassHooks::dispatch`] with C linkage, which the
/// class hook entry runs as one caught call; [`failed_hook`] ends it after a
/// panic.
///
/// Once the class is broken, `OM_NEW` returns 0, `OM_DISPOSE` still runs so
/// that objects are freed, and every other method goes to the superclass.
///
/// # Safety
/// Arguments must be the live ones Intuition passes the class dispatcher,
/// and `undo` the cleared words of the hook entry.
#[doc(hidden)]
pub unsafe extern "C" fn dispatch_hook<H: ClassHooks>(
    class: *mut t::IClass,
    object: t::APTR,
    message: t::Msg,
    undo: *const Undo,
) -> u32 {
    if broken() {
        // SAFETY: Intuition passes a live message, or null.
        match (!message.is_null()).then(|| unsafe { (*message).MethodID }) {
            Some(t::OM_DISPOSE) => {}
            Some(t::OM_NEW) | None => return 0,
            // SAFETY: the arguments go on unchanged to the superclass.
            Some(_) => return unsafe { super_method(class, object, message) },
        }
    }
    // SAFETY: the arguments go on unchanged; `undo` lives until the method
    // has returned or been failed.
    unsafe { H::dispatch_noting(class, object, message, &*undo) }
}

/// Ends a method that panicked; see [`ClassHooks::dispatch_failed`].
///
/// # Safety
/// As for [`dispatch_hook`], with the `undo` the panicking method noted in.
#[doc(hidden)]
pub unsafe extern "C" fn failed_hook<H: ClassHooks>(
    class: *mut t::IClass,
    object: t::APTR,
    message: t::Msg,
    undo: *const Undo,
) -> u32 {
    // SAFETY: forwarded unchanged.
    unsafe { H::dispatch_failed(class, object, message, &*undo) }
}

/// What a method returns when its handler panics.
pub(super) fn failed(method: u32) -> u32 {
    if matches!(method, t::GM_GOACTIVE | t::GM_HANDLEINPUT) { t::GMR_NOREUSE } else { 0 }
}

/// A value carried in the 32-bit data word of an attribute tag or a method
/// message. Conversions follow C: a narrower integer takes the low bits,
/// `bool` is nonzero, and signed values sign-extend into the word.
pub trait AttrValue: Copy {
    /// The value of a data word.
    fn from_data(data: u32) -> Self;
    /// The data word of the value.
    fn to_data(self) -> u32;
}

macro_rules! integer_values {
    ($($type:ty),*) => {$(
        impl AttrValue for $type {
            fn from_data(data: u32) -> Self { data as $type }
            fn to_data(self) -> u32 { self as u32 }
        }
    )*};
}
integer_values!(u8, i8, u16, i16, u32, i32);

impl AttrValue for bool {
    fn from_data(data: u32) -> Self {
        data != 0
    }
    fn to_data(self) -> u32 {
        u32::from(self)
    }
}

/// The result of a method that returns nothing: zero.
impl AttrValue for () {
    fn from_data(_: u32) {}
    fn to_data(self) -> u32 {
        0
    }
}

/// Instance data of a class made with `#[amiga_class]`.
///
/// Each object gets its own value: [`Self::new`] builds it in OM_NEW and it
/// is dropped in OM_DISPOSE. `Send` because Intuition calls methods from
/// several tasks; `'static` because the value outlives every call.
pub trait Class: Sized + Send + 'static {
    /// Builds the instance data of a new object, after the superclass has
    /// made its part and before the attributes marked `i` apply. `None`
    /// refuses the object.
    fn new() -> Option<Self>;
}

/// Handlers of an image class: a subclass of `imageclass` or another image.
/// Each one defaults to the superclass.
pub trait Image: Class {
    /// `IM_DRAW` and `IM_DRAWFRAME`: draws the image.
    fn draw(&mut self, draw: &mut Draw<'_>) {
        draw.forward();
    }
}

/// Handlers of a gadget class: a subclass of `gadgetclass` or another
/// gadget. Each one defaults to the superclass.
pub trait Gadget: Class {
    /// `GM_RENDER`: draws the gadget.
    fn render(&mut self, draw: &mut Draw<'_>) {
        draw.forward();
    }

    /// `GM_HITTEST`: whether the point [`HitTest::mouse`] hits the gadget.
    fn hit_test(&mut self, hit: &mut HitTest<'_>) -> bool {
        hit.forward()
    }

    /// `GM_GOACTIVE`: the gadget was selected.
    fn go_active(&mut self, input: &mut Input<'_>) -> Active {
        input.forward()
    }

    /// `GM_HANDLEINPUT`: one input event while the gadget is active.
    fn handle_input(&mut self, input: &mut Input<'_>) -> Active {
        input.forward()
    }

    /// `GM_GOINACTIVE`: the gadget stopped being active.
    fn go_inactive(&mut self, inactive: &mut Inactive<'_>) {
        inactive.forward();
    }
}

/// A pen of the screen's `DrawInfo`, by its NDK name without `PEN`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pen {
    /// `DETAILPEN`
    Detail,
    /// `BLOCKPEN`
    Block,
    /// `TEXTPEN`
    Text,
    /// `SHINEPEN`
    Shine,
    /// `SHADOWPEN`
    Shadow,
    /// `FILLPEN`
    Fill,
    /// `FILLTEXTPEN`
    FillText,
    /// `BACKGROUNDPEN`
    Background,
    /// `HIGHLIGHTTEXTPEN`
    HighlightText,
}

/// Pens Intuition uses without a `DrawInfo`, the AmigaOS 2.0 defaults.
const DEFAULT_PENS: [u8; 9] = [0, 1, 1, 2, 1, 3, 1, 0, 2];

/// The arguments of the method being dispatched.
#[derive(Clone, Copy)]
struct Raw {
    class: *mut t::IClass,
    object: *mut t::Object,
    message: t::Msg,
}

impl Raw {
    fn id(self) -> u32 {
        // SAFETY: the dispatcher checked that message is not null.
        unsafe { (*self.message).MethodID }
    }

    fn forward(self) -> u32 {
        // SAFETY: live dispatcher arguments; the superclass accepts every method.
        unsafe { alib::DoSuperMethodA(self.class, self.object, self.message) }
    }
}

/// A method being dispatched to a class made with `#[amiga_class]`.
#[doc(hidden)]
pub struct Call<'a> {
    raw: Raw,
    redraw: *mut t::GadgetInfo,
    _call: PhantomData<&'a mut ()>,
}

/// Where and how to draw: an image for `IM_DRAW`, a gadget for `GM_RENDER`.
///
/// Coordinates are relative to the top left of the box being drawn, and
/// every operation is clipped to the box, the area the caller asked for.
pub struct Draw<'a> {
    raw: Raw,
    graphics: graphics::Base,
    rastport: *mut t::RastPort,
    pens: *const t::DrawInfo,
    left: i16,
    top: i16,
    width: i16,
    height: i16,
    selected: bool,
    disabled: bool,
    result: u32,
    _drawing: PhantomData<&'a mut t::RastPort>,
}

impl Draw<'_> {
    /// Width of the box in pixels.
    pub fn width(&self) -> i16 {
        self.width
    }

    /// Height of the box in pixels.
    pub fn height(&self) -> i16 {
        self.height
    }

    /// Whether to draw the selected look.
    pub fn selected(&self) -> bool {
        self.selected
    }

    /// Whether to draw the disabled look.
    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// The screen's pen for `pen`, or the AmigaOS 2.0 default without one.
    pub fn pen(&self, pen: Pen) -> u8 {
        let index = pen as usize;
        // SAFETY: a non-null DrawInfo from Intuition holds dri_NumPens pens.
        unsafe {
            if !self.pens.is_null() && index < (*self.pens).dri_NumPens as usize {
                return *(*self.pens).dri_Pens.add(index) as u8;
            }
        }
        DEFAULT_PENS[index]
    }

    /// Fills the rectangle at `(x, y)` with `pen`.
    pub fn fill(&mut self, pen: u8, x: i16, y: i16, width: i16, height: i16) {
        let x0 = i32::from(x).max(0);
        let y0 = i32::from(y).max(0);
        let x1 = (i32::from(x) + i32::from(width)).min(i32::from(self.width)) - 1;
        let y1 = (i32::from(y) + i32::from(height)).min(i32::from(self.height)) - 1;
        if x0 > x1 || y0 > y1 {
            return;
        }
        let (left, top) = (i32::from(self.left), i32::from(self.top));
        // SAFETY: the rectangle lies in the box, which the caller's RastPort covers.
        unsafe {
            graphics::SetAPen(self.graphics, self.rastport, pen);
            graphics::RectFill(
                self.graphics,
                self.rastport,
                (left + x0) as i16,
                (top + y0) as i16,
                (left + x1) as i16,
                (top + y1) as i16,
            );
        }
    }

    /// Draws the one-pixel outline of the rectangle at `(x, y)` with `pen`.
    pub fn frame(&mut self, pen: u8, x: i16, y: i16, width: i16, height: i16) {
        if width <= 0 || height <= 0 {
            return;
        }
        let right = (i32::from(x) + i32::from(width) - 1) as i16;
        let bottom = (i32::from(y) + i32::from(height) - 1) as i16;
        self.fill(pen, x, y, width, 1);
        self.fill(pen, x, bottom, width, 1);
        self.fill(pen, x, y, 1, height);
        self.fill(pen, right, y, 1, height);
    }

    /// Sets the pixel at `(x, y)` to `pen`.
    pub fn pixel(&mut self, pen: u8, x: i16, y: i16) {
        self.fill(pen, x, y, 1, 1);
    }

    /// Lets the superclass draw, as the default handler does; returns its result.
    pub fn forward(&mut self) -> u32 {
        self.result = self.raw.forward();
        self.result
    }
}

/// Graphics and Intuition, opened while a `#[amiga_class]` class exists.
static GRAPHICS: AtomicPtr<t::Library> = AtomicPtr::new(null_mut());
static INTUITION: AtomicPtr<t::Library> = AtomicPtr::new(null_mut());

impl<'a> Draw<'a> {
    /// The context of an `IM_DRAW` or `IM_DRAWFRAME` message.
    fn image(raw: Raw) -> Option<Self> {
        // SAFETY: the method ID says the message is an impDraw and the object
        // a struct Image, imageclass's instance data at the object pointer.
        unsafe {
            let message = &*(raw.message as *const t::impDraw);
            let image = &*(raw.object as *const t::Image);
            let (width, height) = if message.MethodID == t::IM_DRAWFRAME {
                (message.imp_Dimensions.Width, message.imp_Dimensions.Height)
            } else {
                (image.Width, image.Height)
            };
            let state = message.imp_State;
            Self::new(
                raw,
                message.imp_RPort,
                message.imp_DrInfo,
                message.imp_Offset.X.saturating_add(image.LeftEdge),
                message.imp_Offset.Y.saturating_add(image.TopEdge),
                width,
                height,
                matches!(state, t::IDS_SELECTED | t::IDS_INACTIVESELECTED | t::IDS_SELECTEDDISABLED),
                matches!(state, t::IDS_DISABLED | t::IDS_INACTIVEDISABLED | t::IDS_SELECTEDDISABLED),
            )
        }
    }

    /// The context of a `GM_RENDER` message.
    fn gadget(raw: Raw) -> Option<Self> {
        // SAFETY: the method ID says the message is a gpRender.
        let message = unsafe { &*(raw.message as *const t::gpRender) };
        let (left, top, width, height) = gadget_box(raw.object, message.gpr_GInfo);
        let info = message.gpr_GInfo;
        // SAFETY: a non-null GadgetInfo from Intuition is valid for the call.
        let pens = if info.is_null() { null_mut() } else { unsafe { (*info).gi_DrInfo } };
        let flags = gadget_flags(raw.object);
        Self::new(
            raw,
            message.gpr_RPort,
            pens,
            left,
            top,
            width,
            height,
            flags & t::GFLG_SELECTED as u16 != 0,
            flags & t::GFLG_DISABLED as u16 != 0,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn new(
        raw: Raw,
        rastport: *mut t::RastPort,
        pens: *mut t::DrawInfo,
        left: i16,
        top: i16,
        width: i16,
        height: i16,
        selected: bool,
        disabled: bool,
    ) -> Option<Self> {
        let graphics = GRAPHICS.load(Ordering::Relaxed);
        if rastport.is_null() || graphics.is_null() {
            return None;
        }
        Some(Self {
            raw,
            graphics: graphics.cast(),
            rastport,
            pens,
            left,
            top,
            width: width.max(0),
            height: height.max(0),
            selected,
            disabled,
            result: 0,
            _drawing: PhantomData,
        })
    }
}

/// The box of a gadget: position in its RastPort and size, after the
/// `GFLG_REL...` flags relative to the domain in `info`.
fn gadget_box(object: *mut t::Object, info: *mut t::GadgetInfo) -> (i16, i16, i16, i16) {
    // SAFETY: a gadget object is a struct Gadget; a non-null GadgetInfo from
    // Intuition is valid for the call.
    unsafe {
        let gadget = &*(object as *const t::Gadget);
        let (mut left, mut top, mut width, mut height) =
            (gadget.LeftEdge, gadget.TopEdge, gadget.Width, gadget.Height);
        if !info.is_null() {
            let domain = &(*info).gi_Domain;
            let flags = u32::from(gadget.Flags);
            if flags & t::GFLG_RELRIGHT != 0 {
                left = left.saturating_add(domain.Width - 1);
            }
            if flags & t::GFLG_RELBOTTOM != 0 {
                top = top.saturating_add(domain.Height - 1);
            }
            if flags & t::GFLG_RELWIDTH != 0 {
                width = width.saturating_add(domain.Width);
            }
            if flags & t::GFLG_RELHEIGHT != 0 {
                height = height.saturating_add(domain.Height);
            }
        }
        (left, top, width.max(0), height.max(0))
    }
}

fn gadget_flags(object: *mut t::Object) -> u16 {
    // SAFETY: a gadget object is a struct Gadget.
    unsafe { (*(object as *const t::Gadget)).Flags }
}

/// A `GM_HITTEST` message.
pub struct HitTest<'a> {
    raw: Raw,
    mouse: (i16, i16),
    size: (i16, i16),
    _call: PhantomData<&'a ()>,
}

impl HitTest<'_> {
    /// The point to test, relative to the top left of the gadget's box.
    pub fn mouse(&self) -> (i16, i16) {
        self.mouse
    }

    /// Width and height of the gadget's box.
    pub fn size(&self) -> (i16, i16) {
        self.size
    }

    /// The superclass's answer, as the default handler gives it.
    pub fn forward(&mut self) -> bool {
        self.raw.forward() & t::GMR_GADGETHIT != 0
    }
}

/// An input event from `ie_Class`, `ie_Code`, and `ie_Qualifier` of the NDK
/// `InputEvent`; compare with `IECLASS_...`, `SELECTUP`, and other constants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    /// `ie_Class`, such as `IECLASS_RAWMOUSE`.
    pub class: u8,
    /// `ie_Code`, such as `SELECTDOWN` or a raw key code.
    pub code: u16,
    /// `ie_Qualifier`.
    pub qualifier: u16,
}

/// A `GM_GOACTIVE` or `GM_HANDLEINPUT` message.
pub struct Input<'a> {
    raw: Raw,
    event: Option<Event>,
    mouse: (i16, i16),
    size: (i16, i16),
    redraw: bool,
    _call: PhantomData<&'a ()>,
}

impl Input<'_> {
    /// The event, if any; `GM_GOACTIVE` from `ActivateGadget` has none.
    pub fn event(&self) -> Option<Event> {
        self.event
    }

    /// The pointer position, relative to the top left of the gadget's box.
    pub fn mouse(&self) -> (i16, i16) {
        self.mouse
    }

    /// Width and height of the gadget's box.
    pub fn size(&self) -> (i16, i16) {
        self.size
    }

    /// Redraws the gadget with its `render` handler after this handler returns.
    pub fn redraw(&mut self) {
        self.redraw = true;
    }

    /// The superclass's handling, as the default handler gives it.
    pub fn forward(&mut self) -> Active {
        let message = self.raw.message as *const t::gpInput;
        let code = self.raw.forward();
        // SAFETY: the method ID says the message is a gpInput.
        let termination = unsafe { (*message).gpi_Termination };
        Active::from_code(code, termination)
    }
}

/// A `GM_GOINACTIVE` message.
pub struct Inactive<'a> {
    raw: Raw,
    aborted: bool,
    redraw: bool,
    _call: PhantomData<&'a ()>,
}

impl Inactive<'_> {
    /// Whether Intuition aborted the gadget, not the gadget itself.
    pub fn aborted(&self) -> bool {
        self.aborted
    }

    /// Redraws the gadget with its `render` handler after this handler returns.
    pub fn redraw(&mut self) {
        self.redraw = true;
    }

    /// Lets the superclass handle the message.
    pub fn forward(&mut self) {
        self.raw.forward();
    }
}

/// What an active gadget does next: the `GMR_...` codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Active {
    /// `GMR_MEACTIVE`: stays active.
    Continue,
    /// `GMR_NOREUSE`: goes inactive.
    Done,
    /// `GMR_REUSE`: goes inactive; Intuition reuses the event.
    Reuse,
    /// `GMR_NOREUSE | GMR_VERIFY`: goes inactive and sends `IDCMP_GADGETUP`
    /// with this code.
    Verify(i32),
    /// `GMR_NOREUSE | GMR_NEXTACTIVE`: activates the next gadget.
    Next,
    /// `GMR_NOREUSE | GMR_PREVACTIVE`: activates the previous gadget.
    Previous,
}

impl Active {
    fn from_code(code: u32, termination: *mut i32) -> Self {
        if code & t::GMR_VERIFY != 0 {
            // SAFETY: Intuition supplies the termination word with the message.
            Active::Verify(if termination.is_null() { 0 } else { unsafe { *termination } })
        } else if code & t::GMR_NEXTACTIVE != 0 {
            Active::Next
        } else if code & t::GMR_PREVACTIVE != 0 {
            Active::Previous
        } else if code & t::GMR_REUSE != 0 {
            Active::Reuse
        } else if code & t::GMR_NOREUSE != 0 {
            Active::Done
        } else {
            Active::Continue
        }
    }

    fn code(self, termination: *mut i32) -> u32 {
        match self {
            Active::Continue => t::GMR_MEACTIVE,
            Active::Done => t::GMR_NOREUSE,
            Active::Reuse => t::GMR_REUSE,
            Active::Verify(code) => {
                if !termination.is_null() {
                    // SAFETY: Intuition supplies the termination word with the message.
                    unsafe { *termination = code };
                }
                t::GMR_NOREUSE | t::GMR_VERIFY
            }
            Active::Next => t::GMR_NOREUSE | t::GMR_NEXTACTIVE,
            Active::Previous => t::GMR_NOREUSE | t::GMR_PREVACTIVE,
        }
    }
}

/// The data words of a custom method's message, after its method ID.
pub struct Fields<'a> {
    message: t::Msg,
    next: usize,
    _message: PhantomData<&'a ()>,
}

impl Fields<'_> {
    /// The next data word, converted.
    ///
    /// The caller of the method sends the message the class documents for
    /// its method ID; a [`Message`] reads only the fields of that layout.
    pub fn next<T: AttrValue>(&mut self) -> T {
        self.next += 1;
        // SAFETY: per the method's message layout, the word exists.
        let word = unsafe { (self.message as *const u32).add(self.next).read_unaligned() };
        T::from_data(word)
    }
}

/// The message of a custom method: data words after the method ID, one per
/// field in order, as `DoMethod` pushes them. `#[message]` implements it.
pub trait Message: Sized {
    /// Reads the fields.
    fn read(fields: &mut Fields<'_>) -> Self;
}

/// Applicability bits of attributes: `i`, `s`, and `u`.
#[doc(hidden)]
pub const INIT: u8 = 1;
#[doc(hidden)]
pub const SET: u8 = 2;
#[doc(hidden)]
pub const UPDATE: u8 = 4;

/// What `#[amiga_class]` generates for a class; not written by hand.
#[doc(hidden)]
pub trait Definition: Class {
    const SUPERCLASS: &'static CStr;
    const CLASS_ID: Option<&'static CStr>;
    const DEPENDENCY: Option<&'static CStr>;
    /// Whether attribute changes redraw the object as a gadget.
    const GADGET: bool;
    /// Applies an attribute tag `when` (`INIT`, `SET`, or `UPDATE`) allows it.
    fn apply(&mut self, when: u8, tag: u32, data: u32) -> bool;
    /// The value of a gettable attribute.
    fn get(&self, tag: u32) -> Option<u32>;
    /// Runs a custom method.
    fn method(&mut self, id: u32, fields: &mut Fields<'_>) -> Option<u32>;
    /// Runs an image or gadget handler.
    fn standard(&mut self, call: &mut Call<'_>) -> Option<u32>;
}

/// Methods the runtime dispatches itself, which custom methods cannot reuse.
const STANDARD_METHODS: [u32; 12] = [
    t::OM_NEW,
    t::OM_DISPOSE,
    t::OM_SET,
    t::OM_GET,
    t::OM_UPDATE,
    t::IM_DRAW,
    t::IM_DRAWFRAME,
    t::GM_HITTEST,
    t::GM_RENDER,
    t::GM_GOACTIVE,
    t::GM_HANDLEINPUT,
    t::GM_GOINACTIVE,
];

/// Compile-time checks of a class definition: instance size, attribute
/// tags, and custom method IDs.
#[doc(hidden)]
pub const fn check<T>(tags: &[u32], methods: &[u32]) {
    assert!(
        Slot::<T>::RESERVED <= u16::MAX as usize,
        "instance data is too large: MakeClass takes at most 65535 bytes"
    );
    let mut i = 0;
    while i < tags.len() {
        assert!(tags[i] & t::TAG_USER != 0, "attribute tag must have TAG_USER set");
        let mut j = i + 1;
        while j < tags.len() {
            assert!(tags[i] != tags[j], "duplicate attribute tag");
            j += 1;
        }
        i += 1;
    }
    i = 0;
    while i < methods.len() {
        let mut j = 0;
        while j < STANDARD_METHODS.len() {
            assert!(methods[i] != STANDARD_METHODS[j], "method ID is a standard BOOPSI method");
            j += 1;
        }
        j = i + 1;
        while j < methods.len() {
            assert!(methods[i] != methods[j], "duplicate method ID");
            j += 1;
        }
        i += 1;
    }
}

/// [`ClassHooks`] of a class made with `#[amiga_class]`.
#[doc(hidden)]
pub struct Boopsi<T>(PhantomData<T>);

impl<T: Definition> ClassHooks for Boopsi<T> {
    const SUPERCLASS: &'static CStr = T::SUPERCLASS;
    const CLASS_ID: Option<&'static CStr> = T::CLASS_ID;
    const DEPENDENCY: Option<&'static CStr> = T::DEPENDENCY;
    const INSTANCE_SIZE: u16 = Slot::<T>::RESERVED as u16;

    fn initialize(_class: *mut t::IClass) -> bool {
        let exec = exec_base();
        // SAFETY: names are NUL-terminated; expunge closes what opened.
        unsafe {
            GRAPHICS.store(exec::OpenLibrary(exec, c"graphics.library".as_ptr().cast(), 37), Ordering::Relaxed);
            INTUITION.store(exec::OpenLibrary(exec, c"intuition.library".as_ptr().cast(), 37), Ordering::Relaxed);
        }
        !GRAPHICS.load(Ordering::Relaxed).is_null() && !INTUITION.load(Ordering::Relaxed).is_null()
    }

    fn expunge(_user_data: u32) {
        close_libraries(&[&GRAPHICS, &INTUITION]);
    }

    unsafe fn dispatch(class: *mut t::IClass, object: t::APTR, message: t::Msg) -> u32 {
        // SAFETY: forwarded unchanged.
        unsafe { methods::<T>(class, object, message, &Undo::new()) }
    }

    unsafe fn dispatch_noting(class: *mut t::IClass, object: t::APTR, message: t::Msg, undo: &Undo) -> u32 {
        // SAFETY: forwarded unchanged.
        unsafe { methods::<T>(class, object, message, undo) }
    }

    unsafe fn dispatch_failed(class: *mut t::IClass, object: t::APTR, message: t::Msg, undo: &Undo) -> u32 {
        if message.is_null() || object.is_null() {
            return 0;
        }
        // SAFETY: the live arguments of the method that panicked.
        unsafe { undo.recover::<T>(Raw { class, object: object.cast(), message }) }
    }
}

/// The methods of a `#[amiga_class]` class; `undo` follows what they hold.
///
/// # Safety
/// Arguments must be the live ones Intuition passes the class dispatcher.
unsafe fn methods<T: Definition>(class: *mut t::IClass, object: t::APTR, message: t::Msg, undo: &Undo) -> u32 {
    if message.is_null() || object.is_null() {
        return 0;
    }
    let raw = Raw { class, object: object.cast(), message };
    match raw.id() {
        t::OM_NEW => unsafe { new::<T>(raw, undo) },
        t::OM_DISPOSE => unsafe { dispose::<T>(raw, undo) },
        t::OM_SET => unsafe { set::<T>(raw, SET, undo) },
        t::OM_UPDATE => unsafe { set::<T>(raw, UPDATE, undo) },
        id => {
            let Some(mut held) = (unsafe { Slot::<T>::acquire(raw, undo) }) else {
                return raw.forward();
            };
            let mut call = Call { raw, redraw: null_mut(), _call: PhantomData };
            let value = held.value();
            let result = if id == t::OM_GET {
                // SAFETY: the method ID says the message is an opGet.
                let message = unsafe { &*(raw.message as *const t::opGet) };
                // `opGet` can be packed to two-byte alignment; capture the pointer by value.
                let storage = message.opg_Storage;
                value.get(message.opg_AttrID).map(|data| {
                    if !storage.is_null() {
                        // SAFETY: the caller supplies storage for the value.
                        unsafe { *storage = data };
                    }
                    1
                })
            } else {
                let mut fields = Fields { message, next: 0, _message: PhantomData };
                value.standard(&mut call).or_else(|| value.method(id, &mut fields))
            };
            held.release(undo);
            let result = result.unwrap_or_else(|| raw.forward());
            if !call.redraw.is_null() {
                unsafe { redraw(raw.object, call.redraw) };
            }
            result
        }
    }
}

/// What a method holds while it runs, for [`Undo::recover`] to end it after
/// a panic: the three words the class hook entry in `class-llvm.s` clears on
/// its stack for each method. Only `#[amiga_class]` classes note in it.
#[doc(hidden)]
#[repr(C)]
pub struct Undo {
    /// Instance data (a `Slot`) the method holds.
    held: Cell<*mut u8>,
    /// OM_NEW: the object the superclass made, until the method accepts it.
    made: Cell<*mut t::Object>,
    /// OM_SET and OM_UPDATE: what the superclass returned.
    result: Cell<u32>,
}

const _: () = assert!(size_of::<Undo>() == 12);

impl Undo {
    fn new() -> Self {
        Self { held: Cell::new(null_mut()), made: Cell::new(null_mut()), result: Cell::new(0) }
    }

    fn hold<T>(&self, slot: *mut Slot<T>) {
        self.held.set(slot.cast());
    }

    fn held<T>(&self) -> *mut Slot<T> {
        self.held.get().cast()
    }

    /// Ends the method of `raw`, which panicked, and returns its failure
    /// value. OM_NEW drops the instance data it built and disposes of the
    /// object, so unbuilt instance data is never dropped. OM_DISPOSE, whose
    /// drop panicked, leaves the rest undropped and frees the object all the
    /// same. Instance data other methods held is abandoned: only OM_DISPOSE
    /// takes it again, since the panic may have left it half changed.
    ///
    /// # Safety
    /// `raw` must hold the live arguments of the method that panicked, and
    /// `self` what it noted.
    unsafe fn recover<T>(&self, raw: Raw) -> u32 {
        let held = self.held::<T>();
        match raw.id() {
            t::OM_NEW => {
                let made = self.made.get();
                if made.is_null() {
                    return 0;
                }
                if !held.is_null() {
                    // SAFETY: built, and no method has seen the object yet.
                    catch(|| unsafe { (*held).value.assume_init_drop() });
                }
                let mut dispose = [t::OM_DISPOSE];
                // SAFETY: the superclass made the object and frees it.
                unsafe { alib::DoSuperMethodA(raw.class, made, dispose.as_mut_ptr().cast()) };
                0
            }
            t::OM_DISPOSE if !held.is_null() => {
                // SAFETY: claimed by this method, so live.
                unsafe { (*held).state = 0 };
                raw.forward()
            }
            id => {
                if !held.is_null() {
                    // SAFETY: held by this method, so live.
                    unsafe { (*held).state = ABANDONED };
                }
                if id == t::OM_SET || id == t::OM_UPDATE { self.result.get() } else { failed(id) }
            }
        }
    }
}

/// Closes and clears libraries a class opened in `initialize`. Load and
/// store only: no method runs while the class library is expunged.
pub(super) fn close_libraries(libraries: &[&AtomicPtr<t::Library>]) {
    for library in libraries {
        let base = library.load(Ordering::Relaxed);
        library.store(null_mut(), Ordering::Relaxed);
        if !base.is_null() {
            // SAFETY: initialize opened this base.
            unsafe { exec::CloseLibrary(exec_base(), base) };
        }
    }
}

/// Runs the image handler of `this` for `call`, if the method is one.
#[doc(hidden)]
pub fn image<T: Image>(this: &mut T, call: &mut Call<'_>) -> Option<u32> {
    let id = call.raw.id();
    if id != t::IM_DRAW && id != t::IM_DRAWFRAME {
        return None;
    }
    let mut draw = Draw::image(call.raw)?;
    this.draw(&mut draw);
    Some(draw.result)
}

/// Runs the gadget handler of `this` for `call`, if the method is one.
#[doc(hidden)]
pub fn gadget<T: Gadget>(this: &mut T, call: &mut Call<'_>) -> Option<u32> {
    let raw = call.raw;
    match raw.id() {
        t::GM_RENDER => {
            let mut draw = Draw::gadget(raw)?;
            this.render(&mut draw);
            Some(draw.result)
        }
        t::GM_HITTEST => {
            // SAFETY: the method ID says the message is a gpHitTest.
            let message = unsafe { &*(raw.message as *const t::gpHitTest) };
            let (_, _, width, height) = gadget_box(raw.object, message.gpht_GInfo);
            let mut hit = HitTest {
                raw,
                mouse: (message.gpht_Mouse.X, message.gpht_Mouse.Y),
                size: (width, height),
                _call: PhantomData,
            };
            Some(if this.hit_test(&mut hit) { t::GMR_GADGETHIT } else { 0 })
        }
        id @ (t::GM_GOACTIVE | t::GM_HANDLEINPUT) => {
            // SAFETY: the method ID says the message is a gpInput; a non-null
            // event is valid for the call.
            let message = unsafe { &*(raw.message as *const t::gpInput) };
            let event = unsafe { message.gpi_IEvent.as_ref() }.map(|event| Event {
                class: event.ie_Class,
                code: event.ie_Code,
                qualifier: event.ie_Qualifier,
            });
            let (_, _, width, height) = gadget_box(raw.object, message.gpi_GInfo);
            let mut input = Input {
                raw,
                event,
                mouse: (message.gpi_Mouse.X, message.gpi_Mouse.Y),
                size: (width, height),
                redraw: false,
                _call: PhantomData,
            };
            let active = if id == t::GM_GOACTIVE {
                this.go_active(&mut input)
            } else {
                this.handle_input(&mut input)
            };
            if input.redraw {
                call.redraw = message.gpi_GInfo;
            }
            Some(active.code(message.gpi_Termination))
        }
        t::GM_GOINACTIVE => {
            // SAFETY: the method ID says the message is a gpGoInactive.
            let message = unsafe { &*(raw.message as *const t::gpGoInactive) };
            let mut inactive = Inactive { raw, aborted: message.gpgi_Abort != 0, redraw: false, _call: PhantomData };
            this.go_inactive(&mut inactive);
            if inactive.redraw {
                call.redraw = message.gpgi_GInfo;
            }
            Some(0)
        }
        _ => None,
    }
}

/// Redraws a gadget through its own class, outside any handler.
///
/// # Safety
/// `object` must be a live gadget and `info` the GadgetInfo of the call.
unsafe fn redraw(object: *mut t::Object, info: *mut t::GadgetInfo) {
    let intuition = INTUITION.load(Ordering::Relaxed);
    if intuition.is_null() {
        return;
    }
    // SAFETY: per the caller; the RastPort is released after the render.
    unsafe {
        let rastport = intuition::ObtainGIRPort(intuition.cast(), info);
        if rastport.is_null() {
            return;
        }
        let mut message = t::gpRender {
            MethodID: t::GM_RENDER,
            gpr_GInfo: info,
            gpr_RPort: rastport,
            gpr_Redraw: t::GREDRAW_REDRAW as i32,
        };
        alib::DoMethodA(object, (&mut message as *mut t::gpRender).cast());
        intuition::ReleaseGIRPort(intuition.cast(), rastport);
    }
}

/// OM_NEW: the superclass makes the object, then the instance data is built
/// and the initial attributes apply. A refusal disposes of the object
/// through the superclass, as [`Undo::recover`] does after a panic.
unsafe fn new<T: Definition>(raw: Raw, undo: &Undo) -> u32 {
    let created = raw.forward() as *mut t::Object;
    if created.is_null() {
        return 0;
    }
    undo.made.set(created);
    let made = Raw { object: created, ..raw };
    let slot = unsafe { Slot::<T>::at(made) };
    let Some(value) = T::new() else {
        undo.made.set(null_mut());
        let mut dispose = [t::OM_DISPOSE];
        // SAFETY: the superclass made the object and frees it.
        unsafe { alib::DoSuperMethodA(raw.class, created, dispose.as_mut_ptr().cast()) };
        return 0;
    };
    // SAFETY: the instance area belongs to this class and is not built yet;
    // the message of OM_NEW is an opSet.
    unsafe {
        slot.write(Slot { state: BUSY, value: MaybeUninit::new(value) });
        undo.hold(slot);
        let message = &*(raw.message as *const t::opSet);
        let value = (*slot).value.assume_init_mut();
        each_tag(message.ops_AttrList, |tag, data| {
            value.apply(INIT, tag, data);
        });
        // READY lets methods use it.
        (*slot).state = READY;
    }
    undo.made.set(null_mut());
    created as u32
}

/// OM_DISPOSE: drops the instance data, then the superclass frees the object.
///
/// Instance data whose handler panicked is dropped here too. Instance data a
/// handler still holds, on another task or further up this one, cannot be
/// dropped under it and is left: disposing of an object in use is the
/// caller's error, and the superclass frees the object regardless.
unsafe fn dispose<T: Definition>(raw: Raw, undo: &Undo) -> u32 {
    if let Some(held) = unsafe { Slot::<T>::claim(raw, undo) } {
        // SAFETY: claimed instance data is built and nothing else holds it.
        unsafe {
            (*held.0).value.assume_init_drop();
            (*held.0).state = 0;
        }
        undo.hold::<T>(null_mut());
    }
    raw.forward()
}

/// OM_SET and OM_UPDATE: the superclass applies its attributes, then the
/// class applies its own; a gadget with a GadgetInfo redraws on a change.
unsafe fn set<T: Definition>(raw: Raw, when: u8, undo: &Undo) -> u32 {
    let result = raw.forward();
    undo.result.set(result);
    // SAFETY: opSet and opUpdate start with the same fields.
    let message = unsafe { &*(raw.message as *const t::opSet) };
    let Some(mut held) = (unsafe { Slot::<T>::acquire(raw, undo) }) else {
        return result;
    };
    let value = held.value();
    let mut changed = false;
    // SAFETY: Intuition passes a valid tag list or null.
    unsafe { each_tag(message.ops_AttrList, |tag, data| changed |= value.apply(when, tag, data)) };
    held.release(undo);
    if changed && T::GADGET && !message.ops_GInfo.is_null() {
        unsafe { redraw(raw.object, message.ops_GInfo) };
    }
    result | u32::from(changed)
}

/// Calls `apply` for each tag of a tag list, following `TAG_MORE`.
///
/// # Safety
/// `item` must be null or a valid tag list.
unsafe fn each_tag(mut item: *const t::TagItem, mut apply: impl FnMut(u32, u32)) {
    while !item.is_null() {
        // SAFETY: per the caller, the list continues until TAG_DONE.
        let (tag, data) = unsafe { ((*item).ti_Tag, (*item).ti_Data) };
        item = match tag {
            t::TAG_DONE => return,
            t::TAG_MORE => data as *const t::TagItem,
            t::TAG_SKIP => item.wrapping_add(1 + data as usize),
            t::TAG_IGNORE => item.wrapping_add(1),
            _ => {
                apply(tag, data);
                item.wrapping_add(1)
            }
        };
    }
}

/// Instance data marked [`READY`] when built and idle, [`BUSY`] while a
/// handler holds it, [`ABANDONED`] after a handler panicked on it. Other
/// values mean not built.
#[repr(C)]
struct Slot<T> {
    state: u32,
    value: MaybeUninit<T>,
}

const READY: u32 = 0x4E56_5231;
const BUSY: u32 = 0x4E56_5242;
/// Built, but a handler panicked part way through changing it: only
/// OM_DISPOSE touches it again, to drop it.
const ABANDONED: u32 = 0x4E56_5258;

impl<T> Slot<T> {
    /// Bytes reserved in each object: the slot plus room to align it, since
    /// the superclasses' instance sizes decide where the area starts.
    const RESERVED: usize = size_of::<Self>() + align_of::<Self>() - 1;

    /// The aligned slot in this class's instance area of an object.
    unsafe fn at(raw: Raw) -> *mut Self {
        // SAFETY: cl_InstOffset is the offset of this class's instance area,
        // which holds RESERVED bytes.
        let area = unsafe { raw.object.cast::<u8>().add(usize::from((*raw.class).cl_InstOffset)) };
        let align = align_of::<Self>();
        area.wrapping_add((align - area.addr() % align) % align).cast()
    }

    /// Takes the built, idle instance data of the object, noted in `undo`.
    unsafe fn acquire(raw: Raw, undo: &Undo) -> Option<Held<T>> {
        unsafe { Self::take(raw, false, undo) }
    }

    /// Takes the built instance data of the object to drop it: idle, or left
    /// by a handler that panicked.
    unsafe fn claim(raw: Raw, undo: &Undo) -> Option<Held<T>> {
        unsafe { Self::take(raw, true, undo) }
    }

    unsafe fn take(raw: Raw, abandoned: bool, undo: &Undo) -> Option<Held<T>> {
        let slot = unsafe { Self::at(raw) };
        let exec = exec_base();
        // SAFETY: Forbid makes the test and the mark one step for every task.
        let taken = unsafe {
            exec::Forbid(exec);
            let state = (*slot).state;
            let free = state == READY || (abandoned && state == ABANDONED);
            if free {
                (*slot).state = BUSY;
            }
            exec::Permit(exec);
            free
        };
        if !taken {
            return None;
        }
        undo.hold(slot);
        Some(Held(slot))
    }
}

/// Instance data held by one handler.
struct Held<T>(*mut Slot<T>);

impl<T> Held<T> {
    fn value(&mut self) -> &mut T {
        // SAFETY: held instance data is built, and BUSY keeps other callers out.
        unsafe { (*self.0).value.assume_init_mut() }
    }

    fn release(self, undo: &Undo) {
        // SAFETY: the slot is held, so it is live.
        unsafe { (*self.0).state = READY };
        undo.hold::<T>(null_mut());
    }
}
