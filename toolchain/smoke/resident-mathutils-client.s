.text
.globl _start
_start:
    movem.l %d2-%d3/%a6,-(%sp)
    move.l 4,%a6
    lea name,%a1
    moveq #1,%d0
    jsr (-552,%a6)
    cmpi.l #0,%d0
    beq failed
    move.l %d0,%d3
    move.l %d0,%a6
    moveq #2,%d0
    moveq #3,%d1
    jsr (-30,%a6)
    cmpi.l #5,%d0
    bne close_failed
    moveq #2,%d0
    moveq #3,%d1
    jsr (-36,%a6)
    cmpi.l #6,%d0
    bne close_failed
    moveq #0,%d2
    bra close
close_failed:
    moveq #20,%d2
close:
    move.l 4,%a6
    move.l %d3,%a1
    jsr (-414,%a6)
    move.l %d2,%d0
    bra done
failed:
    moveq #20,%d0
done:
    movem.l (%sp)+,%d2-%d3/%a6
    rts
name:
    .asciz "tmp:library-macro-smoke.library"
