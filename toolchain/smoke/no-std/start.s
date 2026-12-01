.section .text.start,"ax"
.globl _start
.extern novus_smoke_main
.extern novus_rotate_left
.extern novus_rotate_right
.extern check_f128
.extern novus_check_c_f128
_start:
    movem.l %d2-%d7/%a2-%a6, -(%sp)
    move.l #0x12345678, -(%sp)
    jsr novus_smoke_main
    adda.l #4, %sp
    cmpi.l #0x78563412, %d0
    bne failure
    move.l #0x12345678, -(%sp)
    jsr novus_rotate_left
    adda.l #4, %sp
    cmpi.l #0x56781234, %d0
    bne failure
    jsr check_f128
    cmpi.l #0, %d0
    bne failure
    jsr novus_check_c_f128
    cmpi.l #0, %d0
    bne failure
    move.l #0x12345678, -(%sp)
    jsr novus_rotate_right
    adda.l #4, %sp
    cmpi.l #0x56781234, %d0
    bne failure
    moveq #0, %d0
    bra finished
failure:
    moveq #1, %d0
finished:
    movem.l (%sp)+, %d2-%d7/%a2-%a6
    rts
