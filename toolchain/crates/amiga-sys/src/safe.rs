//! The hand-written types the generated library handles are built from.

use crate::types::{BPTR, BSTR, TAG_DONE, TAG_MORE, Tag, TagItem};
use core::ffi::CStr;
use core::marker::PhantomData;
use core::ptr::NonNull;

/// A pointer the system only reads through: a raw pointer, a `NonNull`, a
/// reference, or `None` for NULL.
pub trait IntoPtr<T> {
    /// The pointer passed to the system.
    fn into_ptr(self) -> *const T;
}

/// A pointer the system may write through: a raw `*mut` pointer, a `NonNull`,
/// a `&mut` reference, or `None` for NULL. A shared reference is not accepted.
pub trait IntoMutPtr<T> {
    /// The pointer passed to the system.
    fn into_mut_ptr(self) -> *mut T;
}

impl<T> IntoPtr<T> for *const T {
    fn into_ptr(self) -> *const T { self }
}
impl<T> IntoPtr<T> for *mut T {
    fn into_ptr(self) -> *const T { self }
}
impl<T> IntoPtr<T> for NonNull<T> {
    fn into_ptr(self) -> *const T { self.as_ptr() }
}
impl<T> IntoPtr<T> for Option<NonNull<T>> {
    fn into_ptr(self) -> *const T { self.map_or(core::ptr::null(), |pointer| pointer.as_ptr()) }
}
impl<T> IntoPtr<T> for &T {
    fn into_ptr(self) -> *const T { self }
}
impl<T> IntoPtr<T> for &mut T {
    fn into_ptr(self) -> *const T { self }
}

impl<T> IntoMutPtr<T> for *mut T {
    fn into_mut_ptr(self) -> *mut T { self }
}
impl<T> IntoMutPtr<T> for NonNull<T> {
    fn into_mut_ptr(self) -> *mut T { self.as_ptr() }
}
impl<T> IntoMutPtr<T> for Option<NonNull<T>> {
    fn into_mut_ptr(self) -> *mut T { self.map_or(core::ptr::null_mut(), |pointer| pointer.as_ptr()) }
}
impl<T> IntoMutPtr<T> for &mut T {
    fn into_mut_ptr(self) -> *mut T { self }
}

impl BPTR {
    /// The zero BPTR.
    pub const NULL: Self = Self(0);

    /// True for the zero BPTR.
    pub const fn is_null(self) -> bool { self.0 == 0 }

    /// The address this BPTR names (the NDK's `BADDR`): four times its value.
    pub const fn to_ptr<T>(self) -> *mut T { ((self.0 as u32) << 2) as *mut T }

    /// The BPTR naming a longword-aligned address (the NDK's `MKBADDR`).
    pub fn from_ptr<T>(pointer: *const T) -> Self { Self((pointer as u32 >> 2) as _) }
}

impl BSTR {
    /// True for the zero BSTR.
    pub const fn is_null(self) -> bool { self.0 == 0 }

    /// The address of the string's length byte.
    pub const fn to_ptr(self) -> *mut u8 { ((self.0 as u32) << 2) as *mut u8 }
}

/// A value that fits a tag's 32-bit data word. Borrowed values must outlive
/// the [`Tags`] they are put in.
pub trait TagValue<'a> {
    /// The data word.
    fn tag_value(self) -> u32;
}

macro_rules! tag_numbers {
    ($($number:ty),*) => {$(
        impl TagValue<'_> for $number {
            fn tag_value(self) -> u32 { self as u32 }
        }
    )*};
}
tag_numbers!(u32, i32, u16, i16, u8, i8, bool);

impl<'a> TagValue<'a> for &'a CStr {
    fn tag_value(self) -> u32 { self.as_ptr() as u32 }
}
impl<'a, T> TagValue<'a> for &'a T {
    fn tag_value(self) -> u32 { self as *const T as u32 }
}
impl<'a, T> TagValue<'a> for &'a mut T {
    fn tag_value(self) -> u32 { self as *mut T as u32 }
}
impl<T> TagValue<'_> for *const T {
    fn tag_value(self) -> u32 { self as u32 }
}
impl<T> TagValue<'_> for *mut T {
    fn tag_value(self) -> u32 { self as u32 }
}
impl<T> TagValue<'_> for NonNull<T> {
    fn tag_value(self) -> u32 { self.as_ptr() as u32 }
}
impl TagValue<'_> for BPTR {
    fn tag_value(self) -> u32 { self.0 as u32 }
}

const TAG_CAPACITY: usize = 16;

/// A tag list that always ends with `TAG_DONE`. It lives on the stack and
/// holds up to [`Tags::CAPACITY`] tags; [`Tags::more`] continues a longer list
/// in another one.
///
/// ```no_run
/// use amiga_sys::Tags;
/// use amiga_sys::types::{TAG_DONE, WA_Title, WA_Width};
/// let tags = Tags::new().tag(WA_Title, c"Hello").tag(WA_Width, 320u32);
/// assert_eq!(tags.as_slice().len(), 3);
/// assert_eq!(tags.as_slice()[2].ti_Tag, TAG_DONE);
/// ```
pub struct Tags<'a> {
    items: [TagItem; TAG_CAPACITY + 1],
    len: usize,
    borrowed: PhantomData<&'a ()>,
}

impl<'a> Tags<'a> {
    /// The most tags one list holds.
    pub const CAPACITY: usize = TAG_CAPACITY;

    /// An empty list: `TAG_DONE` alone.
    pub const fn new() -> Self {
        Self { items: [TagItem { ti_Tag: TAG_DONE, ti_Data: 0 }; TAG_CAPACITY + 1], len: 0, borrowed: PhantomData }
    }

    /// Appends a tag and its value.
    ///
    /// # Panics
    /// If the list already holds [`Tags::CAPACITY`] tags.
    #[must_use]
    pub fn tag(mut self, tag: Tag, value: impl TagValue<'a>) -> Self {
        assert!(self.len < Self::CAPACITY, "a Tags list holds 16 tags; continue it with Tags::more");
        self.items[self.len] = TagItem { ti_Tag: tag, ti_Data: value.tag_value() };
        self.len += 1;
        self
    }

    /// Ends this list with `TAG_MORE`, so the system reads on in `next`.
    #[must_use]
    pub fn more(mut self, next: &'a Tags<'a>) -> Self {
        self.items[self.len] = TagItem { ti_Tag: TAG_MORE, ti_Data: next.as_ptr() as u32 };
        self
    }

    /// The first item, for a vector's tag list argument.
    pub const fn as_ptr(&self) -> *const TagItem { self.items.as_ptr() }

    /// The first item, for a vector that changes the list.
    pub const fn as_mut_ptr(&mut self) -> *mut TagItem { self.items.as_mut_ptr() }

    /// The items of this list, its `TAG_DONE` or `TAG_MORE` included.
    pub fn as_slice(&self) -> &[TagItem] { &self.items[..=self.len] }
}

impl Default for Tags<'_> {
    fn default() -> Self { Self::new() }
}
