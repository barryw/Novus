//! How the program was asked to run: the standard commodity settings, from
//! the tool types of an icon and from the shell's command line.

use crate::config::from_latin1;
use crate::os::ShellArgs;
use amiga_sys::Icon;
use amiga_sys::icon::DiskObject;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// `CX_PRIORITY`: the broker's place among the commodities.
    pub priority: i8,
    /// `CX_POPKEY`: the hotkey that shows the settings window.
    pub popkey: String,
    /// `CX_POPUP`: show the settings window at once.
    pub popup: bool,
    /// `CONFIG`: the file of bindings.
    pub config: String,
}

impl Default for Options {
    fn default() -> Self {
        Self { priority: 0, popkey: "ctrl alt h".into(), popup: false, config: "S:hotkeys.cfg".into() }
    }
}

fn priority(number: i32) -> i8 {
    number.clamp(i8::MIN.into(), i8::MAX.into()) as i8
}

impl Options {
    /// Takes what the icon's tool types say.
    pub fn apply_icon(&mut self, icon: &Icon, object: &DiskObject<'_>) {
        let text = |name| icon.FindToolType(object, name).map(|value| from_latin1(value.to_bytes()));
        if let Some(number) = text(c"CX_PRIORITY").and_then(|value| value.trim().parse().ok()) {
            self.priority = priority(number);
        }
        if let Some(keys) = text(c"CX_POPKEY").filter(|keys| !keys.trim().is_empty()) {
            self.popkey = keys;
        }
        if let Some(value) = icon.FindToolType(object, c"CX_POPUP") {
            self.popup = icon.MatchToolValue(value, c"YES");
        }
        if let Some(path) = text(c"CONFIG").filter(|path| !path.is_empty()) {
            self.config = path;
        }
    }

    /// Takes what the command line says.
    pub fn apply_shell(&mut self, args: ShellArgs) {
        if let Some(number) = args.priority {
            self.priority = priority(number);
        }
        if let Some(keys) = args.popkey {
            self.popkey = keys;
        }
        if let Some(value) = args.popup {
            self.popup = value.eq_ignore_ascii_case("yes");
        }
        if let Some(path) = args.config {
            self.config = path;
        }
    }
}
