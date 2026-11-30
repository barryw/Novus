//! ReAction class libraries and owned BOOPSI objects.
#![doc = include_str!("guide.md")]
#![no_std]
#![deny(missing_docs)]

extern crate alloc;

use alloc::vec::Vec;
use amiga_core::Library;
use amiga_sys::{button, checkbox, chooser, clicktab, graphics, intuition, label, layout, listbrowser, radiobutton, string, types as t, utility, window};
use core::{cell::{OnceCell, RefCell}, ffi::CStr, ptr::{self, null, NonNull}};

mod flow;
mod labels;
mod nodes;
pub use flow::{Flow, Sections, Step};
use labels::OwnedLabels;
use nodes::{NodeKind, NodeList};

/// Builds one NDK tag item from a tag ID and its 32-bit value.
///
/// Pointer-valued tags remain the caller's responsibility; append `TAG_DONE`
/// when passing a slice to a raw NDK function.
pub const fn tag(name: u32, data: u32) -> t::TagItem {
    t::TagItem {
        ti_Tag: name,
        ti_Data: data,
    }
}

/// Class libraries stay open while any object built from them exists.
pub struct Reaction {
    _window: Library,
    _layout: Library,
    _button: Library,
    _checkbox: Library,
    _chooser: Library,
    _clicktab: Library,
    _listbrowser: Library,
    _radiobutton: OnceCell<Option<Library>>,
    _string: Library,
    _label: Library,
    _utility: Library,
    _graphics: Library,
    _intuition: Library,
}

/// A locked public screen. Keep this guard alive while a window using its
/// pointer through `WA_PubScreen` exists.
pub struct PublicScreen<'a> {
    reaction: &'a Reaction,
    screen: NonNull<t::Screen>,
}

impl PublicScreen<'_> {
    /// Returns the screen width in pixels.
    pub fn width(&self) -> u32 { unsafe { self.screen.as_ref().Width.max(0) as u32 } }

    /// Returns the screen height in pixels.
    pub fn height(&self) -> u32 { unsafe { self.screen.as_ref().Height.max(0) as u32 } }

    /// Returns the title bar height in pixels.
    pub fn bar_height(&self) -> u32 { unsafe { self.screen.as_ref().BarHeight.max(0) as u32 } }

    /// Returns pointer for `WA_PubScreen`. Keep this guard alive until window
    /// and all objects retaining this pointer have been disposed.
    pub fn as_ptr(&self) -> *mut t::Screen { self.screen.as_ptr() }
}

impl Drop for PublicScreen<'_> {
    fn drop(&mut self) {
        // SAFETY: LockPubScreen returned this pointer and the lock is still held.
        unsafe { intuition::UnlockPubScreen(self.reaction.intuition(), null(), self.screen.as_ptr()) };
    }
}

impl Reaction {
    /// Opens required ReAction class libraries for this context.
    ///
    /// Returns the name of the first unavailable class library. The radio
    /// button class is opened lazily on first use.
    pub fn open() -> Result<Self, &'static CStr> {
        let intuition = Library::open(intuition::NAME, 47).ok_or(intuition::NAME)?;
        let graphics = Library::open(graphics::NAME, 39).ok_or(graphics::NAME)?;
        let utility = Library::open(utility::NAME, 39).ok_or(utility::NAME)?;
        Ok(Self {
            _window: Library::open(window::NAME, 45).ok_or(window::NAME)?,
            _layout: Library::open(c"gadgets/layout.gadget", 45).ok_or(c"gadgets/layout.gadget")?,
            _button: Library::open(c"gadgets/button.gadget", 45).ok_or(c"gadgets/button.gadget")?,
            _checkbox: Library::open(c"gadgets/checkbox.gadget", 45).ok_or(c"gadgets/checkbox.gadget")?,
            _chooser: Library::open(c"gadgets/chooser.gadget", 45).ok_or(c"gadgets/chooser.gadget")?,
            _clicktab: Library::open(c"gadgets/clicktab.gadget", 45).ok_or(c"gadgets/clicktab.gadget")?,
            _listbrowser: Library::open(c"gadgets/listbrowser.gadget", 45).ok_or(c"gadgets/listbrowser.gadget")?,
            _radiobutton: OnceCell::new(),
            _string: Library::open(c"gadgets/string.gadget", 45).ok_or(c"gadgets/string.gadget")?,
            _label: Library::open(c"images/label.image", 45).ok_or(c"images/label.image")?,
            _utility: utility,
            _graphics: graphics,
            _intuition: intuition,
        })
    }

    fn intuition(&self) -> intuition::Base {
        self._intuition.raw().cast()
    }

    /// Locks the default public screen until the returned guard is dropped.
    ///
    /// Use its dimensions to fit windows to small Amiga displays. If a window
    /// receives [`PublicScreen::as_ptr`] through `WA_PubScreen`, drop the
    /// window before this guard.
    pub fn lock_public_screen(&self) -> Option<PublicScreen<'_>> {
        // SAFETY: this context owns a live intuition.library base; null selects
        // the default public screen.
        let screen = unsafe { intuition::LockPubScreen(self.intuition(), null()) };
        Some(PublicScreen { reaction: self, screen: NonNull::new(screen)? })
    }

    fn radio_base(&self) -> Option<radiobutton::Base> {
        self._radiobutton
            .get_or_init(|| Library::open(c"gadgets/radiobutton.gadget", 45))
            .as_ref()
            .map(Library::raw)
    }

    /// Returns a class pointer for one of the libraries owned by this context.
    ///
    /// The pointer remains valid only while this context is alive.
    pub fn class(&self, name: &CStr) -> Option<*mut t::IClass> {
        // SAFETY: corresponding class library remains open for self's lifetime.
        let class = unsafe {
            if name == window::NAME {
                window::WINDOW_GetClass(self._window.raw())
            } else if name == layout::NAME {
                layout::LAYOUT_GetClass(self._layout.raw())
            } else if name == button::NAME {
                button::BUTTON_GetClass(self._button.raw())
            } else if name == checkbox::NAME {
                checkbox::CHECKBOX_GetClass(self._checkbox.raw())
            } else if name == chooser::NAME {
                chooser::CHOOSER_GetClass(self._chooser.raw())
            } else if name == clicktab::NAME {
                clicktab::CLICKTAB_GetClass(self._clicktab.raw())
            } else if name == listbrowser::NAME {
                listbrowser::LISTBROWSER_GetClass(self._listbrowser.raw())
            } else if name == radiobutton::NAME {
                radiobutton::RADIOBUTTON_GetClass(self.radio_base()?)
            } else if name == string::NAME {
                string::STRING_GetClass(self._string.raw())
            } else if name == label::NAME {
                label::LABEL_GetClass(self._label.raw())
            } else if name == c"page.gadget" {
                layout::PAGE_GetClass(self._layout.raw())
            } else {
                return None;
            }
        };
        (!class.is_null()).then_some(class.cast())
    }

    /// Creates an owned BOOPSI object from a class name and tag list.
    ///
    /// # Safety
    /// Pointer-valued tags must remain valid for the NDK-defined lifetime.
    /// Child objects passed through ownership tags must already be disarmed.
    pub unsafe fn new_object<'a>(
        &'a self,
        class: &CStr,
        tags: &[t::TagItem],
    ) -> Option<Object<'a>> {
        let ptr = unsafe {
            intuition::NewObjectA(self.intuition(), self.class(class)?, null(), tags.as_ptr())
        };
        (!ptr.is_null()).then_some(Object {
            reaction: self,
            ptr,
            labels: RefCell::new(Vec::new()),
            nodes: RefCell::new(Vec::new()),
        })
    }

    /// Creates a window and transfers layout ownership to it.
    ///
    /// # Safety
    /// Pointer-valued tags other than `WINDOW_Layout` must remain valid for
    /// their NDK-defined lifetime. Do not pass `WINDOW_Layout` yourself.
    pub unsafe fn new_window<'a>(&'a self, layout: Object<'a>, tags: &[t::TagItem]) -> Option<Object<'a>> {
        if !layout.belongs_to(self) { return None; }
        let mut all = Vec::with_capacity(tags.len() + 2);
        for item in tags {
            if item.ti_Tag == t::TAG_DONE { break; }
            if item.ti_Tag == t::WINDOW_Layout { return None; }
            all.push(tag(item.ti_Tag, item.ti_Data));
        }
        all.push(tag(t::WINDOW_Layout, layout.raw() as u32));
        all.push(tag(t::TAG_DONE, 0));
        // SAFETY: caller upholds pointer-valued tags; layout is live here.
        let window = unsafe { self.new_object(window::NAME, &all) }?;
        layout.adopt_into(&window);
        Some(window)
    }

    /// Creates a layout group; `vertical = false` arranges children in a row.
    pub fn group(&self, vertical: bool) -> Option<Object<'_>> {
        let tags = [
            tag(t::LAYOUT_Orientation, if vertical { t::LAYOUT_ORIENT_VERT } else { t::LAYOUT_ORIENT_HORIZ }),
            tag(t::LAYOUT_SpaceInner, 1),
            tag(t::LAYOUT_SpaceOuter, 0),
            tag(t::LAYOUT_ShrinkWrap, 1),
            tag(t::LAYOUT_VertAlignment, t::LALIGN_TOP),
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: all tags are integer values.
        unsafe { self.new_object(layout::NAME, &tags) }
    }

    /// Creates a button whose release events carry `id`.
    pub fn button(&self, id: u32, title: &'static CStr) -> Option<Object<'_>> {
        let tags = [
            tag(t::GA_ID, id),
            tag(t::GA_RelVerify, 1),
            tag(t::GA_Text, title.as_ptr() as u32),
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: title has static storage and outlives the object.
        unsafe { self.new_object(button::NAME, &tags) }
    }

    /// Creates a read-only, unbeveled text display.
    pub fn text(&self, title: &'static CStr) -> Option<Object<'_>> {
        let tags = [
            tag(t::GA_ReadOnly, 1),
            tag(t::GA_Text, title.as_ptr() as u32),
            tag(t::BUTTON_BevelStyle, t::BVS_NONE),
            tag(t::BUTTON_Justification, t::BCJ_LEFT),
            tag(t::BUTTON_DomainString, c"".as_ptr() as u32),
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: title has static storage and outlives the object.
        unsafe { self.new_object(button::NAME, &tags) }
    }

    /// Creates a tab-cycling string gadget with `capacity` maximum characters.
    ///
    /// `initial` must stay valid for the object's lifetime, hence static
    /// storage. Returns `None` if ReAction cannot create the gadget.
    pub fn string(&self, id: u32, capacity: u32, initial: &'static CStr) -> Option<Object<'_>> {
        let tags = [
            tag(t::GA_ID, id),
            tag(t::GA_RelVerify, 1),
            tag(t::GA_TabCycle, 1),
            tag(t::STRINGA_MaxChars, capacity),
            tag(t::STRINGA_MinVisible, 6),
            tag(t::STRINGA_TextVal, initial.as_ptr() as u32),
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: initial text has static storage.
        unsafe { self.new_object(string::NAME, &tags) }
    }

    /// Creates a password string gadget with `capacity` maximum characters.
    ///
    /// Disables text marking and starts with an empty value.
    pub fn password(&self, id: u32, capacity: u32) -> Option<Object<'_>> {
        let tags = [
            tag(t::GA_ID, id),
            tag(t::GA_RelVerify, 1),
            tag(t::GA_TabCycle, 1),
            tag(t::STRINGA_MaxChars, capacity),
            tag(t::STRINGA_MinVisible, 6),
            tag(t::STRINGA_TextVal, c"".as_ptr() as u32),
            tag(t::STRINGA_HookType, t::SHK_PASSWORD),
            tag(t::STRINGA_AllowMarking, 0),
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: initial text has static storage.
        unsafe { self.new_object(string::NAME, &tags) }
    }

    /// Creates a checkbox with initial checked state.
    pub fn checkbox(&self, id: u32, title: &'static CStr, checked: bool) -> Option<Object<'_>> {
        let tags = [
            tag(t::GA_ID, id),
            tag(t::GA_RelVerify, 1),
            tag(t::GA_Text, title.as_ptr() as u32),
            tag(t::CHECKBOX_Checked, checked as u32),
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: title has static storage.
        unsafe { self.new_object(checkbox::NAME, &tags) }
    }

    /// Copies labels into the object. Adopted parents retain them until disposal.
    pub fn chooser(&self, id: u32, labels: &[&CStr], selected: u32) -> Option<Object<'_>> {
        if labels.is_empty() || selected as usize >= labels.len() { return None; }
        let owned = OwnedLabels::new(labels);
        let tags = [
            tag(t::GA_ID, id),
            tag(t::GA_RelVerify, 1),
            tag(t::GA_TabCycle, 1),
            tag(t::CHOOSER_PopUp, 1),
            tag(t::CHOOSER_LabelArray, owned.pointers.as_ptr() as u32),
            tag(t::CHOOSER_Selected, selected),
            tag(t::CHOOSER_AutoFit, 1),
            tag(t::CHOOSER_MaxLabels, 17),
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: owned labels move into the object before this function returns.
        let object = unsafe { self.new_object(chooser::NAME, &tags) }?;
        object.labels.borrow_mut().push(owned);
        Some(object)
    }

    /// Allocate class nodes and retain their text until object disposal.
    pub fn click_tabs(&self, id: u32, labels: &[&CStr], selected: u32) -> Option<Object<'_>> {
        if labels.is_empty() || selected as usize >= labels.len() || labels.len() > u16::MAX as usize { return None; }
        let mut nodes = NodeList::new(self, labels, NodeKind::ClickTab)?;
        let tags = [
            tag(t::GA_ID, id),
            tag(t::GA_RelVerify, 1),
            tag(t::CLICKTAB_Labels, nodes.list() as u32),
            tag(t::CLICKTAB_Current, selected),
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: nodes and copied text move into object and outlive gadget.
        let object = unsafe { self.new_object(clicktab::NAME, &tags) }?;
        object.nodes.borrow_mut().push(nodes);
        Some(object)
    }

    /// Allocate class nodes and retain their text until object disposal.
    pub fn radio_buttons(&self, id: u32, labels: &[&CStr], selected: u32) -> Option<Object<'_>> {
        if labels.is_empty() || selected as usize >= labels.len() || labels.len() > u16::MAX as usize { return None; }
        let mut nodes = NodeList::new(self, labels, NodeKind::RadioButton)?;
        let tags = [
            tag(t::GA_ID, id),
            tag(t::GA_RelVerify, 1),
            tag(t::RADIOBUTTON_Labels, nodes.list() as u32),
            tag(t::RADIOBUTTON_Selected, selected),
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: nodes and copied text move into object and outlive gadget.
        let object = unsafe { self.new_object(radiobutton::NAME, &tags) }?;
        object.nodes.borrow_mut().push(nodes);
        Some(object)
    }

    /// Allocate listbrowser rows, copy text, and free rows after object disposal.
    pub fn list_browser(&self, id: u32, rows: &[&CStr], selected: u32) -> Option<Object<'_>> {
        if rows.is_empty() || selected as usize >= rows.len() { return None; }
        let mut data = NodeList::new(self, rows, NodeKind::Browser)?;
        let tags = [
            tag(t::GA_ID, id),
            tag(t::GA_RelVerify, 1),
            tag(t::GA_TabCycle, 1),
            tag(t::LISTBROWSER_Labels, data.list() as u32),
            tag(t::LISTBROWSER_Selected, selected),
            tag(t::LISTBROWSER_ShowSelected, 1),
            tag(t::LISTBROWSER_MinVisible, 3),
            tag(t::LISTBROWSER_AutoFit, 1),
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: data outlives object and owns all referenced rows and columns.
        let object = unsafe { self.new_object(listbrowser::NAME, &tags) }?;
        object.nodes.borrow_mut().push(data);
        Some(object)
    }

    /// Creates a two-page gadget and transfers both children into its ownership.
    ///
    /// Returns `None` if children come from another [`Reaction`] context.
    pub fn page<'a>(&'a self, first: Object<'a>, second: Object<'a>) -> Option<Object<'a>> {
        if !first.belongs_to(self) || !second.belongs_to(self) { return None; }
        let tags = [
            tag(t::PAGE_Add, first.raw() as u32),
            tag(t::PAGE_Add, second.raw() as u32),
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: both child objects are live for construction.
        let page = unsafe { self.new_object(c"page.gadget", &tags) }?;
        first.adopt_into(&page);
        second.adopt_into(&page);
        Some(page)
    }

    /// Creates a three-page gadget and transfers child ownership.
    pub fn page_three<'a>(&'a self, first: Object<'a>, second: Object<'a>, third: Object<'a>) -> Option<Object<'a>> {
        if !first.belongs_to(self) || !second.belongs_to(self) || !third.belongs_to(self) { return None; }
        let tags = [
            tag(t::PAGE_Add, first.raw() as u32),
            tag(t::PAGE_Add, second.raw() as u32),
            tag(t::PAGE_Add, third.raw() as u32),
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: all children remain live until page construction finishes.
        let page = unsafe { self.new_object(c"page.gadget", &tags) }?;
        first.adopt_into(&page);
        second.adopt_into(&page);
        third.adopt_into(&page);
        Some(page)
    }

    /// Creates a four-page gadget and transfers child ownership.
    pub fn page_four<'a>(&'a self, first: Object<'a>, second: Object<'a>, third: Object<'a>, fourth: Object<'a>) -> Option<Object<'a>> {
        if !first.belongs_to(self) || !second.belongs_to(self) || !third.belongs_to(self) || !fourth.belongs_to(self) { return None; }
        let tags = [
            tag(t::PAGE_Add, first.raw() as u32),
            tag(t::PAGE_Add, second.raw() as u32),
            tag(t::PAGE_Add, third.raw() as u32),
            tag(t::PAGE_Add, fourth.raw() as u32),
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: all children remain live until page construction finishes.
        let page = unsafe { self.new_object(c"page.gadget", &tags) }?;
        first.adopt_into(&page);
        second.adopt_into(&page);
        third.adopt_into(&page);
        fourth.adopt_into(&page);
        Some(page)
    }

    /// Reads an NDK attribute from an object owned by this context.
    ///
    /// Returns `None` for an unsupported attribute or a foreign object.
    pub fn get(&self, object: &Object<'_>, attribute: u32) -> Option<u32> {
        if !object.belongs_to(self) { return None; }
        let mut value = 0;
        // SAFETY: object belongs to this ReAction context; storage is writable.
        (unsafe { intuition::GetAttr(self.intuition(), attribute, object.ptr, &mut value) } != 0)
            .then_some(value)
    }

    /// Read each attribute. Inner `None` means that attribute is unsupported.
    pub fn get_many(&self, object: &Object<'_>, attributes: &[u32]) -> Option<Vec<Option<u32>>> {
        if !object.belongs_to(self) { return None; }
        Some(attributes.iter().map(|&name| self.get(object, name)).collect())
    }

    /// Decode layout release code from IDCMP update, following Amiga tag chains.
    ///
    /// # Safety
    /// `message` must be a live Intuition message with a valid `IAddress` tag
    /// chain when its class is `IDCMP_IDCMPUPDATE`.
    pub unsafe fn message_code(&self, message: &t::IntuiMessage) -> u16 {
        if message.Class == t::IDCMP_IDCMPUPDATE && !message.IAddress.is_null() {
            // SAFETY: caller guarantees the OS message's tag chain stays live.
            let item = unsafe { utility::FindTagItem(self._utility.raw(), t::LAYOUT_RelCode, message.IAddress.cast()) };
            if !item.is_null() {
                // SAFETY: FindTagItem returned a tag inside the live chain.
                return unsafe { (*item).ti_Data as u16 };
            }
        }
        message.Code
    }

    /// Add node to an attached listbrowser through its BOOPSI method.
    ///
    /// # Safety
    /// `gadget`, optional window/requester, and `after` must be live and related.
    /// Pointer-valued tags must remain valid for their NDK-defined lifetime.
    pub unsafe fn list_browser_add_node(
        &self, gadget: *mut t::Gadget, window: *mut t::Window,
        requester: *mut t::Requester, after: *mut t::Node, tags: &[t::TagItem],
    ) -> *mut t::Node {
        let mut tags = tags.to_vec();
        tags.push(tag(t::TAG_DONE, 0));
        let mut message = t::lbAddNode {
            MethodID: t::LBM_ADDNODE, lba_GInfo: ptr::null_mut(),
            lba_Node: after, lba_NodeAttrs: tags.as_mut_ptr(),
        };
        // SAFETY: caller supplies live BOOPSI operands; message and tags live through call.
        unsafe { intuition::DoGadgetMethodA(self.intuition(), gadget, window, requester, (&mut message as *mut t::lbAddNode).cast()) as *mut t::Node }
    }

    /// Edit node attributes through listbrowser BOOPSI method.
    ///
    /// # Safety
    /// `node` must belong to live `gadget`; optional window/requester must match.
    /// Pointer-valued tags must remain valid for their NDK-defined lifetime.
    pub unsafe fn list_browser_edit_node(
        &self, gadget: *mut t::Gadget, window: *mut t::Window,
        requester: *mut t::Requester, node: *mut t::Node, tags: &[t::TagItem],
    ) -> bool {
        let mut tags = tags.to_vec();
        tags.push(tag(t::TAG_DONE, 0));
        let mut message = t::lbEditNode {
            MethodID: t::LBM_EDITNODE, lbe_GInfo: ptr::null_mut(),
            lbe_Node: node, lbe_NodeAttrs: tags.as_mut_ptr(),
        };
        // SAFETY: caller supplies live BOOPSI operands; message and tags live through call.
        unsafe { intuition::DoGadgetMethodA(self.intuition(), gadget, window, requester, (&mut message as *mut t::lbEditNode).cast()) != 0 }
    }

    /// Remove node from attached listbrowser; node becomes invalid on success.
    ///
    /// # Safety
    /// `node` must belong to live `gadget`; optional window/requester must match.
    pub unsafe fn list_browser_remove_node(
        &self, gadget: *mut t::Gadget, window: *mut t::Window,
        requester: *mut t::Requester, node: *mut t::Node,
    ) -> bool {
        let mut message = t::lbRemNode {
            MethodID: t::LBM_REMNODE, lbr_GInfo: ptr::null_mut(), lbr_Node: node,
        };
        // SAFETY: caller supplies live BOOPSI operands; message lives through call.
        unsafe { intuition::DoGadgetMethodA(self.intuition(), gadget, window, requester, (&mut message as *mut t::lbRemNode).cast()) != 0 }
    }

    /// Opens an EasyRequest in an active window and returns `true` for button 1.
    ///
    /// Returns `false` when the window is unopened or another button is chosen.
    pub fn confirm(&self, window: &Object<'_>, title: &'static CStr, message: &'static CStr, buttons: &'static CStr) -> bool {
        let Some(raw) = self.get(window, t::WINDOW_Window) else { return false; };
        let request = t::EasyStruct {
            es_StructSize: core::mem::size_of::<t::EasyStruct>() as u32,
            es_Flags: 0,
            es_Title: title.as_ptr().cast(),
            es_TextFormat: message.as_ptr().cast(),
            es_GadgetFormat: buttons.as_ptr().cast(),
        };
        // SAFETY: window is live, and all requester strings remain static.
        unsafe { intuition::EasyRequestArgs(self.intuition(), raw as *mut t::Window, &request, core::ptr::null_mut(), core::ptr::null()) == 1 }
    }

    /// # Safety
    /// `object` must remain live in this ReAction context.
    pub unsafe fn get_raw(&self, object: t::APTR, attribute: u32) -> Option<u32> {
        let mut value = 0;
        (unsafe { intuition::GetAttr(self.intuition(), attribute, object, &mut value) } != 0)
            .then_some(value)
    }

    /// Set a gadget attribute after its owning window opens.
    ///
    /// # Safety
    /// `gadget` must remain owned by `window` throughout this call.
    pub unsafe fn set_gadget(&self, gadget: t::APTR, window: &Object<'_>, attribute: u32, value: u32) {
        if let Some(raw) = self.get(window, t::WINDOW_Window) {
            let tags = [tag(attribute, value), tag(t::TAG_DONE, 0)];
            // SAFETY: caller guarantees gadget lifetime; window class supplies live Window.
            unsafe { intuition::SetGadgetAttrsA(self.intuition(), gadget.cast(), raw as *mut t::Window, core::ptr::null_mut(), tags.as_ptr()) };
        }
    }

    /// # Safety
    /// `gadget` must be owned by `page`, and `page` by the live `window`.
    pub unsafe fn set_page_gadget(&self, gadget: t::APTR, page: t::APTR, window: &Object<'_>, attribute: u32, value: u32) {
        if let Some(raw) = self.get(window, t::WINDOW_Window) {
            let mut tags = [tag(attribute, value), tag(t::TAG_DONE, 0)];
            // SAFETY: caller guarantees page ownership and live window.
            unsafe { layout::SetPageGadgetAttrsA(self._layout.raw().cast(), gadget.cast(), page.cast(), raw as *mut t::Window, core::ptr::null_mut(), tags.as_mut_ptr()) };
        }
    }

    /// # Safety
    /// `page` must belong to the live `window`.
    pub unsafe fn rethink_page(&self, page: t::APTR, window: &Object<'_>) {
        if let Some(raw) = self.get(window, t::WINDOW_Window) {
            // SAFETY: caller guarantees page ownership and live window.
            unsafe { layout::RethinkLayout(self._layout.raw().cast(), page.cast(), raw as *mut t::Window, core::ptr::null_mut(), 1) };
        }
    }

    /// ReAction adopts child when added to a layout group.
    pub fn add_child(&self, group: &Object<'_>, child: Object<'_>) -> bool {
        if !group.belongs_to(self) || !child.belongs_to(self) { return false; }
        let attrs = [
            tag(t::LAYOUT_AddChild, child.raw() as u32),
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: both objects are live; layout owns child after this tag is applied.
        unsafe { intuition::SetAttrsA(self.intuition(), group.ptr, attrs.as_ptr()) };
        child.adopt_into(group);
        true
    }

    /// ReAction adopts child; zero weight keeps its minimum size.
    pub fn add_child_weighted(&self, group: &Object<'_>, child: Object<'_>, width: u32, height: u32) -> bool {
        if !group.belongs_to(self) || !child.belongs_to(self) { return false; }
        let attrs = [
            tag(t::LAYOUT_AddChild, child.raw() as u32),
            tag(t::CHILD_WeightedWidth, width),
            tag(t::CHILD_WeightedHeight, height),
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: group and child are live; layout adopts child.
        unsafe { intuition::SetAttrsA(self.intuition(), group.ptr, attrs.as_ptr()) };
        child.adopt_into(group);
        true
    }

    /// Adds string or chooser gadget with a native layout label.
    pub fn field(&self, group: &Object<'_>, child: Object<'_>, title: &'static CStr) -> Option<()> {
        if !group.belongs_to(self) || !child.belongs_to(self) { return None; }
        let label_tags = [tag(t::LABEL_Text, title.as_ptr() as u32), tag(t::TAG_DONE, 0)];
        // SAFETY: title has static storage.
        let label = unsafe { self.new_object(label::NAME, &label_tags) }?;
        let attrs = [
            tag(t::LAYOUT_AddChild, child.raw() as u32),
            tag(t::CHILD_Label, label.raw() as u32),
            tag(t::CHILD_WeightedHeight, 0),
            tag(t::TAG_DONE, 0),
        ];
        // SAFETY: group, child, and label live; layout adopts both.
        unsafe { intuition::SetAttrsA(self.intuition(), group.ptr, attrs.as_ptr()) };
        child.adopt_into(group);
        label.adopt_into(group);
        Some(())
    }

    /// Sets width bounds for an adopted layout child.
    ///
    /// # Safety
    /// `child` must remain owned by `group` throughout this call.
    pub unsafe fn child_width(&self, group: &Object<'_>, child: t::APTR, min: u32, max: u32) {
        let attrs = [
            tag(t::LAYOUT_ModifyChild, child as u32),
            tag(t::CHILD_MinWidth, min),
            tag(t::CHILD_MaxWidth, max),
            tag(t::TAG_DONE, 0),
        ];
        unsafe { intuition::SetAttrsA(self.intuition(), group.ptr, attrs.as_ptr()) };
    }

    /// Changes the title of an open window; does nothing before `WM_OPEN`.
    pub fn set_window_title(&self, object: &Object<'_>, title: &'static CStr) {
        if let Some(raw) = self.get(object, t::WINDOW_Window) {
            // SAFETY: window.class owns the open window, and title is static storage.
            unsafe {
                intuition::SetWindowTitles(
                    self.intuition(),
                    raw as *mut t::Window,
                    title.as_ptr().cast(),
                    (-1isize) as t::CONST_STRPTR,
                )
            }
        }
    }

    /// Brings an open ReAction window forward and gives it keyboard focus.
    pub fn activate_window(&self, object: &Object<'_>) {
        if let Some(raw) = self.get(object, t::WINDOW_Window) {
            // SAFETY: window.class owns this open Intuition window.
            unsafe {
                intuition::WindowToFront(self.intuition(), raw as *mut t::Window);
                intuition::ActivateWindow(self.intuition(), raw as *mut t::Window);
            }
        }
    }
}

/// Disposes object, including its owned ReAction children.
pub struct Object<'a> {
    reaction: &'a Reaction,
    ptr: t::APTR,
    labels: RefCell<Vec<OwnedLabels>>,
    nodes: RefCell<Vec<NodeList>>,
}

fn class_of(object: t::APTR) -> *mut t::IClass {
    // NDK guarantees o_Class is the final word before public object handle.
    unsafe { *object.cast::<*mut t::IClass>().sub(1) }
}

const _: () = assert!(
    core::mem::offset_of!(t::_Object, o_Class) + core::mem::size_of::<*mut t::IClass>()
        == core::mem::size_of::<t::_Object>()
);

impl Object<'_> {
    fn belongs_to(&self, reaction: &Reaction) -> bool {
        ptr::eq(self.reaction, reaction)
    }

    fn adopt_into(mut self, parent: &Object<'_>) {
        parent.labels.borrow_mut().append(self.labels.get_mut());
        parent.nodes.borrow_mut().append(self.nodes.get_mut());
        self.ptr = core::ptr::null_mut();
    }

    /// Borrows the BOOPSI object pointer for raw NDK calls.
    ///
    /// Pointer becomes invalid when this object or its adopting parent drops.
    pub fn raw(&self) -> t::APTR {
        self.ptr
    }

    /// # Safety
    /// Caller must dispose the object before its ReAction context closes.
    /// Returns `None` and disposes objects that own labels or node lists.
    pub unsafe fn into_raw(mut self) -> Option<t::APTR> {
        if !self.labels.get_mut().is_empty() || !self.nodes.get_mut().is_empty() {
            return None;
        }
        let ptr = self.ptr;
        self.ptr = core::ptr::null_mut();
        Some(ptr)
    }

    /// Send BOOPSI method message.
    ///
    /// # Safety
    /// Message must have class-specific method layout and valid pointer fields.
    pub unsafe fn method(&self, message: &mut [u32]) -> u32 {
        if message.is_empty() {
            return 0;
        }
        // NDK defines o_Class as word immediately before public object handle.
        // CallHookPkt is DoMethodA's documented dispatch path on AmigaOS 3.
        unsafe {
            let class = class_of(self.ptr);
            utility::CallHookPkt(
                self.reaction._utility.raw(),
                &raw mut (*class).cl_Dispatcher,
                self.ptr,
                message.as_mut_ptr().cast(),
            )
        }
    }
}

impl Drop for Object<'_> {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            // SAFETY: this is sole owner; ReAction context still holds class libraries.
            unsafe { intuition::DisposeObject(self.reaction.intuition(), self.ptr) }
        }
    }
}
