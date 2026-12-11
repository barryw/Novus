//! `commodities.library`: the reviewed methods and guards of
//! `amiga_sys::Commodities`, with a real broker and injected key events.
//! Every injected key is one a translator swallows, so none reaches the
//! console this program runs in.

use crate::Check;
use amiga_sys::commodities::{Broker, BrokerError, CxFilter, CxObj, CxSender, CxSignal, CxTranslate, FreeIEvents, IEvents, InvertString, IxError, NewBroker};
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Exec};

const F6: u16 = 0x55;
const F7: u16 = 0x56;
const F8: u16 = 0x57;
const F9: u16 = 0x58;
const F10: u16 = 0x59;
const CTRL_ALT: u16 = (t::IEQUALIFIER_CONTROL | t::IEQUALIFIER_LALT) as u16;

fn blank() -> t::IX {
    t::IX { ix_Version: 0, ix_Class: 0, ix_Code: 0, ix_CodeMask: 0, ix_Qualifier: 0, ix_QualMask: 0, ix_QualSame: 0 }
}

/// A key going down with Ctrl and left Alt held.
fn key(code: u16) -> t::InputEvent {
    t::InputEvent {
        ie_NextEvent: core::ptr::null_mut(),
        ie_Class: t::IECLASS_RAWKEY as u8,
        ie_SubClass: 0,
        ie_Code: code,
        ie_Qualifier: CTRL_ALT,
        ie_position: t::InputEvent__bindgen_ty_1 { ie_addr: core::ptr::null_mut() },
        ie_TimeStamp: t::TimeVal_Type { tv_secs: 0, tv_micro: 0 },
    }
}

fn new_broker<'a>(exec: &'a Exec, name: &'static core::ffi::CStr, unique: u32) -> NewBroker<'static, 'a> {
    NewBroker { nb_Name: name, nb_Title: c"stdcheck", nb_Descr: c"amiga-sys runtime check", nb_Unique: unique as i16, nb_Flags: 0, nb_Pri: 0, nb_Port: exec.CreateMsgPort() }
}

/// The next message at the broker's port as type, ID and key code, waiting
/// up to four seconds for it.
fn next(cx: &Commodities, dos: &Dos, broker: &Broker<'_>) -> Option<(u32, i32, u16)> {
    for _ in 0..200 {
        if let Some(message) = broker.GetMsg() {
            return Some((cx.CxMsgType(&message), cx.CxMsgID(&message), cx.CxMsgData(&message).map_or(0xffff, |event| event.ie_Code)));
        }
        dos.Delay(1);
    }
    None
}

/// The next message must be this one.
fn expect(cx: &Commodities, dos: &Dos, broker: &Broker<'_>, step: u32, wanted: (u32, i32, u16)) -> Check {
    match next(cx, dos, broker) {
        Some(message) if message == wanted => Ok(()),
        other => Err(format!("message {step}: wanted {wanted:x?}, got {other:x?}")),
    }
}

fn inject(cx: &Commodities, codes: &[u16]) -> Check {
    let events: Vec<t::InputEvent> = codes.iter().map(|&code| key(code)).collect();
    let chain = IEvents::new(cx, &events).ok_or("no memory for input events")?;
    ensure!(chain.len() == codes.len() && chain.get(0).map(|event| event.ie_Code) == Some(codes[0]));
    cx.AddIEvents(&chain);
    Ok(())
}

/// A filter for Ctrl Alt and a function key that reports to the broker
/// under `id` and lets the key go no further.
fn hotkey<'a>(cx: &'a Commodities, broker: &Broker<'a>, description: &core::ffi::CStr, id: i32) -> Result<CxObj<'a>, String> {
    let filter = CxFilter(cx, Some(description)).ok_or("no memory for a filter")?;
    cx.AttachCxObj(&filter, CxSender(cx, broker, id).ok_or("no memory for a sender")?);
    cx.AttachCxObj(&filter, CxTranslate(cx, None).ok_or("no memory for a translator")?);
    ensure!(cx.CxObjError(&filter) == 0 && cx.CxObjType(&filter) == t::CX_FILTER);
    Ok(filter)
}

fn parse(cx: &Commodities) -> Check {
    let mut ix = blank();
    ensure!(cx.ParseIX(c"ctrl alt h", &mut ix) == Ok(()));
    ensure!(u32::from(ix.ix_Version) == t::IX_VERSION && u32::from(ix.ix_Class) == t::IECLASS_RAWKEY);
    let wanted = (t::IEQUALIFIER_CONTROL | t::IEQUALIFIER_LALT) as u16;
    ensure!(ix.ix_Qualifier & t::IEQUALIFIER_CONTROL as u16 != 0 && ix.ix_Qualifier & !(wanted | t::IEQUALIFIER_RALT as u16) == 0);
    let code = ix.ix_Code;

    // The same key without qualifiers, and another key.
    let mut plain = blank();
    ensure!(cx.ParseIX(c"h", &mut plain) == Ok(()));
    ensure!(plain.ix_Code == code && plain.ix_Qualifier == 0);
    ensure!(cx.ParseIX(c"j", &mut plain) == Ok(()) && plain.ix_Code != code);
    ensure!(cx.ParseIX(c"alt, f1", &mut plain) == Ok(()) && plain.ix_Code == 0x50);
    ensure!(cx.ParseIX(c"-upstroke f1", &mut plain) == Ok(()) && plain.ix_Code == 0x50 && plain.ix_CodeMask & 0x80 == 0);

    // A description that names no key is refused, where the vector says 0
    // and means the key left of 1. One that names that key is not.
    for description in [c"alt ,", c"alt", c",", c" ", c"rawkey", c"shift", c"ctrl alt", c"rawkey ,", c"-upstroke", c"ctrl ctrl ctrl"] {
        let before = (ix.ix_Code, ix.ix_Qualifier, ix.ix_Version);
        ensure!(cx.ParseIX(description, &mut ix) == Err(IxError::NoKey));
        ensure!((ix.ix_Code, ix.ix_Qualifier, ix.ix_Version) == before);
    }
    ensure!(cx.ParseIX(c"alt `", &mut plain) != Err(IxError::NoKey));
    ensure!(cx.ParseIX(c"", &mut ix) == Err(IxError::Empty));
    for description in [c"h j", c"ctrl bogus", c"f1 f2", c"ctrl -", c"rawkey 0x45", c"alt a,", c"a , b"] {
        ensure!(cx.ParseIX(description, &mut ix) == Err(IxError::TokensAfterEnd));
    }
    ensure!(ix.ix_Code == code);
    // Other classes of event have no key to name.
    ensure!(cx.ParseIX(c"diskinserted", &mut plain) == Ok(()) && u32::from(plain.ix_Class) == t::IECLASS_DISKINSERTED);
    let long = std::ffi::CString::new("shift ".repeat(2000)).map_err(|error| error.to_string())?;
    for description in [c"\x01\x02\xff", c"-upstroke -caps", long.as_c_str()] {
        ensure!(cx.ParseIX(description, &mut ix).is_err());
    }

    if let Some(v38) = cx.v38() {
        ensure!(cx.ParseIX(c"ctrl alt f6", &mut ix) == Ok(()));
        ensure!(v38.MatchIX(&key(F6), &ix) && !v38.MatchIX(&key(F7), &ix));
        ensure!(!v38.MatchIX(&key(F6), &t::IX { ix_Version: 0, ..ix }));
        ensure!(!v38.MatchIX(&t::InputEvent { ie_Qualifier: 0, ..key(F6) }, &ix));
    }
    Ok(())
}

fn strings(cx: &Commodities) -> Check {
    // Reverse order, as documented: the first event is the last character.
    let mut events = InvertString(cx, c"ab", None).ok_or("InvertString failed")?;
    let codes = |events: &IEvents<'_>| (0..events.len()).map(|index| events.get(index).map_or(0xffff, |event| event.ie_Code)).collect::<Vec<_>>();
    let (mut a, mut b) = (blank(), blank());
    ensure!(cx.ParseIX(c"a", &mut a) == Ok(()) && cx.ParseIX(c"b", &mut b) == Ok(()));
    ensure!(codes(&events) == [b.ix_Code, a.ix_Code] && events.get(2).is_none() && !events.is_empty());
    events.reverse();
    ensure!(codes(&events) == [a.ix_Code, b.ix_Code]);
    FreeIEvents(events);
    let events = InvertString(cx, c"a<ctrl alt f6>\\n\\t\\\\", None).ok_or("InvertString failed on escapes")?;
    ensure!(events.len() == 5 && events.get(3).map(|event| (event.ie_Code, event.ie_Qualifier & CTRL_ALT)) == Some((F6, CTRL_ALT)));
    // CR is Return or Enter, as the key map has it; Tab is Tab.
    ensure!(matches!(events.get(2).map(|event| event.ie_Code), Some(0x43 | 0x44)) && events.get(1).map(|event| event.ie_Code) == Some(0x42));
    drop(events);
    for refused in [c"", c"\\q", c"a\\", c"<alt f1", c"<bogus key>", c"<alt>", c"<diskinserted>", c"a<>"] {
        ensure!(InvertString(cx, refused, None).is_none());
    }
    // A chain holds key, mouse and pointer events, and at least one.
    ensure!(IEvents::new(cx, &[]).is_none());
    ensure!(IEvents::new(cx, &[key(F6), t::InputEvent { ie_Class: t::IECLASS_NEWPOINTERPOS as u8, ..key(F6) }]).is_none());
    // SAFETY: from_raw below takes the chain back.
    let raw = unsafe { IEvents::new(cx, &[key(F6)]).ok_or("no memory for input events")?.into_raw() };
    // SAFETY: into_raw gave the chain up; it is wrapped again and freed once.
    let chain = unsafe { IEvents::from_raw(cx, raw) }.ok_or("no memory to take the chain back")?;
    ensure!(chain.len() == 1 && chain.as_raw() == raw);
    drop(chain);
    Ok(())
}

fn round(cx: &Commodities, exec: &Exec, dos: &Dos) -> Check {
    let mut broker = cx.CxBroker(new_broker(exec, c"stdcheck.cx", t::NBU_UNIQUE | t::NBU_NOTIFY)).map_err(crate::text)?;
    ensure!(cx.CxObjType(&broker) == t::CX_BROKER && broker.signal_mask() != 0 && broker.nb_Port().is_some());
    ensure!(broker.GetMsg().is_none());

    // One broker of a name: the second is refused and the first is told.
    ensure!(matches!(cx.CxBroker(new_broker(exec, c"stdcheck.cx", t::NBU_UNIQUE | t::NBU_NOTIFY)), Err(BrokerError::Dup)));
    expect(cx, dos, &broker, 1, (t::CXM_COMMAND, t::CXCMD_UNIQUE as i32, 0xffff))?;
    ensure!(matches!(cx.CxBroker(new_broker(exec, c"a name of 24 characters.", 0)), Err(BrokerError::NameTooLong)));
    // A broker without a port hears nothing and has nothing to send to.
    let deaf = cx.CxBroker(NewBroker { nb_Port: None, ..new_broker(exec, c"stdcheck.deaf", 0) }).map_err(crate::text)?;
    ensure!(deaf.signal_mask() == 0 && deaf.GetMsg().is_none() && CxSender(cx, &deaf, 1).is_none());
    cx.DeleteCxObjAll(deaf);

    // F10 reports as 7 and signals. F8 is translated to F9, which the
    // objects after the translator see, and reports as 9.
    let filter = hotkey(cx, &broker, c"ctrl alt f10", 7)?;
    let signal = exec.AllocSignal(-1).ok_or("no signal bit")?;
    let mask = signal.mask();
    let signaller = CxSignal(cx, signal).ok_or("no memory for a signaller")?;
    ensure!(cx.CxObjType(&signaller) == t::CX_SIGNAL);
    let signaller = cx.InsertCxObj(&filter, signaller, None).map_err(|_| "InsertCxObj refused the head of the list")?;
    let hot = cx.AttachCxObj(&broker, filter);
    let translated = CxFilter(cx, Some(c"ctrl alt f8")).ok_or("no memory for a filter")?;
    let translator = cx.AttachCxObj(&translated, CxTranslate(cx, InvertString(cx, c"<ctrl alt f9>", None)).ok_or("no memory for a translator")?);
    cx.AttachCxObj(&translated, CxSender(cx, &broker, 9).ok_or("no memory for a sender")?);
    cx.AttachCxObj(&translated, CxTranslate(cx, None).ok_or("no memory for a translator")?);
    let nine = cx.AttachCxObj(&broker, translated);
    let catcher = cx.AttachCxObj(&broker, hotkey(cx, &broker, c"ctrl alt f10", 99)?);
    ensure!(cx.CxObjError(&broker) == 0);

    // A broker is created inactive; the others active.
    ensure!(!cx.ActivateCxObj(&broker, true) && cx.ActivateCxObj(&broker, true));
    exec.SetSignal(0, mask);
    inject(cx, &[F10, F8])?;
    expect(cx, dos, &broker, 2, (t::CXM_IEVENT, 7, F10))?;
    expect(cx, dos, &broker, 3, (t::CXM_IEVENT, 9, F9))?;
    ensure!(exec.SetSignal(0, mask) & mask != 0);

    // The translator is given other events, which come out last first,
    // then none: it swallows the key.
    let object = broker.attached(translator).ok_or("the translator is not found")?;
    ensure!(cx.CxObjType(object) == t::CX_TRANSLATE);
    cx.SetTranslate(object, IEvents::new(cx, &[key(F6), key(F7)]));
    inject(cx, &[F8])?;
    expect(cx, dos, &broker, 20, (t::CXM_IEVENT, 9, F7))?;
    expect(cx, dos, &broker, 21, (t::CXM_IEVENT, 9, F6))?;
    cx.SetTranslate(object, InvertString(cx, c"<ctrl alt f10>", None));
    inject(cx, &[F8])?;
    expect(cx, dos, &broker, 22, (t::CXM_IEVENT, 9, F10))?;
    cx.SetTranslate(object, None);
    inject(cx, &[F8, F10])?;
    expect(cx, dos, &broker, 23, (t::CXM_IEVENT, 7, F10))?;

    // The first filter is given another description, an expression, a bad
    // one, and a good one again.
    let object = broker.attached(hot).ok_or("the filter is not found")?;
    ensure!(cx.SetFilter(object, c"ctrl alt f7") == Ok(()));
    inject(cx, &[F10, F7])?;
    expect(cx, dos, &broker, 6, (t::CXM_IEVENT, 99, F10))?;
    expect(cx, dos, &broker, 7, (t::CXM_IEVENT, 7, F7))?;
    let mut ix = blank();
    ensure!(cx.ParseIX(c"ctrl alt f6", &mut ix) == Ok(()));
    cx.SetFilterIX(object, &ix);
    ensure!(cx.CxObjError(object) == 0);
    inject(cx, &[F7])?;
    inject(cx, &[F6])?;
    expect(cx, dos, &broker, 8, (t::CXM_IEVENT, 7, F6))?;
    cx.SetFilterIX(object, &blank());
    ensure!(cx.CxObjError(object) as u32 == t::COERR_BADFILTER && !cx.ClearCxObjError(object));
    ensure!(cx.CxObjError(object) as u32 == t::COERR_BADFILTER);
    ensure!(cx.SetFilter(object, c"alt ,") == Err(IxError::NoKey) && cx.CxObjError(object) as u32 == t::COERR_BADFILTER);
    ensure!(cx.SetFilter(object, c"ctrl alt f10") == Ok(()) && cx.CxObjError(object) == 0);
    // A call that is not for this type of object is noted, and can be cleared.
    cx.SetTranslate(object, IEvents::new(cx, &[key(F6)]));
    ensure!(cx.CxObjError(object) as u32 == t::COERR_BADTYPE && cx.ClearCxObjError(object) && cx.CxObjError(object) == 0);
    let no_description = CxFilter(cx, None).ok_or("no memory for a filter")?;
    ensure!(cx.CxObjError(&no_description) as u32 == t::COERR_BADFILTER);
    cx.DeleteCxObj(no_description);

    // An object that is switched off passes its input on: the signaller
    // stays silent, the sender after it still reports.
    let object = broker.attached(signaller).ok_or("the signaller is not found")?;
    ensure!(cx.ActivateCxObj(object, false) && !cx.ActivateCxObj(object, false));
    exec.SetSignal(0, mask);
    inject(cx, &[F10])?;
    expect(cx, dos, &broker, 9, (t::CXM_IEVENT, 7, F10))?;
    ensure!(exec.SetSignal(0, mask) & mask == 0);

    // Removed, an object is a guard of its own again and its handle is void.
    let removed = cx.RemoveCxObj(&mut broker, hot).ok_or("RemoveCxObj did not find the filter")?;
    ensure!(cx.RemoveCxObj(&mut broker, hot).is_none() && broker.attached(hot).is_none());
    ensure!(removed.attached(signaller).is_some() && broker.attached(signaller).is_none());
    inject(cx, &[F10])?;
    expect(cx, dos, &broker, 10, (t::CXM_IEVENT, 99, F10))?;
    // Put back after the catcher, it no longer sees the key; first, it does.
    ensure!(cx.SetCxObjPri(&removed, 5) == (cx.version() >= 38).then_some(0));
    let removed = match cx.InsertCxObj(&broker, removed, Some(signaller)) {
        Err(removed) => removed,
        Ok(_) => return Err("InsertCxObj took a predecessor from another list".into()),
    };
    let hot = cx.InsertCxObj(&broker, removed, Some(catcher)).map_err(|_| "InsertCxObj refused a predecessor in the list")?;
    inject(cx, &[F10])?;
    expect(cx, dos, &broker, 11, (t::CXM_IEVENT, 99, F10))?;
    let removed = cx.RemoveCxObj(&mut broker, hot).ok_or("RemoveCxObj did not find the filter again")?;
    let hot = cx.EnqueueCxObj(&broker, removed);
    inject(cx, &[F10])?;
    expect(cx, dos, &broker, 12, (t::CXM_IEVENT, 7, F10))?;

    // Deleting an object takes its handle and those below it away.
    let removed = cx.RemoveCxObj(&mut broker, nine).ok_or("RemoveCxObj did not find the second filter")?;
    cx.DeleteCxObj(removed);
    ensure!(broker.attached(nine).is_none() && broker.attached(translator).is_none() && broker.attached(hot).is_some());
    let removed = cx.RemoveCxObj(&mut broker, signaller).ok_or("RemoveCxObj did not find the signaller")?;
    cx.DeleteCxObjAll(removed);
    ensure!(broker.attached(signaller).is_none());

    // A sender that outlives its broker keeps the port; messages nobody
    // read are replied when the last of them goes.
    let orphan = CxSender(cx, &broker, 3).ok_or("no memory for a sender")?;
    inject(cx, &[F10, F10])?;
    dos.Delay(10);
    drop(broker);
    ensure!(cx.CxObjType(&orphan) == t::CX_SEND);
    Ok(())
}

pub fn check() -> Check {
    let Ok(cx) = Commodities::open(37) else {
        println!("skipped");
        return Ok(());
    };
    println!("ndk: commodities: version {}", cx.version());
    let exec = Exec::open(37).map_err(crate::text)?;
    let dos = Dos::open(37).map_err(crate::text)?;
    parse(&cx)?;
    strings(&cx)?;

    round(&cx, &exec, &dos)?;
    let before = exec.AvailMem(t::MEMF_ANY);
    for _ in 0..5 {
        parse(&cx)?;
        strings(&cx)?;
        round(&cx, &exec, &dos)?;
    }
    let after = exec.AvailMem(t::MEMF_ANY);
    println!("ndk: commodities: free memory {before} before five rounds, {after} after");
    ensure!(after + 4096 > before);
    forgotten(&cx, &exec, &dos)
}

/// A broker with a hotkey and a signaller, a message taken from it and a
/// chain of events, all forgotten, go when the handle they came from is
/// dropped: the broker leaves the commodities list, the message is replied,
/// and the signal and the memory are free again.
fn forgotten(cx: &Commodities, exec: &Exec, dos: &Dos) -> Check {
    const NAME: &core::ffi::CStr = c"stdcheck.forget";
    let me = exec.FindTask(None).ok_or("FindTask(NULL) returned NULL")?;
    // SAFETY: the calling task's own structure.
    let signals = || unsafe { (*me.as_ptr()).tc_SigAlloc };
    // A broker of that name is in the list: another one is refused.
    let listed = || matches!(cx.CxBroker(new_broker(exec, NAME, t::NBU_UNIQUE)), Err(BrokerError::Dup));
    let (free, before) = (exec.AvailMem(t::MEMF_ANY), signals());
    let other = Commodities::open(37).map_err(crate::text)?;
    let broker = other.CxBroker(new_broker(exec, NAME, t::NBU_UNIQUE)).map_err(crate::text)?;
    let filter = hotkey(&other, &broker, c"ctrl alt f10", 1)?;
    other.AttachCxObj(&filter, CxSignal(&other, exec.AllocSignal(-1).ok_or("no signal bit")?).ok_or("no memory for a signaller")?);
    other.AttachCxObj(&broker, filter);
    other.ActivateCxObj(&broker, true);
    inject(&other, &[F10])?;
    let message = (0..200).find_map(|_| broker.GetMsg().or_else(|| {
        dos.Delay(1);
        None
    }));
    std::mem::forget(message.ok_or("the hotkey did not arrive")?);
    std::mem::forget(broker);
    std::mem::forget(IEvents::new(&other, &[key(F6); 256]).ok_or("no memory for input events")?);
    let held = (listed(), exec.AvailMem(t::MEMF_ANY), signals());
    drop(other);
    let after = (listed(), exec.AvailMem(t::MEMF_ANY), signals());
    // 256 events are over 6 KB; about 40 bytes a listing.
    if !held.0 || held.1 + 6144 > free || held.2 == before || after.0 || after.1 + 2048 < free || after.2 != before {
        return Err(format!("line {}: listed {} held, {} after; free {free}, {} held, {} after; signals {before:#x}, {:#x} held, {:#x} after", line!(), held.0, after.0, held.1, after.1, held.2, after.2));
    }
    Ok(())
}
