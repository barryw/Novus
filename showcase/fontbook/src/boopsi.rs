//! The ReAction classes, and the gadgets fontbook makes of them. Each
//! object is an `amiga_sys::intuition::Object`, which disposes of itself
//! and of what it owns; a gadget given to a group, and a group given to
//! the window, move into it, so the window object at the top owns them all
//! with their texts, label lists and column information.

use crate::fonts::{self, Snapshot};
use crate::sys::Libs;
use amiga_sys::intuition::{Attr, Bevel, Class, Object, ObjectTag, Orientation, Position, Screen, WindowTag};
use amiga_sys::listbrowser::{ColumnTag, NodeTag};
use amiga_sys::types as t;
use amiga_sys::{Intuition, OpenError};
use std::ffi::{CStr, CString};

/// The class libraries, open while any object of theirs exists, and
/// intuition.library, which makes the objects.
pub struct Classes<'a> {
    intuition: &'a Intuition,
    pub window: amiga_sys::Window,
    layout: amiga_sys::Layout,
    pub listbrowser: amiga_sys::Listbrowser,
    pub chooser: amiga_sys::Chooser,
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

/// A gadget's text as the classes take it: Latin-1 without NULs.
pub fn c_string(text: &str) -> CString {
    CString::new(fonts::to_latin1(text).into_iter().filter(|&byte| byte != 0).collect::<Vec<u8>>()).unwrap_or_default()
}

/// A gadget, a label beside it and its weights of 0 to 100 for sharing
/// spare width and height, to add to a group.
pub struct Child<'a> {
    object: Object<'a>,
    label: Option<&'static CStr>,
    weight: (u16, u16),
    image: bool,
}

impl<'a> Child<'a> {
    pub fn of(object: Object<'a>) -> Self {
        Self { object, label: None, weight: (100, 100), image: false }
    }

    pub fn label(mut self, text: &'static CStr) -> Self {
        self.label = Some(text);
        self
    }

    pub fn weight(mut self, width: u16, height: u16) -> Self {
        self.weight = (width.min(100), height.min(100));
        self
    }
}

impl<'a> Classes<'a> {
    /// Opens the classes of AmigaOS 3.2. The error names the first one missing.
    pub fn open(intuition: &'a Intuition) -> Result<Self, OpenError> {
        Ok(Self {
            intuition,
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

    fn new<'c>(&'a self, class: Option<Class<'a>>, tags: impl IntoIterator<Item = ObjectTag<'a, 'c>>) -> Option<Object<'a>> {
        self.intuition.NewObjectA(class?, tags)
    }

    /// A gadget that reports its release with its ID.
    fn gadget<'c>(&'a self, class: Option<Class<'a>>, id: u16, tags: impl IntoIterator<Item = ObjectTag<'a, 'c>>) -> Option<Object<'a>> {
        self.new(class, [ObjectTag::GA_ID(id), ObjectTag::GA_RelVerify(true)].into_iter().chain(tags))
    }

    pub fn button(&'a self, id: u16, text: &CStr) -> Option<Object<'a>> {
        self.gadget(self.button.BUTTON_GetClass(), id, [ObjectTag::GA_Text(text)])
    }

    pub fn checkbox(&'a self, id: u16, text: &CStr, checked: bool) -> Option<Object<'a>> {
        self.gadget(self.checkbox.CHECKBOX_GetClass(), id, [ObjectTag::GA_Text(text), ObjectTag::GA_Selected(checked)])
    }

    /// A number of up to four characters.
    pub fn integer(&'a self, id: u16, number: i32, minimum: i32, maximum: i32) -> Option<Object<'a>> {
        let tags = [ObjectTag::INTEGER_MaxChars(4), ObjectTag::INTEGER_Number(number), ObjectTag::INTEGER_Minimum(minimum), ObjectTag::INTEGER_Maximum(maximum), ObjectTag::GA_TabCycle(true)];
        self.gadget(self.integer.INTEGER_GetClass(), id, tags)
    }

    pub fn slider(&'a self, id: u16, level: i16, minimum: i16, maximum: i16) -> Option<Object<'a>> {
        let tags = [ObjectTag::SLIDER_Level(level), ObjectTag::SLIDER_Min(minimum), ObjectTag::SLIDER_Max(maximum), ObjectTag::SLIDER_Orientation(Orientation::Horizontal)];
        self.gadget(self.slider.SLIDER_GetClass(), id, tags)
    }

    /// A string gadget whose buffer holds `size` bytes, its NUL included
    /// (2 to 128); it copies `text`, cut to fit.
    pub fn string(&'a self, id: u16, text: &str, size: u8) -> Option<Object<'a>> {
        let text = c_string(text);
        let tags = [ObjectTag::STRINGA_MaxChars(size), ObjectTag::STRINGA_TextVal(&text), ObjectTag::GA_TabCycle(true)];
        self.gadget(self.string.STRING_GetClass(), id, tags)
    }

    /// A file name with a button that opens a save requester; it copies `path`.
    pub fn getfile(&'a self, id: u16, title: &CStr, path: &str) -> Option<Object<'a>> {
        let path = c_string(path);
        let tags = [ObjectTag::GETFILE_TitleText(title), ObjectTag::GETFILE_FullFile(&path), ObjectTag::GETFILE_DoSaveMode(true), ObjectTag::GETFILE_ReadOnly(false)];
        self.gadget(self.getfile.GETFILE_GetClass(), id, tags)
    }

    /// An area the program draws in: a field-style bevel that the gadget
    /// draws, and an inside it leaves alone. It is read-only: a selectable
    /// space reports a click only to its ICA_TARGET, never as a release, so a
    /// click must fall through to the window as `IDCMP_MOUSEBUTTONS`.
    pub fn space(&'a self, id: u16, min_width: u16, min_height: u16) -> Option<Object<'a>> {
        let tags = [ObjectTag::SPACE_MinWidth(min_width), ObjectTag::SPACE_MinHeight(min_height), ObjectTag::SPACE_BevelStyle(Bevel::Field), ObjectTag::SPACE_Transparent(true), ObjectTag::GA_ReadOnly(true)];
        self.gadget(self.space.SPACE_GetClass(), id, tags)
    }

    /// A horizontal separator line: a bevel.image for a group.
    pub fn separator(&'a self) -> Option<Child<'a>> {
        let object = self.new(self.bevel.BEVEL_GetClass(), [ObjectTag::BEVEL_Style(Bevel::SBarVert)])?;
        Some(Child { object, label: None, weight: (100, 0), image: true })
    }

    /// The labels of a chooser, which the gadget owns once given them.
    pub fn choices(&'a self, choices: &[String]) -> Option<amiga_sys::chooser::List<'a>> {
        let mut list = self.chooser.NewList()?;
        for choice in choices {
            list.AddTail(self.chooser.AllocChooserNodeA(&c_string(choice))?).ok()?;
        }
        Some(list)
    }

    pub fn chooser(&'a self, id: u16, choices: &[String], selected: u16) -> Option<Object<'a>> {
        let tags = [ObjectTag::CHOOSER_PopUp(true), ObjectTag::CHOOSER_Labels(self.choices(choices)?), ObjectTag::CHOOSER_Selected(selected)];
        self.gadget(self.chooser.CHOOSER_GetClass(), id, tags)
    }

    /// Tabs numbered by their position, the first one current.
    pub fn clicktab(&'a self, id: u16, tabs: &[&str]) -> Option<Object<'a>> {
        let mut list = self.clicktab.NewList()?;
        for (number, tab) in tabs.iter().enumerate() {
            list.AddTail(self.clicktab.AllocClickTabNodeA(&c_string(tab), number as i16)?).ok()?;
        }
        self.gadget(self.clicktab.CLICKTAB_GetClass(), id, [ObjectTag::CLICKTAB_Labels(list), ObjectTag::CLICKTAB_Current(0)])
    }

    /// A list with a titled column for each `(title, weight)`, sorted by the
    /// gadget when a title is clicked. `rows` holds one string for each
    /// column; each row carries its index in `rows` as its user data.
    pub fn listbrowser(&'a self, id: u16, columns: &[(&CStr, u16)], rows: &[Vec<String>]) -> Option<Object<'a>> {
        let titles: Vec<[ColumnTag<'_>; 4]> = columns.iter().map(|&(title, weight)| [ColumnTag::LBCIA_Title(title), ColumnTag::LBCIA_Weight(weight), ColumnTag::LBCIA_AutoSort(true), ColumnTag::LBCIA_SortArrow(true)]).collect();
        let info = self.listbrowser.v45()?.AllocLBColumnInfoA(&titles.iter().map(|column| column.as_slice()).collect::<Vec<_>>())?;
        let mut list = self.listbrowser.NewList()?;
        for (index, row) in rows.iter().enumerate() {
            let texts: Vec<CString> = row.iter().map(|text| c_string(text)).collect();
            let mut node = self.listbrowser.AllocListBrowserNodeA(&texts.iter().map(CString::as_c_str).collect::<Vec<_>>())?;
            self.listbrowser.SetListBrowserNodeAttrsA(&mut node, &[NodeTag::LBNA_UserData(index as u32)]);
            // Refused for a row with another number of columns than the first.
            list.AddTail(node).ok()?;
        }
        let tags = [
            ObjectTag::LISTBROWSER_ColumnInfo(info),
            ObjectTag::LISTBROWSER_Labels(list),
            ObjectTag::LISTBROWSER_ColumnTitles(true),
            ObjectTag::LISTBROWSER_TitleClickable(true),
            ObjectTag::LISTBROWSER_ShowSelected(true),
            ObjectTag::LISTBROWSER_SortColumn(0),
            ObjectTag::LISTBROWSER_MinVisible(3),
            ObjectTag::LISTBROWSER_Selected((!rows.is_empty()).then_some(0)),
        ];
        self.gadget(self.listbrowser.LISTBROWSER_GetClass(), id, tags)
    }

    /// A layout group of `children`, side by side or one above the other,
    /// which owns them.
    pub fn group(&'a self, orientation: Orientation, children: Vec<Child<'a>>) -> Option<Object<'a>> {
        let mut tags = vec![ObjectTag::LAYOUT_Orientation(orientation), ObjectTag::LAYOUT_SpaceInner(true)];
        for child in children {
            tags.push(if child.image { ObjectTag::LAYOUT_AddImage(child.object) } else { ObjectTag::LAYOUT_AddChild(child.object) });
            if let Some(text) = child.label {
                tags.push(ObjectTag::CHILD_Label(self.new(self.label.LABEL_GetClass(), [ObjectTag::LABEL_Text(text)])?));
            }
            tags.extend([ObjectTag::CHILD_WeightedWidth(child.weight.0), ObjectTag::CHILD_WeightedHeight(child.weight.1)]);
        }
        self.new(self.layout.LAYOUT_GetClass(), tags)
    }

    /// A window on `screen` showing `root`, with a close, depth, size and
    /// iconify gadget, for new-look menus. window.class wants a port for
    /// Workbench's messages before it shows the iconify gadget; the object
    /// owns it. The menu strip is the program's own: see `App::open`.
    pub fn window(&'a self, libs: &'a Libs, title: &CStr, screen: &'a Screen<'a>, at: Option<Snapshot>, root: Object<'a>) -> Option<Object<'a>> {
        let (screen_width, screen_height) = (screen.width().max(320) as u16, screen.height().max(200) as u16);
        let place = match at {
            Some(at) => vec![ObjectTag::WA(WindowTag::Left(at.left)), ObjectTag::WA(WindowTag::Top(at.top)), ObjectTag::WA(WindowTag::InnerWidth(at.width)), ObjectTag::WA(WindowTag::InnerHeight(at.height))],
            None => vec![ObjectTag::WINDOW_Position(Position::CenterScreen), ObjectTag::WA(WindowTag::InnerWidth((screen_width - 40).min(600))), ObjectTag::WA(WindowTag::InnerHeight((screen_height - 40).min(380)))],
        };
        // The program draws in the window itself, and can only do that again
        // when it is told to: Intuition keeps the hidden parts.
        let tags = [
            ObjectTag::WA(WindowTag::Title(title)),
            ObjectTag::WA(WindowTag::Screen(screen)),
            ObjectTag::WA(WindowTag::DragBar(true)),
            ObjectTag::WA(WindowTag::CloseGadget(true)),
            ObjectTag::WA(WindowTag::DepthGadget(true)),
            ObjectTag::WA(WindowTag::SizeGadget(true)),
            ObjectTag::WA(WindowTag::Activate(true)),
            ObjectTag::WA(WindowTag::SmartRefresh(true)),
            ObjectTag::WA(WindowTag::IDCMP(t::IDCMP_GADGETUP | t::IDCMP_CLOSEWINDOW | t::IDCMP_MENUPICK | t::IDCMP_NEWSIZE | t::IDCMP_MOUSEBUTTONS)),
            ObjectTag::WA(WindowTag::NewLookMenus(true)),
            ObjectTag::WINDOW_IconifyGadget(true),
            ObjectTag::WINDOW_AppPort(libs.exec.CreateMsgPort()?),
            ObjectTag::WINDOW_Layout(root),
        ];
        self.new(self.window.WINDOW_GetClass(), tags.into_iter().chain(place))
    }
}

/// A numeric attribute of a gadget.
#[derive(Clone, Copy)]
pub enum Value {
    /// clicktab.gadget: the number of the current tab.
    Tab,
    /// listbrowser.gadget: the position of the selected row, `!0` for none.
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
    pub fn attr(self) -> Attr {
        match self {
            Self::Tab => Attr::CLICKTAB_Current,
            Self::Row => Attr::LISTBROWSER_Selected,
            Self::Choice => Attr::CHOOSER_Selected,
            Self::Number => Attr::INTEGER_Number,
            Self::Level => Attr::SLIDER_Level,
            Self::Checked => Attr::GA_Selected,
        }
    }

    /// The tag that sets the attribute to `value`. The typed tags refuse a
    /// tab, row or choice the gadget does not have, and a number too long
    /// for the integer gadget.
    pub fn tag<'a>(self, value: u32) -> ObjectTag<'a, 'a> {
        match self {
            Self::Tab => ObjectTag::CLICKTAB_Current(value as u16),
            Self::Row => ObjectTag::LISTBROWSER_Selected(u16::try_from(value).ok()),
            Self::Choice => ObjectTag::CHOOSER_Selected(value as u16),
            Self::Number => ObjectTag::INTEGER_Number(value as i32),
            Self::Level => ObjectTag::SLIDER_Level(value as i16),
            Self::Checked => ObjectTag::GA_Selected(value != 0),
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
    /// The left button went down outside every gadget.
    Press,
    Resized,
    Iconify,
    Other,
}

impl Event {
    /// The event of a `WM_HANDLEINPUT` result and code.
    pub fn of((result, code): (u32, u16)) -> Self {
        let low = (result & 0xFFFF) as u16;
        match result & t::WMHI_CLASSMASK {
            t::WMHI_CLOSEWINDOW => Self::Close,
            t::WMHI_GADGETUP => Self::Gadget(low, code),
            t::WMHI_MENUPICK => Self::Menu(low),
            t::WMHI_NEWSIZE => Self::Resized,
            t::WMHI_ICONIFY => Self::Iconify,
            t::WMHI_MOUSEBUTTONS if u32::from(code) == t::SELECTDOWN => Self::Press,
            _ => Self::Other,
        }
    }
}
