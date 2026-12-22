//! Exercises SANA-II register callbacks through real indirect calls on 68020.

type Copy = unsafe extern "m68k-fastcall" fn(*mut u8, *const u8, u32) -> u32;
type Filter = unsafe extern "m68k-fastcall" fn(*mut u8, *const u8, *const u8) -> u32;
type RegisterFrame = unsafe extern "m68k-amiga-regframe" fn(
    u32,
    u32,
    u32,
    u32,
    u32,
    u32,
    u32,
    u32,
    u32,
    u32,
    u32,
    u32,
    u32,
    u32,
) -> u32;

#[inline(never)]
unsafe extern "m68k-fastcall" fn copy(destination: *mut u8, source: *const u8, length: u32) -> u32 {
    // SAFETY: main supplies live, nonoverlapping buffers of `length` bytes.
    unsafe { core::ptr::copy_nonoverlapping(source, destination, length as usize) };
    length ^ 0x5a5a_1234
}

#[inline(never)]
unsafe extern "m68k-fastcall" fn filter(
    hook: *mut u8,
    packet: *const u8,
    request: *const u8,
) -> u32 {
    // SAFETY: main supplies three distinct live bytes for this call.
    unsafe { u32::from(*hook) << 16 | u32::from(*packet) << 8 | u32::from(*request) }
}

#[inline(never)]
unsafe extern "m68k-amiga-regframe" fn register_frame(
    _d0: u32,
    _d1: u32,
    _d2: u32,
    _d3: u32,
    _d4: u32,
    _d5: u32,
    _d6: u32,
    d7: u32,
    a0: u32,
    _a1: u32,
    _a2: u32,
    _a3: u32,
    _a4: u32,
    _a5: u32,
) -> u32 {
    d7.wrapping_add(a0)
}

fn find_task_vector_matches() -> bool {
    type Vector = unsafe extern "m68k-amiga-vector" fn(
        u32,
        u32,
        u32,
        u32,
        u32,
        u32,
        u32,
        u32,
        u32,
        u32,
        u32,
        u32,
        u32,
        u32,
        u32,
    ) -> u32;
    let base = amiga_sys::exec_base();
    // SAFETY: Exec's -294 vector is FindTask. A null A1 requests the current task.
    unsafe {
        let find: Vector = core::mem::transmute((-294_isize) as usize);
        let current = amiga_sys::exec::FindTask(base, core::ptr::null());
        !current.is_null()
            && find(base as u32, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0) == current as u32
    }
}

fn main() {
    let source = [3_u8, 5, 7, 11, 13];
    let mut destination = [0_u8; 5];
    let copy_callback: Copy = std::hint::black_box(copy);
    // SAFETY: both buffers are live, disjoint, and exactly five bytes long.
    let copied = unsafe {
        copy_callback(
            destination.as_mut_ptr(),
            source.as_ptr(),
            source.len() as u32,
        )
    };
    let hook = 0x12_u8;
    let packet = 0x34_u8;
    let request = 0x56_u8;
    let filter_callback: Filter = std::hint::black_box(filter);
    // SAFETY: all three bytes are live during this call.
    let filtered = unsafe {
        filter_callback(
            (&raw const hook).cast_mut(),
            &raw const packet,
            &raw const request,
        )
    };
    let frame_callback: RegisterFrame = std::hint::black_box(register_frame);
    // SAFETY: fixed register frame contains values; callback reads D7 and A0.
    let frame = unsafe { frame_callback(0, 0, 0, 0, 0, 0, 0, 0x1234, 0x5600, 0, 0, 0, 0, 0) };
    let vector_ok = find_task_vector_matches();
    if vector_ok
        && destination == source
        && copied == 0x5a5a_1231
        && filtered == 0x123456
        && frame == 0x6834
    {
        println!("PASS m68k-fastcall copy and filter; Amiga regframe and Exec FindTask vector");
    } else {
        eprintln!(
            "FAIL vector={vector_ok} m68k-fastcall copy={copied:08x} filter={filtered:08x} frame={frame:08x} destination={destination:?}"
        );
        std::process::exit(20);
    }
}
