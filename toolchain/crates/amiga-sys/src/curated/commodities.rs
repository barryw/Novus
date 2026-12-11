// Reviewed methods of the commodities.library handle. Each replaces the
// method ndkgen would generate for the vector of the same name; the raw
// vector stays. Reviewed against the NDK 3.2 commodities.doc Autodocs,
// libraries/commodities.h and the amiga.lib Autodocs of CxFilter, CxSender,
// CxSignal, CxTranslate, CxCustom, InvertString and FreeIEvents.
//
// The shape is the C one: `CxBroker` with a `NewBroker`, the `CxFilter`,
// `CxSender`, `CxTranslate`, `CxSignal` macros (functions of this module,
// which take the handle first), `AttachCxObj`, `ActivateCxObj`, `GetMsg` on
// the broker's port, `CxMsgType`, `CxMsgID`, `CxMsgData`, `DeleteCxObjAll`.
// A guard owns its object, every object attached to it, and what those
// objects point to; an attached object is reached through a checked handle.

use core::ffi::CStr;
use core::marker::PhantomData;
use core::ptr::NonNull;

/// Cleared Exec memory; NULL without memory.
fn alloc(size: usize) -> *mut u8 {
    // SAFETY: AllocVec takes any size and these requirements.
    unsafe { crate::exec::AllocVec(crate::exec_base(), size.max(1) as t::ULONG, t::MEMF_PUBLIC | t::MEMF_CLEAR).cast() }
}

/// Frees memory from [`alloc`]; NULL is no memory.
///
/// # Safety
/// Nothing may use the memory any more, and nothing else frees it.
unsafe fn free(memory: *mut u8) {
    // SAFETY: AllocVec returned this block, or it is NULL, which FreeVec accepts.
    unsafe { crate::exec::FreeVec(crate::exec_base(), memory.cast()) };
}

/// An input expression as `ParseIX` leaves one that names nothing.
const BLANK: t::IX = t::IX { ix_Version: t::IX_VERSION as u8, ix_Class: t::IECLASS_NULL as u8, ix_Code: 0, ix_CodeMask: 0, ix_Qualifier: 0, ix_QualMask: 0, ix_QualSame: 0 };

/// True for the classes of input event whose `ie_position` holds numbers:
/// a key, a mouse report, a pointer position, or nothing. Every other class
/// has, or may have, an address there (`ie_EventAddress`) that whoever
/// reads the event follows.
fn plain(class: u8) -> bool {
    [t::IECLASS_NULL, t::IECLASS_RAWKEY, t::IECLASS_RAWMOUSE, t::IECLASS_POINTERPOS].contains(&u32::from(class))
}

/// Why [`Library::ParseIX`] filled no input expression.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IxError {
    /// The description goes on after the key it names (`ParseIX` returned -1).
    TokensAfterEnd,
    /// The description is empty (`ParseIX` returned -2).
    Empty,
    /// The description is of a key event and names no key. `ParseIX`
    /// itself returns 0 for it, with key code 0: the key left of `1`.
    NoKey,
    /// No memory to find out whether the description names a key.
    NoMemory,
    /// Another result of `ParseIX`, which the Autodoc does not list.
    Code(t::LONG),
}

impl core::fmt::Display for IxError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TokensAfterEnd => f.write_str("the input description goes on after its key"),
            Self::Empty => f.write_str("the input description is empty"),
            Self::NoKey => f.write_str("the input description names no key"),
            Self::NoMemory => f.write_str("no memory to check the input description"),
            Self::Code(code) => write!(f, "ParseIX failed with code {code}"),
        }
    }
}

impl core::error::Error for IxError {}

/// Why [`Library::CxBroker`] made no broker: its `CBERR_` code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BrokerError {
    /// `CBERR_SYSERR`: "system problems, not your fault, sign of low
    /// memory". Also when the guard's own memory could not be had.
    SysErr,
    /// `CBERR_DUP`: `nb_Unique` asked for one broker of this name only, and
    /// one exists. With `NBU_NOTIFY` that one has been sent `CXCMD_UNIQUE`.
    Dup,
    /// `CBERR_VERSION`: the library does not know `NB_VERSION`.
    Version,
    /// The name is longer than the `CBD_NAMELEN - 1` bytes a broker's name
    /// holds; the call was not made.
    NameTooLong,
    /// Another code, which `libraries/commodities.h` does not define.
    Code(t::LONG),
}

impl core::fmt::Display for BrokerError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::SysErr => f.write_str("commodities could not create the broker"),
            Self::Dup => f.write_str("a broker of this name exists"),
            Self::Version => f.write_str("commodities does not know this NewBroker version"),
            Self::NameTooLong => f.write_str("the broker's name is too long"),
            Self::Code(code) => write!(f, "CxBroker failed with code {code}"),
        }
    }
}

impl core::error::Error for BrokerError {}

/// What to make a broker from: the NDK's `NewBroker`, with fields that
/// cannot dangle. `nb_Version` is set for you. The three texts are copied
/// by the library during the call; the port is moved in and belongs to the
/// broker from then on.
pub struct NewBroker<'s, 'a> {
    /// The broker's name, as Exchange lists it and as `nb_Unique` compares
    /// it: at most `CBD_NAMELEN - 1` (23) bytes.
    pub nb_Name: &'s CStr,
    /// The title Exchange shows; the first `CBD_TITLELEN - 1` bytes count.
    pub nb_Title: &'s CStr,
    /// The description Exchange shows; the first `CBD_DESCRLEN - 1` bytes count.
    pub nb_Descr: &'s CStr,
    /// `NBU_DUPLICATE`, or `NBU_UNIQUE` and `NBU_NOTIFY`; other bits are cleared.
    pub nb_Unique: t::WORD,
    /// `COF_SHOW_HIDE` if the program has a window to show; other bits are cleared.
    pub nb_Flags: t::WORD,
    /// The broker's priority in the commodities list.
    pub nb_Pri: t::BYTE,
    /// The port the `CXCMD_` commands arrive at, and the messages of the
    /// broker's senders ([`CxSender`]). Without one the broker hears nothing.
    pub nb_Port: Option<crate::exec::MsgPort<'a>>,
}

/// A message port a broker and its senders share. It is deleted, with what
/// is still queued at it replied, when the last of them is gone.
struct Port {
    port: *mut t::MsgPort,
    users: usize,
}

/// Gives up one share of a port.
///
/// # Safety
/// `block` must be NULL or a live [`Port`] whose count includes this share,
/// and the object that had the share must be deleted.
unsafe fn release(block: *mut Port) {
    // SAFETY: the block is live; with no user left no commodity object can
    // send to the port any more, so what is queued is all there will be.
    // Each message is commodities' own and is replied once.
    unsafe {
        if block.is_null() {
            return;
        }
        (*block).users -= 1;
        if (*block).users == 0 {
            let exec = crate::exec_base();
            loop {
                let message = crate::exec::GetMsg(exec, (*block).port);
                if message.is_null() {
                    break;
                }
                crate::exec::ReplyMsg(exec, message);
            }
            crate::exec::delete_port((*block).port);
            free(block.cast());
        }
    }
}

/// The next [`Node::serial`].
// ponytail: wraps after 2^32 objects; a wider counter if a program ever makes that many
static SERIAL: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(1);

/// What a guard keeps for one commodity object, in Exec memory that does
/// not move. The library points into `ix` and at `events`.
struct Node {
    /// This node as a guard, for [`CxObj::attached`] to lend.
    this: CxObj<'static>,
    base: Base,
    object: *mut t::CxObj,
    /// A number no other node has, so that a handle is not taken for a
    /// later object whose node came to lie at the same address.
    serial: u32,
    /// The object this one is attached to, and its place in that list.
    parent: *mut Node,
    child: *mut Node,
    next: *mut Node,
    /// A filter's input expression: the one in use and room for the next.
    ix: [t::IX; 2],
    /// Which of the two the filter was given last.
    current: usize,
    /// A translator's events.
    events: *mut t::InputEvent,
    /// The port of a broker or a sender.
    port: *mut Port,
    /// The signal of a signaller, or -1.
    signal: t::BYTE,
    /// The task that allocated the signal, and so the one to free it.
    task: *mut t::Task,
}

/// A node with nothing in it yet; NULL without memory.
fn node(base: Base) -> *mut Node {
    let node = alloc(size_of::<Node>()).cast::<Node>();
    if let Some(this) = NonNull::new(node) {
        // SAFETY: the block is new, cleared and large enough.
        unsafe {
            (&raw mut (*node).this).write(CxObj { node: this, held: None, library: PhantomData });
            (*node).base = base;
            (*node).serial = SERIAL.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            (*node).signal = -1;
        }
    }
    node
}

/// Frees one node and what it kept for its object.
///
/// # Safety
/// The node's object must be deleted or never have been created, and
/// nothing may point to the node any more.
unsafe fn dispose(node: *mut Node) {
    // SAFETY: the object is gone, so nothing reads the events, sends to the
    // port or signals any more. A signal is freed by the task that
    // allocated it only: at exit, the signal of a thread that has ended is
    // gone with it.
    unsafe {
        free_events((*node).events);
        release((*node).port);
        if (*node).signal >= 0 && crate::exec::FindTask(crate::exec_base(), core::ptr::null()) == (*node).task {
            crate::exec::FreeSignal(crate::exec_base(), (*node).signal);
        }
        free(node.cast());
    }
}

/// Frees a node and the nodes of everything attached to it.
///
/// # Safety
/// As for [`dispose`], for every node of the tree.
unsafe fn dispose_all(root: *mut Node) {
    let mut node = root;
    // SAFETY: the nodes are linked by this module only; each is taken out
    // of its parent's list before it is freed, children first.
    unsafe {
        loop {
            let child = (*node).child;
            if !child.is_null() {
                (*node).child = (*child).next;
                node = child;
                continue;
            }
            let (parent, last) = ((*node).parent, node == root);
            dispose(node);
            if last {
                break;
            }
            node = parent;
        }
    }
}

/// The node of `co` if it is attached to `root`, at any depth; else NULL.
///
/// # Safety
/// `root` must be a live node.
unsafe fn find(root: *mut Node, co: Attached) -> *mut Node {
    // SAFETY: the tree's links are this module's own; the handle's pointer
    // is only compared until a live node is found to be the same.
    unsafe {
        let mut node = (*root).child;
        while !node.is_null() {
            if node == co.node.as_ptr() && (*node).serial == co.serial {
                return node;
            }
            if !(*node).child.is_null() {
                node = (*node).child;
                continue;
            }
            while node != root && (*node).next.is_null() {
                node = (*node).parent;
            }
            if node == root {
                break;
            }
            node = (*node).next;
        }
    }
    core::ptr::null_mut()
}

/// Frees a chain of events from [`alloc`]; NULL is no chain.
///
/// # Safety
/// Every event must be a block of [`alloc`], linked through `ie_NextEvent`
/// to NULL, that nothing uses any more.
unsafe fn free_events(mut event: *mut t::InputEvent) {
    // SAFETY: the caller's.
    unsafe {
        while !event.is_null() {
            let next = (*event).ie_NextEvent;
            free(event.cast());
            event = next;
        }
    }
}

/// A commodity object with everything attached to it, deleted
/// (`DeleteCxObjAll`) when dropped, or when the program ends if it is
/// forgotten (see [`crate::exit`]). It comes from [`CxFilter`],
/// [`CxSender`], [`CxTranslate`], [`CxSignal`] or [`CxCustom`], and from
/// [`Library::RemoveCxObj`]; [`Library::AttachCxObj`] and its relatives move
/// it into another object, which owns it from then on.
///
/// The guard also owns what its objects point to: a filter's input
/// expression, a translator's events, a signaller's signal bit, and a share
/// of the port a sender sends to.
pub struct CxObj<'a> {
    node: NonNull<Node>,
    /// The listed tree; `None` only for the copy in a node that
    /// [`CxObj::attached`] lends, which is never dropped.
    held: Option<crate::exit::Tracked<HeldTree>>,
    library: PhantomData<&'a Library>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for CxObj<'_> {
    fn drop(&mut self) {}
}

/// A tree of commodity objects to delete, listed by [`crate::exit`].
struct HeldTree {
    node: *mut Node,
}

impl Drop for HeldTree {
    fn drop(&mut self) {
        let node = self.node;
        // SAFETY: the state owns the object and all attached to it, none of
        // which is deleted yet; only then is what they pointed to freed.
        unsafe {
            DeleteCxObjAll((*node).base, (*node).object);
            dispose_all(node);
        }
    }
}

impl<'a> CxObj<'a> {
    /// Wraps a commodity object made by the raw `CreateCxObj`, which this
    /// value then owns. `None`, with the object deleted, without memory.
    ///
    /// # Safety
    /// `object` must be a commodity object that is in no list, has nothing
    /// attached to it and that nothing else deletes. Whatever it points to
    /// (a port, a task, input events, a function) must stay valid until
    /// the result is dropped.
    pub unsafe fn from_raw(commodities: &'a Library, object: NonNull<t::CxObj>) -> Option<Self> {
        let Some(listing) = crate::exit::Reserved::new() else {
            // SAFETY: the caller's object, which nothing else deletes.
            unsafe { DeleteCxObj(commodities.as_raw(), object.as_ptr()) };
            return None;
        };
        let node = node(commodities.as_raw());
        // SAFETY: the caller's object; the node is new or NULL.
        unsafe { adopt(commodities, listing, node, object.as_ptr()) }
    }

    /// The object, for raw vector calls. It belongs to the guard.
    pub fn as_raw(&self) -> NonNull<t::CxObj> {
        // SAFETY: a guard's node is live and its object is not NULL.
        unsafe { NonNull::new_unchecked((*self.node.as_ptr()).object) }
    }

    /// Gives up the object and everything attached to it without deleting
    /// them. What the guard kept for them (expressions, events, signal
    /// bits, ports) is never freed.
    ///
    /// # Safety
    /// Something must delete the objects: nothing does at exit. Until then
    /// what they point to stays, for good.
    pub unsafe fn into_raw(self) -> NonNull<t::CxObj> {
        let object = self.as_raw();
        self.unlist();
        object
    }

    /// Takes the tree off the exit list: whoever has its node from here on
    /// deletes it.
    fn unlist(self) {
        if let Some(held) = crate::exit::take!(self, held) {
            core::mem::forget(held.into_inner());
        }
    }

    /// The object behind a handle, if it is attached to this one, at any
    /// depth: what `AttachCxObj`, `EnqueueCxObj` or `InsertCxObj` returned.
    /// `None` for a handle of another tree and for an object that has been
    /// removed or deleted since.
    pub fn attached(&self, co: Attached) -> Option<&CxObj<'a>> {
        // SAFETY: this guard's node is live. A node found is live until it
        // is removed or deleted, which takes the owning guard by value or
        // exclusively; `this` is that node as a guard, never dropped.
        unsafe {
            let node = find(self.node.as_ptr(), co);
            if node.is_null() { None } else { Some(&*(&raw const (*node).this).cast::<CxObj<'a>>()) }
        }
    }
}

/// Puts a new object in its node and lists the tree. `None`, with both
/// freed, if either is NULL.
///
/// # Safety
/// `node` must be NULL or new, with what the object points to already in
/// it; `object` must be NULL or a commodity object of `commodities` that
/// nothing else owns.
unsafe fn adopt<'a>(commodities: &'a Library, listing: crate::exit::Reserved<HeldTree>, node: *mut Node, object: *mut t::CxObj) -> Option<CxObj<'a>> {
    // SAFETY: the caller's; a node without an object is freed with what it
    // kept, and an object without a node is deleted (NULL is accepted). The
    // guard borrows `commodities`, so it cannot outlive the handle's open.
    unsafe {
        let Some(this) = NonNull::new(node) else {
            DeleteCxObj(commodities.as_raw(), object);
            return None;
        };
        if object.is_null() {
            dispose(node);
            return None;
        }
        (*node).object = object;
        let held = listing.list(HeldTree { node }, commodities.parent());
        Some(CxObj { node: this, held: Some(held), library: PhantomData })
    }
}

/// An object that was attached to another: what [`Library::AttachCxObj`],
/// [`Library::EnqueueCxObj`] and [`Library::InsertCxObj`] return. It is a
/// copyable handle that keeps nothing alive; [`CxObj::attached`] of the
/// owning guard gives the object, or `None` once it is gone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Attached {
    node: NonNull<Node>,
    serial: u32,
}

/// A broker from [`Library::CxBroker`], deleted with everything attached to
/// it when dropped, or when the program ends if it is forgotten (see
/// [`crate::exit`]): it is then out of the commodities list and the input
/// stream. It owns its port, which goes after the broker and the last
/// sender that sends to it, with every message still queued replied.
///
/// A broker is used where a `CxObj` is read (`ActivateCxObj`, `AttachCxObj`
/// as the head, [`CxObj::attached`]), but cannot be attached to anything.
pub struct Broker<'a>(CxObj<'a>);

impl<'a> core::ops::Deref for Broker<'a> {
    type Target = CxObj<'a>;
    fn deref(&self) -> &CxObj<'a> { &self.0 }
}

impl Broker<'_> {
    fn port(&self) -> *mut t::MsgPort {
        // SAFETY: the broker's node is live, and its port block as long.
        unsafe { (*self.0.node.as_ptr()).port.as_ref().map_or(core::ptr::null_mut(), |block| block.port) }
    }

    /// The broker's port, for raw vector calls; `None` if it was created
    /// without one. It belongs to the broker.
    pub fn nb_Port(&self) -> Option<NonNull<t::MsgPort>> { NonNull::new(self.port()) }

    /// The signal of the broker's port as a mask, for `Wait`; zero for a
    /// broker without a port.
    pub fn signal_mask(&self) -> t::ULONG {
        // SAFETY: the port is live as long as the broker.
        unsafe { self.port().as_ref() }.map_or(0, |port| 1u32.checked_shl(port.mp_SigBit.into()).unwrap_or(0))
    }

    /// Takes the next message off the broker's port (Exec's `GetMsg`), or
    /// `None` if there is none; it never waits. The message is a command
    /// for the broker or comes from one of its senders: ask
    /// [`Library::CxMsgType`]. It is replied when dropped. Without memory
    /// to list the message the result is `None` and the message stays at
    /// the port.
    pub fn GetMsg(&self) -> Option<CxMsg<'_>> {
        let port = NonNull::new(self.port())?;
        let listing = crate::exit::Reserved::new()?;
        let broker = self.0.held.as_ref()?;
        // SAFETY: the port is live. It has no name and only commodities was
        // given it, so what arrives is a commodity message.
        let message = NonNull::new(unsafe { crate::exec::GetMsg(crate::exec_base(), port.as_ptr()) })?;
        // SAFETY: the message borrows the broker, whose state replies it
        // first if it is forgotten.
        let held = unsafe { listing.list(HeldCxMsg { message: message.cast() }, broker.parent()) };
        Some(CxMsg { held, broker: PhantomData })
    }
}

mod sealed {
    pub trait Sealed {}
    impl Sealed for super::CxObj<'_> {}
    impl Sealed for super::Broker<'_> {}
}

/// A [`CxObj`] or a [`Broker`]: a guard that owns its object and all that
/// is attached to it. No other type implements this.
pub trait Head<'a>: sealed::Sealed {
    /// The guard's object.
    fn head(&self) -> &CxObj<'a>;
}

impl<'a> Head<'a> for CxObj<'a> {
    fn head(&self) -> &CxObj<'a> { self }
}

impl<'a> Head<'a> for Broker<'a> {
    fn head(&self) -> &CxObj<'a> { &self.0 }
}

/// A commodity message from [`Broker::GetMsg`], replied (`ReplyMsg`) when
/// dropped, or before its broker goes if it is forgotten (see
/// [`crate::exit`]). The broker cannot be deleted while it exists.
pub struct CxMsg<'m> {
    held: crate::exit::Tracked<HeldCxMsg>,
    broker: PhantomData<&'m Broker<'m>>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for CxMsg<'_> {
    fn drop(&mut self) {}
}

/// A commodity message to reply, listed by [`crate::exit`] as made from its broker.
struct HeldCxMsg {
    message: NonNull<t::CxMsg>,
}

impl Drop for HeldCxMsg {
    fn drop(&mut self) {
        // SAFETY: received from the port and replied once, here; a commodity
        // message starts with its Exec message.
        unsafe { crate::exec::ReplyMsg(crate::exec_base(), self.message.as_ptr().cast()) };
    }
}

impl CxMsg<'_> {
    /// The message, for raw vector calls. The guard replies to it.
    pub fn as_raw(&self) -> NonNull<t::CxMsg> { self.held.message }
}

/// A chain of input events the program owns, freed when dropped
/// (`FreeIEvents`), or when the program ends if it is forgotten (see
/// [`crate::exit`]): from [`InvertString`] or [`IEvents::new`], for
/// [`Library::AddIEvents`], [`CxTranslate`] and [`Library::SetTranslate`].
/// It holds key, mouse and pointer position events only.
pub struct IEvents<'a> {
    held: crate::exit::Tracked<HeldEvents>,
    library: PhantomData<&'a Library>,
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so what it
// was made from cannot be dropped first and free the state under it.
impl Drop for IEvents<'_> {
    fn drop(&mut self) {}
}

/// A chain of input events to free, listed by [`crate::exit`].
struct HeldEvents {
    /// The first event; never NULL.
    first: *mut t::InputEvent,
}

impl Drop for HeldEvents {
    fn drop(&mut self) {
        // SAFETY: the chain is this state's own and given to nothing.
        unsafe { free_events(self.first) };
    }
}

impl<'a> IEvents<'a> {
    /// Lists a chain, which `listing` was reserved for.
    fn own(commodities: &'a Library, listing: crate::exit::Reserved<HeldEvents>, first: NonNull<t::InputEvent>) -> Self {
        // SAFETY: the value borrows `commodities`, so it cannot outlive the handle's open.
        let held = unsafe { listing.list(HeldEvents { first: first.as_ptr() }, commodities.parent()) };
        Self { held, library: PhantomData }
    }

    /// A chain of copies of `events`, linked in this order; what their
    /// `ie_NextEvent` held is ignored. `None` for no events, without
    /// memory, and if an event is of a class other than `IECLASS_NULL`,
    /// `IECLASS_RAWKEY`, `IECLASS_RAWMOUSE` or `IECLASS_POINTERPOS`: every
    /// other class has or may have an address in `ie_position`
    /// (`ie_EventAddress`) that the receiver of the event would follow.
    ///
    /// The order matters: [`Library::AddIEvents`] adds a chain first event
    /// first, a translator inserts it last event first.
    pub fn new(commodities: &'a Library, events: &[t::InputEvent]) -> Option<Self> {
        if !events.iter().all(|event| plain(event.ie_Class)) {
            return None;
        }
        let listing = crate::exit::Reserved::new()?;
        let mut first = core::ptr::null_mut();
        for event in events.iter().rev() {
            first = link(first, event);
            if first.is_null() {
                return None;
            }
        }
        Some(Self::own(commodities, listing, NonNull::new(first)?))
    }

    /// Wraps a chain obtained elsewhere, which this value then owns. With
    /// no memory to list it the chain is freed and the result is `None`.
    ///
    /// # Safety
    /// Every event must be memory of its own from `AllocVec`, linked
    /// through `ie_NextEvent` to NULL, that nothing else uses or frees. An
    /// event whose class has an `ie_EventAddress` must hold NULL there or
    /// an address that is valid for as long as the chain is in use.
    pub unsafe fn from_raw(commodities: &'a Library, first: NonNull<t::InputEvent>) -> Option<Self> {
        let Some(listing) = crate::exit::Reserved::new() else {
            // SAFETY: the caller's chain, which nothing else uses or frees.
            unsafe { free_events(first.as_ptr()) };
            return None;
        };
        Some(Self::own(commodities, listing, first))
    }

    /// The first event, for raw vector calls. The chain belongs to the guard.
    pub fn as_raw(&self) -> NonNull<t::InputEvent> {
        // SAFETY: a chain has a first event.
        unsafe { NonNull::new_unchecked(self.held.first) }
    }

    /// Gives up the chain without freeing it: each event is to be freed
    /// with the raw `FreeVec`.
    ///
    /// # Safety
    /// Something must free the events: nothing does at exit.
    pub unsafe fn into_raw(self) -> NonNull<t::InputEvent> {
        let first = self.as_raw();
        core::mem::forget(crate::exit::take!(self, held).into_inner());
        first
    }

    /// How many events the chain has: at least one.
    pub fn len(&self) -> usize {
        let (mut count, mut event) = (0, self.held.first);
        while !event.is_null() {
            count += 1;
            // SAFETY: the chain is the guard's own, linked to NULL.
            event = unsafe { (*event).ie_NextEvent };
        }
        count
    }

    /// Always false: a chain has at least one event.
    pub fn is_empty(&self) -> bool { false }

    /// The event at `index`, counted from the first; its `ie_NextEvent` is
    /// the chain's own.
    pub fn get(&self, index: usize) -> Option<&t::InputEvent> {
        let mut event = self.held.first;
        // SAFETY: the chain is the guard's own, linked to NULL.
        unsafe {
            for _ in 0..index {
                if event.is_null() {
                    break;
                }
                event = (*event).ie_NextEvent;
            }
            event.as_ref()
        }
    }

    /// Turns the chain around: the last event becomes the first. A chain
    /// from [`InvertString`] is in the order a translator wants, the
    /// reverse of the one [`Library::AddIEvents`] wants.
    pub fn reverse(&mut self) {
        let (mut event, mut before) = (self.held.first, core::ptr::null_mut());
        // SAFETY: the chain is the guard's own, borrowed exclusively and
        // given to nothing; its links are rewritten in one pass.
        unsafe {
            while !event.is_null() {
                let next = core::mem::replace(&mut (*event).ie_NextEvent, before);
                (before, event) = (event, next);
            }
        }
        self.held.first = before;
    }
}

/// A copy of `event` in memory of its own, with `next` after it; NULL, with
/// the chain at `next` freed, without memory.
fn link(next: *mut t::InputEvent, event: &t::InputEvent) -> *mut t::InputEvent {
    let copy = alloc(size_of::<t::InputEvent>()).cast::<t::InputEvent>();
    // SAFETY: the block is new and large enough, or NULL, in which case the
    // chain so far, which nothing else has, is freed.
    unsafe {
        if copy.is_null() {
            free_events(next);
        } else {
            copy.write(t::InputEvent { ie_NextEvent: next, ..*event });
        }
    }
    copy
}

/// Creates a filter (the C macro `CxFilter`, which is `CreateCxObj` with
/// `CX_FILTER`): an object that passes the input events `description`
/// describes on to the objects attached to it. `None` without memory.
///
/// The description is parsed with [`Library::ParseIX`], with its rules; the
/// filter is given the result and never the text. `None` for
/// `description`, and a description `ParseIX` refuses, make a filter that
/// matches nothing and has `COERR_BADFILTER` in [`Library::CxObjError`].
///
/// ```no_run
/// use amiga_sys::commodities::{CxFilter, CxSender, CxTranslate, NewBroker};
/// use amiga_sys::types as t;
/// let exec = amiga_sys::Exec::open(37)?;
/// let cx = amiga_sys::Commodities::open(37)?;
/// let broker = cx.CxBroker(NewBroker {
///     nb_Name: c"Example",
///     nb_Title: c"Example 1.0",
///     nb_Descr: c"Says when Ctrl Alt E is pressed",
///     nb_Unique: (t::NBU_UNIQUE | t::NBU_NOTIFY) as i16,
///     nb_Flags: 0,
///     nb_Pri: 0,
///     nb_Port: exec.CreateMsgPort(),
/// })?;
/// // What amiga.lib's HotKey() builds: the key is reported and goes no further.
/// let filter = CxFilter(&cx, Some(c"ctrl alt e")).ok_or("no memory")?;
/// cx.AttachCxObj(&filter, CxSender(&cx, &broker, 1).ok_or("no memory")?);
/// cx.AttachCxObj(&filter, CxTranslate(&cx, None).ok_or("no memory")?);
/// if cx.CxObjError(&filter) != 0 {
///     return Err("bad hotkey".into());
/// }
/// cx.AttachCxObj(&broker, filter);
/// cx.ActivateCxObj(&broker, true);
/// loop {
///     if exec.Wait(broker.signal_mask() | t::SIGBREAKF_CTRL_C) & t::SIGBREAKF_CTRL_C != 0 {
///         break;
///     }
///     while let Some(message) = broker.GetMsg() {
///         match (cx.CxMsgType(&message), cx.CxMsgID(&message)) {
///             (t::CXM_IEVENT, 1) => { /* the hotkey */ }
///             (t::CXM_COMMAND, id) if id as u32 == t::CXCMD_KILL => return Ok(()),
///             _ => {}
///         }
///     }
/// }
/// # Ok::<(), Box<dyn core::error::Error>>(())
/// ```
pub fn CxFilter<'a>(commodities: &'a Library, description: Option<&CStr>) -> Option<CxObj<'a>> {
    let listing = crate::exit::Reserved::new()?;
    let node = node(commodities.as_raw());
    // SAFETY: a filter with no description, which is documented to match
    // nothing, keeps no pointer.
    let filter = unsafe { adopt(commodities, listing, node, CreateCxObj(commodities.as_raw(), t::CX_FILTER, 0, 0)) }?;
    if let Some(description) = description {
        // The filter remembers a refused description: `CxObjError`.
        let _ = commodities.SetFilter(&filter, description);
    }
    Some(filter)
}

/// Creates a sender (the C macro `CxSender`, `CreateCxObj` with `CX_SEND`):
/// an object that sends each input event that reaches it to the port of
/// `port`, the program's broker, as a message with this `id`
/// ([`Broker::GetMsg`], [`Library::CxMsgID`]). `None` without memory and
/// for a broker without a port. The port stays until the sender is deleted.
pub fn CxSender<'a>(commodities: &'a Library, port: &Broker<'a>, id: t::LONG) -> Option<CxObj<'a>> {
    // SAFETY: the broker's node is live.
    let block = unsafe { (*port.0.node.as_ptr()).port };
    if block.is_null() {
        return None;
    }
    let listing = crate::exit::Reserved::new()?;
    let node = node(commodities.as_raw());
    // SAFETY: the port block is live, and with one more user stays so until
    // the node of the sender is freed, after the sender. A node that could
    // not be had takes no share.
    unsafe {
        if !node.is_null() {
            (*block).users += 1;
            (*node).port = block;
        }
        adopt(commodities, listing, node, CreateCxObj(commodities.as_raw(), t::CX_SEND, (*block).port as t::LONG, id))
    }
}

/// Creates a signaller (the C macro `CxSignal`, `CreateCxObj` with
/// `CX_SIGNAL`): an object that sends the calling task `signal` for each
/// input event that reaches it. Take [`SignalBit::mask`] for `Wait` first:
/// the signal bit is moved in and freed after the object, by the calling
/// task. `None`, with the signal freed, without memory.
///
/// [`SignalBit::mask`]: crate::exec::SignalBit::mask
pub fn CxSignal<'a>(commodities: &'a Library, signal: crate::exec::SignalBit<'a>) -> Option<CxObj<'a>> {
    let listing = crate::exit::Reserved::new()?;
    // SAFETY: the node frees the signal after the object, also at exit as
    // part of its tree, or it is freed below.
    let (node, number) = (node(commodities.as_raw()), unsafe { signal.into_raw() } as t::BYTE);
    // SAFETY: the signal is allocated in the calling task, which the node
    // notes: it frees the signal after the object only in that task, and
    // the guard cannot leave it. Without a node it is freed here.
    unsafe {
        let task = crate::exec::FindTask(crate::exec_base(), core::ptr::null());
        if node.is_null() {
            crate::exec::FreeSignal(crate::exec_base(), number);
        } else {
            ((*node).signal, (*node).task) = (number, task);
        }
        adopt(commodities, listing, node, CreateCxObj(commodities.as_raw(), t::CX_SIGNAL, task as t::LONG, number.into()))
    }
}

/// Creates a translator (the C macro `CxTranslate`, `CreateCxObj` with
/// `CX_TRANSLATE`): an object that replaces each input event that reaches
/// it with the events of `ie`, last event first, or with nothing for
/// `None`. The chain is moved in and freed after the object. `None`
/// without memory.
///
/// Observed with version 45, not documented: the new events go on to the
/// objects after the translator in its own list, and then leave the
/// broker; a filter further down the broker's list does not see them.
pub fn CxTranslate<'a>(commodities: &'a Library, ie: Option<IEvents<'a>>) -> Option<CxObj<'a>> {
    let listing = crate::exit::Reserved::new()?;
    let node = node(commodities.as_raw());
    // SAFETY: the node frees the chain after the object, also at exit as
    // part of its tree, or it is freed below.
    let events = ie.map_or(core::ptr::null_mut(), |ie| unsafe { ie.into_raw() }.as_ptr());
    // SAFETY: the chain is NULL or a guard's, ended by NULL; the node keeps
    // it unchanged until the object is deleted, or it is freed here.
    unsafe {
        if node.is_null() {
            free_events(events);
        } else {
            (*node).events = events;
        }
        adopt(commodities, listing, node, CreateCxObj(commodities.as_raw(), t::CX_TRANSLATE, events as t::LONG, 0))
    }
}

/// Creates a custom object (the C macro `CxCustom`, `CreateCxObj` with
/// `CX_CUSTOM`): an object that calls `action` with each commodity message
/// that reaches it. `None` without memory.
///
/// # Safety
/// `action` runs as part of the input handler's task, not of the program:
/// it must be code that may run there (no DOS, nothing that waits, a few
/// hundred bytes of stack, no panic) and must stay loaded until the object
/// is deleted. The Autodoc says that it "will be passed a pointer to the
/// actual commodities message" and not how; `CxMsgID` of that message is
/// `id`. Inside it the raw `CxMsgType`, `CxMsgData`, `DivertCxMsg`,
/// `RouteCxMsg` and `DisposeCxMsg` apply to that message, and to no other.
pub unsafe fn CxCustom<'a>(commodities: &'a Library, action: t::PFL, id: t::LONG) -> Option<CxObj<'a>> {
    let listing = crate::exit::Reserved::new()?;
    let node = node(commodities.as_raw());
    // SAFETY: the caller answers for the function.
    unsafe { adopt(commodities, listing, node, CreateCxObj(commodities.as_raw(), t::CX_CUSTOM, action.map_or(0, |action| action as usize as t::LONG), id)) }
}

/// Makes the input events that would type `str` (amiga.lib's
/// `InvertString`), with the key map `km` or the system's default one. The
/// string holds characters, the escapes `\n` and `\r` (both a CR), `\t` (Tab)
/// and `\\`, and input descriptions as for [`Library::ParseIX`] in angle
/// brackets: `abc<alt f1>\nhi there.`
///
/// As in C, the chain is in reverse order: its first event is the last
/// character. That is what [`CxTranslate`] and [`Library::SetTranslate`]
/// want; for [`Library::AddIEvents`] call [`IEvents::reverse`] first.
///
/// `None` for an empty string, without memory, for a character the key
/// map cannot type (`InvertKeyMap` fails), any other escape, a `<` without
/// its `>`, a description `ParseIX` refuses, and a description of a class
/// other than a key, a mouse report or a pointer position. This function
/// is written here from the Autodoc and does not call amiga.lib, whose
/// function changes the string it is given while it works and may return a
/// chain for a string it could not convert.
///
/// ```no_run
/// use amiga_sys::commodities::InvertString;
/// let cx = amiga_sys::Commodities::open(37)?;
/// let mut events = InvertString(&cx, c"Hello\n", None).ok_or("cannot be typed")?;
/// events.reverse();
/// cx.AddIEvents(&events);
/// # Ok::<(), Box<dyn core::error::Error>>(())
/// ```
pub fn InvertString<'a>(commodities: &'a Library, str: &CStr, km: Option<crate::keymap::KeyMap<'_>>) -> Option<IEvents<'a>> {
    let listing = crate::exit::Reserved::new()?;
    let (bytes, km) = (str.to_bytes(), km.map_or(core::ptr::null(), |km| km.as_raw().as_ptr().cast_const()));
    let (mut first, mut at) = (core::ptr::null_mut(), 0);
    while at < bytes.len() {
        // SAFETY: all zero is an input event of class IECLASS_NULL.
        let mut event: t::InputEvent = unsafe { core::mem::zeroed() };
        let converted = match bytes[at] {
            b'<' => bytes[at..].iter().position(|&byte| byte == b'>').and_then(|length| {
                let ix = parse(commodities, &bytes[at + 1..at + length]).ok().filter(|ix| plain(ix.ix_Class))?;
                (event.ie_Class, event.ie_Code, event.ie_Qualifier) = (ix.ix_Class, ix.ix_Code, ix.ix_Qualifier);
                Some(length + 1)
            }),
            b'\\' => match bytes.get(at + 1) {
                Some(b'n' | b'r') => Some((2, b'\r')),
                Some(b't') => Some((2, b'\t')),
                Some(b'\\') => Some((2, b'\\')),
                _ => None,
            }
            .and_then(|(length, character)| invert(commodities, character, &mut event, km).then_some(length)),
            character => invert(commodities, character, &mut event, km).then_some(1),
        };
        let Some(length) = converted else {
            // SAFETY: the chain so far is this function's own.
            unsafe { free_events(first) };
            return None;
        };
        first = link(first, &event);
        if first.is_null() {
            return None;
        }
        at += length;
    }
    Some(IEvents::own(commodities, listing, NonNull::new(first)?))
}

/// `InvertKeyMap` for one character into a cleared event.
fn invert(commodities: &Library, character: u8, event: &mut t::InputEvent, km: *const t::KeyMap) -> bool {
    // SAFETY: the event is writable and cleared, which the vector needs
    // before V40; the key map is NULL or valid by its guard.
    unsafe { InvertKeyMap(commodities.as_raw(), character.into(), event, km) != 0 }
}

/// [`Library::ParseIX`] for bytes without a NUL.
fn parse(commodities: &Library, description: &[u8]) -> Result<t::IX, IxError> {
    let copy = alloc(description.len() + 1);
    if copy.is_null() {
        return Err(IxError::NoMemory);
    }
    let mut ix = BLANK;
    // SAFETY: the block holds the bytes and, cleared, a NUL after them; the
    // bytes come from a C string and hold no other. It is freed once.
    unsafe {
        copy.copy_from_nonoverlapping(description.as_ptr(), description.len());
        let result = commodities.ParseIX(CStr::from_ptr(copy.cast()), &mut ix);
        free(copy);
        result.map(|()| ix)
    }
}

/// Frees a chain of input events (amiga.lib's `FreeIEvents`), as dropping
/// it does.
pub fn FreeIEvents(events: IEvents<'_>) {
    drop(events);
}

impl Library {
    /// Fills an input expression from a description such as
    /// `"ctrl alt f1"` (`ParseIX`), `ix_Version` included. On an error
    /// the expression is left as it was.
    ///
    /// The vector returns 0 for every description it can read to its end,
    /// also for one of a key event that names no key, such as `"alt"` or
    /// `"alt ,"` (a comma separates, like a blank): the expression then has
    /// key code 0, the key left of `1`. This method refuses those with
    /// [`IxError::NoKey`]. It tells them from a description of that key by
    /// parsing once more with a key name appended, which the vector
    /// refuses if there was a key already. Observed with version 45, not
    /// documented: an empty description gives -2 ([`IxError::Empty`]).
    ///
    /// ```no_run
    /// use amiga_sys::types as t;
    /// let commodities = amiga_sys::Commodities::open(37)?;
    /// let mut ix = t::IX { ix_Version: 0, ix_Class: 0, ix_Code: 0, ix_CodeMask: 0, ix_Qualifier: 0, ix_QualMask: 0, ix_QualSame: 0 };
    /// commodities.ParseIX(c"ctrl alt f1", &mut ix)?;
    /// assert_eq!(ix.ix_Code, 0x50);
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn ParseIX(&self, description: &CStr, ix: &mut t::IX) -> Result<(), IxError> {
        let mut parsed = BLANK;
        // SAFETY: the description is NUL-terminated and the expression,
        // which holds no pointers, is writable.
        match unsafe { ParseIX(self.as_raw(), description.as_ptr().cast(), &mut parsed) } {
            0 => {}
            -1 => return Err(IxError::TokensAfterEnd),
            -2 => return Err(IxError::Empty),
            code => return Err(IxError::Code(code)),
        }
        if u32::from(parsed.ix_Class) == t::IECLASS_RAWKEY && u32::from(parsed.ix_Code) & !t::IECODE_UP_PREFIX == 0 {
            const KEY: &[u8] = b" f1\0";
            let length = description.to_bytes().len();
            let probe = alloc(length + KEY.len());
            if probe.is_null() {
                return Err(IxError::NoMemory);
            }
            // SAFETY: the block holds the description and the key name with
            // its NUL after it, and is freed once.
            let named = unsafe {
                probe.copy_from_nonoverlapping(description.as_ptr().cast(), length);
                probe.add(length).copy_from_nonoverlapping(KEY.as_ptr(), KEY.len());
                let named = ParseIX(self.as_raw(), probe, &mut BLANK.clone());
                free(probe);
                named
            };
            if named == 0 {
                return Err(IxError::NoKey);
            }
        }
        parsed.ix_Version = t::IX_VERSION as u8;
        *ix = parsed;
        Ok(())
    }

    /// Creates a broker (`CxBroker`): the object that stands for the
    /// program in the commodities list and in Exchange. It is created
    /// inactive: attach the program's objects, then
    /// [`Library::ActivateCxObj`]. The broker is deleted, with everything
    /// attached to it, when the result is dropped, or when the program ends
    /// if it is forgotten. On an error the port is deleted. See
    /// [`CxFilter`] for an example.
    pub fn CxBroker<'a>(&'a self, nb: NewBroker<'_, 'a>) -> Result<Broker<'a>, BrokerError> {
        if nb.nb_Name.to_bytes().len() >= t::CBD_NAMELEN as usize {
            return Err(BrokerError::NameTooLong);
        }
        let listing = crate::exit::Reserved::new().ok_or(BrokerError::SysErr)?;
        let node = node(self.as_raw());
        if node.is_null() {
            return Err(BrokerError::SysErr);
        }
        let mut port = core::ptr::null_mut();
        if let Some(given) = nb.nb_Port {
            let block = alloc(size_of::<Port>()).cast::<Port>();
            if block.is_null() {
                // SAFETY: the node is new and holds nothing.
                unsafe { dispose(node) };
                return Err(BrokerError::SysErr);
            }
            // SAFETY: the broker's port block deletes the port with its last share.
            port = unsafe { given.into_raw() }.as_ptr();
            // SAFETY: both blocks are new; the node has the port's one share.
            unsafe {
                block.write(Port { port, users: 1 });
                (*node).port = block;
            }
        }
        let new = t::NewBroker {
            nb_Version: t::NB_VERSION as t::BYTE,
            nb_Name: nb.nb_Name.as_ptr().cast_mut().cast(),
            nb_Title: nb.nb_Title.as_ptr().cast_mut().cast(),
            nb_Descr: nb.nb_Descr.as_ptr().cast_mut().cast(),
            nb_Unique: nb.nb_Unique & (t::NBU_UNIQUE | t::NBU_NOTIFY) as t::WORD,
            nb_Flags: nb.nb_Flags & t::COF_SHOW_HIDE as t::WORD,
            nb_Pri: nb.nb_Pri,
            nb_Port: port,
            nb_ReservedChannel: 0,
        };
        let mut error = 0;
        // SAFETY: the NewBroker has the current version and three
        // NUL-terminated strings, copied during the call; its port is NULL
        // or one the node keeps until after the broker and its senders.
        // Without a broker the node is freed, and the port with it.
        match unsafe { adopt(self, listing, node, CxBroker(self.as_raw(), &new, &mut error)) } {
            Some(broker) => Ok(Broker(broker)),
            None => Err(match error as u32 {
                t::CBERR_SYSERR => BrokerError::SysErr,
                t::CBERR_DUP => BrokerError::Dup,
                t::CBERR_VERSION => BrokerError::Version,
                _ => BrokerError::Code(error),
            }),
        }
    }

    /// Switches an object on or off (`ActivateCxObj`) and returns whether
    /// it was on. An object that is off passes messages on untouched. Every
    /// object but a broker is created on.
    pub fn ActivateCxObj(&self, co: &CxObj<'_>, flag: bool) -> bool {
        // SAFETY: a guard's object is live.
        unsafe { ActivateCxObj(self.as_raw(), co.as_raw().as_ptr(), flag.into()) != 0 }
    }

    /// Deletes an object (`DeleteCxObj`). An object that has others
    /// attached is deleted with them, as by `DeleteCxObjAll`: the Autodoc
    /// does not say what becomes of them otherwise.
    pub fn DeleteCxObj(&self, co: CxObj<'_>) {
        let node = co.node.as_ptr();
        // SAFETY: the guard owns the live object, which has nothing
        // attached; it is given up, deleted once and its node freed. One
        // with objects attached is dropped, which deletes them all.
        unsafe {
            if (*node).child.is_null() {
                co.unlist();
                DeleteCxObj(self.as_raw(), (*node).object);
                dispose(node);
            }
        }
    }

    /// Deletes an object or a broker with everything attached to it
    /// (`DeleteCxObjAll`), as dropping it does.
    pub fn DeleteCxObjAll<'a>(&self, co: impl Head<'a>) {
        drop(co);
    }

    /// The type of an object (`CxObjType`): `CX_FILTER`, `CX_SEND`, ...
    pub fn CxObjType(&self, co: &CxObj<'_>) -> t::ULONG {
        // SAFETY: a guard's object is live.
        unsafe { CxObjType(self.as_raw(), co.as_raw().as_ptr()) }
    }

    /// The errors an object has collected (`CxObjError`), as `COERR_`
    /// bits: `COERR_BADFILTER` for a filter with no or a bad description,
    /// `COERR_BADTYPE` after a call that is not for this type of object.
    pub fn CxObjError(&self, co: &CxObj<'_>) -> t::LONG {
        // SAFETY: a guard's object is live.
        unsafe { CxObjError(self.as_raw(), co.as_raw().as_ptr()) }
    }

    /// Clears the errors an object has collected (`ClearCxObjError`).
    /// Returns false and clears nothing while `COERR_BADFILTER` is among
    /// them: the Autodoc warns that clearing it "will fool commodities
    /// into thinking the filter is OK". Set a valid filter instead.
    pub fn ClearCxObjError(&self, co: &CxObj<'_>) -> bool {
        let clear = self.CxObjError(co) as u32 & t::COERR_BADFILTER == 0;
        if clear {
            // SAFETY: a guard's object is live and its filter is not bad.
            unsafe { ClearCxObjError(self.as_raw(), co.as_raw().as_ptr()) };
        }
        clear
    }

    /// Sets the priority [`Library::EnqueueCxObj`] goes by (`SetCxObjPri`)
    /// and returns the previous one; `None` before V38, which returns
    /// none. An object that is in a list already stays where it is.
    pub fn SetCxObjPri(&self, co: &CxObj<'_>, pri: t::BYTE) -> Option<t::BYTE> {
        // SAFETY: a guard's object is live and the priority in range.
        let old = unsafe { SetCxObjPri(self.as_raw(), co.as_raw().as_ptr(), pri.into()) };
        (self.version() >= 38).then_some(old as t::BYTE)
    }

    /// Takes `co` into the list of `headObj`.
    fn take(&self, headObj: &CxObj<'_>, co: CxObj<'_>) -> (*mut t::CxObj, *mut t::CxObj, Attached) {
        let (head, node) = (headObj.node.as_ptr(), co.node.as_ptr());
        co.unlist();
        // SAFETY: both nodes are live; the one given up is in no list, and
        // from here on is found, and freed, through its new parent.
        unsafe {
            ((*node).parent, (*node).next) = (head, (*head).child);
            (*head).child = node;
            ((*head).object, (*node).object, Attached { node: NonNull::new_unchecked(node), serial: (*node).serial })
        }
    }

    /// Attaches `co` to the end of the list of `headObj` (`AttachCxObj`),
    /// which owns it from then on: it is deleted with `headObj`. The
    /// result finds it again: [`CxObj::attached`].
    pub fn AttachCxObj<'a>(&self, headObj: &CxObj<'a>, co: CxObj<'a>) -> Attached {
        let (head, object, attached) = self.take(headObj, co);
        // SAFETY: both objects are live and `object` was in no list.
        unsafe { AttachCxObj(self.as_raw(), head, object) };
        attached
    }

    /// Puts `co` in the list of `headObj` by its priority (`EnqueueCxObj`,
    /// [`Library::SetCxObjPri`]): before the first object of a lower one.
    /// `headObj` owns it from then on, as with [`Library::AttachCxObj`].
    pub fn EnqueueCxObj<'a>(&self, headObj: &CxObj<'a>, co: CxObj<'a>) -> Attached {
        let (head, object, attached) = self.take(headObj, co);
        // SAFETY: both objects are live and `object` was in no list.
        unsafe { EnqueueCxObj(self.as_raw(), head, object) };
        attached
    }

    /// Puts `co` in the list of `headObj` after `pred`, or first for
    /// `None` (`InsertCxObj`). `headObj` owns it from then on, as with
    /// [`Library::AttachCxObj`]. If `pred` is not an object in the list of
    /// `headObj` itself, nothing is done and `co` comes back.
    pub fn InsertCxObj<'a>(&self, headObj: &CxObj<'a>, co: CxObj<'a>, pred: Option<Attached>) -> Result<Attached, CxObj<'a>> {
        let mut after = core::ptr::null_mut();
        if let Some(pred) = pred {
            // SAFETY: the head's node is live; a node found in its tree is
            // live, and its parent says whose list its object is in.
            match unsafe { find(headObj.node.as_ptr(), pred).as_ref() } {
                Some(node) if node.parent == headObj.node.as_ptr() => after = node.object,
                _ => return Err(co),
            }
        }
        let (head, object, attached) = self.take(headObj, co);
        // SAFETY: the objects are live, `object` was in no list and `after`
        // is NULL or in the list of `head`.
        unsafe { InsertCxObj(self.as_raw(), head, object, after) };
        Ok(attached)
    }

    /// Takes an object out of the list it is in (`RemoveCxObj`) and returns
    /// it, with what is attached to it, as a guard of its own, to delete or
    /// attach again. `headObj` is the guard that owns it: the object, or
    /// broker, it is attached to at any depth. `None` if `co` is not
    /// attached to `headObj`, and, with nothing done, without memory to
    /// list the result.
    pub fn RemoveCxObj<'a>(&'a self, headObj: &mut impl Head<'a>, co: Attached) -> Option<CxObj<'a>> {
        // SAFETY: the head's node is live and borrowed exclusively, so no
        // reference to an attached object exists. The node found is taken
        // out of its parent's list, as its object is out of the library's.
        // The result borrows this handle, so it cannot outlive its open.
        unsafe {
            let node = NonNull::new(find(headObj.head().node.as_ptr(), co))?;
            let listing = crate::exit::Reserved::new()?;
            let mut link = &raw mut (*(*node.as_ptr()).parent).child;
            while *link != node.as_ptr() {
                link = &raw mut (**link).next;
            }
            *link = (*node.as_ptr()).next;
            ((*node.as_ptr()).parent, (*node.as_ptr()).next) = (core::ptr::null_mut(), core::ptr::null_mut());
            RemoveCxObj(self.as_raw(), (*node.as_ptr()).object);
            let held = listing.list(HeldTree { node: node.as_ptr() }, self.parent());
            Some(CxObj { node, held: Some(held), library: PhantomData })
        }
    }

    /// Gives a translator other events to replace input with
    /// (`SetTranslate`), last event first, or none: it then swallows what
    /// reaches it. The chain is moved in; the one it replaces is freed.
    /// For an object that is no translator the library notes
    /// `COERR_BADTYPE`.
    pub fn SetTranslate<'a>(&self, translator: &CxObj<'a>, events: Option<IEvents<'a>>) {
        let node = translator.node.as_ptr();
        // SAFETY: the node frees the chain after the object, also at exit
        // as part of its tree.
        let events = events.map_or(core::ptr::null_mut(), |events| unsafe { events.into_raw() }.as_ptr());
        // SAFETY: the object is live and the chain NULL or a guard's; the
        // node keeps it unchanged until the object is deleted or given
        // another. The chain replaced is the node's and is freed after the
        // call, when the object no longer has it.
        unsafe {
            SetTranslate(self.as_raw(), (*node).object, events);
            free_events(core::mem::replace(&mut (*node).events, events));
        }
    }

    /// Gives a filter another description of the input events it passes
    /// on (`SetFilter`). The description is parsed with
    /// [`Library::ParseIX`], with its rules, and the filter given the
    /// result. One that `ParseIX` refuses leaves a filter that matches
    /// nothing, with `COERR_BADFILTER` in [`Library::CxObjError`]; that
    /// error is returned.
    pub fn SetFilter(&self, filter: &CxObj<'_>, text: &CStr) -> Result<(), IxError> {
        let mut ix = t::IX { ix_Version: 0, ..BLANK };
        let parsed = self.ParseIX(text, &mut ix);
        // A refused description leaves `ix` with a version the library
        // does not know, which is documented to give COERR_BADFILTER.
        self.SetFilterIX(filter, &ix);
        parsed
    }

    /// Gives a filter an input expression to match input events with
    /// (`SetFilterIX`). The expression is copied. One whose `ix_Version`
    /// is not `IX_VERSION` leaves a filter that matches nothing, with
    /// `COERR_BADFILTER` in [`Library::CxObjError`]; for an object that is
    /// no filter the library notes `COERR_BADTYPE`.
    pub fn SetFilterIX(&self, filter: &CxObj<'_>, ix: &t::IX) {
        let node = filter.node.as_ptr();
        // SAFETY: the object is live. The copy is in the node, in the place
        // the filter was not given last, and stays there unchanged until
        // the object is deleted or has been given the other one.
        unsafe {
            let next = 1 - (*node).current;
            let copy = &raw mut (*node).ix[next];
            copy.write(*ix);
            SetFilterIX(self.as_raw(), (*node).object, copy);
            (*node).current = next;
        }
    }

    /// The type of a message (`CxMsgType`): `CXM_IEVENT` from a sender,
    /// `CXM_COMMAND` for a command to the broker.
    pub fn CxMsgType(&self, cxm: &CxMsg<'_>) -> t::ULONG {
        // SAFETY: the message was received and is not replied yet.
        unsafe { CxMsgType(self.as_raw(), cxm.as_raw().as_ptr()) }
    }

    /// The input event of a message from a sender (`CxMsgData`); `None`
    /// for a message of another type than `CXM_IEVENT`. The addresses in
    /// the event are not the program's to follow, and before V40
    /// `ie_EventAddress` is not reliable at all.
    pub fn CxMsgData<'m>(&self, cxm: &'m CxMsg<'_>) -> Option<&'m t::InputEvent> {
        if self.CxMsgType(cxm) != t::CXM_IEVENT {
            return None;
        }
        // SAFETY: the message is not NULL, received and not replied yet;
        // the data of a CXM_IEVENT message is an InputEvent, valid until
        // the reply, which needs the guard back.
        unsafe { CxMsgData(self.as_raw(), cxm.as_raw().as_ptr()).cast::<t::InputEvent>().as_ref() }
    }

    /// The ID of a message (`CxMsgID`): the one its sender was created
    /// with, or the `CXCMD_` command of a `CXM_COMMAND` message.
    pub fn CxMsgID(&self, cxm: &CxMsg<'_>) -> t::LONG {
        // SAFETY: the message was received and is not replied yet.
        unsafe { CxMsgID(self.as_raw(), cxm.as_raw().as_ptr()) }
    }

    /// Puts copies of the events in the input stream of the whole system
    /// (`AddIEvents`), first event first, as if the user had made them.
    pub fn AddIEvents(&self, events: &IEvents<'_>) {
        // SAFETY: the chain is a guard's: linked to NULL, valid during the
        // call, with no event of class IECLASS_NEWPOINTERPOS, the one whose
        // data the vector does not copy before V40.
        unsafe { AddIEvents(self.as_raw(), events.as_raw().as_ptr()) };
    }
}

impl V38<'_> {
    /// True if the input event matches the input expression (`MatchIX`),
    /// as a filter with that expression would find. Class, code and
    /// qualifier of the event are what is compared (the Autodoc does not
    /// say which fields are read: the vector is given a copy with these
    /// alone). False, without a call, for an expression whose `ix_Version`
    /// is not `IX_VERSION`.
    pub fn MatchIX(&self, event: &t::InputEvent, ix: &t::IX) -> bool {
        if u32::from(ix.ix_Version) != t::IX_VERSION {
            return false;
        }
        // SAFETY: all zero is an input event with no addresses in it.
        let mut copy: t::InputEvent = unsafe { core::mem::zeroed() };
        (copy.ie_Class, copy.ie_Code, copy.ie_Qualifier) = (event.ie_Class, event.ie_Code, event.ie_Qualifier);
        // SAFETY: both are readable during the call; the expression has
        // its version and the event points nowhere.
        unsafe { MatchIX(self.as_raw(), &copy, ix) != 0 }
    }
}
