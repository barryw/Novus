.text
.globl _start
_start:
    moveq #0, %d0
    rts
    .long _start - 4
