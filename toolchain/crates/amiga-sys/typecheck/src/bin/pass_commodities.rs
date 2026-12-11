//@ pass
#![allow(unused)]
use amiga_sys::types as t;
use amiga_sys::{Commodities, Dos, Exec, Iffparse, Rexxsyslib};
use amiga_sys::commodities::{Attached, Broker, BrokerError, CxCustom, CxFilter, CxMsg, CxObj, CxSender, CxSignal, CxTranslate, FreeIEvents, Head, IEvents, InvertString, IxError, NewBroker};
use amiga_sys::rexxsyslib::{Argstring, Arrived, BaseLock, Command, Port, PortError, RexxMsg};
use core::ptr::NonNull;

/// A program's whole commodities state in one value with one lifetime, that
/// of the library handles an outer frame holds. No field borrows another.
struct Hotkeys<'l> {
    cx: &'l Commodities,
    exec: &'l Exec,
    broker: Broker<'l>,
    popkey: Option<Attached>,
    tap: Option<Attached>,
    signal: t::ULONG,
}

impl<'l> Hotkeys<'l> {
    fn new(cx: &'l Commodities, exec: &'l Exec) -> Result<Self, BrokerError> {
        let broker: Broker<'l> = cx.CxBroker(NewBroker {
            nb_Name: c"Example",
            nb_Title: c"Example 1.0",
            nb_Descr: c"An example",
            nb_Unique: (t::NBU_UNIQUE | t::NBU_NOTIFY) as i16,
            nb_Flags: t::COF_SHOW_HIDE as i16,
            nb_Pri: 0,
            nb_Port: exec.CreateMsgPort(),
        })?;
        Ok(Self { cx, exec, broker, popkey: None, tap: None, signal: 0 })
    }

    /// What amiga.lib's HotKey() builds, attached to the broker.
    fn hotkey(&mut self, description: &core::ffi::CStr, id: i32) -> Option<Attached> {
        let filter: CxObj<'l> = CxFilter(self.cx, Some(description))?;
        let _: Attached = self.cx.AttachCxObj(&filter, CxSender(self.cx, &self.broker, id)?);
        self.cx.AttachCxObj(&filter, CxTranslate(self.cx, None)?);
        if self.cx.CxObjError(&filter) != 0 {
            self.cx.DeleteCxObjAll(filter);
            return None;
        }
        Some(self.cx.AttachCxObj(&self.broker, filter))
    }

    fn setup(&mut self) -> Option<()> {
        self.popkey = self.hotkey(c"ctrl alt e", 1);
        let tap = CxFilter(self.cx, None)?;
        let mut ix = t::IX { ix_Version: 0, ix_Class: 0, ix_Code: 0, ix_CodeMask: 0, ix_Qualifier: 0, ix_QualMask: 0, ix_QualSame: 0 };
        let parsed: Result<(), IxError> = self.cx.ParseIX(c"ctrl alt f1", &mut ix);
        self.cx.SetFilterIX(&tap, &ix);
        let signal = self.exec.AllocSignal(-1)?;
        self.signal = signal.mask();
        self.cx.AttachCxObj(&tap, CxSignal(self.cx, signal)?);
        self.cx.SetCxObjPri(&tap, 1);
        self.tap = Some(self.cx.EnqueueCxObj(&self.broker, tap));
        let was: bool = self.cx.ActivateCxObj(&self.broker, true);
        Some(())
    }

    fn change(&mut self, description: &core::ffi::CStr) -> Result<(), IxError> {
        let Some(filter) = self.popkey.and_then(|popkey| self.broker.attached(popkey)) else { return Ok(()) };
        self.cx.SetFilter(filter, description)?;
        let _: (u32, i32, bool) = (self.cx.CxObjType(filter), self.cx.CxObjError(filter), self.cx.ClearCxObjError(filter));
        Ok(())
    }

    fn remove(&mut self) {
        if let Some(popkey) = self.popkey.take() {
            if let Some(filter) = self.cx.RemoveCxObj(&mut self.broker, popkey) {
                let filter = match self.cx.InsertCxObj(&self.broker, filter, self.tap) {
                    Ok(attached) => return self.popkey = Some(attached),
                    Err(filter) => filter,
                };
                self.cx.DeleteCxObj(filter);
            }
        }
    }

    fn next_event(&mut self) -> Option<(u32, i32, u16, u16)> {
        let message: CxMsg<'_> = self.broker.GetMsg()?;
        let event: Option<&t::InputEvent> = self.cx.CxMsgData(&message);
        let (code, qualifier) = event.map_or((0, 0), |event| (event.ie_Code, event.ie_Qualifier));
        Some((self.cx.CxMsgType(&message), self.cx.CxMsgID(&message), code, qualifier))
    }

    fn inject(&mut self, text: &core::ffi::CStr, event: &t::InputEvent) -> Option<()> {
        let mut typed: IEvents<'l> = InvertString(self.cx, text, None)?;
        typed.reverse();
        self.cx.AddIEvents(&typed);
        FreeIEvents(typed);
        let chain = IEvents::new(self.cx, &[*event, *event])?;
        let _: (usize, Option<&t::InputEvent>) = (chain.len(), chain.get(1));
        self.cx.AddIEvents(&chain);
        let translator = CxTranslate(self.cx, Some(chain))?;
        self.cx.SetTranslate(&translator, InvertString(self.cx, c"<alt f1>", None));
        Some(())
    }

    fn wait(&self) -> t::ULONG {
        self.exec.Wait(self.broker.signal_mask() | self.signal)
    }
}

fn matches(cx: &Commodities, event: &t::InputEvent, ix: &t::IX) -> bool {
    cx.v38().is_some_and(|v38| v38.MatchIX(event, ix))
}

fn raw(cx: &Commodities, exec: &Exec) -> Option<()> {
    // SAFETY: compile-only.
    unsafe {
        let debug: Option<NonNull<t::CxObj>> = cx.CreateCxObj(t::CX_DEBUG, 1, 0);
        let debug: CxObj<'_> = CxObj::from_raw(cx, debug?)?;
        let object: NonNull<t::CxObj> = debug.as_raw();
        let object: NonNull<t::CxObj> = debug.into_raw();
        let custom: CxObj<'_> = CxCustom(cx, None, 1)?;
        let events = InvertString(cx, c"a", None)?;
        let first: NonNull<t::InputEvent> = events.as_raw();
        let events: Option<IEvents<'_>> = IEvents::from_raw(cx, events.into_raw());
    }
    let broker = cx.CxBroker(NewBroker { nb_Name: c"Example", nb_Title: c"Example", nb_Descr: c"An example", nb_Unique: 0, nb_Flags: 0, nb_Pri: 0, nb_Port: exec.CreateMsgPort() }).ok()?;
    let port: Option<NonNull<t::MsgPort>> = broker.nb_Port();
    let message = broker.GetMsg()?;
    let message: NonNull<t::CxMsg> = message.as_raw();
    Some(())
}

fn main() {
    let _ = (Hotkeys::new as fn(_, _) -> _, Hotkeys::setup as fn(_) -> _, Hotkeys::change as fn(_, _) -> _, Hotkeys::remove as fn(_), Hotkeys::next_event as fn(_) -> _, Hotkeys::inject as fn(_, _, _) -> _, Hotkeys::wait as fn(_) -> _);
    let _ = (matches as fn(_, _, _) -> _, raw as fn(_, _) -> _);
}
