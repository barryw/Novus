.section .text.start,"ax"
.globl _start
_start:
    lea counter(%pc), %a0
    move.l (%a0), %d0
    rts

.bss
.balign 4
counter:
    .space 4096
