.text
.globl _start
_start:
    move.l #message, %d0
    moveq #0, %d0
    rts

.section .rodata
message:
    .long 0x12345678
