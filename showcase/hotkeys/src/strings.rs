//! The program's texts: built in, in English, and replaced by those of a
//! `locale.library` catalog where the user's language has one.
//! `hotkeys.cd` lists the same strings for translators.

use crate::config::from_latin1;
use crate::os;
use amiga_sys::Locale;
use amiga_sys::locale::Catalog;
use std::ffi::CStr;

macro_rules! messages {
    ($($name:ident = $text:literal;)*) => {
        /// A text of the program. Its number in the catalog is its
        /// position here, counted from 1.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Msg { $($name),* }

        impl Msg {
            pub const ALL: &'static [Msg] = &[$(Msg::$name),*];

            /// The built-in English text.
            pub fn default(self) -> &'static CStr {
                match self { $(Msg::$name => $text),* }
            }
        }
    };
}

messages! {
    BrokerTitle = c"Hotkeys 1.0";
    BrokerDescription = c"Hotkey launcher and text expander";
    WindowTitle = c"Hotkeys: settings";
    Hotkey = c"Hotkey";
    Action = c"Action";
    Capture = c"Capture";
    Add = c"Add";
    Remove = c"Remove";
    Test = c"Test";
    Save = c"Save";
    Help = c"Help";
    PressKey = c"Press the keys of the hotkey now.";
    KeyHasNoName = c"Commodities has no name for that key.";
    Added = c"Added.";
    Removed = c"Removed.";
    Saved = c"Saved";
    CannotSave = c"Cannot save";
    BadHotkey = c"Commodities cannot read that hotkey.";
    BadAction = c"Not an action";
    SelectFirst = c"Select a binding first.";
    Done = c"Done";
    Failed = c"Failed";
    NoHelp = c"No help: hotkeys.guide or amigaguide.library is missing.";
    HelpOpened = c"Help is opening.";
    Enabled = c"Hotkeys are on.";
    Disabled = c"Hotkeys are off.";
    AlreadyRunning = c"hotkeys is already running; its window has been asked to appear.";
    MenuProject = c"Project";
    MenuEdit = c"Edit";
    MenuSettings = c"Settings";
    Open = c"Open...";
    SaveAs = c"Save As...";
    Hide = c"Hide";
    About = c"About...";
    Quit = c"Quit Hotkeys...";
    Erase = c"Erase";
    Undo = c"Undo";
    EnabledItem = c"Enabled?";
    PopupItem = c"Popup at Start?";
    SaveSettings = c"Save Settings";
    OpenTitle = c"Open bindings";
    SaveTitle = c"Save bindings as";
    Opened = c"Opened";
    CannotOpen = c"Cannot open";
    Undone = c"Undone.";
    NothingToUndo = c"Nothing to undo.";
    SettingsSaved = c"Settings saved in the tool types of";
    CannotSaveSettings = c"Cannot save the settings";
    AboutText = c"Hotkey launcher and text expander\nA commodity with the ARexx port HOTKEYS";
    Ok = c"OK";
    QuitText = c"The bindings have changed\nsince they were saved.";
    QuitGadgets = c"Save|Discard|Cancel";
}

/// The texts in the user's language.
pub struct Strings<'l> {
    locale: Option<&'l Locale>,
    catalog: Option<Catalog<'l>>,
}

impl<'l> Strings<'l> {
    /// Opens the catalog if `locale.library` is there and has one.
    pub fn open(locale: Option<&'l Locale>) -> Self {
        Self { locale, catalog: locale.and_then(os::open_catalog) }
    }

    /// True if a catalog replaces the built-in texts.
    pub fn translated(&self) -> bool {
        self.catalog.is_some()
    }

    /// A text as a C string, for gadgets and titles.
    pub fn get(&self, msg: Msg) -> &CStr {
        match self.locale {
            Some(locale) => locale.GetCatalogStr(self.catalog.as_ref(), msg as i32 + 1, msg.default()),
            None => msg.default(),
        }
    }

    /// A text for printing.
    pub fn text(&self, msg: Msg) -> String {
        from_latin1(self.get(msg).to_bytes())
    }
}
