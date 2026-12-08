.text
.globl _start
_start:
    movem.l %d2-%d6/%a2-%a3/%a6,-(%sp)
    moveq #20,%d2
    moveq #0,%d3
    moveq #0,%d4
    moveq #0,%d6
    move.l 4,%a6
    lea classname,%a1
    moveq #1,%d0
    jsr (-552,%a6)
    move.l %d0,%d3
    beq cleanup
    move.l %d3,%a6
    jsr (-30,%a6)
    move.l %d0,%d5
    beq cleanup
    move.l 4,%a6
    lea intuitionname,%a1
    moveq #37,%d0
    jsr (-552,%a6)
    move.l %d0,%d4
    beq cleanup
    move.l %d4,%a6
    move.l %d5,%a0
    moveq #0,%d0
    move.l %d0,%a1
    lea tags,%a2
    jsr (-636,%a6)
    move.l %d0,%d6
    beq cleanup
    move.l %d5,%a0
    lea method,%a1
    move.l %d6,%a2
    move.l (8,%a0),%a3
    jsr (%a3)
    cmpi.l #42,%d0
    bne cleanup
    moveq #0,%d2
cleanup:
    move.l 4,%a6
    cmpi.l #0,%d6
    beq close_intuition
    move.l %d4,%a6
    move.l %d6,%a0
    jsr (-642,%a6)
close_intuition:
    move.l 4,%a6
    cmpi.l #0,%d4
    beq close_class
    move.l %d4,%a1
    jsr (-414,%a6)
close_class:
    move.l 4,%a6
    cmpi.l #0,%d3
    beq report
    move.l %d3,%a1
    jsr (-414,%a6)
report:
    move.l 4,%a6
    lea dosname,%a1
    moveq #37,%d0
    jsr (-552,%a6)
    beq done
    move.l %d0,%d3
    move.l %d0,%a6
    lea failmsg,%a0
    cmpi.l #0,%d2
    bne print
    lea passmsg,%a0
print:
    move.l %a0,%d1
    jsr (-948,%a6)
    move.l 4,%a6
    move.l %d3,%a1
    jsr (-414,%a6)
done:
    move.l %d2,%d0
    movem.l (%sp)+,%d2-%d6/%a2-%a3/%a6
    rts
classname:
    .asciz "SYS:Libs/boopsi-stub.image"
intuitionname:
    .asciz "intuition.library"
dosname:
    .asciz "dos.library"
passmsg:
    .asciz "PASS LLVM class OpenLibrary, NewObjectA, method, DisposeObject\n"
failmsg:
    .asciz "FAIL LLVM class\n"
.p2align 2
tags:
    .long 0,0
method:
    .long 0x85500101,42             ; boopsi-stub ADD 42 to a new object: 42
