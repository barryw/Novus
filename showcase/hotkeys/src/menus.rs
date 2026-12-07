//! The settings window's menus, in the order and with the shortcuts of the
//! Amiga User Interface Style Guide: what they are, where each item is, and
//! which items can be used. Nothing here calls the system, so the tests run
//! on the development machine.

use std::ffi::CStr;

/// What a menu item does. The number is the item's `nm_UserData`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Command {
    Open = 1,
    Save,
    SaveAs,
    Hide,
    About,
    Quit,
    Erase,
    Undo,
    Add,
    Remove,
    Test,
    Capture,
    Enabled,
    Popup,
    SaveSettings,
}

impl Command {
    pub const ALL: [Command; 15] = [
        Command::Open,
        Command::Save,
        Command::SaveAs,
        Command::Hide,
        Command::About,
        Command::Quit,
        Command::Erase,
        Command::Undo,
        Command::Add,
        Command::Remove,
        Command::Test,
        Command::Capture,
        Command::Enabled,
        Command::Popup,
        Command::SaveSettings,
    ];

    /// The command an item's user data names.
    pub fn from_id(id: u32) -> Option<Command> {
        Self::ALL.into_iter().find(|&command| command as u32 == id)
    }

    /// This command's bit in a [`MenuState`].
    pub const fn bit(self) -> u16 {
        1 << (self as u8 - 1)
    }

    /// The menu and the item of this command, counted from 0; a separator
    /// bar is an item too.
    pub fn place(self) -> (u16, u16) {
        let (mut menu, mut item) = (0, 0);
        for entry in BAR {
            match entry {
                Entry::Title(0) => {}
                Entry::Title(_) => (menu, item) = (menu + 1, 0),
                Entry::Item(command, _) | Entry::Toggle(command) if command == self => break,
                _ => item += 1,
            }
        }
        (menu, item)
    }

    /// True for an item with a checkmark.
    pub fn is_toggle(self) -> bool {
        BAR.contains(&Entry::Toggle(self))
    }
}

/// One entry of the menus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    /// A menu, by its number among the titles.
    Title(usize),
    /// An item and its Right-Amiga shortcut.
    Item(Command, Option<&'static CStr>),
    /// An item that is on or off and shows a checkmark.
    Toggle(Command),
    /// A separator bar.
    Bar,
}

/// The four menus: Project, Edit, Hotkey, Settings.
pub const TITLES: usize = 4;

/// The menu strip. The guide's order: Project, Edit, the program's own menu,
/// Settings; in Project, Open, the saves, Hide, About and Quit, each group
/// behind a bar; in Edit, Erase and then Undo.
pub const BAR: [Entry; 26] = [
    Entry::Title(0),
    Entry::Item(Command::Open, Some(c"O")),
    Entry::Bar,
    Entry::Item(Command::Save, Some(c"S")),
    Entry::Item(Command::SaveAs, Some(c"A")),
    Entry::Bar,
    Entry::Item(Command::Hide, None),
    Entry::Bar,
    Entry::Item(Command::About, None),
    Entry::Bar,
    Entry::Item(Command::Quit, Some(c"Q")),
    Entry::Title(1),
    Entry::Item(Command::Erase, None),
    Entry::Bar,
    Entry::Item(Command::Undo, Some(c"Z")),
    Entry::Title(2),
    Entry::Item(Command::Add, None),
    Entry::Item(Command::Remove, None),
    Entry::Item(Command::Test, None),
    Entry::Item(Command::Capture, None),
    Entry::Bar,
    Entry::Toggle(Command::Enabled),
    Entry::Title(3),
    Entry::Toggle(Command::Popup),
    Entry::Bar,
    Entry::Item(Command::SaveSettings, None),
];

/// Which items cannot be used now and which toggles are on: a bit for each
/// [`Command`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuState {
    /// The ghosted items.
    pub off: u16,
    /// The toggles that show their checkmark.
    pub checked: u16,
}

impl MenuState {
    /// The same with `command` ghosted if `ghosted`.
    #[must_use]
    pub fn ghost(mut self, command: Command, ghosted: bool) -> Self {
        if ghosted {
            self.off |= command.bit();
        }
        self
    }

    /// The same with the checkmark of `command` shown if `checked`.
    #[must_use]
    pub fn check(mut self, command: Command, checked: bool) -> Self {
        if checked {
            self.checked |= command.bit();
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_is_one_item() {
        for command in Command::ALL {
            let found = BAR.iter().filter(|entry| matches!(entry, Entry::Item(known, _) | Entry::Toggle(known) if *known == command)).count();
            assert_eq!(found, 1, "{command:?}");
            assert_eq!(Command::from_id(command as u32), Some(command));
        }
        assert_eq!(Command::from_id(0), None);
        assert_eq!(Command::from_id(16), None);
        let titles: Vec<usize> = BAR.iter().filter_map(|entry| if let Entry::Title(title) = entry { Some(*title) } else { None }).collect();
        assert_eq!(titles, (0..TITLES).collect::<Vec<_>>());
    }

    #[test]
    fn the_places_count_bars() {
        assert_eq!(Command::Open.place(), (0, 0));
        assert_eq!(Command::Save.place(), (0, 2));
        assert_eq!(Command::Quit.place(), (0, 9));
        assert_eq!(Command::Erase.place(), (1, 0));
        assert_eq!(Command::Undo.place(), (1, 2));
        assert_eq!(Command::Enabled.place(), (2, 5));
        assert_eq!(Command::SaveSettings.place(), (3, 2));
        let mut places: Vec<_> = Command::ALL.map(Command::place).to_vec();
        places.dedup();
        assert_eq!(places.len(), Command::ALL.len());
    }

    #[test]
    fn the_shortcuts_are_the_guides() {
        let shortcut = |command| BAR.iter().find_map(|entry| if let Entry::Item(known, key) = entry { (*known == command).then_some(*key) } else { None }).flatten();
        assert_eq!(shortcut(Command::Open), Some(c"O"));
        assert_eq!(shortcut(Command::Save), Some(c"S"));
        assert_eq!(shortcut(Command::SaveAs), Some(c"A"));
        assert_eq!(shortcut(Command::Quit), Some(c"Q"));
        assert_eq!(shortcut(Command::Undo), Some(c"Z"));
        let keys = BAR.iter().filter(|entry| matches!(entry, Entry::Item(_, Some(_)))).count();
        assert_eq!(keys, 5);
    }

    #[test]
    fn bars_separate_groups_and_toggles() {
        for (index, entry) in BAR.iter().enumerate() {
            let (before, after) = (index.checked_sub(1).map(|index| BAR[index]), BAR.get(index + 1).copied());
            match entry {
                // No menu starts or ends with a bar, and no two bars meet.
                Entry::Bar => assert!(matches!(before, Some(Entry::Item(..) | Entry::Toggle(_))) && matches!(after, Some(Entry::Item(..) | Entry::Toggle(_)))),
                // A toggle has no plain item next to it.
                Entry::Toggle(_) => assert!(!matches!(before, Some(Entry::Item(..))) && !matches!(after, Some(Entry::Item(..)))),
                // Every menu has an item.
                Entry::Title(_) => assert!(matches!(after, Some(Entry::Item(..) | Entry::Toggle(_)))),
                Entry::Item(..) => {}
            }
        }
        assert!(Command::Enabled.is_toggle() && Command::Popup.is_toggle() && !Command::Save.is_toggle());
    }

    #[test]
    fn a_state_has_a_bit_for_each_command() {
        let state = MenuState::default().ghost(Command::Save, true).ghost(Command::Undo, false).check(Command::Popup, true);
        assert_eq!(state, MenuState { off: Command::Save.bit(), checked: Command::Popup.bit() });
        assert_eq!(Command::ALL.iter().fold(0, |bits, command| bits | command.bit()), 0x7FFF);
    }
}
