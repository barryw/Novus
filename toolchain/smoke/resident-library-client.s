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
    jsr (-30,%a6)
    move.l %d0,%d2
    move.l 4,%a6
    move.l %d3,%a1
    jsr (-414,%a6)
    cmpi.l #42,%d2
    bne failed
    moveq #0,%d0
    bra done
failed:
    moveq #20,%d0
done:
    movem.l (%sp)+,%d2-%d3/%a6
    rts
name:
    .asciz "tmp:library-stub.library"
