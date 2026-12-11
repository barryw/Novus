//! What a program holds is given back when it ends, however it ends.
//!
//! Every owner of a system resource keeps the resource's raw state in a
//! [`Tracked`] node. Dropping the owner drops the state, and the state's own
//! `Drop` releases the resource. A program can also end without dropping its
//! owners: it panics, calls `process::exit`, is broken with Ctrl-C, takes a
//! CPU exception, or forgets an owner. The startup code then calls the hook
//! this module installs, after the program's threads have stopped and before
//! its heap is freed, and every state still listed is dropped there, the
//! newest first, by the same `Drop` that would have run.
//!
//! A state made from another, such as a lock from a `dos.library` handle,
//! names that one as its [`Parent`]. When the parent is dropped, any state
//! made from it that is still listed is dropped first: its owner was
//! forgotten, since an owner borrows what it was made from.
//!
//! Resident code has no program end. Its startup sets the hook slot to 1, and
//! nothing is listed: each state is still dropped with its owner.

use core::marker::PhantomData;
use core::mem::{ManuallyDrop, align_of, size_of};
use core::ops::{Deref, DerefMut};
use core::ptr::{NonNull, null_mut};

#[repr(C)]
struct Link {
    newer: *mut Link,
    older: *mut Link,
    parent: *mut Link,
    /// States listed that name this one as their parent.
    children: u32,
    /// Bytes of the whole node, for FreeMem.
    bytes: u32,
    /// Drops the state and frees the node.
    release: unsafe fn(*mut Link),
    listed: bool,
}

#[repr(C)]
struct Node<T> {
    link: Link,
    state: ManuallyDrop<T>,
}

/// The newest state listed. Changed only under Forbid.
static mut NEWEST: *mut Link = null_mut();

/// The value of the startup code's hook slot when nothing is to be listed.
const RESIDENT: usize = 1;

unsafe extern "C" {
    /// The startup code's slot: zero until the first state is listed, then
    /// [`release_all`]; resident startups set it to [`RESIDENT`].
    static mut __amiga_release_hook: usize;
}

/// Moves fields out of an owner without running its `Drop` impl, which an
/// owner has only to keep what it borrows alive until it is dropped. Fields
/// not named are not dropped, so each must be one with nothing to drop.
macro_rules! take {
    ($owner:expr, $($field:ident),+) => {{
        let owner = core::mem::ManuallyDrop::new($owner);
        // SAFETY: the owner is never dropped, so each field is read once.
        unsafe { ($(core::ptr::read(&owner.$field)),+) }
    }};
}
pub(crate) use take;

/// What a new state was made from; see [`Tracked::with_parent`].
#[derive(Clone, Copy)]
pub struct Parent<'a>(*mut Link, PhantomData<&'a ()>);

impl Parent<'_> {
    /// Made from nothing that is tracked.
    pub const NONE: Parent<'static> = Parent(null_mut(), PhantomData);
}

/// A resource's raw state, dropped with its owner or, failing that, when the
/// parent it names is dropped or the program ends.
///
/// The state is `'static`: raw pointers and owned data, never a reference,
/// since it may be dropped after every frame that made it is gone.
pub struct Tracked<T: 'static> {
    node: NonNull<Node<T>>,
    _state: PhantomData<T>,
}

impl<T: 'static> Tracked<T> {
    /// Lists `state`, made from nothing tracked. `Err` gives it back when
    /// there is no memory for the node, for the caller to drop.
    pub fn new(state: T) -> Result<Self, T> {
        // SAFETY: no parent is named.
        unsafe { Self::with_parent(state, Parent::NONE) }
    }

    /// Lists `state`, made from `parent`. `Err` gives it back when there is no
    /// memory for the node, for the caller to drop.
    ///
    /// # Safety
    /// The owner of the result must not outlive the owner of `parent`, which
    /// drops this state first if it is still listed then.
    pub unsafe fn with_parent(state: T, parent: Parent<'_>) -> Result<Self, T> {
        match Reserved::new() {
            // SAFETY: as the caller promises.
            Some(node) => Ok(unsafe { node.list(state, parent) }),
            None => Err(state),
        }
    }

    /// For states made from this one.
    pub fn parent(&self) -> Parent<'_> {
        Parent(self.node.as_ptr().cast(), PhantomData)
    }

    /// Gives up ownership but leaves the state listed, for code that keeps
    /// it in a structure of its own, which the state's `Drop` leaves. The
    /// result points to the state until it is dropped, through
    /// [`Tracked::from_listed`] or when the program ends.
    pub(crate) fn into_listed(self) -> NonNull<T> {
        let node = ManuallyDrop::new(self).node;
        // SAFETY: the node is live; `ManuallyDrop<T>` has the layout of `T`.
        unsafe { NonNull::new_unchecked((&raw mut (*node.as_ptr()).state).cast::<T>()) }
    }

    /// Owns again a state that [`Tracked::into_listed`] left.
    ///
    /// # Safety
    /// `state` must come from `into_listed` of a `Tracked<T>`, the state
    /// must not have been dropped, and nothing else may own it again.
    pub(crate) unsafe fn from_listed(state: NonNull<T>) -> Self {
        // SAFETY: as the caller promises, `state` is the `state` field of a live node.
        let node = unsafe { state.byte_sub(core::mem::offset_of!(Node<T>, state)).cast::<Node<T>>() };
        Tracked { node, _state: PhantomData }
    }

    /// Unlists the state and gives it back: its owner hands the resource
    /// over. States made from it that are still listed belong to forgotten
    /// owners and are dropped first, while what they were made from is live.
    pub fn into_inner(self) -> T {
        let link = self.node.as_ptr().cast::<Link>();
        // SAFETY: the node is this value's, live until freed here.
        unsafe {
            release_descendants(link);
            unlink(link);
            let state = ManuallyDrop::take(&mut (*self.node.as_ptr()).state);
            crate::exec::FreeMem(crate::exec_base(), link.cast(), (*link).bytes);
            core::mem::forget(self);
            state
        }
    }
}

/// Memory for a [`Tracked`] node, taken before a resource is acquired when
/// acquiring it uses up something that could not be given back if listing
/// it then failed.
///
/// The memory is listed at once, holding nothing, so that it is freed if
/// the program ends before the state is listed in it: by a panic, an
/// allocation that fails, `process::exit` from another thread or Ctrl-C.
pub struct Reserved<T: 'static> {
    node: NonNull<Node<T>>,
}

impl<T: 'static> Reserved<T> {
    /// The memory, or `None` when there is none.
    pub fn new() -> Option<Self> {
        const { assert!(align_of::<Node<T>>() <= 8, "AllocMem aligns to eight bytes") };
        let exec = crate::exec_base();
        // SAFETY: AllocMem takes any size; the link is written before it is
        // listed and the state before it is read.
        let node = NonNull::new(unsafe { crate::exec::AllocMem(exec, size_of::<Node<T>>() as u32, 0) }.cast::<Node<T>>())?;
        let link = node.as_ptr().cast::<Link>();
        // SAFETY: the memory is this value's; the list and the slot change
        // only under Forbid.
        unsafe {
            link.write(Link {
                newer: null_mut(),
                older: null_mut(),
                parent: null_mut(),
                children: 0,
                bytes: size_of::<Node<T>>() as u32,
                release: release_empty,
                listed: false,
            });
            crate::exec::Forbid(exec);
            push(link);
            crate::exec::Permit(exec);
        }
        Some(Self { node })
    }

    /// Lists `state` in this memory, made from `parent`.
    ///
    /// # Safety
    /// As for [`Tracked::with_parent`].
    pub unsafe fn list(self, state: T, parent: Parent<'_>) -> Tracked<T> {
        let (exec, node) = (crate::exec_base(), self.node);
        core::mem::forget(self);
        let link = node.as_ptr().cast::<Link>();
        // SAFETY: the node is this value's; the list and the slot change only
        // under Forbid, and a parent is live while its `Parent` is borrowed.
        // The node moves to the newest place, so that it goes before what it
        // was made from, whenever that was listed.
        unsafe {
            (&raw mut (*node.as_ptr()).state).write(ManuallyDrop::new(state));
            crate::exec::Forbid(exec);
            let listed = (*link).listed;
            if listed {
                detach(link);
            }
            (*link).release = release::<T>;
            (*link).parent = parent.0;
            if listed {
                push(link);
                if !parent.0.is_null() {
                    (*parent.0).children += 1;
                }
            }
            crate::exec::Permit(exec);
        }
        Tracked { node, _state: PhantomData }
    }
}

impl<T: 'static> Drop for Reserved<T> {
    fn drop(&mut self) {
        // SAFETY: the memory is this value's and holds nothing.
        unsafe {
            let link = self.node.as_ptr().cast::<Link>();
            unlink(link);
            release_empty(link);
        }
    }
}

/// Lists `link` as the newest, unless the program is resident, when nothing
/// is listed. Called under Forbid.
unsafe fn push(link: *mut Link) {
    // SAFETY: as the caller promises.
    unsafe {
        let hook = core::ptr::read_volatile(&raw const __amiga_release_hook);
        if hook == RESIDENT {
            return;
        }
        if hook == 0 {
            core::ptr::write_volatile(&raw mut __amiga_release_hook, release_all as *const () as usize);
        }
        (*link).newer = null_mut();
        (*link).older = NEWEST;
        if !NEWEST.is_null() {
            (*NEWEST).newer = link;
        }
        NEWEST = link;
        (*link).listed = true;
    }
}

/// Takes a listed `link` off the list, leaving its parent's count alone.
/// Called under Forbid.
unsafe fn detach(link: *mut Link) {
    // SAFETY: as the caller promises.
    unsafe {
        if (*link).newer.is_null() {
            NEWEST = (*link).older;
        } else {
            (*(*link).newer).older = (*link).older;
        }
        if !(*link).older.is_null() {
            (*(*link).older).newer = (*link).newer;
        }
        (*link).listed = false;
    }
}

/// Frees a node that holds no state, which is not listed.
unsafe fn release_empty(link: *mut Link) {
    // SAFETY: the caller has unlisted the node, which nothing else frees.
    unsafe { crate::exec::FreeMem(crate::exec_base(), link.cast(), (*link).bytes) };
}

impl<T: 'static> Deref for Tracked<T> {
    type Target = T;
    fn deref(&self) -> &T {
        // SAFETY: the state lives as long as this value.
        unsafe { &(*self.node.as_ptr()).state }
    }
}

impl<T: 'static> DerefMut for Tracked<T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: the state lives as long as this value, which is borrowed mutably.
        unsafe { &mut (*self.node.as_ptr()).state }
    }
}

impl<T: 'static> Drop for Tracked<T> {
    fn drop(&mut self) {
        let link = self.node.as_ptr().cast::<Link>();
        // SAFETY: the node is this value's; its descendants still listed
        // belong to forgotten owners and go first.
        unsafe {
            release_descendants(link);
            unlink(link);
            release::<T>(link);
        }
    }
}

/// Drops a node's state and frees the node, which is not listed.
unsafe fn release<T>(link: *mut Link) {
    let node = link.cast::<Node<T>>();
    // SAFETY: the caller has unlisted the node, which nothing else frees.
    unsafe {
        let bytes = (*link).bytes;
        ManuallyDrop::drop(&mut (*node).state);
        crate::exec::FreeMem(crate::exec_base(), link.cast(), bytes);
    }
}

/// Takes a node off the list, if it is on it, and off its parent's count.
unsafe fn unlink(link: *mut Link) {
    let exec = crate::exec_base();
    // SAFETY: the list changes only under Forbid.
    unsafe {
        crate::exec::Forbid(exec);
        if (*link).listed {
            detach(link);
            if !(*link).parent.is_null() {
                (*(*link).parent).children -= 1;
            }
        }
        crate::exec::Permit(exec);
    }
}

/// True if `link` was made from `ancestor`, directly or not.
unsafe fn descends(link: *mut Link, ancestor: *mut Link) -> bool {
    let mut parent = unsafe { (*link).parent };
    while !parent.is_null() {
        if parent == ancestor {
            return true;
        }
        parent = unsafe { (*parent).parent };
    }
    false
}

/// Takes the newest listed descendant of `ancestor` off the list.
unsafe fn take_descendant(ancestor: *mut Link) -> *mut Link {
    let exec = crate::exec_base();
    // SAFETY: the list is walked and changed under Forbid; descendants are
    // newer than their ancestor.
    unsafe {
        crate::exec::Forbid(exec);
        let mut found = null_mut();
        if (*ancestor).children != 0 {
            let mut link = NEWEST;
            while !link.is_null() && link != ancestor {
                if descends(link, ancestor) {
                    found = link;
                    break;
                }
                link = (*link).older;
            }
        }
        crate::exec::Permit(exec);
        if !found.is_null() {
            unlink(found);
        }
        found
    }
}

/// Drops the states still listed that were made from `ancestor`, the newest
/// first, so that each goes before what it was made from.
unsafe fn release_descendants(ancestor: *mut Link) {
    loop {
        let link = unsafe { take_descendant(ancestor) };
        if link.is_null() {
            return;
        }
        unsafe { ((*link).release)(link) };
    }
}

/// Drops every state still listed, the newest first. The startup code calls
/// it once, when the program ends.
unsafe extern "C" fn release_all() {
    let exec = crate::exec_base();
    loop {
        // SAFETY: the list changes only under Forbid; each state is taken off
        // it before it is dropped, so a fault in one is not retried.
        let link = unsafe {
            crate::exec::Forbid(exec);
            let link = NEWEST;
            crate::exec::Permit(exec);
            if link.is_null() {
                return;
            }
            unlink(link);
            link
        };
        unsafe { ((*link).release)(link) };
    }
}
