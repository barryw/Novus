    ; 68060 traps on the 64-bit form of MULU.L. Low-32 and 16x16 forms are safe.
    ; C ABI: a_hi, a_lo, b_hi, b_lo on stack; return product in d0:d1.
    .text
    .globl __muldi3
    .type __muldi3,@function
__muldi3:
    movem.l %d2-%d5,-(%sp)
    move.l 20(%sp),%d0
    move.l 32(%sp),%d3
    mulu.l %d3,%d0
    move.l 28(%sp),%d4
    move.l 24(%sp),%d2
    mulu.l %d2,%d4
    add.l %d4,%d0

    move.l %d2,%d1
    mulu %d3,%d1
    move.l %d2,%d4
    swap %d4
    mulu %d3,%d4
    move.l %d3,%d5
    swap %d5
    mulu %d2,%d5
    swap %d2
    swap %d3
    mulu %d3,%d2
    add.l %d2,%d0

    moveq #0,%d3
    add.l %d5,%d4
    addx.l %d3,%d3
    swap %d3
    move.l %d4,%d5
    swap %d5
    and.l #65535,%d5
    add.l %d5,%d3
    swap %d4
    move.w #0,%d4
    add.l %d4,%d1
    moveq #0,%d4
    addx.l %d4,%d0
    add.l %d3,%d0
    movem.l (%sp)+,%d2-%d5
    rts
    .size __muldi3, .-__muldi3
