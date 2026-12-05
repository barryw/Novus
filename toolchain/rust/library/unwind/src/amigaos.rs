//! DWARF call-frame unwinder for 68k AmigaOS.
//!
//! An AmigaOS program is one statically linked load image, so the unwinder
//! only has to understand what this toolchain emits: `.eh_frame_hdr` with a
//! sorted lookup table, PC-relative pointers, and the handful of call-frame
//! instructions the M68k backend produces. Anything else stops the unwind and
//! the panic runtime aborts.
//!
//! Only the integer registers are restored. That is complete for this
//! backend: its callee-saved set is D2-D7 and A2-A6, so no caller expects an
//! FPU register to survive a call, unwound or not.

use core::arch::global_asm;
use core::ffi::{c_int, c_void};

use crate::libunwind::{
    _URC_CONTINUE_UNWIND, _URC_END_OF_STACK, _URC_FATAL_PHASE1_ERROR, _URC_FATAL_PHASE2_ERROR,
    _URC_FOREIGN_EXCEPTION_CAUGHT, _URC_HANDLER_FOUND, _URC_INSTALL_CONTEXT, _UA_SEARCH_PHASE,
    _Unwind_Action, _Unwind_Context, _Unwind_Exception, _Unwind_Exception_Class, _Unwind_Ptr,
    _Unwind_Reason_Code, _Unwind_Word,
};

const _UA_CLEANUP_PHASE: c_int = 2;
const _UA_HANDLER_FRAME: c_int = 4;

/// DWARF column of the stack pointer (A7).
const SP: usize = 15;
/// DWARF column of the return address.
const RA: usize = 24;
const COLUMNS: usize = 25;

/// Register state of one frame. The layout is shared with the assembly below.
#[repr(C)]
#[derive(Clone, Copy)]
struct Registers {
    /// D0-D7, then A0-A6.
    general: [usize; 15],
    pc: usize,
    sp: usize,
}

impl Registers {
    fn get(&self, column: usize) -> usize {
        if column == SP { self.sp } else { self.general[column] }
    }
}

/// What the personality routine sees through `_Unwind_Context`.
struct Frame {
    registers: Registers,
    start: usize,
    lsda: usize,
}

type Personality = unsafe extern "C" fn(
    c_int,
    _Unwind_Action,
    _Unwind_Exception_Class,
    *mut _Unwind_Exception,
    *mut _Unwind_Context,
) -> _Unwind_Reason_Code;

/// Where a frame keeps its caller's registers.
#[derive(Clone, Copy)]
struct Rules {
    cfa_register: usize,
    cfa_offset: isize,
    /// Bit `n` set: column `n` is stored at `offset[n]` from its base.
    saved: u32,
    offset: [isize; COLUMNS],
    /// Base of each stored column: a register column, or `CFA`.
    base: [u8; COLUMNS],
}

/// `Rules::base` value for a slot addressed from the canonical frame address.
const CFA: u8 = 0xff;

struct Reader(usize);

impl Reader {
    unsafe fn u8(&mut self) -> u8 {
        let value = unsafe { *(self.0 as *const u8) };
        self.0 += 1;
        value
    }

    unsafe fn u16(&mut self) -> u16 {
        let value = unsafe { (self.0 as *const u16).read_unaligned() };
        self.0 += 2;
        value
    }

    unsafe fn u32(&mut self) -> u32 {
        let value = unsafe { (self.0 as *const u32).read_unaligned() };
        self.0 += 4;
        value
    }

    unsafe fn uleb(&mut self) -> usize {
        let mut value = 0;
        let mut shift = 0;
        loop {
            let byte = unsafe { self.u8() };
            value |= ((byte & 0x7f) as usize) << shift;
            if byte & 0x80 == 0 {
                return value;
            }
            shift += 7;
        }
    }

    unsafe fn sleb(&mut self) -> isize {
        let mut value = 0;
        let mut shift = 0;
        loop {
            let byte = unsafe { self.u8() };
            value |= ((byte & 0x7f) as isize) << shift;
            shift += 7;
            if byte & 0x80 == 0 {
                if shift < usize::BITS && byte & 0x40 != 0 {
                    value |= -1 << shift;
                }
                return value;
            }
        }
    }

    /// Reads a pointer in one of the encodings this toolchain emits.
    unsafe fn pointer(&mut self, encoding: u8) -> Option<usize> {
        const ABSPTR: u8 = 0x00;
        const UDATA4: u8 = 0x03;
        const SDATA4: u8 = 0x0b;
        const PCREL: u8 = 0x10;
        let base = match encoding & 0x70 {
            0 => 0,
            PCREL => self.0,
            _ => return None,
        };
        match encoding & 0x0f {
            ABSPTR | UDATA4 | SDATA4 => Some(base.wrapping_add(unsafe { self.u32() } as usize)),
            _ => None,
        }
    }
}

struct Function {
    start: usize,
    lsda: usize,
    personality: Option<Personality>,
    rules: Rules,
}

unsafe extern "C" {
    /// Start of `.eh_frame_hdr`, provided by the Novus linker script.
    static __eh_frame_hdr: u8;
}

/// Finds the frame description covering `address` and evaluates it there.
unsafe fn describe(address: usize) -> Option<Function> {
    unsafe {
        let header = &raw const __eh_frame_hdr as usize;
        let mut reader = Reader(header);
        // version 1, PC-relative frame pointer, unsigned count, and a table of
        // signed 32-bit offsets from the header: the only form LLD writes.
        if reader.u32() != 0x011b_033b {
            return None;
        }
        reader.u32();
        let count = reader.u32() as usize;
        let table = reader.0;
        let entry = |index: usize| {
            let mut reader = Reader(table + index * 8);
            let start = header.wrapping_add(reader.u32() as usize);
            (start, header.wrapping_add(reader.u32() as usize))
        };
        // Last entry that starts at or before `address`.
        let (mut low, mut high) = (0, count);
        while low < high {
            let middle = (low + high) / 2;
            if entry(middle).0 <= address { low = middle + 1 } else { high = middle }
        }
        if low == 0 {
            return None;
        }

        let mut fde = Reader(entry(low - 1).1);
        let length = fde.u32() as usize;
        let end = fde.0 + length;
        let mut cie = Reader(fde.0 - fde.u32() as usize);

        let cie_length = cie.u32() as usize;
        let cie_end = cie.0 + cie_length;
        if cie.u32() != 0 {
            return None;
        }
        let version = cie.u8();
        let augmentation = cie.0;
        while cie.u8() != 0 {}
        let code_alignment = cie.uleb();
        let data_alignment = cie.sleb();
        let return_column = if version == 1 { cie.u8() as usize } else { cie.uleb() };
        if code_alignment != 1 || return_column != RA {
            return None;
        }
        let mut personality = None;
        let mut lsda_encoding = 0xff;
        let mut address_encoding = 0;
        let mut letters = Reader(augmentation);
        if letters.u8() == b'z' {
            let data = cie.uleb();
            let instructions = cie.0 + data;
            loop {
                match letters.u8() {
                    0 => break,
                    b'P' => {
                        let encoding = cie.u8();
                        let routine = cie.pointer(encoding)?;
                        personality = Some(core::mem::transmute::<usize, Personality>(routine));
                    }
                    b'L' => lsda_encoding = cie.u8(),
                    b'R' => address_encoding = cie.u8(),
                    _ => return None,
                }
            }
            cie.0 = instructions;
        } else if *(augmentation as *const u8) != 0 {
            return None;
        }

        let start = fde.pointer(address_encoding)?;
        let size = fde.pointer(address_encoding & 0x0f)?;
        if address - start >= size {
            return None;
        }
        let mut lsda = 0;
        if *(augmentation as *const u8) == b'z' {
            let data = fde.uleb();
            let instructions = fde.0 + data;
            if lsda_encoding != 0xff {
                lsda = fde.pointer(lsda_encoding)?;
            }
            fde.0 = instructions;
        }

        let mut rules = Rules {
            cfa_register: SP,
            cfa_offset: 0,
            saved: 0,
            offset: [0; COLUMNS],
            base: [CFA; COLUMNS],
        };
        run(&mut cie, cie_end, usize::MAX, data_alignment, &mut rules, None)?;
        let initial = rules;
        run(&mut fde, end, address - start, data_alignment, &mut rules, Some(&initial))?;
        Some(Function { start, lsda, personality, rules })
    }
}

/// Runs call-frame instructions until the row covering `target` is complete.
unsafe fn run(
    reader: &mut Reader,
    end: usize,
    target: usize,
    data_alignment: isize,
    rules: &mut Rules,
    initial: Option<&Rules>,
) -> Option<()> {
    unsafe {
        let mut location = 0;
        let save = |rules: &mut Rules, column: usize, factored: isize| {
            if column >= COLUMNS {
                return None;
            }
            rules.saved |= 1 << column;
            rules.offset[column] = factored * data_alignment;
            rules.base[column] = CFA;
            Some(())
        };
        let restore = |rules: &mut Rules, column: usize| {
            let initial = initial?;
            if column >= COLUMNS {
                return None;
            }
            rules.saved = rules.saved & !(1 << column) | initial.saved & (1 << column);
            rules.offset[column] = initial.offset[column];
            rules.base[column] = initial.base[column];
            Some(())
        };
        while reader.0 < end {
            let opcode = reader.u8();
            let advance = match opcode {
                0x40..=0x7f => (opcode & 0x3f) as usize,
                0x80..=0xbf => {
                    let factored = reader.uleb() as isize;
                    save(rules, (opcode & 0x3f) as usize, factored)?;
                    0
                }
                0xc0..=0xff => {
                    restore(rules, (opcode & 0x3f) as usize)?;
                    0
                }
                0x00 => 0, // nop
                0x02 => reader.u8() as usize,
                0x03 => reader.u16() as usize,
                0x04 => reader.u32() as usize,
                0x05 => {
                    // offset_extended
                    let column = reader.uleb();
                    let factored = reader.uleb() as isize;
                    save(rules, column, factored)?;
                    0
                }
                0x06 => {
                    // restore_extended
                    let column = reader.uleb();
                    restore(rules, column)?;
                    0
                }
                0x07 | 0x08 => {
                    // undefined, same_value
                    let column = reader.uleb();
                    if column >= COLUMNS {
                        return None;
                    }
                    rules.saved &= !(1 << column);
                    0
                }
                0x0c => {
                    // def_cfa
                    rules.cfa_register = reader.uleb();
                    rules.cfa_offset = reader.uleb() as isize;
                    0
                }
                0x0d => {
                    rules.cfa_register = reader.uleb();
                    0
                }
                0x0e => {
                    rules.cfa_offset = reader.uleb() as isize;
                    0
                }
                0x10 => {
                    // expression. Realigned frames store registers at a fixed
                    // distance from SP or a base register: `DW_OP_bregN`.
                    let column = reader.uleb();
                    let block = reader.uleb();
                    let end = reader.0 + block;
                    let base = reader.u8();
                    if column >= COLUMNS || !(0x70..=0x7f).contains(&base) {
                        return None;
                    }
                    rules.saved |= 1 << column;
                    rules.offset[column] = reader.sleb();
                    rules.base[column] = base - 0x70;
                    if reader.0 != end {
                        return None;
                    }
                    0
                }
                0x11 => {
                    // offset_extended_sf
                    let column = reader.uleb();
                    let factored = reader.sleb();
                    save(rules, column, factored)?;
                    0
                }
                0x12 => {
                    // def_cfa_sf
                    rules.cfa_register = reader.uleb();
                    rules.cfa_offset = reader.sleb() * data_alignment;
                    0
                }
                0x13 => {
                    rules.cfa_offset = reader.sleb() * data_alignment;
                    0
                }
                0x2e => {
                    // GNU_args_size: this target reserves its call frames.
                    reader.uleb();
                    0
                }
                _ => return None,
            };
            location += advance;
            if location > target {
                break;
            }
        }
        (rules.cfa_register <= SP).then_some(())
    }
}

/// Replaces `registers` with the state of the calling frame.
unsafe fn step(registers: &mut Registers, rules: &Rules) -> Option<()> {
    if rules.saved & (1 << RA) == 0 {
        return None;
    }
    let cfa = registers.get(rules.cfa_register).wrapping_add_signed(rules.cfa_offset);
    // Every location is read from the frame as it stands, before any register
    // is replaced.
    let frame = *registers;
    let load = |column: usize| unsafe {
        let base = match rules.base[column] {
            CFA => cfa,
            register => frame.get(register as usize),
        };
        (base.wrapping_add_signed(rules.offset[column]) as *const usize).read()
    };
    for column in 0..SP {
        if rules.saved & (1 << column) != 0 {
            registers.general[column] = load(column);
        }
    }
    registers.pc = load(RA);
    registers.sp = cfa;
    Some(())
}

/// Looks up the frame `registers` is suspended in. `pc` is a return address,
/// so the call that is unwinding ends just before it.
unsafe fn frame(registers: &Registers) -> Option<(Function, Frame)> {
    let function = unsafe { describe(registers.pc.wrapping_sub(1))? };
    let frame = Frame { registers: *registers, start: function.start, lsda: function.lsda };
    Some((function, frame))
}

unsafe fn search(
    exception: *mut _Unwind_Exception,
    registers: &Registers,
) -> _Unwind_Reason_Code {
    unsafe {
        let mut current = *registers;
        loop {
            let Some((function, mut frame)) = frame(&current) else {
                return _URC_END_OF_STACK;
            };
            if let Some(personality) = function.personality {
                match personality(
                    1,
                    _UA_SEARCH_PHASE,
                    (*exception).exception_class,
                    exception,
                    (&raw mut frame).cast(),
                ) {
                    _URC_HANDLER_FOUND => {
                        // The handler frame is identified by its stack pointer.
                        (*exception).private = [core::ptr::null(), current.sp as _Unwind_Word];
                        return cleanup(exception, registers);
                    }
                    _URC_CONTINUE_UNWIND => {}
                    _ => return _URC_FATAL_PHASE1_ERROR,
                }
            }
            if step(&mut current, &function.rules).is_none() {
                return _URC_FATAL_PHASE1_ERROR;
            }
        }
    }
}

/// Second phase: runs cleanups up to the handler frame. Returns only on error.
unsafe fn cleanup(
    exception: *mut _Unwind_Exception,
    registers: &Registers,
) -> _Unwind_Reason_Code {
    unsafe {
        let mut current = *registers;
        loop {
            let Some((function, mut frame)) = frame(&current) else {
                return _URC_FATAL_PHASE2_ERROR;
            };
            let handler = current.sp as _Unwind_Word == (*exception).private[1];
            if let Some(personality) = function.personality {
                let actions = _UA_CLEANUP_PHASE | if handler { _UA_HANDLER_FRAME } else { 0 };
                match personality(
                    1,
                    actions,
                    (*exception).exception_class,
                    exception,
                    (&raw mut frame).cast(),
                ) {
                    _URC_INSTALL_CONTEXT => __novus_unwind_install(&frame.registers),
                    _URC_CONTINUE_UNWIND => {}
                    _ => return _URC_FATAL_PHASE2_ERROR,
                }
            }
            if handler || step(&mut current, &function.rules).is_none() {
                return _URC_FATAL_PHASE2_ERROR;
            }
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn __novus_unwind_raise(
    exception: *mut _Unwind_Exception,
    registers: &Registers,
) -> _Unwind_Reason_Code {
    unsafe { search(exception, registers) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn __novus_unwind_resume(
    exception: *mut _Unwind_Exception,
    registers: &Registers,
) -> ! {
    unsafe {
        cleanup(exception, registers);
    }
    core::intrinsics::abort_immediate()
}

unsafe extern "C" {
    fn __novus_unwind_install(registers: &Registers) -> !;
    fn __novus_unwind_trace(callback: *mut &mut dyn FnMut(usize, usize) -> bool);
}

/// Calls `callback(return address, stack pointer)` for each active frame,
/// innermost first, until it returns `false` or a frame has no unwind table.
pub fn trace(mut callback: &mut dyn FnMut(usize, usize) -> bool) {
    // SAFETY: the callback outlives the call, which only reads live stack frames.
    unsafe { __novus_unwind_trace(&raw mut callback) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn __novus_unwind_walk(
    callback: *mut &mut dyn FnMut(usize, usize) -> bool,
    registers: &Registers,
) {
    let mut current = *registers;
    // The bound stops a damaged frame chain from walking forever.
    for _ in 0..128 {
        unsafe {
            if !(*callback)(current.pc, current.sp) {
                return;
            }
            let Some(function) = describe(current.pc.wrapping_sub(1)) else { return };
            if step(&mut current, &function.rules).is_none() {
                return;
            }
        }
    }
}

// `_Unwind_RaiseException` and `_Unwind_Resume` record the caller's registers
// in a `Registers` on the stack and hand it to the Rust code above.
//
// `__novus_unwind_install` moves D0-A6 and the new PC to just below the target
// stack pointer before switching stacks. Exec saves a preempted task's context
// below its stack pointer, so the block must sit above SP while it is read.
// The target is always above the source, hence the descending copy.
global_asm!(
    ".macro novus_unwind_capture",
    "lea (-68,%sp), %sp",
    "movem.l %d0-%d7/%a0-%a6, (%sp)",
    "move.l (68,%sp), (60,%sp)",
    "lea (72,%sp), %a0",
    "move.l %a0, (64,%sp)",
    "move.l %sp, -(%sp)",
    "move.l (76,%sp), -(%sp)",
    ".endm",
    ".section .text._Unwind_RaiseException,\"ax\",@progbits",
    ".globl _Unwind_RaiseException",
    ".type _Unwind_RaiseException,@function",
    "_Unwind_RaiseException:",
    "novus_unwind_capture",
    "jsr __novus_unwind_raise",
    "lea (76,%sp), %sp",
    "rts",
    ".section .text._Unwind_Resume,\"ax\",@progbits",
    ".globl _Unwind_Resume",
    ".type _Unwind_Resume,@function",
    "_Unwind_Resume:",
    "novus_unwind_capture",
    "jsr __novus_unwind_resume",
    ".section .text.__novus_unwind_trace,\"ax\",@progbits",
    ".globl __novus_unwind_trace",
    ".type __novus_unwind_trace,@function",
    "__novus_unwind_trace:",
    "novus_unwind_capture",
    "jsr __novus_unwind_walk",
    "lea (76,%sp), %sp",
    "rts",
    ".section .text.__novus_unwind_install,\"ax\",@progbits",
    ".globl __novus_unwind_install",
    ".type __novus_unwind_install,@function",
    "__novus_unwind_install:",
    "move.l (4,%sp), %a0",
    "move.l (64,%a0), %a1",
    "lea (64,%a0), %a0",
    "moveq #16, %d0",
    "1:",
    "move.l -(%a0), -(%a1)",
    "subq.l #1, %d0",
    "bne 1b",
    "move.l %a1, %sp",
    "movem.l (%sp)+, %d0-%d7/%a0-%a6",
    "rts",
);

#[unsafe(no_mangle)]
unsafe extern "C" fn _Unwind_DeleteException(exception: *mut _Unwind_Exception) {
    unsafe {
        if let Some(cleanup) = (*exception).exception_cleanup {
            cleanup(_URC_FOREIGN_EXCEPTION_CAUGHT, exception);
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn _Unwind_GetLanguageSpecificData(context: *mut _Unwind_Context) -> *mut c_void {
    unsafe { (*context.cast::<Frame>()).lsda as *mut c_void }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn _Unwind_GetRegionStart(context: *mut _Unwind_Context) -> _Unwind_Ptr {
    unsafe { (*context.cast::<Frame>()).start as _Unwind_Ptr }
}

// Text- and data-relative pointer encodings are never emitted for this target.
#[unsafe(no_mangle)]
unsafe extern "C" fn _Unwind_GetTextRelBase(_context: *mut _Unwind_Context) -> _Unwind_Ptr {
    core::ptr::null()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn _Unwind_GetDataRelBase(_context: *mut _Unwind_Context) -> _Unwind_Ptr {
    core::ptr::null()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn _Unwind_GetGR(context: *mut _Unwind_Context, register: c_int) -> _Unwind_Word {
    unsafe { (*context.cast::<Frame>()).registers.get(register as usize) as _Unwind_Word }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn _Unwind_SetGR(
    context: *mut _Unwind_Context,
    register: c_int,
    value: _Unwind_Word,
) {
    // The personality routine only passes values in D0 and D1.
    unsafe { (*context.cast::<Frame>()).registers.general[register as usize] = value as usize }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn _Unwind_SetIP(context: *mut _Unwind_Context, value: _Unwind_Word) {
    unsafe { (*context.cast::<Frame>()).registers.pc = value as usize }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn _Unwind_GetIPInfo(
    context: *mut _Unwind_Context,
    before_instruction: *mut c_int,
) -> _Unwind_Word {
    unsafe {
        *before_instruction = 0;
        (*context.cast::<Frame>()).registers.pc as _Unwind_Word
    }
}
