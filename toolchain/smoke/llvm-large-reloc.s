.section .text.start,"ax"
.globl _start
_start:
    moveq #0,%d0
    rts
target:
    .long 0
.rept 65536
    .long target
.endr
