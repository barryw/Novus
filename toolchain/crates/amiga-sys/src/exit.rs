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
//! A dropped owner's node is kept as a spare for the next owner, which then
//! needs no AllocMem: a few at most, freed when the program ends or by
//! [`release_spares`]. A spare goes into that keeping before its state is
//! dropped, so it is freed even if the program ends during the drop.
//!
//! Resident code has no program end. Its startup sets the hook slot to 1, and
//! nothing is listed or kept: each state is still dropped with its owner, and
//! its node freed. The same holds after the program's end.

use core::marker::PhantomData;
use core::mem::{ManuallyDrop, align_of, size_of};
use core::ops::{Deref, DerefMut};
use core::ptr::{NonNull, null_mut};
use core::sync::atomic::{Ordering, compiler_fence};

use crate::exec::Base as Exec;

#[repr(C)]
struct Link {
    newer: *mut Link,
    older: *mut Link,
    parent: *mut Link,
    /// States listed that name this one as their parent.
    children: u32,
    /// Drops the state and frees the node.
    release: unsafe fn(*mut Link),
    /// Bytes of the node as allocated, a multiple of eight: for FreeMem, and
    /// to tell which states a spare fits.
    bytes: u16,
    /// False only in a node that [`push`] did not list: in a resident, or
    /// after the program's end. A spare keeps it true for its next listing.
    listed: bool,
    /// A spare whose owner is still dropping the state in it.
    busy: bool,
}

#[repr(C)]
struct Node<T> {
    link: Link,
    state: ManuallyDrop<T>,
}

impl<T> Node<T> {
    /// What a node takes. AllocMem rounds every size up to eight bytes, so
    /// asking for that costs nothing and lets more states share spares.
    const BYTES: u16 = {
        assert!(align_of::<Node<T>>() <= 8, "AllocMem aligns to eight bytes");
        let bytes = (size_of::<Node<T>>() + 7) & !7;
        assert!(bytes <= u16::MAX as usize, "a node's size fits its link");
        bytes as u16
    };
}

/// The newest state listed. Changed only while the list is held: by
/// [`disable`] for work of bounded length, by [`forbid`] for a walk.
static mut NEWEST: *mut Link = null_mut();

/// Spares kept at most. A program makes and drops a few kinds of owners in
/// turn; more spares would only hold memory.
const SPARES: usize = 8;

/// Nodes of dropped owners, kept for owners to come. Changed only while the
/// list is held.
// ponytail: a linear scan of eight slots; a free list per size if programs keep many kinds of owners going.
static mut SPARE: [*mut Link; SPARES] = [null_mut(); SPARES];

/// The value of the startup code's hook slot when nothing is to be listed.
const RESIDENT: usize = 1;

unsafe extern "C" {
    /// The startup code's slot: zero until the first state is listed, then
    /// [`release_all`]; resident startups set it to [`RESIDENT`], and so does
    /// `release_all` when it is done.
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
/// since it may be dropped after every frame that made it is gone. It is
/// dropped where it was put, never moved first.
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
    #[inline]
    pub unsafe fn with_parent(state: T, parent: Parent<'_>) -> Result<Self, T> {
        let exec = crate::exec_base();
        // SAFETY: the node is this value's; the list changes only while it is
        // held, as `take_node` leaves it, and a parent is live while its
        // `Parent` is borrowed.
        unsafe {
            let link = take_node(exec, Node::<T>::BYTES);
            if link.is_null() {
                return Err(state);
            }
            let node = link.cast::<Node<T>>();
            (&raw mut (*node).state).write(ManuallyDrop::new(state));
            make(link, parent.0, release::<T>);
            if push(link) && !parent.0.is_null() {
                (*parent.0).children += 1;
            }
            enable(exec);
            Ok(Tracked { node: NonNull::new_unchecked(node), _state: PhantomData })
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
        let node = ManuallyDrop::new(self).node;
        let (exec, link) = (crate::exec_base(), node.as_ptr().cast::<Link>());
        // SAFETY: the node is this value's, which is not dropped; the state
        // is read once, and the node is not used after `settle`.
        unsafe {
            let free = unlist(exec, link);
            let state = ManuallyDrop::take(&mut (*node.as_ptr()).state);
            settle(exec, link, free);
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
        let exec = crate::exec_base();
        // SAFETY: the link is written before it is listed and the state
        // before it is read; the list changes only while it is held, as
        // `take_node` leaves it.
        unsafe {
            let link = take_node(exec, Node::<T>::BYTES);
            if link.is_null() {
                return None;
            }
            make(link, null_mut(), release_empty);
            push(link);
            enable(exec);
            Some(Self { node: NonNull::new_unchecked(link.cast()) })
        }
    }

    /// Lists `state` in this memory, made from `parent`.
    ///
    /// # Safety
    /// As for [`Tracked::with_parent`].
    pub unsafe fn list(self, state: T, parent: Parent<'_>) -> Tracked<T> {
        let (exec, node) = (crate::exec_base(), self.node);
        core::mem::forget(self);
        let link = node.as_ptr().cast::<Link>();
        // SAFETY: the node is this value's; the list changes only while it is
        // held, and a parent is live while its `Parent` is borrowed. The node
        // moves to the newest place, so that it goes before what it was made
        // from, whenever that was listed.
        unsafe {
            (&raw mut (*node.as_ptr()).state).write(ManuallyDrop::new(state));
            disable(exec);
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
            enable(exec);
        }
        Tracked { node, _state: PhantomData }
    }
}

impl<T: 'static> Drop for Reserved<T> {
    fn drop(&mut self) {
        let (exec, link) = (crate::exec_base(), self.node.as_ptr().cast::<Link>());
        // SAFETY: the memory is this value's and holds nothing.
        unsafe {
            let free = unlist(exec, link);
            settle(exec, link, free);
        }
    }
}

/// Makes a node from [`take_node`] that of a state made from `parent`,
/// before it is listed. The rest of its link is as a spare keeps it: `bytes`
/// set, no `children`, as a node is retired only once it has none, `listed`
/// set and `busy` clear.
#[inline(always)]
unsafe fn make(link: *mut Link, parent: *mut Link, release: unsafe fn(*mut Link)) {
    // SAFETY: the node is the caller's.
    unsafe {
        (*link).parent = parent;
        (*link).release = release;
    }
}

/// The custom chips, where [`disable`] and [`enable`] reach INTENA.
const CUSTOM: u32 = 0xdff000;

/// Holds the list: stops other tasks, and interrupts, as the DISABLE macro
/// of exec/ables.i does, inline. Permit must be a call, into ROM code; on
/// an emulated A1200/020 a pair of these takes 5.7 µs, an inline Forbid and
/// Permit 6.0, Disable and Enable 10.1. It is held only for list work of
/// bounded length, never across a call, a wait or a walk of the list, which
/// take Forbid. The asm is a compiler barrier, as a call is.
#[inline(always)]
unsafe fn disable(exec: Exec) {
    // SAFETY: `exec` is ExecBase; any task may disable.
    unsafe {
        core::arch::asm!(
            "move.w #{off}, ({intena}, {custom})",
            "add.b #1, ({nest}, {exec})",
            exec = in(reg_addr) exec as u32,
            custom = in(reg_addr) CUSTOM,
            off = const crate::types::INTF_INTEN,
            intena = const core::mem::offset_of!(crate::types::Custom, intena),
            nest = const core::mem::offset_of!(crate::types::ExecBase, IDNestCnt),
            options(nostack),
        );
    }
}

/// The ENABLE macro of exec/ables.i: interrupts come back with the outermost.
#[inline(always)]
unsafe fn enable(exec: Exec) {
    // SAFETY: the caller disabled once for this.
    unsafe {
        core::arch::asm!(
            "sub.b #1, ({nest}, {exec})",
            "bge 1f",
            "move.w #{on}, ({intena}, {custom})",
            "1:",
            exec = in(reg_addr) exec as u32,
            custom = in(reg_addr) CUSTOM,
            on = const crate::types::INTF_SETCLR | crate::types::INTF_INTEN,
            intena = const core::mem::offset_of!(crate::types::Custom, intena),
            nest = const core::mem::offset_of!(crate::types::ExecBase, IDNestCnt),
            options(nostack),
        );
    }
}

/// Forbids task switching as the FORBID macro of exec/ables.i does, by
/// counting up TDNestCnt in place, without a call. [`permit`] stays the
/// vector, which also switches tasks if a switch came due meanwhile. Under
/// Forbid no other task can hold the list either.
#[inline(always)]
unsafe fn forbid(exec: Exec) {
    // SAFETY: `exec` is ExecBase; one instruction, which nothing interrupts
    // between its read and its write.
    unsafe {
        core::arch::asm!(
            "add.b #1, ({nest}, {exec})",
            exec = in(reg_addr) exec as u32,
            nest = const core::mem::offset_of!(crate::types::ExecBase, TDNestCnt),
            options(nostack),
        );
    }
}

#[inline(always)]
unsafe fn permit(exec: Exec) {
    // SAFETY: the caller forbade once for this.
    unsafe { crate::exec::Permit(exec) }
}

/// A node of `bytes`, with the list held: a spare, else new memory. Null,
/// with the list let go, when there is no memory.
#[inline(always)]
unsafe fn take_node(exec: Exec, bytes: u16) -> *mut Link {
    // SAFETY: the spares change only while the list is held.
    unsafe {
        disable(exec);
        let link = take_spare(bytes);
        if link.is_null() { new_node(exec, bytes) } else { link }
    }
}

/// Called with the list held; returns with it held and new memory, or let
/// go and null when there is none.
#[cold]
#[inline(never)]
unsafe fn new_node(exec: Exec, bytes: u16) -> *mut Link {
    // SAFETY: AllocMem takes any size; the list is not held across it.
    unsafe {
        enable(exec);
        let link = crate::exec::AllocMem(exec, bytes.into(), 0).cast::<Link>();
        if !link.is_null() {
            (*link).children = 0;
            (*link).bytes = bytes;
            (*link).listed = true;
            (*link).busy = false;
            disable(exec);
        }
        link
    }
}

/// Takes a spare of `bytes` whose owner is done with it. The list is held.
unsafe fn take_spare(bytes: u16) -> *mut Link {
    let spares = (&raw mut SPARE).cast::<*mut Link>();
    // SAFETY: the slots and the spares in them change only while the list
    // is held, but for a spare's `busy`, which its owner clears.
    unsafe {
        for index in 0..SPARES {
            let link = *spares.add(index);
            if !link.is_null() && (*link).bytes == bytes && !(*link).busy {
                *spares.add(index) = null_mut();
                return link;
            }
        }
    }
    null_mut()
}

/// Lists `link` as the newest, unless nothing is listed: in a resident, or
/// after the program's end. True if it is listed. The list is held.
unsafe fn push(link: *mut Link) -> bool {
    // SAFETY: as the caller promises.
    unsafe {
        let hook = core::ptr::read_volatile(&raw const __amiga_release_hook);
        let release_all = release_all as *const () as usize;
        if hook != release_all {
            if hook == RESIDENT {
                (*link).listed = false;
                return false;
            }
            core::ptr::write_volatile(&raw mut __amiga_release_hook, release_all);
        }
        (*link).newer = null_mut();
        (*link).older = NEWEST;
        if !NEWEST.is_null() {
            (*NEWEST).newer = link;
        }
        NEWEST = link;
        true
    }
}

/// Takes a listed `link` off the list, leaving its parent's count and its
/// `listed` alone: it is freed, kept as a spare or listed again. The list is
/// held.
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
    }
}

/// Takes an owner's node off the list and its parent's count, the states
/// still listed that were made from it first, as their owners were
/// forgotten. A node that was listed is kept as a spare, busy until
/// [`settle`]. Returns what `settle` frees: the node itself when it is not
/// kept, a spare it pushed out, or null.
#[inline(always)]
unsafe fn unlist(exec: Exec, link: *mut Link) -> *mut Link {
    // SAFETY: the node is the caller's. Once its descendants are released
    // it has no children: none can be made from an owner being dropped.
    unsafe {
        let mut free = retire(exec, link);
        if free == HAS_CHILDREN {
            release_descendants(exec, link);
            free = retire(exec, link);
        }
        free
    }
}

/// What [`retire`] returns for a node that still has children.
const HAS_CHILDREN: *mut Link = core::ptr::without_provenance_mut(1);

/// The list work of [`unlist`], or [`HAS_CHILDREN`]. Out of line, and a leaf,
/// so without a stack probe: each owner's drop stays small.
#[inline(never)]
unsafe fn retire(exec: Exec, link: *mut Link) -> *mut Link {
    // SAFETY: the node is the caller's; the list is held for the work.
    unsafe {
        disable(exec);
        let free = if (*link).children == 0 { retire_held(link) } else { HAS_CHILDREN };
        enable(exec);
        free
    }
}

/// [`retire`] with the list held.
#[inline(always)]
unsafe fn retire_held(link: *mut Link) -> *mut Link {
    // SAFETY: the node is the caller's; the list and the slots change only
    // while the list is held.
    unsafe {
        if !(*link).listed {
            return link;
        }
        detach(link);
        let parent = (*link).parent;
        if !parent.is_null() {
            (*parent).children -= 1;
        }
        // An empty slot, else one whose spare is not busy, pushed out.
        let spares = (&raw mut SPARE).cast::<*mut Link>();
        for index in 0..SPARES {
            if (*spares.add(index)).is_null() {
                (*link).busy = true;
                *spares.add(index) = link;
                return null_mut();
            }
        }
        for index in 0..SPARES {
            let out = *spares.add(index);
            if !(*out).busy {
                (*link).busy = true;
                *spares.add(index) = link;
                return out;
            }
        }
        link
    }
}

/// Ends what [`unlist`] began, once the node's state is dropped or taken:
/// the node may be used again, and what `unlist` returned is freed.
#[inline(always)]
unsafe fn settle(exec: Exec, link: *mut Link, free: *mut Link) {
    // SAFETY: a kept node is the caller's until `busy` is cleared, and what
    // is freed is on no list and in no slot.
    unsafe {
        if free != link {
            // The state's drop is done before another owner may take the node.
            compiler_fence(Ordering::Release);
            (&raw mut (*link).busy).write_volatile(false);
        }
        if !free.is_null() {
            crate::exec::FreeMem(exec, free.cast(), (*free).bytes.into());
        }
    }
}

/// Frees a node that holds no state, which is not listed.
unsafe fn release_empty(link: *mut Link) {
    // SAFETY: the caller has unlisted the node, which nothing else frees.
    unsafe { crate::exec::FreeMem(crate::exec_base(), link.cast(), (*link).bytes.into()) };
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
    #[inline]
    fn drop(&mut self) {
        let (exec, link) = (crate::exec_base(), self.node.as_ptr().cast::<Link>());
        // SAFETY: the node is this value's; the state is dropped in place,
        // once, and the node is not used after `settle`.
        unsafe {
            let free = unlist(exec, link);
            ManuallyDrop::drop(&mut (*self.node.as_ptr()).state);
            settle(exec, link, free);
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
        crate::exec::FreeMem(crate::exec_base(), link.cast(), bytes.into());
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

/// Drops the states still listed that were made from `ancestor`, the newest
/// first, so that each goes before what it was made from. Each is newer than
/// its parent, so none is left once `ancestor` counts no children. The list
/// is walked under Forbid: a walk is too long to disable for.
#[cold]
#[inline(never)]
unsafe fn release_descendants(exec: Exec, ancestor: *mut Link) {
    // SAFETY: the list is walked and changed under Forbid; a state is taken
    // off it before it is dropped.
    unsafe {
        loop {
            forbid(exec);
            let mut link = NEWEST;
            while (*ancestor).children != 0 && !link.is_null() && link != ancestor && !descends(link, ancestor) {
                link = (*link).older;
            }
            if (*ancestor).children == 0 || link.is_null() || link == ancestor {
                permit(exec);
                return;
            }
            detach(link);
            (*(*link).parent).children -= 1;
            permit(exec);
            ((*link).release)(link);
        }
    }
}

/// Frees the spares now, as the program's end would: for a program that
/// measures free memory, or wants it back before it waits for long.
pub fn release_spares() {
    let exec = crate::exec_base();
    let spares = (&raw mut SPARE).cast::<*mut Link>();
    let mut taken = [null_mut::<Link>(); SPARES];
    // SAFETY: the slots change only while the list is held; a spare not
    // busy is no owner's, and is freed once, out of its slot.
    unsafe {
        disable(exec);
        for (index, taken) in taken.iter_mut().enumerate() {
            let link = *spares.add(index);
            if !link.is_null() && !(*link).busy {
                *spares.add(index) = null_mut();
                *taken = link;
            }
        }
        enable(exec);
        for link in taken {
            if !link.is_null() {
                release_empty(link);
            }
        }
    }
}

/// The state [`release_all`] is dropping, null between drops. A drop that
/// ends the program again brings the startup code back to `release_all`
/// with this set; the state was taken off the list first, so it is never
/// the newest then unless the list is broken.
static mut DROPPING: *mut Link = null_mut();

/// Drops every state still listed, the newest first, then frees the spares.
/// The startup code calls it when the program ends, and again each time a
/// drop here ends the program again, which goes on with the states left.
unsafe extern "C" fn release_all() {
    let exec = crate::exec_base();
    let spares = (&raw mut SPARE).cast::<*mut Link>();
    // SAFETY: the list is held under Forbid; each state is taken off it
    // before it is dropped, and each spare out of its slot before it is
    // freed, so a fault in one is not retried. No other task runs: a spare
    // still busy is one whose owner's drop the end cut short, so no owner
    // made since has its node.
    unsafe {
        loop {
            forbid(exec);
            let link = NEWEST;
            // The state whose drop ended the program, newest still: taking it
            // off did not, and it would be dropped again without end.
            if link.is_null() || link == DROPPING {
                break;
            }
            detach(link);
            if !(*link).parent.is_null() {
                (*(*link).parent).children -= 1;
            }
            DROPPING = link;
            permit(exec);
            ((*link).release)(link);
            DROPPING = null_mut();
        }
        for index in 0..SPARES {
            let link = *spares.add(index);
            *spares.add(index) = null_mut();
            if !link.is_null() {
                release_empty(link);
            }
        }
        // From here an owner's node is freed with it, as in a resident: none
        // is kept for a hook that has run.
        core::ptr::write_volatile(&raw mut __amiga_release_hook, RESIDENT);
        permit(exec);
    }
}
