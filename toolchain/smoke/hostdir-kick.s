; Started with `Run >NIL: hostdir-kick` before a test. FS-UAE 3.2.35 can leave
; a packet to a host-directory volume unanswered until another packet to one
; completes (OS_DEFECTS.md, "In the emulator"). Once a second this sends
; ACTION_IS_FILESYSTEM to DH0: and waits for it, so no such wait lasts long.
; It allocates nothing after it starts, and ends on Ctrl-C.
; ponytail: if its own packet is the lost one it waits like any caller, until
; another packet completes; two lost in a row with nothing between would stop it.
.text
.globl _start
_start:
    movem.l %d2-%d4/%a6,-(%sp)
    move.l 4,%a6
    lea dosname,%a1
    moveq #36,%d0
    jsr (-552,%a6)
    cmpi.l #0,%d0
    beq done
    move.l %d0,%d4
    move.l %d0,%a6
    lea devname,%a0
    move.l %a0,%d1
    jsr (-174,%a6)
    cmpi.l #0,%d0
    beq close
    move.l %d0,%d2
    move.l 4,%a6
    move.l #0,%a1
    jsr (-294,%a6)
    move.l %d0,%a0
    lea (92,%a0),%a0
    move.l %a0,%d3
    lea packet,%a0
    lea (20,%a0),%a1
    move.l %a1,(10,%a0)
    move.l %a0,(%a1)
    move.l %d4,%a6
loop:
    moveq #50,%d1
    jsr (-198,%a6)
    move.l #0x1000,%d1
    jsr (-792,%a6)
    cmpi.l #0,%d0
    bne close
    lea packet,%a0
    lea (20,%a0),%a0
    move.l #1027,(8,%a0)
    move.l %a0,%d1
    jsr (-246,%a6)
    jsr (-252,%a6)
    bra loop
close:
    move.l %d4,%a1
    move.l 4,%a6
    jsr (-414,%a6)
done:
    moveq #0,%d0
    movem.l (%sp)+,%d2-%d4/%a6
    rts
dosname:
    .asciz "dos.library"
devname:
    .asciz "DH0:"
.bss
.p2align 2
; A StandardPacket: its Message, then its DosPacket.
packet:
    .space 68
