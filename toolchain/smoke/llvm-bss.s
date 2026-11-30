.section .text.start,"ax"
.globl _start
_start:
    move.l #counter, %a0
    move.l (%a0), %d0
    rts

.bss
.balign 4
counter:
    .space 4096
