; 64-bit divides in hardware when the 68020's 64/32 unsigned divide can do
; them. C ABI: dividend at 4(sp) (high) and 8(sp) (low), divisor at 12(sp)
; and 16(sp); quotient in d0 (high) and d1 (low).
; compiler-builtins defines these symbols weak; these strong ones replace
; them. A divisor wider than 32 bits, a zero divisor, or a quotient of 2^32
; or more goes to compiler-builtins' __divmoddi4 or __udivmoddi4, so results
; and division by zero behave exactly as before.
; Signed division divides the magnitudes with divu.l and checks for overflow
; by comparing, never with divs.l and the V flag: the Miggy1200's TG68K core
; leaves V clear for some overflowing divs.l (dividends near -2^63).
; A 68060 does not have the 64/32 divide (68060.library would emulate it on
; a trap). Startup (crt0-llvm.s) sets __amiga_no_divide64 on a 68060, and
; both routines then go to compiler-builtins, as the 68060 profile's 64-bit
; multiply does (CPU_PROFILES.md).

    .section .text.__divdi3,"ax",@progbits
    .globl __divdi3
    .type __divdi3,@function
__divdi3:
    move.b __amiga_no_divide64,%d0
    bne .Lsigned_soft            ; a 68060
    move.l 16(%sp),%d1           ; divisor, low half
    move.l %d1,%d0
    add.l %d0,%d0
    subx.l %d0,%d0               ; 0 or -1: the low half's sign extended
    cmp.l 12(%sp),%d0
    bne .Lsigned_soft            ; divisor wider than 32 bits
    tst.l %d1
    beq .Lsigned_soft            ; division by zero
    movem.l %d2-%d3,-(%sp)       ; the arguments are now 8 further
    move.l %d1,%d2
    bpl .Ldivisor_positive
    neg.l %d2                    ; d2 = |divisor|, 2^31 stays 2^31 unsigned
.Ldivisor_positive:
    move.l 12(%sp),%d0
    move.l 16(%sp),%d1           ; d0:d1 = dividend
    move.l 24(%sp),%d3           ; divisor, low half
    eor.l %d0,%d3                ; bit 31 set: the quotient is negative
    tst.l %d0
    bpl .Ldividend_positive
    neg.l %d1
    negx.l %d0                   ; d0:d1 = |dividend|, -2^63 is 2^63
.Ldividend_positive:
    cmp.l %d2,%d0
    bcc .Lsigned_wide            ; |quotient| would be 2^32 or more
    divu.l %d2,%d0:%d1           ; d1 = |quotient|
    moveq #0,%d0
    tst.l %d3
    bpl .Lsigned_done
    neg.l %d1
    negx.l %d0
.Lsigned_done:
    movem.l (%sp)+,%d2-%d3
    rts
.Lsigned_wide:
    movem.l (%sp)+,%d2-%d3
.Lsigned_soft:
    subq.l #8,%sp                ; remainder, discarded
    move.l %sp,%a0
    move.l %a0,-(%sp)
    move.l 28(%sp),-(%sp)        ; each push moves the arguments 4 further
    move.l 28(%sp),-(%sp)
    move.l 28(%sp),-(%sp)
    move.l 28(%sp),-(%sp)
    jsr __divmoddi4
    lea 28(%sp),%sp
    rts
    .size __divdi3, .-__divdi3

    .section .text.__udivdi3,"ax",@progbits
    .globl __udivdi3
    .type __udivdi3,@function
__udivdi3:
    move.b __amiga_no_divide64,%d0
    bne .Lunsigned_soft          ; a 68060
    tst.l 12(%sp)
    bne .Lunsigned_soft          ; divisor wider than 32 bits
    move.l 16(%sp),%d1
    beq .Lunsigned_soft          ; division by zero
    move.l 4(%sp),%d0
    cmp.l %d1,%d0
    bcc .Lunsigned_soft          ; quotient would be 2^32 or more
    move.l %d2,%a1
    move.l %d1,%d2
    move.l 8(%sp),%d1
    divu.l %d2,%d0:%d1           ; d1 = quotient
    move.l %a1,%d2
    moveq #0,%d0
    rts
.Lunsigned_soft:
    clr.l -(%sp)                 ; no remainder wanted
    move.l 20(%sp),-(%sp)
    move.l 20(%sp),-(%sp)
    move.l 20(%sp),-(%sp)
    move.l 20(%sp),-(%sp)
    jsr __udivmoddi4
    lea 20(%sp),%sp
    rts
    .size __udivdi3, .-__udivdi3
