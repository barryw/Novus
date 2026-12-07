; RUN: llvm-mc -triple=m68k -mcpu=M68020 -show-encoding %s | FileCheck %s

; TST, CLR, EXG, and the 68020 scaled index (d8,An,Xn*SCALE).

; CHECK:      tst.l  %d0
; CHECK-SAME: encoding: [0x4a,0x80]
tst.l	%d0
; CHECK:      tst.b  (%a0)
; CHECK-SAME: encoding: [0x4a,0x10]
tst.b	(%a0)
; CHECK:      tst.w  (8,%a1)
; CHECK-SAME: encoding: [0x4a,0x69,0x00,0x08]
tst.w	(8,%a1)
; CHECK:      clr.l  (4,%a0)
; CHECK-SAME: encoding: [0x42,0xa8,0x00,0x04]
clr.l	(4,%a0)
; CHECK:      clr.b  (%a1)
; CHECK-SAME: encoding: [0x42,0x11]
clr.b	(%a1)
; CHECK:      clr.w  (2,%a0,%d1*2)
; CHECK-SAME: encoding: [0x42,0x70,0x1a,0x02]
clr.w	(2,%a0,%d1*2)
; CHECK:      exg  %d1, %d2
; CHECK-SAME: encoding: [0xc3,0x42]
exg	%d1, %d2
; CHECK:      exg  %a1, %a2
; CHECK-SAME: encoding: [0xc3,0x4a]
exg	%a1, %a2
; CHECK:      exg  %d3, %a4
; CHECK-SAME: encoding: [0xc7,0x8c]
exg	%d3, %a4
; CHECK:      move.l  (8,%a0,%d1*4), %d0
; CHECK-SAME: encoding: [0x20,0x30,0x1c,0x08]
move.l	(8,%a0,%d1*4), %d0
; CHECK:      move.w  %d3, (0,%a1,%a2*8)
; CHECK-SAME: encoding: [0x33,0x83,0xae,0x00]
move.w	%d3, (0,%a1,%a2*8)
; CHECK:      lea  (2,%a1,%d2*2), %a3
; CHECK-SAME: encoding: [0x47,0xf1,0x2a,0x02]
lea	(2,%a1,%d2*2), %a3
; CHECK:      add.l  (0,%a0,%d1*4), %d0
; CHECK-SAME: encoding: [0xd0,0xb0,0x1c,0x00]
add.l	(0,%a0,%d1*4), %d0
