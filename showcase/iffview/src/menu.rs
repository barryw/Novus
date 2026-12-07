//! The menus, in the order and with the shortcuts of the Amiga User
//! Interface Style Guide: Project, Edit, and the program's own View. They
//! are a `NewMenu` array, as in C; each item carries its command as user
//! data, and each command knows the menu number of its item.

use amiga_sys::gadtools::NewMenu;
use amiga_sys::intuition::FULLMENUNUM;
use amiga_sys::types as t;

/// What a menu item asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Open,
    SaveAs,
    About,
    Quit,
    Copy,
    TopLeft,
    Centre,
    Information,
    TitleBar,
}

impl Command {
    pub const ALL: [Command; 9] = [Command::Open, Command::SaveAs, Command::About, Command::Quit, Command::Copy, Command::TopLeft, Command::Centre, Command::Information, Command::TitleBar];

    /// The item's `nm_UserData`: never 0, which a bar has.
    const fn id(self) -> u32 {
        self as u32 + 1
    }

    /// The command of an item with this user data.
    pub fn from_user_data(data: u32) -> Option<Command> {
        Command::ALL.into_iter().find(|command| command.id() == data)
    }

    /// The menu number of the command's item in [`MENU`]: its menu and its
    /// place in it, bars counted.
    pub const fn number(self) -> u16 {
        let (menu, item) = match self {
            Command::Open => (0, 0),
            Command::SaveAs => (0, 2),
            Command::About => (0, 4),
            Command::Quit => (0, 6),
            Command::Copy => (1, 0),
            Command::TopLeft => (2, 0),
            Command::Centre => (2, 1),
            Command::Information => (2, 3),
            Command::TitleBar => (2, 5),
        };
        FULLMENUNUM(menu, item, t::NOSUB as u16)
    }
}

const TITLE: u8 = t::NM_TITLE as u8;
const ITEM: u8 = t::NM_ITEM as u8;
/// An item with a checkmark the user switches on and off.
const TOGGLE: u16 = (t::CHECKIT | t::MENUTOGGLE) as u16;

pub const MENU: [NewMenu<'static>; 18] = [
    NewMenu::new(TITLE, c"Project", None, 0, 0, 0),
    NewMenu::new(ITEM, c"Open...", Some(c"O"), 0, 0, Command::Open.id()),
    NewMenu::barlabel(ITEM),
    NewMenu::new(ITEM, c"Save As...", Some(c"A"), 0, 0, Command::SaveAs.id()),
    NewMenu::barlabel(ITEM),
    NewMenu::new(ITEM, c"About...", None, 0, 0, Command::About.id()),
    NewMenu::barlabel(ITEM),
    NewMenu::new(ITEM, c"Quit Iffview...", Some(c"Q"), 0, 0, Command::Quit.id()),
    NewMenu::new(TITLE, c"Edit", None, 0, 0, 0),
    NewMenu::new(ITEM, c"Copy", Some(c"C"), 0, 0, Command::Copy.id()),
    NewMenu::new(TITLE, c"View", None, 0, 0, 0),
    NewMenu::new(ITEM, c"Show Top Left", None, 0, 0, Command::TopLeft.id()),
    NewMenu::new(ITEM, c"Show Centre", None, 0, 0, Command::Centre.id()),
    NewMenu::barlabel(ITEM),
    NewMenu::new(ITEM, c"Information...", None, 0, 0, Command::Information.id()),
    NewMenu::barlabel(ITEM),
    NewMenu::new(ITEM, c"Title Bar?", None, TOGGLE, 0, Command::TitleBar.id()),
    NewMenu::END,
];
