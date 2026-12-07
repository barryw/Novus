    .text
    .weak memcpy
    .type memcpy,@function
memcpy:
    move.l 4(%sp),%a0
    move.l 8(%sp),%a1
    move.l 12(%sp),%d0
    .if {move16}
    cmpi.l #64,%d0
    bcs 10f
    move.l %a0,%d1
    move.l %a1,%d0
    eor.l %d0,%d1
    move.l 12(%sp),%d0
    and.l #15,%d1
    bne 10f
    move.l %a0,%d1
    and.l #15,%d1
    beq 13f
    neg.l %d1
    add.l #16,%d1
    sub.l %d1,%d0
12:
    move.b (%a1)+,(%a0)+
    subq.l #1,%d1
    bne 12b
13:
    move.l %d0,%d1
    lsr.l #4,%d1
    beq 15f
14:
    move16 (%a1)+,(%a0)+
    subq.l #1,%d1
    bne 14b
15:
    and.l #15,%d0
10:
    .endif
    move.l %d0,%d1
    lsr.l #4,%d1
    beq 21f
20:
    move.l (%a1)+,(%a0)+
    move.l (%a1)+,(%a0)+
    move.l (%a1)+,(%a0)+
    move.l (%a1)+,(%a0)+
    subq.l #1,%d1
    bne 20b
21:
    move.l %d0,%d1
    lsr.l #2,%d1
    and.l #3,%d1
    beq 2f
1:
    move.l (%a1)+,(%a0)+
    subq.l #1,%d1
    bne 1b
2:
    and.l #3,%d0
    beq 4f
3:
    move.b (%a1)+,(%a0)+
    subq.l #1,%d0
    bne 3b
4:
    move.l 4(%sp),%a0
    rts
    .size memcpy, .-memcpy

    .weak memmove
    .type memmove,@function
memmove:
    move.l 4(%sp),%a0
    move.l 8(%sp),%a1
    move.l %a0,%d0
    move.l %a1,%d1
    cmp.l %d1,%d0
    bls memcpy
    move.l 12(%sp),%d0
    adda.l %d0,%a0
    adda.l %d0,%a1
    move.l %d0,%d1
    lsr.l #4,%d1
    beq 23f
22:
    move.l -(%a1),-(%a0)
    move.l -(%a1),-(%a0)
    move.l -(%a1),-(%a0)
    move.l -(%a1),-(%a0)
    subq.l #1,%d1
    bne 22b
23:
    move.l %d0,%d1
    lsr.l #2,%d1
    and.l #3,%d1
    beq 6f
5:
    move.l -(%a1),-(%a0)
    subq.l #1,%d1
    bne 5b
6:
    and.l #3,%d0
    beq 8f
7:
    move.b -(%a1),-(%a0)
    subq.l #1,%d0
    bne 7b
8:
    move.l 4(%sp),%a0
    rts
    .size memmove, .-memmove

    .weak memset
    .type memset,@function
memset:
    move.l 4(%sp),%a0
    move.l 8(%sp),%d0
    and.l #255,%d0
    move.l #0x01010101,%d1
    mulu.l %d1,%d0
    move.l 12(%sp),%d1
    move.l %d1,%a1
    lsr.l #4,%d1
    beq 25f
24:
    move.l %d0,(%a0)+
    move.l %d0,(%a0)+
    move.l %d0,(%a0)+
    move.l %d0,(%a0)+
    subq.l #1,%d1
    bne 24b
25:
    move.l %a1,%d1
    lsr.l #2,%d1
    and.l #3,%d1
    beq 10f
9:
    move.l %d0,(%a0)+
    subq.l #1,%d1
    bne 9b
10:
    move.l %a1,%d1
    and.l #3,%d1
    beq 12f
11:
    move.b %d0,(%a0)+
    subq.l #1,%d1
    bne 11b
12:
    move.l 4(%sp),%a0
    rts
    .size memset, .-memset

    # Longword compares: on a big-endian CPU the first differing longword
    # orders the buffers the way the first differing byte does.
    .weak memcmp
    .type memcmp,@function
    .weak bcmp
    .type bcmp,@function
memcmp:
bcmp:
    move.l 4(%sp),%a0
    move.l 8(%sp),%a1
    move.l 12(%sp),%d0
    move.l %d0,%d1
    lsr.l #2,%d1
    beq 31f
30:
    # cmpm.l (%a1)+,(%a0)+: the assembler has no cmpm.
    .short 0xb189
    bne 34f
    subq.l #1,%d1
    bne 30b
31:
    and.l #3,%d0
    beq 33f
32:
    # cmpm.b (%a1)+,(%a0)+
    .short 0xb109
    bne 34f
    subq.l #1,%d0
    bne 32b
33:
    # %d0 is zero here.
    rts
34:
    bcs 35f
    moveq #1,%d0
    rts
35:
    moveq #-1,%d0
    rts
    .size memcmp, .-memcmp
