; Software-ABI f32 arithmetic on systems with an installed FPU.
; C ABI: operands at 4(sp), 8(sp); result bits in d0.
; Exec AttnFlags is independent of CPU class: EC/LC CPUs have no FPU.
    .macro f32_binary symbol, operation, software
    .section .text.\symbol,"ax",@progbits
    .globl \symbol
    .type \symbol,@function
\symbol:
    move.l 4,%a0
    move.w 296(%a0),%d0
    and.w #0x70,%d0              ; AFF_68881 | AFF_68882 | AFF_FPU40
    beq .Lsoft\@

    ; Preserve software helper's special-value behavior and NaN payloads.
    move.l 4(%sp),%d0
    and.l #0x7f800000,%d0
    beq .Lsoft\@
    cmpi.l #0x7f800000,%d0
    beq .Lsoft\@
    move.l 8(%sp),%d0
    and.l #0x7f800000,%d0
    beq .Lsoft\@
    cmpi.l #0x7f800000,%d0
    beq .Lsoft\@

    ; Force round-to-nearest, then restore caller's control and status.
    movem.l %d2-%d3,-(%sp)
    fmove.l %fpcr,%d2
    fmove.l %fpsr,%d3
    moveq #0x40,%d0              ; round operations to single precision
    fmove.l %d0,%fpcr
    fmove.s 12(%sp),%fp0
    fmove.s 16(%sp),%fp1
    \operation %fp1,%fp0
    fmove.s %fp0,-(%sp)
    move.l (%sp)+,%d0
    fmove.l %d3,%fpsr
    fmove.l %d2,%fpcr
    movem.l (%sp)+,%d2-%d3

    ; Software handles zero, subnormal, infinity, and NaN results.
    move.l %d0,%d1
    and.l #0x7f800000,%d1
    beq .Lsoft\@
    cmpi.l #0x7f800000,%d1
    beq .Lsoft\@
    rts
.Lsoft\@:
    bra \software             ; Tail branch preserves original stack arguments.
    .size \symbol, .-\symbol
    .endm

    f32_binary __addsf3, fadd.x, __novus_addsf3_soft
    f32_binary __mulsf3, fmul.x, __novus_mulsf3_soft
    f32_binary __divsf3, fdiv.x, __novus_divsf3_soft
