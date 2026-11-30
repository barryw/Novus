.section .text.start,"ax"
.globl _start
.extern novus_smoke_main
_start:
    movem.l %d2-%d7/%a2-%a6, -(%sp)
    jsr novus_smoke_main
    movem.l (%sp)+, %d2-%d7/%a2-%a6
    rts
