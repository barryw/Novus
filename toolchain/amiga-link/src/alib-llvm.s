; ELF implementations of BOOPSI helpers and core C runtime symbol.
; C ABI: arguments on stack, result in D0. Hook ABI: A0=Hook, A1=Msg, A2=Object.
.text
.globl _DoMethodA
.globl _CoerceMethodA
.globl _DoSuperMethodA
.globl strlen

_DoMethodA:
    move.l %a3,-(%sp)
    move.l (8,%sp),%a2
    move.l %a2,%d0
    beq .null
    move.l (12,%sp),%a1
    ; NewObjectA returns public handle after private _Object header; OCLASS(o) is -4.
    move.l (-4,%a2),%a0
    bra .dispatch

_CoerceMethodA:
    move.l %a3,-(%sp)
    move.l (8,%sp),%a0
    move.l (12,%sp),%a2
    move.l (16,%sp),%a1
    bra .dispatch

_DoSuperMethodA:
    move.l %a3,-(%sp)
    move.l (8,%sp),%a0
    move.l %a0,%d0
    beq .null
    move.l (24,%a0),%a0
    move.l (12,%sp),%a2
    move.l (16,%sp),%a1

.dispatch:
    move.l %a0,%d0
    beq .null
    move.l %a2,%d0
    beq .null
    move.l (8,%a0),%a3
    jsr (%a3)
    move.l (%sp)+,%a3
    rts
.null:
    moveq #0,%d0
    move.l (%sp)+,%a3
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
