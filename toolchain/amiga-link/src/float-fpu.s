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

; Software-ABI f64 arithmetic: operands at 4(sp), 12(sp); result in d0:d1.
    .macro f64_binary symbol, operation, software
    .section .text.\symbol,"ax",@progbits
    .globl \symbol
    .type \symbol,@function
\symbol:
    move.l 4,%a0
    move.w 296(%a0),%d0
    and.w #0x70,%d0
    beq .Lsoft\@

    move.l 4(%sp),%d0
    and.l #0x7ff00000,%d0
    beq .Lsoft\@
    cmpi.l #0x7ff00000,%d0
    beq .Lsoft\@
    move.l 12(%sp),%d0
    and.l #0x7ff00000,%d0
    beq .Lsoft\@
    cmpi.l #0x7ff00000,%d0
    beq .Lsoft\@

    movem.l %d2-%d3,-(%sp)
    fmove.l %fpcr,%d2
    fmove.l %fpsr,%d3
    move.l #0x80,%d0             ; nearest, double-precision rounding
    fmove.l %d0,%fpcr
    fmove.d 12(%sp),%fp0
    fmove.d 20(%sp),%fp1
    \operation %fp1,%fp0
    fmove.d %fp0,-(%sp)
    move.l (%sp)+,%d0
    move.l (%sp)+,%d1
    fmove.l %d3,%fpsr
    fmove.l %d2,%fpcr

    move.l %d0,%d3
    and.l #0x7ff00000,%d3
    beq .Lrestore_soft\@
    cmpi.l #0x7ff00000,%d3
    beq .Lrestore_soft\@
    movem.l (%sp)+,%d2-%d3
    rts
.Lrestore_soft\@:
    movem.l (%sp)+,%d2-%d3
.Lsoft\@:
    bra \software
    .size \symbol, .-\symbol
    .endm

    f64_binary __adddf3, fadd.x, __novus_adddf3_soft
    f64_binary __muldf3, fmul.x, __novus_muldf3_soft
    f64_binary __divdf3, fdiv.x, __novus_divdf3_soft

; Keep libm's behavior for negative, zero, subnormal, infinity, and NaN inputs.
    .section .text.sqrtf,"ax",@progbits
    .globl sqrtf
    .type sqrtf,@function
sqrtf:
    move.l 4,%a0
    move.w 296(%a0),%d0
    and.w #0x70,%d0
    beq .Lsqrtf_soft
    move.l 4(%sp),%d0
    bmi .Lsqrtf_soft
    and.l #0x7f800000,%d0
    beq .Lsqrtf_soft
    cmpi.l #0x7f800000,%d0
    beq .Lsqrtf_soft

    movem.l %d2-%d3,-(%sp)
    fmove.l %fpcr,%d2
    fmove.l %fpsr,%d3
    moveq #0x40,%d0
    fmove.l %d0,%fpcr
    fmove.s 12(%sp),%fp0
    fsqrt.x %fp0,%fp0
    fmove.s %fp0,-(%sp)
    move.l (%sp)+,%d0
    fmove.l %d3,%fpsr
    fmove.l %d2,%fpcr
    movem.l (%sp)+,%d2-%d3
    rts
.Lsqrtf_soft:
    bra __novus_sqrtf_soft
    .size sqrtf, .-sqrtf

    .section .text.sqrt,"ax",@progbits
    .globl sqrt
    .type sqrt,@function
sqrt:
    move.l 4,%a0
    move.w 296(%a0),%d0
    and.w #0x70,%d0
    beq .Lsqrt_soft
    move.l 4(%sp),%d0
    bmi .Lsqrt_soft
    and.l #0x7ff00000,%d0
    beq .Lsqrt_soft
    cmpi.l #0x7ff00000,%d0
    beq .Lsqrt_soft

    movem.l %d2-%d3,-(%sp)
    fmove.l %fpcr,%d2
    fmove.l %fpsr,%d3
    move.l #0x80,%d0
    fmove.l %d0,%fpcr
    fmove.d 12(%sp),%fp0
    fsqrt.x %fp0,%fp0
    fmove.d %fp0,-(%sp)
    move.l (%sp)+,%d0
    move.l (%sp)+,%d1
    fmove.l %d3,%fpsr
    fmove.l %d2,%fpcr
    movem.l (%sp)+,%d2-%d3
    rts
.Lsqrt_soft:
    bra __novus_sqrt_soft
    .size sqrt, .-sqrt
