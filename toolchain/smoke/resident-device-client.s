.text
.globl _start
_start:
    movem.l %d2-%d3/%a2/%a6,-(%sp)
    move.l 4,%a6
    lea name,%a0
    moveq #0,%d0
    lea request,%a1
    moveq #0,%d1
    jsr (-444,%a6)
    cmpi.b #0,%d0
    bne failed
    lea request,%a1
    move.w #1,(28,%a1)
    move.b #1,(30,%a1)
    move.l (20,%a1),%a6
    jsr (-30,%a6)
    lea request,%a1
    cmpi.b #0,(31,%a1)
    bne close_failed
    move.w #2,(28,%a1)
    move.l (20,%a1),%a6
    jsr (-30,%a6)
    lea request,%a1
    cmpi.b #-3,(31,%a1)
    bne close_failed
    move.l 4,%a6
    jsr (-450,%a6)
    moveq #0,%d2
    lea passmsg,%a2
    bra report
close_failed:
    move.l 4,%a6
    jsr (-450,%a6)
failed:
    moveq #20,%d2
    lea failmsg,%a2
report:
    move.l 4,%a6
    lea dosname,%a1
    moveq #37,%d0
    jsr (-552,%a6)
    cmpi.l #0,%d0
    beq done
    move.l %d0,%d3
    move.l %d0,%a6
    move.l %a2,%d1
    jsr (-948,%a6)
    move.l 4,%a6
    move.l %d3,%a1
    jsr (-414,%a6)
done:
    move.l %d2,%d0
    movem.l (%sp)+,%d2-%d3/%a2/%a6
    rts
name:
    .asciz "SYS:Devs/device-stub.device"
dosname:
    .asciz "dos.library"
passmsg:
    .asciz "PASS LLVM device OpenDevice, BeginIO, CloseDevice\n"
failmsg:
    .asciz "FAIL LLVM device\n"
.bss
.p2align 2
request:
    .space 256
