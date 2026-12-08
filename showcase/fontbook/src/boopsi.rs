//! A small safe toolkit over the ReAction classes. `amiga-sys` gives each
//! class library a handle and the BOOPSI vectors of intuition.library as
//! `unsafe` methods, because only the class documentation says what each
//! attribute's value must be. This module builds every tag list itself, from
//! typed arguments, and owns every object, label list and column array it
//! makes, so its callers need no `unsafe`.

use crate::fonts::{self, Snapshot};
use crate::sys::Libs;
use amiga_sys::intuition::{Screen, Window as IWindow};
use amiga_sys::types as t;
use amiga_sys::{OpenError, Tags};
use std::cell::RefCell;
use std::ffi::{CStr, CString, c_void};
use std::marker::PhantomData;
use std::ptr::NonNull;

/// The class libraries, open while any object of theirs exists.
pub struct Classes {
    window: amiga_sys::Window,
    layout: amiga_sys::Layout,
    listbrowser: amiga_sys::Listbrowser,
    chooser: amiga_sys::Chooser,
    clicktab: amiga_sys::Clicktab,
    button: amiga_sys::Button,
    string: amiga_sys::string::Library,
    integer: amiga_sys::Integer,
    slider: amiga_sys::Slider,
    checkbox: amiga_sys::Checkbox,
    label: amiga_sys::Label,
    bevel: amiga_sys::Bevel,
    space: amiga_sys::Space,
    getfile: amiga_sys::Getfile,
}

impl Classes {
    /// Opens the classes of AmigaOS 3.2. The error names the first one missing.
    pub fn open() -> Result<Self, OpenError> {
        Ok(Self {
            // window.class 47 creates menus from a NewMenu array and listbrowser.gadget 47 sorts by itself.
            window: amiga_sys::Window::open(47)?,
            layout: amiga_sys::Layout::open(47)?,
            listbrowser: amiga_sys::Listbrowser::open(47)?,
            chooser: amiga_sys::Chooser::open(0)?,
            clicktab: amiga_sys::Clicktab::open(0)?,
            button: amiga_sys::Button::open(0)?,
            string: amiga_sys::string::Library::open(0)?,
            integer: amiga_sys::Integer::open(0)?,
            slider: amiga_sys::Slider::open(0)?,
            checkbox: amiga_sys::Checkbox::open(0)?,
            label: amiga_sys::Label::open(0)?,
            bevel: amiga_sys::Bevel::open(0)?,
            space: amiga_sys::Space::open(0)?,
            getfile: amiga_sys::Getfile::open(0)?,
        })
    }
}

/// A live object of a [`Toolkit`], which disposes of it when dropped.
#[derive(Clone, Copy)]
pub struct Obj<'o> {
    ptr: NonNull<c_void>,
    toolkit: PhantomData<&'o ()>,
}

/// A numeric attribute of a gadget that takes any number: each class
/// brings a value out of range back into it.
#[derive(Clone, Copy)]
pub enum Value {
    /// clicktab.gadget: the number of the current tab.
    Tab,
    /// listbrowser.gadget: the position of the selected row, -1 for none.
    Row,
    /// chooser.gadget: the position of the chosen label.
    Choice,
    /// integer.gadget: the number.
    Number,
    /// slider.gadget: the level.
    Level,
    /// checkbox.gadget: 1 when checked.
    Checked,
}

impl Value {
    fn tag(self) -> u32 {
        match self {
            Self::Tab => t::CLICKTAB_Current,
            Self::Row => t::LISTBROWSER_Selected,
            Self::Choice => t::CHOOSER_Selected,
            Self::Number => t::INTEGER_Number,
            Self::Level => t::SLIDER_Level,
            Self::Checked => t::GA_Selected,
        }
    }
}

/// How a gadget sits in its layout group.
#[derive(Clone, Copy)]
pub struct Child<'o> {
    object: Obj<'o>,
    label: Option<&'static CStr>,
    /// Weights of 0 to 100 for sharing spare width and height.
    weight: (u32, u32),
    image: bool,
}

impl<'o> Child<'o> {
    pub fn of(object: Obj<'o>) -> Self {
        Self { object, label: None, weight: (100, 100), image: false }
    }

    pub fn label(mut self, text: &'static CStr) -> Self {
        self.label = Some(text);
        self
    }

    pub fn weight(mut self, width: u32, height: u32) -> Self {
        self.weight = (width.min(100), height.min(100));
        self
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Chooser,
    Tab,
    Row,
}

/// An Exec list of class nodes with the strings they show.
struct Labels {
    owner: Option<NonNull<c_void>>,
    kind: Kind,
    list: Box<t::List>,
    _texts: Vec<CString>,
}

/// Makes and owns the objects of one window. Dropping it disposes of the
/// objects, which closes the window, and then frees the lists and arrays
/// they showed. The screen outlives it.
pub struct Toolkit<'a> {
    libs: &'a Libs,
    classes: &'a Classes,
    screen: &'a Screen<'a>,
    /// Objects no other object owns yet: all are disposed of at the end.
    orphans: RefCell<Vec<NonNull<c_void>>>,
    lists: RefCell<Vec<Labels>>,
    columns: RefCell<Vec<NonNull<t::ColumnInfo>>>,
}

impl<'a> Toolkit<'a> {
    pub fn new(libs: &'a Libs, classes: &'a Classes, screen: &'a Screen<'a>) -> Self {
        Self { libs, classes, screen, orphans: RefCell::default(), lists: RefCell::default(), columns: RefCell::default() }
    }

    /// Creates an object. `adopts` are the objects in `tags` that the class
    /// documents as becoming the new object's property.
    fn create<'o>(&'o self, class: Option<NonNull<t::Class>>, tags: &Tags<'_>, adopts: &[Obj<'o>]) -> Option<Obj<'o>> {
        // SAFETY: the class comes from an open class library held in `classes`.
        // Every caller is in this module and passes only attributes of that
        // class with values of the documented type; strings are 'static,
        // lists, arrays and child objects belong to this toolkit and outlive
        // the object. The result is disposed of once, by `drop` or its owner.
        let ptr = unsafe { self.libs.intuition.NewObjectA(class, None, tags) }?;
        let mut orphans = self.orphans.borrow_mut();
        orphans.retain(|orphan| adopts.iter().all(|adopted| adopted.ptr != *orphan));
        orphans.push(ptr);
        Some(Obj { ptr, toolkit: PhantomData })
    }

    /// Sets attributes of a gadget and redraws it if its class asks for that.
    fn set(&self, gadget: Obj<'_>, window: Option<&IWindow<'_>>, tags: &Tags<'_>) {
        let (gadget, window) = (gadget.ptr.as_ptr().cast::<t::Gadget>(), window.map(|window| window.as_raw()));
        // SAFETY: `gadget` is a live gadget object of this toolkit, `window`
        // is the open window it is in or NULL, and the tags are attributes of
        // its class built in this module. A nonzero result asks for a refresh
        // of this one gadget, which is in that window's list. These are
        // BOOPSI gadgets, foreign to GadTools: L1 serves foreign gadgets with
        // the raw functions, and its safe `RefreshGList` refreshes the
        // GadTools list a window guard owns.
        unsafe {
            if self.libs.intuition.SetGadgetAttrsA(gadget, window, None::<NonNull<t::Requester>>, tags) != 0 {
                if let Some(window) = window {
                    amiga_sys::intuition::RefreshGList(self.libs.intuition.as_raw(), gadget, window.as_ptr(), std::ptr::null_mut(), 1);
                }
            }
        }
    }

    /// Reads an attribute that the class stores as one longword; 0 if the
    /// class does not know it.
    fn get(&self, object: Obj<'_>, attribute: u32) -> u32 {
        let mut value = 0u32;
        // SAFETY: the object is live and the storage is a ULONG, which is what
        // every attribute read in this module is documented to store.
        unsafe { self.libs.intuition.GetAttr(attribute, object.ptr.as_ptr(), &mut value) };
        value
    }

    /// Sends a method to an object, as amiga.lib's `DoMethodA` does: through
    /// the dispatcher hook of the object's class.
    fn method(&self, object: Obj<'_>, message: &mut [u32]) -> u32 {
        // SAFETY: a BOOPSI object pointer follows its `struct _Object`, whose
        // last field is the class; the class's dispatcher is the hook to
        // call with the object and the message. Callers pass a complete
        // message for a method of the object's class.
        unsafe {
            let class = object.ptr.as_ptr().cast::<*mut t::IClass>().sub(1).read();
            self.libs.utility.CallHookPkt(&raw mut (*class).cl_Dispatcher, object.ptr.as_ptr(), message.as_mut_ptr().cast())
        }
    }

    fn c_string(&self, text: &str) -> CString {
        CString::new(fonts::to_latin1(text).into_iter().filter(|&byte| byte != 0).collect::<Vec<u8>>()).unwrap_or_default()
    }

    /// Builds the list a chooser, clicktab or listbrowser shows. Each row of
    /// a listbrowser carries its index in `rows` as its user data.
    fn labels(&self, kind: Kind, rows: &[Vec<String>]) -> Option<Labels> {
        let mut list = Box::new(t::List { lh_Head: std::ptr::null_mut(), lh_Tail: std::ptr::null_mut(), lh_TailPred: std::ptr::null_mut(), lh_Type: 0, l_pad: 0 });
        // An empty Exec list: the head points at the tail field and back.
        list.lh_Head = (&raw mut list.lh_Tail).cast();
        list.lh_TailPred = (&raw mut list.lh_Head).cast();
        let texts: Vec<Vec<CString>> = rows.iter().map(|row| row.iter().map(|text| self.c_string(text)).collect()).collect();
        let mut labels = Labels { owner: None, kind, list, _texts: Vec::new() };
        for (index, row) in texts.iter().enumerate() {
            let first = row.first()?;
            let node = match kind {
                Kind::Chooser => self.classes.chooser.AllocChooserNodeA(first).map(|node| node.into_raw()),
                Kind::Tab => self.classes.clicktab.AllocClickTabNodeA(first, index as i16).map(|node| node.into_raw()),
                Kind::Row => {
                    let columns: Vec<&CStr> = row.iter().map(CString::as_c_str).collect();
                    self.classes.listbrowser.AllocListBrowserNodeA(&columns).map(|node| node.into_raw())
                }
            };
            let Some(node) = node else {
                self.free(&mut labels);
                return None;
            };
            // SAFETY: the node is new, in no list and attached to no gadget; the
            // list is initialised, private to this task and at a fixed address
            // in its box. The node keeps pointers to strings whose heap
            // buffers go into `labels` below and are freed after it.
            unsafe {
                if kind == Kind::Row {
                    let mut tags = [t::TagItem { ti_Tag: t::LBNA_UserData, ti_Data: index as u32 }, t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }];
                    self.classes.listbrowser.SetListBrowserNodeAttrsA(node, tags.as_mut_ptr());
                }
                self.libs.exec.AddTail(&mut *labels.list, node);
            }
        }
        labels._texts = texts.into_iter().flatten().collect();
        Some(labels)
    }

    /// Frees the nodes of a list that no gadget shows any more.
    fn free(&self, labels: &mut Labels) {
        // SAFETY: the list holds only nodes `labels` allocated from the class
        // of its kind, each freed once after it is unlinked; no gadget has
        // the list, and the strings the nodes point to are still alive.
        unsafe {
            while let Some(node) = self.libs.exec.RemHead(&mut *labels.list) {
                match labels.kind {
                    Kind::Chooser => amiga_sys::chooser::FreeChooserNode(self.classes.chooser.as_raw(), node.as_ptr()),
                    Kind::Tab => amiga_sys::clicktab::FreeClickTabNode(self.classes.clicktab.as_raw(), node.as_ptr()),
                    Kind::Row => amiga_sys::listbrowser::FreeListBrowserNode(self.classes.listbrowser.as_raw(), node.as_ptr()),
                }
            }
        }
    }

    /// Keeps `labels` until the toolkit goes, as the list `owner` shows.
    fn keep(&self, mut labels: Labels, owner: Obj<'_>) {
        labels.owner = Some(owner.ptr);
        self.lists.borrow_mut().push(labels);
    }

    fn gadget<'o>(&'o self, class: Option<NonNull<t::Class>>, id: u16, tags: Tags<'_>) -> Option<Obj<'o>> {
        self.create(class, &tags.tag(t::GA_ID, id).tag(t::GA_RelVerify, true), &[])
    }

    pub fn button(&self, id: u16, text: &'static CStr) -> Option<Obj<'_>> {
        self.gadget(self.classes.button.BUTTON_GetClass(), id, Tags::new().tag(t::GA_Text, text))
    }

    pub fn checkbox(&self, id: u16, text: &'static CStr, checked: bool) -> Option<Obj<'_>> {
        self.gadget(self.classes.checkbox.CHECKBOX_GetClass(), id, Tags::new().tag(t::GA_Text, text).tag(t::GA_Selected, checked))
    }

    pub fn integer(&self, id: u16, number: i32, minimum: i32, maximum: i32) -> Option<Obj<'_>> {
        let tags = Tags::new().tag(t::INTEGER_Number, number).tag(t::INTEGER_Minimum, minimum).tag(t::INTEGER_Maximum, maximum).tag(t::INTEGER_MaxChars, 4u32).tag(t::GA_TabCycle, true);
        self.gadget(self.classes.integer.INTEGER_GetClass(), id, tags)
    }

    pub fn slider(&self, id: u16, level: i32, minimum: i32, maximum: i32) -> Option<Obj<'_>> {
        let tags = Tags::new().tag(t::SLIDER_Level, level).tag(t::SLIDER_Min, minimum).tag(t::SLIDER_Max, maximum).tag(t::SLIDER_Orientation, t::SLIDER_HORIZONTAL);
        self.gadget(self.classes.slider.SLIDER_GetClass(), id, tags)
    }

    /// A string gadget holding up to `limit` characters; it copies `text`.
    pub fn string(&self, id: u16, text: &str, limit: u16) -> Option<Obj<'_>> {
        let text = self.c_string(text);
        let tags = Tags::new().tag(t::STRINGA_TextVal, text.as_c_str()).tag(t::STRINGA_MaxChars, limit.clamp(2, 512)).tag(t::GA_TabCycle, true);
        self.gadget(self.classes.string.STRING_GetClass(), id, tags)
    }

    /// A file name with a button that opens a save requester; it copies `path`.
    pub fn getfile(&self, id: u16, title: &'static CStr, path: &str) -> Option<Obj<'_>> {
        let path = self.c_string(path);
        let tags = Tags::new().tag(t::GETFILE_TitleText, title).tag(t::GETFILE_FullFile, path.as_c_str()).tag(t::GETFILE_DoSaveMode, true).tag(t::GETFILE_ReadOnly, false);
        self.gadget(self.classes.getfile.GETFILE_GetClass(), id, tags)
    }

    /// An area the program draws in: a field-style bevel that the gadget
    /// draws, and an inside it leaves alone.
    pub fn space(&self, id: u16, min_width: u16, min_height: u16) -> Option<Obj<'_>> {
        let tags = Tags::new().tag(t::SPACE_MinWidth, min_width).tag(t::SPACE_MinHeight, min_height).tag(t::SPACE_BevelStyle, t::BVS_FIELD).tag(t::SPACE_Transparent, true);
        self.gadget(self.classes.space.SPACE_GetClass(), id, tags)
    }

    /// A horizontal separator line: a bevel.image for a layout group.
    pub fn separator(&self) -> Option<Child<'_>> {
        let object = self.create(self.classes.bevel.BEVEL_GetClass(), &Tags::new().tag(t::BEVEL_Style, t::BVS_SBAR_VERT), &[])?;
        Some(Child { object, label: None, weight: (100, 0), image: true })
    }

    pub fn chooser(&self, id: u16, choices: &[String], selected: u32) -> Option<Obj<'_>> {
        let labels = self.labels(Kind::Chooser, &choices.iter().map(|choice| vec![choice.clone()]).collect::<Vec<_>>())?;
        let tags = Tags::new().tag(t::CHOOSER_PopUp, true).tag(t::CHOOSER_Labels, &raw const *labels.list).tag(t::CHOOSER_Selected, selected);
        let object = self.gadget(self.classes.chooser.CHOOSER_GetClass(), id, tags);
        self.finish(object, labels)
    }

    pub fn clicktab(&self, id: u16, tabs: &[&str]) -> Option<Obj<'_>> {
        let labels = self.labels(Kind::Tab, &tabs.iter().map(|tab| vec![tab.to_string()]).collect::<Vec<_>>())?;
        let tags = Tags::new().tag(t::CLICKTAB_Labels, &raw const *labels.list).tag(t::CLICKTAB_Current, 0u32);
        let object = self.gadget(self.classes.clicktab.CLICKTAB_GetClass(), id, tags);
        self.finish(object, labels)
    }

    /// A list with a titled column for each `(title, weight)`, sorted by the
    /// gadget when a title is clicked. `rows` holds one string for each column.
    pub fn listbrowser(&self, id: u16, columns: &[(&'static CStr, u16)], rows: &[Vec<String>]) -> Option<Obj<'_>> {
        if columns.is_empty() || rows.iter().any(|row| row.len() != columns.len()) {
            return None;
        }
        let mut tags = Vec::new();
        for (column, (title, weight)) in columns.iter().enumerate() {
            let attributes = [(t::LBCIA_Column, column as u32), (t::LBCIA_Title, title.as_ptr() as u32), (t::LBCIA_Weight, *weight as u32), (t::LBCIA_AutoSort, 1), (t::LBCIA_SortArrow, 1)];
            tags.extend(attributes.map(|(tag, data)| t::TagItem { ti_Tag: tag, ti_Data: data }));
        }
        tags.push(t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 });
        // SAFETY: LBCIA_ tags with numbers, booleans and 'static titles, each
        // column below the count, ended by TAG_DONE. The array is freed in
        // `drop`, after the gadget that uses it.
        let info = unsafe { self.classes.listbrowser.v45()?.AllocLBColumnInfoA(columns.len() as u32, tags.as_mut_ptr()) }?;
        self.columns.borrow_mut().push(info);
        let labels = self.labels(Kind::Row, rows)?;
        let tags = Tags::new()
            .tag(t::LISTBROWSER_Labels, &raw const *labels.list)
            .tag(t::LISTBROWSER_ColumnInfo, info)
            .tag(t::LISTBROWSER_ColumnTitles, true)
            .tag(t::LISTBROWSER_TitleClickable, true)
            .tag(t::LISTBROWSER_ShowSelected, true)
            .tag(t::LISTBROWSER_SortColumn, 0u32)
            .tag(t::LISTBROWSER_MinVisible, 3u32)
            .tag(t::LISTBROWSER_Selected, 0u32);
        let object = self.gadget(self.classes.listbrowser.LISTBROWSER_GetClass(), id, tags);
        self.finish(object, labels)
    }

    /// Gives `labels` to the gadget made for them, or frees them if it was not made.
    fn finish<'o>(&'o self, object: Option<Obj<'o>>, mut labels: Labels) -> Option<Obj<'o>> {
        match object {
            Some(object) => self.keep(labels, object),
            None => self.free(&mut labels),
        }
        object
    }

    /// A layout group of `children`, side by side or one above the other.
    pub fn group<'o>(&'o self, vertical: bool, children: &[Child<'o>]) -> Option<Obj<'o>> {
        let orientation = if vertical { t::LAYOUT_VERTICAL } else { t::LAYOUT_HORIZONTAL };
        let group = self.create(self.classes.layout.LAYOUT_GetClass(), &Tags::new().tag(t::LAYOUT_Orientation, orientation).tag(t::LAYOUT_SpaceInner, true), &[])?;
        for child in children {
            let mut tags = Tags::new().tag(if child.image { t::LAYOUT_AddImage } else { t::LAYOUT_AddChild }, child.object.ptr);
            let label = match child.label {
                Some(text) => Some(self.create(self.classes.label.LABEL_GetClass(), &Tags::new().tag(t::LABEL_Text, text), &[])?),
                None => None,
            };
            if let Some(label) = label {
                tags = tags.tag(t::CHILD_Label, label.ptr);
            }
            tags = tags.tag(t::CHILD_WeightedWidth, child.weight.0).tag(t::CHILD_WeightedHeight, child.weight.1);
            // SAFETY: the group is a live layout.gadget in no window yet; the
            // child and its label are live objects of this toolkit that no
            // other object owns, and the group owns them from here on.
            unsafe { self.libs.intuition.SetAttrsA(group.ptr.as_ptr(), &tags) };
            self.orphans.borrow_mut().retain(|orphan| *orphan != child.object.ptr && Some(*orphan) != label.map(|label| label.ptr));
        }
        Some(group)
    }

    /// A window on the toolkit's screen showing `root`, with a close, depth,
    /// size and iconify gadget, for new-look menus. `port` receives nothing
    /// from the window: window.class wants one before it shows the iconify
    /// gadget. The menu strip is the program's own: see [`WindowObject::open`].
    pub fn window<'o>(&'o self, title: &'static CStr, at: Option<Snapshot>, port: &amiga_sys::exec::MsgPort<'_>, root: Obj<'o>) -> Option<WindowObject<'o>> {
        let (screen_width, screen_height) = (self.screen.width().max(320) as u32, self.screen.height().max(200) as u32);
        let place = match at {
            Some(at) => Tags::new().tag(t::WA_Left, at.left).tag(t::WA_Top, at.top).tag(t::WA_InnerWidth, at.width).tag(t::WA_InnerHeight, at.height),
            None => Tags::new().tag(t::WINDOW_Position, t::WPOS_CENTERSCREEN).tag(t::WA_InnerWidth, (screen_width - 40).min(600)).tag(t::WA_InnerHeight, (screen_height - 40).min(380)),
        };
        // The program draws in the window itself, and can only do that again
        // when it is told to: Intuition keeps the hidden parts.
        let tags = Tags::new()
            .tag(t::WA_Title, title)
            .tag(t::WA_PubScreen, self.screen.as_raw())
            .tag(t::WA_DragBar, true)
            .tag(t::WA_CloseGadget, true)
            .tag(t::WA_DepthGadget, true)
            .tag(t::WA_SizeGadget, true)
            .tag(t::WA_Activate, true)
            .tag(t::WA_SmartRefresh, true)
            .tag(t::WA_IDCMP, t::IDCMP_GADGETUP | t::IDCMP_CLOSEWINDOW | t::IDCMP_MENUPICK | t::IDCMP_NEWSIZE)
            .tag(t::WINDOW_IconifyGadget, true)
            .tag(t::WA_NewLookMenus, true)
            .tag(t::WINDOW_AppPort, port.as_raw())
            .tag(t::WINDOW_Layout, root.ptr)
            .more(&place);
        let object = self.create(self.classes.window.WINDOW_GetClass(), &tags, &[root])?;
        Some(WindowObject { toolkit: self, object, shown: None })
    }

    pub fn set_value(&self, gadget: Obj<'_>, window: Option<&IWindow<'_>>, which: Value, value: u32) {
        self.set(gadget, window, &Tags::new().tag(which.tag(), value));
    }

    pub fn value(&self, gadget: Obj<'_>, which: Value) -> u32 {
        self.get(gadget, which.tag())
    }

    /// Replaces the text of a string gadget, which copies it.
    pub fn set_text(&self, string: Obj<'_>, window: Option<&IWindow<'_>>, text: &str) {
        let text = self.c_string(text);
        self.set(string, window, &Tags::new().tag(t::STRINGA_TextVal, text.as_c_str()));
    }

    /// Replaces the file name of a getfile gadget, which copies it.
    pub fn set_path(&self, getfile: Obj<'_>, window: Option<&IWindow<'_>>, path: &str) {
        let path = self.c_string(path);
        self.set(getfile, window, &Tags::new().tag(t::GETFILE_FullFile, path.as_c_str()));
    }

    /// The contents of a string gadget (`STRINGA_TextVal`) or the file name
    /// of a getfile gadget (`GETFILE_FullFile`).
    fn text_of(&self, object: Obj<'_>, attribute: u32) -> String {
        let text = self.get(object, attribute) as *const std::ffi::c_char;
        if text.is_null() {
            return String::new();
        }
        // SAFETY: both attributes are read as a pointer to the NUL-terminated
        // string the gadget holds, which stays until the gadget is next set.
        fonts::latin1(unsafe { CStr::from_ptr(text) }.to_bytes())
    }

    pub fn text(&self, string: Obj<'_>) -> String {
        self.text_of(string, t::STRINGA_TextVal)
    }

    pub fn path(&self, getfile: Obj<'_>) -> String {
        self.text_of(getfile, t::GETFILE_FullFile)
    }

    /// Shows new choices in a chooser and frees the old ones.
    pub fn set_choices(&self, chooser: Obj<'_>, window: Option<&IWindow<'_>>, choices: &[String], selected: u32) {
        let Some(labels) = self.labels(Kind::Chooser, &choices.iter().map(|choice| vec![choice.clone()]).collect::<Vec<_>>()) else { return };
        // The documented way to change labels: take the list away, then give the new one.
        self.set(chooser, window, &Tags::new().tag(t::CHOOSER_Labels, u32::MAX));
        let mut lists = self.lists.borrow_mut();
        if let Some(position) = lists.iter().position(|list| list.owner == Some(chooser.ptr)) {
            let mut old = lists.swap_remove(position);
            self.free(&mut old);
        }
        drop(lists);
        self.set(chooser, window, &Tags::new().tag(t::CHOOSER_Labels, &raw const *labels.list).tag(t::CHOOSER_Selected, selected));
        self.keep(labels, chooser);
    }

    /// The user data of a listbrowser node: the row's index when it was made.
    fn row_index(&self, node: *mut t::Node) -> Option<usize> {
        let mut index = u32::MAX;
        let mut tags = [t::TagItem { ti_Tag: t::LBNA_UserData, ti_Data: (&raw mut index) as u32 }, t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }];
        // SAFETY: the node is a live listbrowser node of one of this toolkit's
        // lists, and the destination is a ULONG.
        unsafe { self.classes.listbrowser.GetListBrowserNodeAttrsA(NonNull::new(node)?, tags.as_mut_ptr()) };
        (index != u32::MAX).then_some(index as usize)
    }

    /// Which of the rows it was made with a listbrowser has selected.
    pub fn selected_row(&self, list: Obj<'_>) -> Option<usize> {
        self.row_index(self.get(list, t::LISTBROWSER_SelectedNode) as *mut t::Node)
    }

    /// Which of the rows it was made with a listbrowser shows first.
    pub fn first_row(&self, list: Obj<'_>) -> Option<usize> {
        let lists = self.lists.borrow();
        let labels = lists.iter().find(|labels| labels.owner == Some(list.ptr))?;
        let head = labels.list.lh_Head;
        // An empty list's head is its own tail field, whose successor is NULL.
        // SAFETY: the list is initialised and its nodes are live.
        if unsafe { (*head).ln_Succ.is_null() } { None } else { self.row_index(head) }
    }

    /// Where in the listbrowser's present order the row made from `rows[index]` is.
    pub fn row_position(&self, list: Obj<'_>, index: usize) -> Option<u32> {
        let lists = self.lists.borrow();
        let labels = lists.iter().find(|labels| labels.owner == Some(list.ptr))?;
        let mut node = labels.list.lh_Head;
        for position in 0.. {
            // SAFETY: the list is initialised and its nodes are live; the walk ends at the tail, whose successor is NULL.
            if unsafe { (*node).ln_Succ.is_null() } {
                break;
            }
            if self.row_index(node) == Some(index) {
                return Some(position);
            }
            // SAFETY: as above.
            node = unsafe { (*node).ln_Succ };
        }
        None
    }

    /// The column whose title was clicked, if that is what the listbrowser
    /// last reported.
    pub fn title_clicked(&self, list: Obj<'_>) -> Option<u32> {
        (self.get(list, t::LISTBROWSER_RelEvent) & t::LBRE_TITLECLICK != 0).then(|| self.get(list, t::LISTBROWSER_RelColumn))
    }

    /// Sorts a listbrowser by a column, as a click on its title does (`LBM_SORT`).
    pub fn sort(&self, list: Obj<'_>, window: Option<&IWindow<'_>>, column: u32, reverse: bool) -> bool {
        let Some(v39) = self.libs.intuition.v39() else { return false };
        // struct lbSort: the method, room for the GadgetInfo, column, direction, compare hook.
        let mut message = [t::LBM_SORT, 0, column, if reverse { t::LBMSORT_REVERSE } else { t::LBMSORT_FORWARD }, 0];
        // SAFETY: a live listbrowser gadget, the open window it is in or NULL,
        // and a complete lbSort message with no hook.
        unsafe { v39.DoGadgetMethodA(list.ptr.as_ptr().cast::<t::Gadget>(), window.map(|window| window.as_raw()), None::<NonNull<t::Requester>>, message.as_mut_ptr().cast()) != 0 }
    }

    /// Opens the file requester of a getfile gadget (`GFILE_REQUEST`). True
    /// if the user chose a file.
    pub fn request_file(&self, getfile: Obj<'_>, window: &IWindow<'_>) -> bool {
        self.method(getfile, &mut [t::GFILE_REQUEST, window.as_raw().as_ptr() as u32]) != 0
    }

    /// The inside of a space gadget, relative to its window: left, top,
    /// width, height. `None` before the window has been laid out.
    pub fn area(&self, space: Obj<'_>) -> Option<(i16, i16, i16, i16)> {
        let area = self.get(space, t::SPACE_AreaBox) as *const t::IBox;
        // SAFETY: SPACE_AreaBox is read as a pointer to an IBox inside the live gadget, or NULL.
        let area = unsafe { area.as_ref() }?;
        (area.Width > 0 && area.Height > 0).then_some((area.Left, area.Top, area.Width, area.Height))
    }
}

impl Drop for Toolkit<'_> {
    fn drop(&mut self) {
        for orphan in self.orphans.get_mut().drain(..) {
            // SAFETY: an object this toolkit created that no other object owns.
            // Disposing of the window object closes its window and disposes
            // of the gadgets in it.
            unsafe { self.libs.intuition.DisposeObject(orphan.as_ptr()) };
        }
        let mut lists = std::mem::take(self.lists.get_mut());
        for labels in &mut lists {
            self.free(labels);
        }
        for info in self.columns.get_mut().drain(..) {
            // SAFETY: from AllocLBColumnInfoA, freed once, its gadget disposed of above.
            if let Some(v45) = self.classes.listbrowser.v45() {
                unsafe { v45.FreeLBColumnInfo(info) };
            }
        }
    }
}

/// What `WM_HANDLEINPUT` reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Close,
    /// A gadget was released: its ID and the message's code.
    Gadget(u16, u16),
    /// Menu items were picked: the menu number of the first.
    Menu(u16),
    Resized,
    Iconify,
    Other,
}

/// A window.class object, and its window while that is open.
pub struct WindowObject<'o> {
    toolkit: &'o Toolkit<'o>,
    object: Obj<'o>,
    /// Intuition's window through `amiga-sys`'s guard, which takes the menu
    /// strip attached through it out when dropped, and then what closes the
    /// window: a tuple is dropped in that order.
    shown: Option<(IWindow<'o>, Close<'o>)>,
}

/// Closes the window of a window.class object when dropped (`WM_CLOSE`,
/// which keeps the gadgets).
struct Close<'o> {
    toolkit: &'o Toolkit<'o>,
    object: Obj<'o>,
}

impl Drop for Close<'_> {
    fn drop(&mut self) {
        self.toolkit.method(self.object, &mut [t::WM_CLOSE]);
    }
}

impl<'o> WindowObject<'o> {
    /// Opens the window (`WM_OPEN`) unless it is open, and gives it as the
    /// guard the safe `SetMenuStrip` and the window accessors take. `None`
    /// if it cannot be opened.
    pub fn open(&mut self) -> Option<&mut IWindow<'o>> {
        if self.shown.is_none() {
            if self.toolkit.method(self.object, &mut [t::WM_OPEN]) == 0 {
                return None;
            }
            let close = Close { toolkit: self.toolkit, object: self.object };
            let window = NonNull::new(self.toolkit.get(self.object, t::WINDOW_Window) as *mut t::Window)?;
            // SAFETY: WINDOW_Window is the window WM_OPEN opened for this task
            // on the toolkit's screen. Only WM_CLOSE closes it, which `close`
            // sends after the guard beside it has been dropped; the object is
            // disposed of by the toolkit, which this value borrows. The
            // object is given no WINDOW_MenuStrip or WINDOW_NewMenu, so the
            // only strip is the one attached through the guard, and the
            // program does not change the IDCMP flags. The font is the one
            // the window opened with, which stays open as long as the window.
            // Messages: window.class takes and replies the window's messages
            // itself, inside WM_HANDLEINPUT, so none is held between calls;
            // the guard's own `get_msg` is never called and no gadget list
            // is attached through it, so nothing the guard does looks at the
            // port.
            let window = unsafe { IWindow::borrow_raw(&self.toolkit.libs.intuition, window) };
            self.shown = Some((window, close));
        }
        self.shown_mut()
    }

    /// The open window, or `None` while it is closed.
    pub fn shown(&self) -> Option<&IWindow<'o>> {
        self.shown.as_ref().map(|(window, _)| window)
    }

    pub fn shown_mut(&mut self) -> Option<&mut IWindow<'o>> {
        self.shown.as_mut().map(|(window, _)| window)
    }

    /// Closes the window if it is open: a strip still attached is cleared
    /// and freed, then `WM_CLOSE` is sent.
    pub fn close(&mut self) {
        self.shown = None;
    }

    /// True while the object has a window open.
    pub fn is_open(&self) -> bool {
        self.toolkit.get(self.object, t::WINDOW_Window) != 0
    }

    /// The signals to wait for before calling [`WindowObject::next_event`].
    pub fn signal_mask(&self) -> u32 {
        self.toolkit.get(self.object, t::WINDOW_SigMask)
    }

    /// The next thing the user did (`WM_HANDLEINPUT`), or `None` when there
    /// is nothing more to handle.
    pub fn next_event(&self) -> Option<Event> {
        let mut code = 0u16;
        let result = self.toolkit.method(self.object, &mut [t::WM_HANDLEINPUT, (&raw mut code) as u32]);
        if result == t::WMHI_LASTMSG {
            return None;
        }
        let low = (result & 0xFFFF) as u16;
        Some(match result & t::WMHI_CLASSMASK {
            t::WMHI_CLOSEWINDOW => Event::Close,
            t::WMHI_GADGETUP => Event::Gadget(low, code),
            t::WMHI_MENUPICK => Event::Menu(low),
            t::WMHI_NEWSIZE => Event::Resized,
            t::WMHI_ICONIFY => Event::Iconify,
            _ => Event::Other,
        })
    }
}
