//! amiga.lib, debug.lib and ddebug.lib as `amiga-sys` supplies them, each
//! function checked by what it does: lists, ports, I/O requests, tasks,
//! pools, random numbers, delays, FFP strings, tool types, hot keys, input
//! strings, ARexx variables, hooks, BOOPSI, ACrypt and debug output. Where
//! the Autodocs leave a value open, it is what NDK 3.2's libraries give.

use crate::Check;
use amiga_sys::rexxsyslib::{Arrived, Port};
use amiga_sys::types as t;
use amiga_sys::{alib, commodities, ddebug, debug, exec, exec_base, graphics, icon, intuition, rexxsyslib};
use amiga_sys::{Commodities, Dos, Exec, Graphics, Icon, Intuition, Rexxsyslib};
use core::ffi::{CStr, c_void};
use core::ptr::{null, null_mut};
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};
use std::time::{Duration, Instant};

unsafe extern "C" {
    #[link_name = "_RangeSeed"]
    static mut RANGE_SEED: u32;
}

/// A C string as the NDK prototypes take it.
fn s(text: &CStr) -> t::CONST_STRPTR {
    text.as_ptr().cast()
}

fn free() -> u32 {
    // SAFETY: AvailMem only reads the free lists.
    unsafe { exec::AvailMem(exec_base(), t::MEMF_ANY) }
}

pub fn check() -> Check {
    // No "insert volume" requester for a missing ENV: or LIBS:.
    amiga_sys::dos::without_requesters(checked)
}

fn checked() -> Check {
    random()?;
    ffp()?;
    crypt()?;
    hooks()?;
    boopsi()?;
    serial()?;
    parallel()?;
    timing()?;
    frames()?;
    rexx()?;
    // Once to open what the functions open, once more counting memory.
    let mut before = 0;
    for round in 0..2 {
        if round == 1 {
            before = free();
        }
        lists_and_ports()?;
        io()?;
        task()?;
        pools()?;
        arguments()?;
        hot_keys()?;
    }
    let after = free();
    println!("ndk: alib: free memory {before} before a round, {after} after");
    ensure!(after + 4096 > before);
    Ok(())
}

fn random() -> Check {
    let mut seed = 0;
    for expected in [0x1d87_2b41, 0x3b0e_5682, 0x761c_ad04, 0xec39_5a08, 0xc5f5_9f51, 0x966c_15e3, 0x315f_0087, 0x62be_010e] {
        // SAFETY: FastRand takes any seed.
        seed = unsafe { alib::FastRand(seed) };
        ensure!(seed == expected);
    }
    // SAFETY: as above.
    ensure!(unsafe { (alib::FastRand(0x8000_0000), alib::FastRand(0xffff_ffff), alib::FastRand(42)) } == (0x1d87_2b41, 0xe278_d4bf, 0x54));
    // RangeRand steps RangeSeed once per bit of max - 1 and scales its low word.
    // SAFETY: only this task uses RangeSeed.
    unsafe { RANGE_SEED = 0 };
    for (max, value, seed) in [(0, 19942, 0x223c_4de6), (1, 0, 0x4478_9bcc), (2, 0, 0x88f1_3798), (100, 38, 0x3fd8_6183), (65535, 10100, 0x578f_2775), (7, 2, 0x8777_6d2a)] {
        // SAFETY: as above.
        ensure!(unsafe { (alib::RangeRand(max), RANGE_SEED) } == (value, seed));
    }
    Ok(())
}

fn ffp() -> Check {
    for (text, bits) in [(c"3.14159265358979", 0xc90f_db42), (c"-2.5E-3", 0xa3d7_0ab8), (c"0.1", 0xcccc_cd3d), (c"4294967296", 0x8000_0061), (c"1E20", 0xffff_ff7f), (c"abc", 0), (c"12E+", 12), (c"1.5E1x", 0xf000_0044)] {
        // SAFETY: the text is a C string.
        ensure!(unsafe { alib::afp(s(text)) } == bits);
    }
    // fpa writes 14 characters and a NUL.
    for (bits, exponent, text) in [(0, 0, b"+.00000000E+00"), (0x8000_0041, 1, b"+.10000000E+01"), (0xffff_ff7f, 19, b"+.92233717E+19"), (0xfd5f_ebfb, 18, b"-.57054907E+18"), (0xa25b_6d0c, -15, b"+.14082237E-15")] {
        let mut buffer = [0x5au8; 16];
        // SAFETY: the 16 bytes the Autodoc asks for.
        ensure!(unsafe { alib::fpa(bits, buffer.as_mut_ptr()) } == exponent && &buffer[..14] == text && buffer[14] == 0);
    }
    for (place, exponent, text, rounded) in [
        (7, 11, b"-.97083498E+11", b"-.97100000E+11"),
        (-1, 5, b"+.83322164E+05", b"+.83322000E+05"),
        (12, 14, b"-.93112186E+14", b"-.90000000E+14"),
        (-3, 3, b"+.89064782E+03", b"+.89065000E+03"),
        (10, 11, b"+.55805009E+11", b"+.10000000E+12"),
        (0, 1, b"-.55815072E+01", b"-.10000000E+02"),
        (18, 18, b"+.12996220E+18", b"+.00000000E+00"),
    ] {
        let mut buffer = [0u8; 16];
        buffer[..14].copy_from_slice(text);
        // SAFETY: a string as fpa writes it.
        unsafe { alib::arnd(place, exponent, buffer.as_mut_ptr()) };
        ensure!(&buffer[..14] == rounded);
    }
    // Bit 16 of the exponent is the sign, as the Autodoc has it; NDK 3.2's
    // C entry drops it, giving 0x9b97_a823 for the last.
    for (exponent, mantissa, bits) in [
        (0x0000_000d, 2, 0x9184_e76d),
        (0x0000_fffb, 0x1a35_f8d1, 0x896b_944d),
        (0x0000_ffe2, 0x4842_fa41, 0),
        (0x0000_001d, 0x0c34_78e1, 0xffff_ff7f),
        (6, 0xdad7_76d1, 0x8dbf_72f2),
        (0x0001_0007, 0xf98e_cfc9, 0xf5bf_8bf2),
        (0x0001_0005, 0xfb19_c7da, 0xef39_2eeb),
        (0x0001_ffee, 0x437a_3a19, 0x9b97_a8a3),
    ] {
        // SAFETY: dbf takes any numbers.
        ensure!(unsafe { alib::dbf(exponent, mantissa) } == bits);
    }
    Ok(())
}

fn crypt() -> Check {
    for (password, user, expected) in [(c"password", c"alf", c"IthmiWAB^Cs"), (c"a", c"b", c"jhsPpBL\\CBq"), (c"secret", c"Barry", c"JDKpgaKZtoa"), (c"x", c"averyveryverylongusername", c"sN^icGHj]hM"), (c"", c"", c"WUMnBPh_INT")] {
        let mut buffer = [0x5au8; 16];
        // SAFETY: the buffer holds the 12 bytes ACrypt writes.
        let result = unsafe { alib::ACrypt(buffer.as_mut_ptr(), s(password), s(user)) };
        ensure!(result == buffer.as_mut_ptr() && &buffer[..12] == expected.to_bytes_with_nul() && buffer[12] == 0x5a);
    }
    Ok(())
}

/// A hook entry as `Hook` holds it; it is called with the hook ABI.
fn entry(function: *const ()) -> Option<unsafe extern "C" fn() -> t::ULONG> {
    // SAFETY: only the address is kept; callers use the ABI of the hook.
    Some(unsafe { core::mem::transmute::<*const (), unsafe extern "C" fn() -> t::ULONG>(function) })
}

/// A hook that HookEntry passes on to `sub`, a C function.
fn hook(sub: *const ()) -> t::Hook {
    t::Hook { h_MinNode: t::MinNode { mln_Succ: null_mut(), mln_Pred: null_mut() }, h_Entry: entry(alib::HookEntry as *const ()), h_SubEntry: entry(sub), h_Data: 1000 as t::APTR }
}

/// What the hook was given, as one number.
unsafe extern "C" fn sub_entry(hook: *mut t::Hook, object: *mut t::Object, message: *const u32) -> u32 {
    // SAFETY: called through HookEntry with this check's hook and message.
    unsafe { (*hook).h_Data as u32 + object as u32 + 3 * *message + *message.add(1) }
}

fn hooks() -> Check {
    let mut hook = hook(sub_entry as *const ());
    let message = [5u32, 7];
    let object = 20 as *mut t::Object;
    // SAFETY: the hook takes these arguments.
    unsafe {
        ensure!(alib::CallHookA(&mut hook, object, message.as_ptr().cast_mut().cast()) == 1042);
        ensure!(alib::CallHook(&mut hook, object, 5u32, 7u32) == 1042);
    }
    Ok(())
}

const METHOD: u32 = 0x5aa5_0001;

/// The dispatcher of both classes: METHOD gives the class's number and
/// its argument, OM_SET of the first its first tag and value; the rest
/// goes to the superclass.
unsafe extern "C" fn dispatch(class: *mut t::IClass, object: *mut t::Object, message: *mut u32) -> u32 {
    // SAFETY: called through HookEntry for a class of this check with a message.
    unsafe {
        match *message {
            METHOD => (*class).cl_UserData * 100 + *message.add(1),
            t::OM_SET if (*class).cl_UserData == 1 => {
                let tags = *message.add(1) as *const t::TagItem;
                (*tags).ti_Tag + (*tags).ti_Data
            }
            _ => alib::DoSuperMethodA(class, object, message.cast()),
        }
    }
}

fn boopsi() -> Check {
    let intuition = Intuition::open(37).map_err(crate::text)?;
    let base = intuition.as_raw();
    // SAFETY: the classes and the object are made, used and freed here.
    unsafe {
        let first = intuition::MakeClass(base, null(), s(c"rootclass"), null(), 0, 0);
        ensure!(!first.is_null());
        let second = intuition::MakeClass(base, null(), null(), first, 0, 0);
        if second.is_null() {
            intuition::FreeClass(base, first);
            return Err("MakeClass failed for a subclass".into());
        }
        for (class, number) in [(first, 1), (second, 2)] {
            (*class).cl_Dispatcher = hook(dispatch as *const ());
            (*class).cl_UserData = number;
        }
        let object = intuition::NewObjectA(base, second, null(), null()).cast::<t::Object>();
        let result = if object.is_null() { Err("NewObjectA failed".into()) } else { methods(first, second, object) };
        intuition::DisposeObject(base, object.cast());
        ensure!(intuition::FreeClass(base, second) != 0 && intuition::FreeClass(base, first) != 0);
        result
    }
}

unsafe fn methods(first: *mut t::IClass, second: *mut t::IClass, object: *mut t::Object) -> Check {
    let mut message = [METHOD, 6];
    let message = message.as_mut_ptr().cast();
    // SAFETY: a live object of `second`, whose superclass is `first`.
    unsafe {
        ensure!(alib::DoMethod(object, METHOD, 5u32) == 205 && alib::DoMethodA(object, message) == 206);
        ensure!(alib::CoerceMethod(first, object, METHOD, 7u32) == 107 && alib::CoerceMethodA(first, object, message) == 106);
        ensure!(alib::DoSuperMethod(second, object, METHOD, 9u32) == 109 && alib::DoSuperMethodA(second, object, message) == 106);
        // rootclass knows no such method.
        ensure!(alib::DoSuperMethod(first, object, METHOD, 9u32) == 0);
        ensure!(alib::SetSuperAttrs(second, object, 0x8000_1234u32, 5u32, t::TAG_END) == 0x8000_1239);
        // A NULL class or object is 0.
        ensure!(alib::DoMethod(null_mut(), METHOD, 1u32) == 0 && alib::DoSuperMethod(null_mut(), object, METHOD, 1u32) == 0);
        ensure!(alib::CoerceMethod(first, null_mut(), METHOD, 1u32) == 0 && alib::SetSuperAttrs(null_mut(), object, t::TAG_END) == 0);
    }
    Ok(())
}

// Exec's RawPutChar and RawMayGetChar as the serial checks replace them
// (character in d0, other registers kept, as Exec's keep them), and a
// RawDoFmt procedure that stores at a3.
std::arch::global_asm!(
    ".globl stdcheck_alib_raw_put",
    "stdcheck_alib_raw_put:",
    "movem.l %d0-%d1/%a0-%a1,-(%sp)",
    "move.l %d0,-(%sp)",
    "jsr stdcheck_alib_put",
    "addq.l #4,%sp",
    "movem.l (%sp)+,%d0-%d1/%a0-%a1",
    "rts",
    ".globl stdcheck_alib_raw_get",
    "stdcheck_alib_raw_get:",
    "movem.l %d1/%a0-%a1,-(%sp)",
    "jsr stdcheck_alib_get",
    "movem.l (%sp)+,%d1/%a0-%a1",
    "rts",
    ".globl stdcheck_alib_stuff",
    "stdcheck_alib_stuff:",
    "move.b %d0,(%a3)+",
    "rts",
);

unsafe extern "C" {
    fn stdcheck_alib_raw_put();
    fn stdcheck_alib_raw_get();
    fn stdcheck_alib_stuff();
}

/// What the replaced RawPutChar was given; what RawMayGetChar hands out,
/// how far, and how often it had nothing.
static mut OUTPUT: ([u8; 64], usize) = ([0; 64], 0);
static mut INPUT: (&[u8], usize, u32) = (b"", 0, 0);

#[unsafe(no_mangle)]
extern "C" fn stdcheck_alib_put(ch: u32) {
    // SAFETY: called only while `serial` has RawPutChar replaced.
    let output = unsafe { &mut *(&raw mut OUTPUT) };
    if let Some(slot) = output.0.get_mut(output.1) {
        *slot = ch as u8;
    }
    output.1 += 1;
}

#[unsafe(no_mangle)]
extern "C" fn stdcheck_alib_get() -> i32 {
    // SAFETY: called only while `serial` has RawMayGetChar replaced.
    let input = unsafe { &mut *(&raw mut INPUT) };
    match input.0.get(input.1) {
        Some(&byte) => {
            input.1 += 1;
            byte.into()
        }
        // Nothing: -1, but in the end a CR, so that a wrong KGetNum ends.
        None => {
            input.2 += 1;
            if input.2 > 10_000 { b'\r'.into() } else { -1 }
        }
    }
}

fn feed(input: &'static [u8]) {
    // SAFETY: the replacements run in this task, not now.
    unsafe {
        INPUT = (input, 0, 0);
        (*(&raw mut OUTPUT)).1 = 0;
    }
}

fn output() -> Vec<u8> {
    // SAFETY: as in `feed`.
    let output = unsafe { &*(&raw const OUTPUT) };
    output.0[..output.1.min(64)].to_vec()
}

/// Exec's RawPutChar and RawMayGetChar replaced until dropped.
struct Patch([t::APTR; 2]);

impl Patch {
    fn new() -> Self {
        let exec = exec_base();
        // SAFETY: replacements with the vectors' register ABI, put back on drop.
        unsafe {
            Patch([
                exec::SetFunction(exec, exec.cast(), -516, stdcheck_alib_raw_put as *const c_void),
                exec::SetFunction(exec, exec.cast(), -510, stdcheck_alib_raw_get as *const c_void),
            ])
        }
    }
}

impl Drop for Patch {
    fn drop(&mut self) {
        let exec = exec_base();
        // SAFETY: the vectors SetFunction returned.
        unsafe {
            exec::SetFunction(exec, exec.cast(), -516, self.0[0].cast_const());
            exec::SetFunction(exec, exec.cast(), -510, self.0[1].cast_const());
        }
    }
}

fn serial() -> Check {
    let _patch = Patch::new();
    feed(b"");
    // SAFETY: the debug functions call the replaced vectors.
    unsafe {
        debug::KPutChar(b'a'.into());
        debug::kputc(b'b'.into());
        debug::kputchar(b'c'.into());
        debug::kputch(b'd'.into());
        debug::KPutCh(b'e'.into());
        debug::KPutStr(s(c"f"));
        debug::kputs(s(c"g"));
        debug::KPutS(s(c"h"));
        debug::KPrintF(s(c"<%ld %s>"), -42i32, s(c"i"));
        debug::kprintf(s(c"%lx"), 0xbeefu32);
        debug::KPutFmt(s(c"%ld"), [7i32].as_ptr().cast());
    }
    // The formats send RawDoFmt's closing NUL too; its hex is upper case.
    ensure!(output() == b"abcdefgh<-42 i>\0BEEF\x007\0");
    feed(b"q");
    // SAFETY: as above.
    ensure!(unsafe { (debug::KMayGetChar(), debug::KMayGetChar(), debug::KMayGetCh()) } == (b'q'.into(), -1, -1));
    feed(b"vwxyz");
    // SAFETY: as above.
    ensure!(unsafe { [debug::KGetChar(), debug::kgetc(), debug::kgetchar(), debug::kgetch(), debug::KGetCh()] } == [118, 119, 120, 121, 122]);
    // KGetNum echoes what it takes. Backspace rubs out, and anew when it
    // rubs out all; a digit that would overflow is ignored.
    for (input, number, echo) in [
        (&b"-12\x083\r"[..], -13, &b"-12\x08 \x083"[..]),
        (b"\x0899999999999\r", 999_999_999, b"999999999"),
        (b"5\x08\x08-7\r", -7, b"5\x08 \x08-7"),
        (b"x12\r", 12, b"12"),
    ] {
        feed(input);
        // SAFETY: as above.
        let got = unsafe { debug::KGetNum() };
        if (got, output()) != (number, echo.to_vec()) {
            return Err(format!("KGetNum of {input:?} gave {got}, echo {:?}", output()));
        }
    }
    feed(b"8\r");
    // SAFETY: as above.
    ensure!(unsafe { debug::kgetnum() } == 8 && output() == b"8");
    // KDoFmt sends to the caller's procedure.
    feed(b"");
    let mut text = [0u8; 16];
    let data = [s(c"a") as u32, 5];
    // SAFETY: the data fits the format; the procedure stores into `text`.
    unsafe { debug::KDoFmt(s(c"%s=%ld"), data.as_ptr().cast(), stdcheck_alib_stuff as *const c_void, text.as_mut_ptr().cast()) };
    ensure!(&text[..4] == b"a=5\0" && output().is_empty());
    // KCmpStr: the place of the first difference, negative where `a` ends first.
    for (a, b, place) in [(c"abc", c"abc", 0), (c"abc", c"abd", 3), (c"abc", c"ab", 3), (c"ab", c"abc", -3), (c"", c"", 0), (c"", c"a", -1), (c"a", c"", 1), (c"b", c"a", 1)] {
        // SAFETY: C strings.
        ensure!(unsafe { (debug::KCmpStr(s(a), s(b)), debug::cmpstrexec(s(a), s(b)), ddebug::KCmpStr(s(a), s(b))) } == (place, place, place));
    }
    Ok(())
}

fn parallel() -> Check {
    // ddebug.lib reads nothing.
    // SAFETY: DMayGetChar touches nothing.
    ensure!(unsafe { (ddebug::DMayGetChar(), ddebug::DMayGetCh()) } == (-1, -1));
    let mut text = [0u8; 16];
    let data = [s(c"b") as u32, 6];
    // SAFETY: as for KDoFmt.
    unsafe { ddebug::DDoFmt(s(c"%s=%ld"), data.as_ptr().cast(), stdcheck_alib_stuff as *const c_void, text.as_mut_ptr().cast()) };
    ensure!(&text[..4] == b"b=6\0");
    // The output waits for BUSY (CIA-B port A bit 0) to clear, for ever;
    // what it sends stays in CIA-A port B.
    // SAFETY: the CIA registers are always there and reading them changes nothing.
    let busy = || unsafe { (0xbf_d000 as *const u8).read_volatile() } & 1 != 0;
    // SAFETY: as above.
    let sent = || unsafe { (0xbf_e101 as *const u8).read_volatile() };
    if busy() {
        println!("ndk: alib: parallel port BUSY: ddebug output not checked");
        return Ok(());
    }
    // An 8520 reads back the levels its output pins drive. Minimig-based
    // cores (the Miggy1200 among them) return the parallel joystick lines
    // from port B whatever its direction, so what was sent cannot be seen.
    let reads_back = [0x5a, 0xa5].into_iter().all(|probe| {
        // SAFETY: port B is the parallel data port; ddebug sets it to output too.
        unsafe {
            (0xbf_e301 as *mut u8).write_volatile(0xff);
            (0xbf_e101 as *mut u8).write_volatile(probe);
        }
        sent() == probe
    });
    if !reads_back {
        println!("ndk: alib: parallel port does not read back its output: ddebug output not checked");
        return Ok(());
    }
    // SAFETY: the port takes the output.
    unsafe {
        let puts: [unsafe extern "C" fn(t::LONG); 5] = [ddebug::DPutChar, ddebug::dputchar, ddebug::dputch, ddebug::DPutCh, ddebug::dputc];
        for (put, byte) in puts.into_iter().zip(*b"abcde") {
            put(byte.into());
            ensure!(sent() == byte);
        }
        ddebug::DPutChar(b'\n'.into());
        ensure!(sent() == b'\n');
        let puts: [unsafe extern "C" fn(t::CONST_STRPTR); 4] = [ddebug::DPutStr, ddebug::dputstr, ddebug::dputs, ddebug::DPutS];
        for put in puts {
            ddebug::DPutChar(b'z'.into());
            put(s(c"xy"));
            ensure!(sent() == b'y');
        }
        // The formats end with RawDoFmt's NUL.
        ddebug::DPutChar(b'z'.into());
        ddebug::DPrintF(s(c"%ld"), 1i32);
        ensure!(sent() == 0);
        ddebug::DPutChar(b'z'.into());
        ddebug::dprintf(s(c"%ld"), 2i32);
        ensure!(sent() == 0);
        ddebug::DPutChar(b'z'.into());
        ddebug::DPutFmt(s(c"%ld"), [3i32].as_ptr().cast());
        ensure!(sent() == 0);
    }
    Ok(())
}

fn timing() -> Check {
    let start = Instant::now();
    // SAFETY: TimeDelay takes any unit and time.
    ensure!(unsafe { alib::TimeDelay(t::UNIT_MICROHZ as i32, 0, 300_000) } == 0);
    let elapsed = start.elapsed();
    // SAFETY: as above.
    ensure!(unsafe { alib::TimeDelay(t::UNIT_VBLANK as i32, 1, 0) } == 0);
    let total = start.elapsed();
    println!("ndk: alib: TimeDelay 0.3 s took {elapsed:?}, then 1 s more {total:?} in all");
    ensure!(elapsed >= Duration::from_millis(280) && elapsed < Duration::from_secs(3) && total >= Duration::from_millis(1250));
    // No such unit.
    // SAFETY: as above.
    ensure!(unsafe { alib::TimeDelay(99, 0, 1) } != 0);
    // waitbeam waits until the beam reaches a line.
    let graphics = Graphics::open(37).map_err(crate::text)?;
    // SAFETY: VBeamPos reads the beam; Forbid is undone at once.
    let (start, line) = unsafe {
        exec::Forbid(exec_base());
        // Two reads in order near the top of the frame: one read can be
        // torn as the line counter passes 255.
        let start = loop {
            let first = graphics::VBeamPos(graphics.as_raw());
            let second = graphics::VBeamPos(graphics.as_raw());
            if first <= second && second < 50 {
                break second;
            }
        };
        alib::waitbeam(120);
        let line = graphics::VBeamPos(graphics.as_raw());
        exec::Permit(exec_base());
        (start, line)
    };
    println!("ndk: alib: waitbeam(120) from line {start} returned at line {line}");
    ensure!((120..170).contains(&line));
    Ok(())
}

/// Frames AddTOF's function has counted.
static mut FRAMES: u32 = 0;

/// AddTOF's function, run in the vertical blank interrupt.
unsafe extern "C" fn frame(counter: t::APTR) -> t::LONG {
    let counter = counter.cast::<u32>();
    // SAFETY: AddTOF's argument is FRAMES, which only this interrupt writes.
    unsafe { counter.write_volatile(counter.read_volatile() + 1) };
    0
}

fn frames() -> Check {
    let dos = Dos::open(37).map_err(crate::text)?;
    let counter = &raw mut FRAMES;
    // SAFETY: the server is removed before it goes; FRAMES is read volatile.
    unsafe {
        let mut server: t::Isrvstr = core::mem::zeroed();
        counter.write_volatile(0);
        alib::AddTOF(&mut server, Some(frame), counter.cast());
        dos.Delay(25);
        alib::RemTOF(&mut server);
        let counted = counter.read_volatile();
        dos.Delay(5);
        println!("ndk: alib: AddTOF counted {counted} frames in half a second");
        ensure!((20..=40).contains(&counted) && counter.read_volatile() == counted);
    }
    Ok(())
}

fn lists_and_ports() -> Check {
    let exec = exec_base();
    // SAFETY: the list, ports and message live until their last use here.
    unsafe {
        // NewList keeps lh_Type and makes a list Exec can use.
        let mut list: t::List = core::mem::zeroed();
        list.lh_Type = 7;
        alib::NewList(&mut list);
        let tail = (&raw mut list.lh_Tail).cast::<t::Node>();
        ensure!(list.lh_Head == tail && list.lh_Tail.is_null() && list.lh_TailPred == (&raw mut list).cast() && list.lh_Type == 7);
        let mut node: t::Node = core::mem::zeroed();
        exec::AddTail(exec, &mut list, &mut node);
        ensure!(list.lh_Head == &raw mut node && exec::RemHead(exec, &mut list) == &raw mut node && list.lh_Head == tail);

        // A port has a signal of this task, which goes with it.
        let task = exec::FindTask(exec, null());
        let signals = (*task).tc_SigAlloc;
        let port = alib::CreatePort(null(), 3);
        ensure!(!port.is_null());
        let mask = 1u32 << (*port).mp_SigBit;
        ensure!((*port).mp_Node.ln_Type == t::NT_MSGPORT as u8 && (*port).mp_Node.ln_Pri == 3 && (*port).mp_Node.ln_Name.is_null());
        ensure!((*port).mp_Flags == t::PA_SIGNAL as u8 && (*port).mp_SigTask == task.cast() && signals & mask == 0 && (*task).tc_SigAlloc & mask != 0);
        let mut message: t::Message = core::mem::zeroed();
        exec::SetSignal(exec, 0, mask);
        exec::PutMsg(exec, port, &mut message);
        ensure!(exec::SetSignal(exec, 0, 0) & mask != 0 && exec::GetMsg(exec, port) == &raw mut message && exec::GetMsg(exec, port).is_null());
        alib::DeletePort(port);
        ensure!((*task).tc_SigAlloc == signals);

        // A named port is public until deleted.
        let name = c"stdcheck.alib.port";
        let port = alib::CreatePort(s(name), -5);
        ensure!(!port.is_null() && exec::FindPort(exec, s(name)) == port && (*port).mp_Node.ln_Pri == -5);
        alib::DeletePort(port);
        ensure!(exec::FindPort(exec, s(name)).is_null() && (*task).tc_SigAlloc == signals);
    }
    Ok(())
}

fn io() -> Check {
    let exec = exec_base();
    // SAFETY: requests and port live until deleted here; the request is
    // back before the device is closed.
    unsafe {
        ensure!(alib::CreateExtIO(null(), 64).is_null() && alib::CreateStdIO(null()).is_null());
        alib::DeleteExtIO(null_mut());
        let port = alib::CreatePort(null(), 0);
        ensure!(!port.is_null());
        let size = size_of::<t::timerequest>();
        let io = alib::CreateExtIO(port, size as i32);
        ensure!(!io.is_null() && (*io).io_Message.mn_Node.ln_Type == t::NT_REPLYMSG as u8 && (*io).io_Message.mn_ReplyPort == port);
        ensure!((*io).io_Message.mn_Length as usize == size && (*io).io_Command == 0 && (*io).io_Device.is_null());
        // BeginIO sends a request, which comes back to the port.
        let opened = exec::OpenDevice(exec, s(c"timer.device"), t::UNIT_MICROHZ, io, 0) == 0;
        if opened {
            (*io).io_Command = t::TR_ADDREQUEST as u16;
            (*io.cast::<t::timerequest>()).tr_time = t::timeval { tv_secs: 0, tv_micro: 20_000 };
            alib::BeginIO(io);
            exec::WaitPort(exec, port);
            let back = exec::GetMsg(exec, port) == io.cast();
            exec::CloseDevice(exec, io);
            ensure!(back && (*io).io_Error == 0);
        }
        alib::DeleteExtIO(io);
        let request = alib::CreateStdIO(port);
        ensure!(opened && !request.is_null() && (*request).io_Message.mn_Length as usize == size_of::<t::IOStdReq>());
        ensure!((*request).io_Message.mn_ReplyPort == port && (*request).io_Message.mn_Node.ln_Type == t::NT_REPLYMSG as u8);
        alib::DeleteStdIO(request);
        alib::DeletePort(port);
    }
    Ok(())
}

static PARENT: AtomicPtr<t::Task> = AtomicPtr::new(null_mut());
static SIGNAL: AtomicU32 = AtomicU32::new(0);

/// The task CreateTask starts: it signals this one, then waits until
/// DeleteTask removes it.
extern "C" fn child() {
    // SAFETY: the parent waits for the signal and is there until it comes.
    unsafe {
        exec::Signal(exec_base(), PARENT.load(Ordering::Relaxed), SIGNAL.load(Ordering::Relaxed));
        exec::Wait(exec_base(), 0);
    }
}

fn task() -> Check {
    let exec = exec_base();
    let name = c"stdcheck.alib.task";
    // SAFETY: the task runs `child`, waits once started and is removed here.
    unsafe {
        let signal = exec::AllocSignal(exec, -1);
        ensure!(signal >= 0);
        let mask = 1u32 << signal;
        PARENT.store(exec::FindTask(exec, null()), Ordering::Relaxed);
        SIGNAL.store(mask, Ordering::Relaxed);
        exec::SetSignal(exec, 0, mask);
        let before = free();
        let task = alib::CreateTask(s(name), -1, child as *const () as t::APTR, 3001);
        let result = if task.is_null() {
            Err("CreateTask failed".into())
        } else {
            exec::Wait(exec, mask);
            let result = inspect(task, name);
            alib::DeleteTask(task);
            result
        };
        exec::FreeSignal(exec, signal);
        result?;
        // DeleteTask gave back the task and its stack.
        ensure!(exec::FindTask(exec, s(name)).is_null() && free() + 1024 > before);
    }
    Ok(())
}

unsafe fn inspect(task: *mut t::Task, name: &CStr) -> Check {
    // SAFETY: a live task, waiting.
    unsafe {
        ensure!(exec::FindTask(exec_base(), s(name)) == task && CStr::from_ptr((*task).tc_Node.ln_Name) == name);
        ensure!((*task).tc_Node.ln_Type == t::NT_TASK as u8 && (*task).tc_Node.ln_Pri == -1);
        // 3001 bytes of stack are 3004. The task and its stack are one
        // MemList of two entries on tc_MemEntry.
        ensure!((*task).tc_SPUpper as usize - (*task).tc_SPLower as usize == 3004);
        let list = (*task).tc_MemEntry.lh_Head.cast::<t::MemList>();
        ensure!((*list).ml_NumEntries == 2 && (*list).ml_ME[0].me_Un.meu_Addr == task.cast() && (*list).ml_ME[0].me_Length as usize == size_of::<t::Task>());
        let stack = (*list).ml_ME.as_ptr().add(1);
        ensure!((*stack).me_Un.meu_Addr == (*task).tc_SPLower && (*stack).me_Length == 3004);
    }
    Ok(())
}

fn pools() -> Check {
    let before = free();
    // SAFETY: the pool is used until deleted here, its blocks with their sizes.
    unsafe {
        ensure!(alib::LibCreatePool(t::MEMF_ANY, 100, 200).is_null() && alib::LibAllocPooled(null_mut(), 16).is_null());
        alib::LibFreePooled(null_mut(), null_mut(), 16);
        alib::LibDeletePool(null_mut());
        let pool = alib::LibCreatePool(t::MEMF_CLEAR, 1000, 250);
        ensure!(!pool.is_null());
        let result = blocks(pool, before);
        alib::LibDeletePool(pool);
        result?;
    }
    ensure!(free() + 512 > before);
    Ok(())
}

/// Blocks of a pool: cleared, apart, and freed in any order.
unsafe fn blocks(pool: t::APTR, before: u32) -> Check {
    // SAFETY: the caller's pool.
    unsafe {
        ensure!(alib::LibAllocPooled(pool, 0).is_null());
        let mut blocks = Vec::new();
        for index in 0..60u32 {
            // Every tenth is large and alone, the others share puddles.
            let size = if index % 10 == 9 { 3000 + index } else { 1 + index * 4 };
            let block = alib::LibAllocPooled(pool, size).cast::<u8>();
            ensure!(!block.is_null() && block as usize % 4 == 0);
            let bytes = core::slice::from_raw_parts_mut(block, size as usize);
            ensure!(bytes.iter().all(|&byte| byte == 0));
            bytes.fill(index as u8 + 1);
            blocks.push((block, size));
        }
        ensure!(free() + 6 * 3000 < before);
        for (index, &(block, size)) in blocks.iter().enumerate() {
            ensure!(core::slice::from_raw_parts(block, size as usize).iter().all(|&byte| byte == index as u8 + 1));
        }
        // Freed out of order. Before V39 the pool is amiga-sys's own, which
        // frees a puddle once it is empty; exec's of V39 and V40 keep them
        // until DeletePool.
        for pass in [1, 0] {
            for &(block, size) in blocks.iter().skip(pass).step_by(2) {
                alib::LibFreePooled(pool, block.cast(), size);
            }
        }
        ensure!((*exec_base()).LibNode.lib_Version >= 39 || free() + 2048 > before);
        let again = alib::LibAllocPooled(pool, 40);
        ensure!(!again.is_null());
        alib::LibFreePooled(pool, again, 40);
    }
    Ok(())
}

fn arguments() -> Check {
    let has_icon = Icon::open(37).is_ok();
    let none = s(c"none");
    // SAFETY: the arguments outlive the array, which ArgArrayDone frees.
    unsafe {
        let mut argv = [s(c"stdcheck"), s(c"CX_PRIORITY=5"), s(c"NAME=hello"), s(c"DONOTWAIT")];
        ensure!(alib::ArgArrayInit(1, argv.as_mut_ptr()).is_null());
        let types = alib::ArgArrayInit(4, argv.as_mut_ptr());
        ensure!(!types.is_null());
        let copied = core::slice::from_raw_parts(types, 4);
        let result = if copied[..3].iter().zip(&argv[1..]).all(|(&copy, &argument)| copy.cast_const() == argument) && copied[3].is_null() {
            if has_icon { tool_types(types.cast(), c"hello", 5) } else { Ok(()) }
        } else {
            Err("ArgArrayInit copied the arguments wrong".into())
        };
        alib::ArgArrayDone();
        result?;
        // A second ArgArrayInit before ArgArrayDone leaves the first array
        // as it was: it is freed when the program ends, not by this Done.
        // Freed memory would hold the allocator's links in its first words.
        let first = alib::ArgArrayInit(4, argv.as_mut_ptr());
        let second = alib::ArgArrayInit(4, argv.as_mut_ptr());
        alib::ArgArrayDone();
        let kept = if first.is_null() { None } else { Some(core::slice::from_raw_parts(first, 4).to_vec()) };
        let expected: Vec<_> = argv[1..].iter().map(|&argument| argument.cast_mut()).chain([null_mut()]).collect();
        if first == second || kept.as_ref() != Some(&expected) {
            return Err(format!("two ArgArrayInit calls: {first:?} and {second:?}, the first holding {kept:?} after ArgArrayDone, not {expected:?}"));
        }
        // Without tool types, the defaults.
        ensure!(alib::ArgString(null_mut(), s(c"NAME"), none) == none.cast_mut() && alib::ArgInt(null_mut(), s(c"CX_PRIORITY"), 3) == 3);
    }
    if has_icon { workbench() } else {
        println!("ndk: alib: no icon.library: tool types not checked");
        Ok(())
    }
}

unsafe fn tool_types(types: *mut t::CONST_STRPTR, name: &CStr, priority: i32) -> Check {
    let none = s(c"none");
    // SAFETY: a tool type array.
    unsafe {
        let found = alib::ArgString(types, s(c"NAME"), none);
        ensure!(!found.is_null() && CStr::from_ptr(found.cast()) == name);
        ensure!(alib::ArgString(types, s(c"MISSING"), none) == none.cast_mut());
        ensure!(alib::ArgInt(types, s(c"CX_PRIORITY"), -9) == priority && alib::ArgInt(types, s(c"MISSING"), -9) == -9);
    }
    Ok(())
}

/// From Workbench, ArgArrayInit gives the tool types of the program's icon.
fn workbench() -> Check {
    let icon = Icon::open(37).map_err(crate::text)?;
    let name = c"RAM:stdcheck-alib";
    // SAFETY: the icon is written, read through a startup message as
    // Workbench sends it, and deleted.
    unsafe {
        let object = icon::GetDefDiskObject(icon.as_raw(), t::WBTOOL as i32);
        ensure!(!object.is_null());
        let mut types = [s(c"NAME=wb"), s(c"CX_PRIORITY=12"), null()];
        let kept = (*object).do_ToolTypes;
        (*object).do_ToolTypes = types.as_mut_ptr().cast();
        let written = icon::PutDiskObject(icon.as_raw(), s(name), object) != 0;
        (*object).do_ToolTypes = kept;
        icon::FreeDiskObject(icon.as_raw(), object);
        ensure!(written);
        let mut argument = t::WBArg { wa_Lock: t::BPTR::NULL, wa_Name: name.as_ptr().cast_mut().cast() };
        let mut startup: t::WBStartup = core::mem::zeroed();
        startup.sm_NumArgs = 1;
        startup.sm_ArgList = &mut argument;
        let types = alib::ArgArrayInit(0, (&raw mut startup).cast());
        let result = if types.is_null() { Err("ArgArrayInit found no tool types".into()) } else { tool_types(types.cast(), c"wb", 12) };
        alib::ArgArrayDone();
        icon::DeleteDiskObject(icon.as_raw(), s(name));
        result
    }
}

/// Class, code and qualifier of each event of a chain, first to last.
unsafe fn walk(mut event: *const t::InputEvent) -> Vec<(u8, u16, u16)> {
    let mut found = Vec::new();
    while !event.is_null() {
        // SAFETY: a chain of input events.
        unsafe {
            found.push(((*event).ie_Class, (*event).ie_Code, (*event).ie_Qualifier));
            event = (*event).ie_NextEvent;
        }
    }
    found
}

/// InvertString's events, the chain freed.
fn invert(text: &CStr) -> Option<Vec<(u8, u16, u16)>> {
    // SAFETY: a C string; the chain is freed once.
    unsafe {
        let chain = alib::InvertString(s(text), null());
        let found = walk(chain);
        alib::FreeIEvents(chain);
        (!chain.is_null()).then_some(found)
    }
}

fn hot_keys() -> Check {
    let Ok(cx) = Commodities::open(37) else {
        println!("ndk: alib: no commodities.library: HotKey and InvertString not checked");
        return Ok(());
    };
    // What NDK 3.2's InvertString gives with the default key map, the last
    // character first.
    const KEY: u8 = t::IECLASS_RAWKEY as u8;
    for (text, events) in [
        (c"a", &[(KEY, 0x20, 0)][..]),
        (c"aB<ctrl c>", &[(KEY, 0x33, 8), (KEY, 0x35, 1), (KEY, 0x20, 0)]),
        (c"<lalt f1>x", &[(KEY, 0x32, 0), (KEY, 0x50, 0x10)]),
        (c"<>z", &[(KEY, 0x31, 0)]),
        (c"a<ctrl", &[(KEY, 0, 8), (KEY, 0x20, 0)]),
        (c"1<shift f2>\t", &[(KEY, 0x42, 0), (KEY, 0x51, 3), (KEY, 0x01, 0)]),
    ] {
        ensure!(invert(text).as_deref() == Some(events));
    }
    for refused in [c"", c"<rawkey nonsense>", c"\\q"] {
        ensure!(invert(refused).is_none());
    }
    // SAFETY: NULL is no string and no chain.
    unsafe {
        ensure!(alib::InvertString(null(), null()).is_null());
        alib::FreeIEvents(null_mut());
    }
    // The escapes as the Autodoc gives them, and as the reviewed method has them.
    let escapes = c"a<ctrl alt f6>\\n\\t\\\\";
    let reviewed = amiga_sys::commodities::InvertString(&cx, escapes, None).ok_or("InvertString failed")?;
    let reviewed = (0..reviewed.len()).map(|index| reviewed.get(index).map(|event| (event.ie_Class, event.ie_Code, event.ie_Qualifier))).collect::<Option<Vec<_>>>();
    ensure!(reviewed.is_some() && invert(escapes) == reviewed);

    let dos = Dos::open(37).map_err(crate::text)?;
    // SAFETY: the port outlives the broker, whose messages are all replied.
    unsafe {
        let port = alib::CreatePort(null(), 0);
        ensure!(!port.is_null());
        let result = hot_key(cx.as_raw(), &dos, port);
        loop {
            let message = exec::GetMsg(exec_base(), port);
            if message.is_null() {
                break;
            }
            exec::ReplyMsg(exec_base(), message);
        }
        alib::DeletePort(port);
        result
    }
}

/// A key typed with InvertString reaches a broker through HotKey's filter.
unsafe fn hot_key(cx: *mut t::Library, dos: &Dos, port: *mut t::MsgPort) -> Check {
    // SAFETY: the broker is deleted with what is attached to it.
    unsafe {
        ensure!(alib::HotKey(s(c"no such key"), port, 1).is_null());
        let name = c"stdcheck.alib".as_ptr().cast_mut().cast();
        let mut new: t::NewBroker = core::mem::zeroed();
        new.nb_Version = t::NB_VERSION as i8;
        (new.nb_Name, new.nb_Title, new.nb_Descr) = (name, name, name);
        new.nb_Unique = t::NBU_UNIQUE as i16;
        new.nb_Port = port;
        let broker = commodities::CxBroker(cx, &new, null_mut());
        ensure!(!broker.is_null());
        let hot = alib::HotKey(s(c"ctrl alt f10"), port, 7);
        let events = alib::InvertString(s(c"<ctrl alt f10>"), null());
        let mut found = None;
        if !hot.is_null() && !events.is_null() && commodities::CxObjType(cx, hot) == t::CX_FILTER {
            commodities::AttachCxObj(cx, broker, hot);
            commodities::ActivateCxObj(cx, broker, 1);
            commodities::AddIEvents(cx, events);
            for _ in 0..200 {
                let message = exec::GetMsg(exec_base(), port);
                if !message.is_null() {
                    found = Some((commodities::CxMsgType(cx, message.cast()), commodities::CxMsgID(cx, message.cast())));
                    exec::ReplyMsg(exec_base(), message);
                    break;
                }
                dos.Delay(1);
            }
        } else if !hot.is_null() {
            commodities::DeleteCxObjAll(cx, hot);
        }
        alib::FreeIEvents(events);
        commodities::DeleteCxObjAll(cx, broker);
        ensure!(found == Some((t::CXM_IEVENT, 7)));
    }
    Ok(())
}

fn rexx() -> Check {
    let Ok(rexx) = Rexxsyslib::open(37) else {
        println!("ndk: alib: no rexxsyslib.library: ARexx variables not checked");
        return Ok(());
    };
    // A message ARexx did not send has no variables.
    // SAFETY: the message and port are deleted here.
    unsafe {
        let port = alib::CreatePort(null(), 0);
        ensure!(!port.is_null());
        let message = rexxsyslib::CreateRexxMsg(rexx.as_raw(), port, null(), null());
        let mut value = null_mut();
        let refused = !message.is_null()
            && alib::CheckRexxMsg(message) == 0
            && alib::GetRexxVar(message, s(c"X"), &mut value) == 10
            && alib::SetRexxVar(message, s(c"X"), s(c"1"), 1) == 10
            && value.is_null();
        if !message.is_null() {
            rexxsyslib::DeleteRexxMsg(rexx.as_raw(), message);
        }
        alib::DeletePort(port);
        ensure!(refused);
    }
    let exec = Exec::open(37).map_err(crate::text)?;
    let dos = Dos::open(37).map_err(crate::text)?;
    let started = exec.FindPort(c"REXX").is_none();
    if started {
        // SAFETY: the command line is NUL-terminated; no file handles go with it.
        unsafe { dos.Execute(c"C:RexxMast >NIL:", t::BPTR::NULL, t::BPTR::NULL) };
        for _ in 0..50 {
            if exec.FindPort(c"REXX").is_some() {
                break;
            }
            dos.Delay(5);
        }
    }
    if exec.FindPort(c"REXX").is_none() {
        println!("ndk: alib: no REXX port and no C:RexxMast: ARexx variables not checked");
        return Ok(());
    }
    let result = variables(&rexx, &exec, &dos);
    if started {
        close_rexx(&rexx, &exec, &dos)?;
    }
    result
}

/// A string program sends one command, whose variables the host reads
/// and sets, and returns them.
fn variables(rexx: &Rexxsyslib, exec: &Exec, dos: &Dos) -> Check {
    const NAME: &CStr = c"STDCHECK.ALIB";
    let host = Port::new(rexx, exec.CreateMsgPort().ok_or("no message port")?, Some(NAME)).map_err(crate::text)?;
    let mut message = rexx.CreateRexxMsg(&host, None, Some(NAME)).ok_or("CreateRexxMsg failed")?;
    message.set_action(t::RXCOMM | t::RXFF_STRING | t::RXFF_RESULT);
    message.set_arg(0, rexx.CreateArgstring(b"options results; x = 'old'; stem.tail = 'deep'; 'vars'; return x stem.new rc"));
    ensure!(host.PutMsg(c"REXX", message).is_ok());
    let (mut commands, mut outcome) = (0, None);
    for _ in 0..500 {
        match host.GetMsg() {
            Some(Arrived::Command(command)) => {
                commands += 1;
                ensure!(command.arg(0) == Some(b"vars"));
                let message = command.as_raw().as_ptr();
                let mut value = null_mut();
                // SAFETY: a command from an ARexx program, replied below; a
                // value read is a C string of ARexx's.
                let text = |value: t::STRPTR| (!value.is_null()).then(|| unsafe { CStr::from_ptr(value.cast()) }.to_bytes().to_vec());
                // SAFETY: as above.
                unsafe {
                    ensure!(alib::CheckRexxMsg(message) != 0);
                    ensure!(alib::GetRexxVar(message, s(c"X"), &mut value) == 0 && text(value).as_deref() == Some(b"old"));
                    ensure!(alib::GetRexxVar(message, s(c"STEM.TAIL"), &mut value) == 0 && text(value).as_deref() == Some(b"deep"));
                    ensure!(alib::SetRexxVar(message, s(c"X"), s(c"new"), 3) == 0);
                    ensure!(alib::SetRexxVar(message, s(c"STEM.NEW"), s(c"made!"), 4) == 0);
                    ensure!(alib::GetRexxVar(message, s(c"X"), &mut value) == 0 && text(value).as_deref() == Some(b"new"));
                    // No symbol, and a value too long.
                    ensure!(alib::GetRexxVar(message, s(c"A-B"), &mut value) == 40);
                    ensure!(alib::SetRexxVar(message, s(c"X"), s(c"long"), 65536) == 9);
                }
                ensure!(command.reply(0, 0, None));
            }
            Some(Arrived::Reply(mut message)) => {
                outcome = Some((message.result1(), message.result().map(|result| result.as_bytes().to_vec())));
                break;
            }
            None => dos.Delay(2),
        }
    }
    println!("ndk: alib: ARexx sent {commands} commands and returned {outcome:?}");
    ensure!(commands == 1 && outcome == Some((0, Some(b"new made 0".to_vec()))));
    Ok(())
}

/// Ends the ARexx this check started (RXCLOSE).
fn close_rexx(rexx: &Rexxsyslib, exec: &Exec, dos: &Dos) -> Check {
    let client = exec.CreateMsgPort().ok_or("no message port")?;
    // SAFETY: the message is made for this port, sent to a port found
    // under Forbid, waited for and deleted once it is back.
    unsafe {
        let message = rexxsyslib::CreateRexxMsg(rexx.as_raw(), client.as_raw().as_ptr(), null(), null());
        ensure!(!message.is_null());
        (*message).rm_Action = t::RXCLOSE as i32;
        let forbidden = exec.Forbid();
        let target = exec.FindPort(c"REXX");
        if let Some(target) = target {
            exec::PutMsg(exec.as_raw(), target.as_ptr(), message.cast());
        }
        exec.Permit(forbidden);
        if target.is_some() {
            exec.WaitPort(&client);
            ensure!(exec.GetMsg(&client).is_some());
        }
        rexxsyslib::DeleteRexxMsg(rexx.as_raw(), message);
    }
    for _ in 0..50 {
        if exec.FindPort(c"REXX").is_none() {
            break;
        }
        dos.Delay(5);
    }
    ensure!(exec.FindPort(c"REXX").is_none());
    Ok(())
}
