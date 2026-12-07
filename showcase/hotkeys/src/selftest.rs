//! `--selftest`: drives the real program without a user. It creates the
//! broker, presses hotkeys through the input stream, talks to the ARexx
//! port from a second port, works the settings window's handlers, saves and
//! reloads, and checks that everything is gone afterwards.

use crate::app::{self, App, BROKER_NAME, Flow, Libs, PORT_NAME, StartError, VERSION};
use crate::config::{self, Action, c_string, from_latin1};
use crate::gadgets::{Control, Panel, PanelEvent, PanelText};
use crate::keys::{self, Stroke};
use crate::options::Options;
use crate::os::{self, Broker, CxEvent, RexxClient, RexxOutcome};
use crate::strings::{Msg, Strings};
use amiga_sys::dos::Access;
use amiga_sys::icon::IconType;
use amiga_sys::types as t;
use amiga_sys::{Commodities, Rexxsyslib};
use std::process::ExitCode;

const CONFIG: &str = "RAM:hotkeys-selftest.cfg";
const OUTPUT: &str = "RAM:hotkeys-selftest.out";
const ICON: &std::ffi::CStr = c"RAM:hotkeys-selftest";
const TYPED: &str = "Hi, Amiga!\n";
const BINDINGS: &str = "# hotkeys selftest
\"ctrl alt t\" run Echo >RAM:hotkeys-selftest.out fired
\"ctrl alt i\" insert Hi, Amiga!\\n
\"ctrl alt w\" window Hotkeys
\"ctrl alt s\" screen Workbench
\"ctrl alt r\" rexx HOTKEYS VERSION
";

type Step = Result<String, String>;

#[derive(Default)]
struct Report {
    passed: usize,
    skipped: usize,
    failures: Vec<String>,
}

impl Report {
    fn step(&mut self, name: &str, result: Step) {
        match result {
            Ok(detail) => {
                println!("ok   {name}: {detail}");
                self.passed += 1;
            }
            Err(why) => {
                println!("FAIL {name}: {why}");
                self.failures.push(format!("{name}: {why}"));
            }
        }
    }

    fn skip(&mut self, name: &str, why: &str) {
        println!("skip {name}: {why}");
        self.skipped += 1;
    }
}

fn ensure(condition: bool, otherwise: impl FnOnce() -> String) -> Result<(), String> {
    if condition { Ok(()) } else { Err(otherwise()) }
}

/// Calls `done` every two ticks until it is true or `ticks` have passed.
fn wait_for(libs: &Libs, ticks: u32, mut done: impl FnMut() -> bool) -> bool {
    for _ in 0..ticks / 2 {
        if done() {
            return true;
        }
        libs.dos.Delay(2);
    }
    done()
}

/// The key press a hotkey description stands for.
fn stroke_for(cx: &Commodities, keys: &str) -> Result<Stroke, String> {
    let mut ix = os::blank_ix();
    cx.ParseIX(&c_string(keys), &mut ix).map_err(|code| format!("ParseIX \"{keys}\": {code}"))?;
    let stroke = Stroke::plain(ix.ix_Code, ix.ix_Qualifier);
    ensure(os::matches(cx, &ix, stroke), || format!("MatchIX does not match \"{keys}\" with its own key"))?;
    Ok(stroke)
}

pub fn run(libs: &Libs, strings: &Strings<'_>, options: &Options) -> ExitCode {
    let mut report = Report::default();
    println!("hotkeys selftest: priority {}, pop key \"{}\", popup {}", options.priority, options.popkey, options.popup);
    report.step("keymap", keymap(libs));
    report.step("config file", config_file());
    match &libs.icon {
        Some(_) => report.step("tool types", tool_types(libs)),
        None => report.skip("tool types", "icon.library is not there"),
    }
    report.step("strings", texts(libs, strings));
    report.step("window", bare_window(libs, strings));

    match (&libs.commodities, &libs.rexx) {
        (Some(cx), rexx) => {
            match rexx {
                Some(rexx) => commodity(libs, strings, options, cx, rexx, &mut report),
                None => report.skip("the commodity with ARexx", "rexxsyslib.library version 37 or later is not installed"),
            }
            report.step("without ARexx", without_arexx(libs, strings, options, cx));
            match rexx {
                Some(rexx) => report.step("memory", memory(libs, strings, options, cx, rexx)),
                None => report.skip("memory", "measured with the ARexx steps"),
            }
        }
        (None, _) => {
            report.skip("the commodity", "commodities.library is not installed: no broker, no hotkeys, no ARexx port");
            report.step("start without it", match App::start_with(libs, strings, options.clone(), None) {
                Err(error @ StartError::Missing(_)) => Ok(format!("refused: {error}")),
                Err(error) => Err(format!("refused for another reason: {error}")),
                Ok(_) => Err("started".into()),
            });
        }
    }
    for file in [CONFIG, OUTPUT] {
        let _ = std::fs::remove_file(file);
    }
    match report.failures.first() {
        None if report.skipped == 0 => println!("PASS selftest: {} steps", report.passed),
        None => println!("PASS selftest: {} steps, {} skipped", report.passed, report.skipped),
        Some(first) => println!("FAIL selftest: {first}"),
    }
    if report.failures.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(10) }
}

// ------------------------------------------------- steps that need no broker

/// Text to key presses and back, through the current key map.
fn keymap(libs: &Libs) -> Step {
    let strokes = app::strokes(&libs.keymap, TYPED)?;
    ensure(strokes.len() == TYPED.len(), || format!("{} strokes for {} characters", strokes.len(), TYPED.len()))?;
    let mut back = Vec::new();
    for stroke in &strokes {
        back.extend(app::typed(&libs.keymap, stroke.code, stroke.qualifier).ok_or("MapRawKey failed")?);
    }
    ensure(back == b"Hi, Amiga!\r", || format!("the strokes type {:?}", from_latin1(&back)))?;
    let accent = match app::strokes(&libs.keymap, "\u{e9}") {
        Ok(strokes) if strokes[0].dead != [0; 4] => "e acute takes a dead key",
        Ok(_) => "e acute is one key",
        Err(_) => "e acute cannot be typed",
    };
    Ok(format!("MapANSI and MapRawKey agree on {} keys; {accent}", strokes.len()))
}

/// The test configuration, through a file in RAM:.
fn config_file() -> Step {
    let (bindings, errors) = config::parse(BINDINGS);
    ensure(bindings.len() == 5 && errors.is_empty(), || format!("{} bindings, errors {errors:?}", bindings.len()))?;
    std::fs::write(CONFIG, config::to_latin1(&config::format(&bindings, "selftest"))).map_err(|error| format!("write {CONFIG}: {error}"))?;
    let read = std::fs::read(CONFIG).map_err(|error| format!("read {CONFIG}: {error}"))?;
    ensure(config::parse(&from_latin1(&read)) == (bindings, Vec::new()), || "the file reads back differently".into())?;
    Ok(format!("5 bindings written to {CONFIG} and read back"))
}

/// The commodity settings, from the tool types of an icon made for the test.
fn tool_types(libs: &Libs) -> Step {
    let icon = libs.icon.as_ref().ok_or("no icon.library")?;
    let mut object = icon.GetDefDiskObject(IconType::Tool).ok_or("no default tool icon")?;
    let types = [c"CX_PRIORITY=7", c"CX_POPKEY=ctrl alt p", c"CX_POPUP=yes", c"DONOTWAIT", c"CONFIG=RAM:other.cfg"];
    os::with_tool_types(&mut object, &types, |object| icon.PutDiskObject(ICON, object)).map_err(|error| format!("PutDiskObject: {error}"))?;
    drop(object);
    let mut options = Options::default();
    {
        let object = icon.GetDiskObject(ICON).ok_or("the icon written cannot be read")?;
        options.apply_icon(icon, &object);
    }
    icon.DeleteDiskObject(ICON).map_err(|error| format!("DeleteDiskObject: {error}"))?;
    let wanted = Options { priority: 7, popkey: "ctrl alt p".into(), popup: true, config: "RAM:other.cfg".into() };
    ensure(options == wanted, || format!("read {options:?}"))?;
    Ok("CX_PRIORITY, CX_POPKEY, CX_POPUP and CONFIG read from an icon".into())
}

fn texts(libs: &Libs, strings: &Strings<'_>) -> Step {
    ensure(Msg::ALL.iter().all(|&msg| !strings.get(msg).is_empty()), || "an empty string".into())?;
    Ok(format!(
        "{} strings, {}",
        Msg::ALL.len(),
        match (&libs.locale, strings.translated()) {
            (None, _) => "built in: locale.library is not there",
            (Some(_), false) => "built in: no catalog for the user's language",
            (Some(_), true) => "from hotkeys.catalog",
        }
    ))
}

/// The settings window on its own: opens, fills, reads back, closes.
fn bare_window(libs: &Libs, strings: &Strings<'_>) -> Step {
    let screen = libs.intuition.LockPubScreen(None).ok_or("no public screen")?;
    let label = strings.get(Msg::Add);
    let text = PanelText { title: strings.get(Msg::WindowTitle), hotkey: strings.get(Msg::Hotkey), action: strings.get(Msg::Action), capture: label, add: label, remove: label, test: label, save: label, help: label };
    let mut panel = Panel::open(&libs.intuition, &libs.gadtools, &screen, &text, &["one".to_string()]).map_err(|error| format!("{error:?}"))?;
    panel.set_rows(&["first".into(), "second".into(), "third".into()], Some(1));
    panel.set_text(Control::Hotkey, "ctrl alt x");
    panel.set_text(Control::Action, "insert Gr\u{fc}\u{df}e");
    panel.set_status("selftest");
    ensure(panel.text(Control::Hotkey) == "ctrl alt x" && panel.text(Control::Action) == "insert Gr\u{fc}\u{df}e", || "a string gadget does not hold what was put in it".into())?;
    let active = wait_for(libs, 50, || panel.is_active());
    panel.set_rows(&[], None);
    ensure(panel.next_event().is_none(), || "an event nobody caused".into())?;
    Ok(format!("opened on the default public screen, {}, filled and closed", if active { "active" } else { "not active" }))
}

// ---------------------------------------------------- steps of the commodity

fn commodity(libs: &Libs, strings: &Strings<'_>, options: &Options, cx: &Commodities, rexx: &Rexxsyslib, report: &mut Report) {
    if let Err(error) = std::fs::write(CONFIG, BINDINGS) {
        return report.step("start", Err(format!("write {CONFIG}: {error}")));
    }
    let options = Options { config: CONFIG.into(), popup: false, ..options.clone() };
    let mut app = match App::start(libs, strings, options.clone()) {
        Ok(app) => app,
        Err(error) => return report.step("start", Err(error.to_string())),
    };
    report.step("start", (|| {
        ensure(app.bindings.len() == 5, || format!("{} of 5 bindings loaded", app.bindings.len()))?;
        ensure(libs.exec.FindPort(PORT_NAME).is_some(), || "no public port HOTKEYS".into())?;
        Ok("broker created, 5 hotkeys parsed and attached, port HOTKEYS public".into())
    })());
    report.step("bad hotkeys", bad_hotkeys(&mut app));
    report.step("unique", unique(libs, strings, &options, &mut app));
    report.step("hotkey runs a command", hotkey_runs(libs, cx, &mut app));
    report.step("text is typed", text_is_typed(libs, &mut app));
    report.step("exchange commands", exchange(&mut app));
    report.step("settings window", settings(libs, strings, cx, &mut app));
    match RexxClient::new(rexx, &libs.exec) {
        Some(client) => {
            report.step("arexx commands", arexx(libs, &mut app, &client));
            report.step("arexx errors", arexx_errors(&mut app, &client));
            report.step("save and reload", reload(&mut app, &client));
            report.step("ctrl-c", {
                // The break signal, as Ctrl-C or the Break command raises it.
                libs.exec.SetSignal(t::SIGBREAKF_CTRL_C, t::SIGBREAKF_CTRL_C);
                app.run();
                Ok("the event loop ends on the break signal".into())
            });
            report.step("event loop", event_loop(cx, &mut app));
            report.step("arexx quit", (|| {
                let (outcome, flow) = ask(&mut app, &client, "QUIT")?;
                ensure(outcome.rc == 0 && flow == Some(Flow::Quit), || format!("rc {} and {flow:?}", outcome.rc))?;
                Ok("QUIT replied with rc 0 and ends the event loop".into())
            })());
        }
        None => report.step("arexx commands", Err("no second message port".into())),
    }
    if libs.guide.is_some() && libs.dos.Lock(c"PROGDIR:hotkeys.guide", Access::Read).is_ok() {
        report.step("help", help(libs, &mut app));
    } else {
        report.skip("help", "amigaguide.library or PROGDIR:hotkeys.guide is not there");
    }
    let pending = app.pending_replies();
    drop(app);
    report.step("shutdown", (|| {
        ensure(pending == 0, || format!("{pending} ARexx replies were still owed"))?;
        ensure(libs.exec.FindPort(PORT_NAME).is_none(), || "the port HOTKEYS is still public".into())?;
        // A unique broker of the same name can be made only if the old one is gone.
        Broker::new(cx, &libs.exec, BROKER_NAME, c"selftest", c"selftest", 0).map_err(|error| format!("the broker is still there: {error:?}"))?;
        Ok("the broker and the port HOTKEYS are gone".into())
    })());
}

fn bad_hotkeys(app: &mut App<'_>) -> Step {
    let bad = ["ctrl bogus", "f1 f2", "", "ctrl -", "rawkey 0x45"];
    for keys in bad {
        ensure(app.add_binding(keys, Action::Run("x".into())).is_err(), || format!("\"{keys}\" was accepted"))?;
    }
    ensure(app.bindings.len() == 5, || "a bad hotkey was kept".into())?;
    Ok(format!("{} bad descriptions refused", bad.len()))
}

/// A second start finds the first: it fails, and the first is told.
fn unique(libs: &Libs, strings: &Strings<'_>, options: &Options, app: &mut App<'_>) -> Step {
    match App::start(libs, strings, options.clone()) {
        Err(StartError::Running) => {}
        Err(error) => return Err(format!("the second start failed with: {error}")),
        Ok(_) => return Err("a second copy started".into()),
    }
    let mut flow = None;
    wait_for(libs, 100, || {
        flow = app.poll(None);
        flow.is_some()
    });
    ensure(flow == Some(Flow::Show), || format!("the first copy got {flow:?}"))?;
    Ok("a second start is refused and the first is asked to show its window".into())
}

/// Presses "ctrl alt t" in the input stream and waits for the file its
/// command writes.
fn hotkey_runs(libs: &Libs, cx: &Commodities, app: &mut App<'_>) -> Step {
    let _ = std::fs::remove_file(OUTPUT);
    app.broker.inject(&[stroke_for(cx, "ctrl alt t")?]);
    let mut content = Vec::new();
    let written = wait_for(libs, 500, || {
        app.poll(None);
        content = std::fs::read(OUTPUT).unwrap_or_default();
        !content.is_empty()
    });
    ensure(written, || format!("{OUTPUT} did not appear; status: {}", app.status))?;
    ensure(content == b"fired\n", || format!("{OUTPUT} holds {:?}", from_latin1(&content)))?;
    Ok(format!("AddIEvents, filter, sender, SystemTagList: {OUTPUT} holds \"fired\""))
}

/// Performs the insert binding with the tap on, and reads what arrives.
fn text_is_typed(libs: &Libs, app: &mut App<'_>) -> Step {
    app.broker.set_tap(true);
    let (reply, _) = app.execute("TRIGGER 2");
    let mut seen = Vec::new();
    wait_for(libs, 250, || {
        while let Some(event) = app.broker.next_event() {
            if let CxEvent::Tap { code, qualifier } = event {
                seen.extend(app::typed(&libs.keymap, code, qualifier).unwrap_or_default());
            }
        }
        seen.len() >= TYPED.len()
    });
    app.broker.set_tap(false);
    ensure(reply == Ok(None), || format!("TRIGGER 2: {reply:?}"))?;
    ensure(seen == b"Hi, Amiga!\r", || format!("{:?} arrived in the input stream", from_latin1(&seen)))?;
    Ok(format!("{:?} arrived in the input stream, key by key", TYPED))
}

/// The commands Exchange sends.
fn exchange(app: &mut App<'_>) -> Step {
    ensure(app.cx_event(CxEvent::Command(t::CXCMD_DISABLE), None).is_none() && !app.enabled, || "CXCMD_DISABLE".into())?;
    ensure(app.cx_event(CxEvent::Command(t::CXCMD_ENABLE), None).is_none() && app.enabled, || "CXCMD_ENABLE".into())?;
    ensure(app.cx_event(CxEvent::Command(t::CXCMD_APPEAR), None) == Some(Flow::Show), || "CXCMD_APPEAR".into())?;
    ensure(app.cx_event(CxEvent::Command(t::CXCMD_DISAPPEAR), None).is_none(), || "CXCMD_DISAPPEAR".into())?;
    ensure(app.cx_event(CxEvent::PopKey, None) == Some(Flow::Show), || "the pop key".into())?;
    ensure(app.cx_event(CxEvent::Command(t::CXCMD_KILL), None) == Some(Flow::Quit), || "CXCMD_KILL".into())?;
    Ok("disable, enable, appear, disappear, kill and the pop key".into())
}

/// The settings window with the commodity behind it: every gadget's
/// handler, the key capture, and the actions that need a window to find.
fn settings(libs: &Libs, strings: &Strings<'_>, cx: &Commodities, app: &mut App<'_>) -> Step {
    let screen = libs.intuition.LockPubScreen(None).ok_or("no public screen")?;
    let mut panel = app.open_panel(&screen).map_err(|error| format!("{error:?}"))?;
    let used = |app: &mut App<'_>, panel: &mut Panel<'_>, control| app.panel_event(panel, PanelEvent::Used(control, 0));

    panel.set_text(Control::Hotkey, "ctrl alt x");
    panel.set_text(Control::Action, "insert x");
    used(app, &mut panel, Control::Add);
    ensure(app.bindings.len() == 6, || format!("Add: {}", app.status))?;
    panel.set_text(Control::Action, "fly away");
    used(app, &mut panel, Control::Add);
    ensure(app.bindings.len() == 6, || "Add took a bad action".into())?;
    ensure(app.poll(Some(&mut panel)).is_none(), || "an event nobody caused".into())?;

    app.panel_event(&mut panel, PanelEvent::Used(Control::List, 0));
    ensure(panel.text(Control::Hotkey) == "ctrl alt t" && panel.text(Control::Action).starts_with("run Echo"), || "choosing a line does not fill the gadgets".into())?;
    app.panel_event(&mut panel, PanelEvent::Used(Control::List, 5));
    used(app, &mut panel, Control::Remove);
    ensure(app.bindings.len() == 5, || format!("Remove: {}", app.status))?;
    used(app, &mut panel, Control::Remove);
    ensure(app.bindings.len() == 5, || "Remove without a choice removed something".into())?;

    // Test sends an ARexx command to this program's own port and gets the reply.
    panel.set_text(Control::Action, "rexx HOTKEYS VERSION");
    used(app, &mut panel, Control::Test);
    ensure(wait_for(libs, 100, || app.poll(Some(&mut panel)).is_some() || app.last_reply.is_some()), || format!("Test: no ARexx reply; status: {}", app.status))?;
    let reply = app.last_reply.take();
    ensure(reply.as_ref().is_some_and(|reply| reply.rc == 0 && reply.result.as_deref() == Some(VERSION.as_bytes())), || format!("Test: reply {reply:?}"))?;
    ensure(app.perform(&Action::Rexx { port: "NO.SUCH.PORT".into(), command: "x".into() }).is_err(), || "a command went to a port that is not there".into())?;

    // Capture: the next key press, wherever it goes, names the hotkey.
    for (stroke, name) in [(stroke_for(cx, "ctrl alt k")?, "ctrl alt k"), (Stroke::plain(0x50, keys::LCOMMAND), "lcommand f1"), (Stroke::plain(0x45, 1), "shift esc")] {
        panel.set_text(Control::Hotkey, "");
        used(app, &mut panel, Control::Capture);
        app.broker.inject(&[stroke]);
        let captured = wait_for(libs, 100, || {
            app.poll(Some(&mut panel));
            !panel.text(Control::Hotkey).is_empty()
        });
        ensure(captured && panel.text(Control::Hotkey) == name, || format!("Capture of {name}: \"{}\"; status: {}", panel.text(Control::Hotkey), app.status))?;
    }

    // Typed text ends up where typing goes: in the active string gadget.
    panel.set_text(Control::Action, "");
    let typing = if wait_for(libs, 100, || panel.is_active()) && panel.activate(Control::Action) {
        app.perform(&Action::Insert("Typed by hotkeys".into()))?;
        ensure(wait_for(libs, 150, || panel.text(Control::Action) == "Typed by hotkeys"), || format!("the active string gadget holds \"{}\"", panel.text(Control::Action)))?;
        "text typed into the active string gadget"
    } else {
        "the window is not active, so typing into it was not tried"
    };

    // The window and screen actions, with a window to find.
    let own = strings.text(Msg::WindowTitle).to_ascii_uppercase();
    ensure(app.perform(&Action::Window(own)).is_ok(), || "the settings window was not found by its title".into())?;
    ensure(app.perform(&Action::Window("No such window anywhere".into())).is_err(), || "a window that is not there was found".into())?;
    ensure(app.perform(&Action::Screen("Workbench".into())).is_ok(), || "the Workbench screen was not found".into())?;
    ensure(app.perform(&Action::Screen("No.Such.Screen".into())).is_err(), || "a screen that is not there was found".into())?;

    used(app, &mut panel, Control::Save);
    ensure(app.status.starts_with("Saved") || app.status.contains(CONFIG), || format!("Save: {}", app.status))?;
    ensure(app.panel_event(&mut panel, PanelEvent::Close) == Some(Flow::Hide), || "the close gadget".into())?;
    drop(panel);
    app.stop_capture();
    Ok(format!("add, remove, select, test, capture (3 keys named by keymap and commodities), {typing}, window and screen actions, save, close"))
}

/// Sends a command to the port HOTKEYS from the second port, lets the
/// program answer, and takes the reply.
fn ask(app: &mut App<'_>, client: &RexxClient<'_>, command: &str) -> Result<(RexxOutcome, Option<Flow>), String> {
    client.send(PORT_NAME, &config::to_latin1(command)).map_err(|error| format!("{command}: not sent: {error:?}"))?;
    let flow = app.poll(None);
    let outcome = client.next_reply().ok_or_else(|| format!("{command}: no reply"))?;
    Ok((outcome, flow))
}

fn result_of(app: &mut App<'_>, client: &RexxClient<'_>, command: &str) -> Result<String, String> {
    let (outcome, _) = ask(app, client, command)?;
    ensure(outcome.rc == 0, || format!("{command}: rc {} ({})", outcome.rc, outcome.secondary))?;
    Ok(from_latin1(&outcome.result.unwrap_or_default()))
}

fn arexx(libs: &Libs, app: &mut App<'_>, client: &RexxClient<'_>) -> Step {
    ensure(result_of(app, client, "VERSION")? == VERSION, || "VERSION".into())?;
    let list = result_of(app, client, "list")?;
    ensure(list.lines().count() == 5 && list.starts_with("1 \"ctrl alt t\" run Echo"), || format!("LIST: {list:?}"))?;
    result_of(app, client, "ADD \"ctrl alt y\" \"insert say \"\"yes\"\"\"")?;
    let list = result_of(app, client, "LIST")?;
    ensure(list.lines().last() == Some("6 \"ctrl alt y\" insert say \"yes\""), || format!("LIST after ADD: {list:?}"))?;
    result_of(app, client, "REMOVE 6")?;
    ensure(app.bindings.len() == 5, || "REMOVE 6".into())?;
    result_of(app, client, "DISABLE")?;
    ensure(!app.enabled, || "DISABLE".into())?;
    result_of(app, client, "ENABLE")?;
    ensure(app.enabled, || "ENABLE".into())?;
    // Binding 5 sends VERSION to this very port: one program, both ends.
    result_of(app, client, "TRIGGER 5")?;
    ensure(wait_for(libs, 100, || app.poll(None).is_some() || app.last_reply.is_some()), || "TRIGGER 5: no reply to the command it sent".into())?;
    let reply = app.last_reply.take();
    ensure(reply.as_ref().is_some_and(|reply| reply.result.as_deref() == Some(VERSION.as_bytes())), || format!("TRIGGER 5: {reply:?}"))?;
    Ok("VERSION, LIST, ADD, REMOVE, DISABLE, ENABLE and TRIGGER answered with rc 0 and result strings".into())
}

fn arexx_errors(app: &mut App<'_>, client: &RexxClient<'_>) -> Step {
    let cases = [
        ("DANCE", 1),
        ("", 1),
        ("ADD \"ctrl alt q\"", 2),
        ("LIST ALL", 2),
        ("TRIGGER 0", 2),
        ("ADD \"unclosed", 2),
        ("REMOVE 99", 3),
        ("TRIGGER 6", 3),
        ("ADD \"ctrl bogus\" \"run x\"", 4),
        ("ADD \"ctrl alt q\" \"fly away\"", 5),
        // Binding 3 looks for a window "Hotkeys", and the settings window is closed.
        ("TRIGGER 3", 7),
    ];
    for (command, secondary) in cases {
        let (outcome, flow) = ask(app, client, command)?;
        ensure(outcome.rc == 10 && outcome.secondary == secondary && outcome.result.is_none() && flow.is_none(), || format!("{command:?}: rc {} ({}), wanted 10 ({secondary})", outcome.rc, outcome.secondary))?;
    }
    ensure(app.bindings.len() == 5, || "a failed command changed the bindings".into())?;
    Ok(format!("{} bad commands answered with rc 10 and the right secondary code", cases.len()))
}

fn reload(app: &mut App<'_>, client: &RexxClient<'_>) -> Step {
    result_of(app, client, "ADD \"shift f10\" \"insert \\sGr\u{fc}\u{df}e\\n\"")?;
    result_of(app, client, "SAVE")?;
    let saved = std::fs::read(CONFIG).map_err(|error| format!("read {CONFIG}: {error}"))?;
    let (bindings, errors) = config::parse(&from_latin1(&saved));
    ensure(errors.is_empty() && bindings == app.bindings && bindings.len() == 6, || format!("{} bindings read back, errors {errors:?}", bindings.len()))?;
    ensure(bindings[5].action == Action::Insert(" Gr\u{fc}\u{df}e\n".into()), || format!("{:?}", bindings[5].action))?;
    let header = from_latin1(&saved).lines().next().unwrap_or_default().to_string();
    Ok(format!("6 bindings saved and read back the same; header \"{header}\""))
}

/// The real loop, from `Wait` on: a hotkey pressed in the input stream
/// sends QUIT to the program's own port, with the settings window open.
fn event_loop(cx: &Commodities, app: &mut App<'_>) -> Step {
    app.add_binding("ctrl alt q", Action::Rexx { port: "HOTKEYS".into(), command: "QUIT".into() }).map_err(|_| "no hotkey for the test")?;
    app.broker.inject(&[stroke_for(cx, "ctrl alt q")?]);
    app.options.popup = true;
    app.run();
    app.options.popup = false;
    app.poll(None);
    let reply = app.last_reply.take();
    app.remove_binding(6).map_err(|_| "the test's binding is gone")?;
    ensure(reply.as_ref().is_some_and(|reply| reply.rc == 0) && app.pending_replies() == 0, || format!("the reply to QUIT: {reply:?}"))?;
    Ok("window opened, Wait, hotkey, ARexx QUIT to its own port, window closed, loop ended".into())
}

fn help(libs: &Libs, app: &mut App<'_>) -> Step {
    ensure(app.show_help(), || "the guide did not open".into())?;
    let shown = wait_for(libs, 750, || app.poll_help() || !app.help_open());
    let open = app.help_open();
    app.close_help();
    ensure(shown && open, || "the help viewer did not report that it shows the guide".into())?;
    Ok("hotkeys.guide opened by amigaguide.library and closed".into())
}

/// The commodity where the ARexx library is too old or missing: hotkeys
/// work, there is no port, and rexx actions say why they fail.
fn without_arexx(libs: &Libs, strings: &Strings<'_>, options: &Options, cx: &Commodities) -> Step {
    std::fs::write(CONFIG, BINDINGS).map_err(|error| format!("write {CONFIG}: {error}"))?;
    let options = Options { config: CONFIG.into(), popup: false, ..options.clone() };
    let mut app = App::start_with(libs, strings, options, None).map_err(|error| error.to_string())?;
    ensure(app.bindings.len() == 5, || format!("{} of 5 bindings loaded", app.bindings.len()))?;
    ensure(libs.exec.FindPort(PORT_NAME).is_none(), || "a port HOTKEYS without ARexx".into())?;
    let refused = app.perform(&Action::Rexx { port: "HOTKEYS".into(), command: "VERSION".into() });
    ensure(refused.as_ref().is_err_and(|error| error.starts_with("no ARexx")), || format!("a rexx action: {refused:?}"))?;
    hotkey_runs(libs, cx, &mut app)?;
    ensure(app.poll(None).is_none() && app.pending_replies() == 0, || "an event nobody caused".into())?;
    Ok("hotkeys work, no port, rexx actions refused with the reason".into())
}

/// One more start, use and stop, with the free memory compared.
fn memory(libs: &Libs, strings: &Strings<'_>, options: &Options, cx: &Commodities, rexx: &Rexxsyslib) -> Step {
    let cycle = || -> Result<(), String> {
        std::fs::write(CONFIG, BINDINGS).map_err(|error| format!("write {CONFIG}: {error}"))?;
        let options = Options { config: CONFIG.into(), popup: false, ..options.clone() };
        let mut app = App::start(libs, strings, options).map_err(|error| error.to_string())?;
        let client = RexxClient::new(rexx, &libs.exec).ok_or("no port")?;
        let screen = libs.intuition.LockPubScreen(None).ok_or("no public screen")?;
        let mut panel = app.open_panel(&screen).map_err(|error| format!("{error:?}"))?;
        app.panel_event(&mut panel, PanelEvent::Used(Control::Capture, 0));
        app.broker.inject(&[stroke_for(cx, "ctrl alt k")?]);
        wait_for(libs, 100, || {
            app.poll(Some(&mut panel));
            !panel.text(Control::Hotkey).is_empty()
        });
        result_of(&mut app, &client, "ADD \"ctrl alt y\" \"insert yes\"")?;
        result_of(&mut app, &client, "TRIGGER 5")?;
        wait_for(libs, 100, || app.poll(Some(&mut panel)).is_some() || app.last_reply.is_some());
        result_of(&mut app, &client, "REMOVE 6")?;
        result_of(&mut app, &client, "SAVE")?;
        Ok(())
    };
    // The first cycle after the tests settles what the system keeps for itself.
    cycle()?;
    libs.dos.Delay(50);
    let before = libs.exec.AvailMem(t::MEMF_ANY);
    cycle()?;
    libs.dos.Delay(25);
    let after = libs.exec.AvailMem(t::MEMF_ANY);
    let lost = i64::from(before) - i64::from(after);
    ensure(lost < 4096, || format!("{lost} bytes less free after a start, use and stop"))?;
    Ok(format!("a start, use and stop left {lost} bytes less free ({after} free)"))
}
