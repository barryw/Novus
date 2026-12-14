// Reviewed against NDK 3.2 input.doc: IND_WRITEEVENT owns one mutable
// InputEvent for the duration of I/O and destroys its contents.

/// An input.device request with event storage inside the request allocation.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EventRequest {
    /// Standard request header required by input.device.
    pub io: t::IOStdReq,
    /// Event mutated by input.device before completion.
    pub event: t::InputEvent,
}

// SAFETY: repr(C), starts with IOStdReq/IORequest, and contains only NDK data.
unsafe impl crate::exec::Request for EventRequest {}

/// input.device unit zero.
#[derive(Clone, Copy)]
pub struct Unit;

/// One raw-key event to propagate through input.device.
#[derive(Clone, Copy)]
pub struct RawKey {
    /// Raw key code, including wheel codes from keymap.h.
    pub code: u16,
    /// Qualifiers in effect for the event.
    pub qualifier: u16,
}

// SAFETY: unit zero accepts IOStdReq; the event lives in the same immovable
// request allocation, and IND_WRITEEVENT ignores ie_NextEvent. DoIO/SendIO
// complete on their own or can be aborted before the request is freed.
unsafe impl crate::exec::Unit for Unit {
    type Request = EventRequest;
    type Command = RawKey;
    const NAME: &'static core::ffi::CStr = NAME;
    const ROM: bool = true;

    fn number(self) -> t::ULONG { 0 }

    fn prepare(self, command: RawKey, request: &mut EventRequest) -> bool {
        request.event = unsafe { core::mem::zeroed() };
        request.event.ie_Class = t::IECLASS_RAWKEY as u8;
        request.event.ie_Code = command.code;
        request.event.ie_Qualifier = command.qualifier;
        request.io.io_Command = t::IND_WRITEEVENT as u16;
        request.io.io_Data = (&raw mut request.event).cast();
        request.io.io_Length = core::mem::size_of::<t::InputEvent>() as u32;
        true
    }
}

impl crate::exec::DeviceRequest<'_, Unit> {
    /// Snapshot qualifiers from the open input.device (V36+).
    pub fn qualifiers(&self) -> u16 {
        // SAFETY: OpenDevice set io_Device; this request keeps device open.
        let base = unsafe { (*self.as_raw().as_ptr()).io.io_Device };
        // SAFETY: the device base is live while the request is open.
        unsafe { PeekQualifier(base) }
    }
}
