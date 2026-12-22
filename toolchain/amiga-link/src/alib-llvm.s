; ELF implementations of BOOPSI helpers and core C runtime symbol.
; C ABI: arguments on stack, result in D0. Hook ABI: A0=Hook, A1=Msg, A2=Object.
.text
.globl _DoMethodA
.globl _CoerceMethodA
.globl _DoSuperMethodA
.globl strlen

_DoMethodA:
    movem.l %a2-%a3,-(%sp)
    move.l (12,%sp),%a2
    move.l %a2,%d0
    beq .null
    move.l (16,%sp),%a1
    ; NewObjectA returns public handle after private _Object header; OCLASS(o) is -4.
    move.l (-4,%a2),%a0
    bra .dispatch

_CoerceMethodA:
    movem.l %a2-%a3,-(%sp)
    move.l (12,%sp),%a0
    move.l (16,%sp),%a2
    move.l (20,%sp),%a1
    bra .dispatch

_DoSuperMethodA:
    movem.l %a2-%a3,-(%sp)
    move.l (12,%sp),%a0
    move.l %a0,%d0
    beq .null
    move.l (24,%a0),%a0
    move.l (16,%sp),%a2
    move.l (20,%sp),%a1

.dispatch:
    move.l %a0,%d0
    beq .null
    move.l %a2,%d0
    beq .null
    move.l (8,%a0),%a3
    jsr (%a3)
    movem.l (%sp)+,%a2-%a3
    rts
.null:
    moveq #0,%d0
    movem.l (%sp)+,%a2-%a3
    rts

; core::ffi::CStr uses strlen for non-constant strings.
strlen:
    move.l (4,%sp),%a0
    moveq #0,%d0
.strlen_next:
    move.b (%a0)+,%d1
    beq .strlen_done
    add.l #1,%d0
    bra .strlen_next
.strlen_done:
    rts

; Rust function prologues call this with the stack the function needs on the
; stack. It pops that argument and preserves every register; only the flags
; change. If the function would leave less than STACK_MARGIN bytes on the
; running task's stack it raises TRAPV with the need in D0, before the frame
; can overwrite memory below the stack. The margin holds what is not checked:
; functions that call nothing and need under 512 bytes, and the registers
; exec saves on a task switch. A stack pointer outside tc_SPLower..tc_SPUpper
; is not the task's own stack (supervisor mode, or a stack exec was not told
; about) and is not checked.
    .section .text.__amiga_stack_probe,"ax",@progbits
    .globl __amiga_stack_probe
    .globl __amiga_stack_probe_end
    .set STACK_MARGIN, 1024
__amiga_stack_probe:
    move.l %a0,-(%sp)
    move.l 4,%a0
    move.l (276,%a0),%a0
    .short 0xbfe8, 62           ; cmpa.l (62,%a0),%sp
    bhi .probe_done
    move.l (58,%a0),%a0
    adda.l (8,%sp),%a0
    lea (STACK_MARGIN-12,%a0),%a0
    .short 0xbfc8               ; cmpa.l %a0,%sp
    bcc .probe_done
    ; Too little room, or a stack pointer below the task's stack.
    move.l 4,%a0
    move.l (276,%a0),%a0
    .short 0xbfe8, 58           ; cmpa.l (58,%a0),%sp
    bcs .probe_done
    move.l %d0,-(%sp)
    move.l (12,%sp),%d0
    ; move #2,%ccr and trapv: set the overflow flag and trap on it.
    .short 0x44fc, 0x0002, 0x4e76
    move.l (%sp)+,%d0
.probe_done:
    move.l (%sp)+,%a0
    move.l (%sp)+,(%sp)
    rts
__amiga_stack_probe_end:
