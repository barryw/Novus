; RUN: llvm-mc -triple=m68k -mcpu=M68020 -show-encoding %s | FileCheck %s
; RUN: llvm-mc -triple=m68k -mcpu=M68080 -show-encoding %s | FileCheck %s

; CHECK:      divs  %d1, %d0
; CHECK-SAME: encoding: [0x81,0xc1]
divs	%d1, %d0
; CHECK:      divu  %d1, %d0
; CHECK-SAME: encoding: [0x80,0xc1]
divu	%d1, %d0
; CHECK:      divs  #0, %d0
; CHECK-SAME: encoding: [0x81,0xfc,0x00,0x00]
divs	#0, %d0
; CHECK:      divu  #-1, %d0
; CHECK-SAME: encoding: [0x80,0xfc,0xff,0xff]
divu	#-1, %d0
; CHECK:	divs.l	%d1, %d0
; CHECK-SAME:	encoding: [0x4c,0x41,0x08,0x00]
divs.l	%d1, %d0
; CHECK:	divu.l	%d1, %d0
; CHECK-SAME:	encoding: [0x4c,0x41,0x00,0x00]
divu.l	%d1, %d0
; CHECK:	divs.l	%d0, %d1
; CHECK-SAME:	encoding: [0x4c,0x40,0x18,0x01]
divs.l	%d0, %d1
; CHECK:	divu.l	%d3, %d2
; CHECK-SAME:	encoding: [0x4c,0x43,0x20,0x02]
divu.l	%d3, %d2
; CHECK:      divsl.l  %d1, %d2:%d0
; CHECK-SAME: encoding: [0x4c,0x41,0x08,0x02]
divsl.l %d1, %d2:%d0
; CHECK:      divul.l  %d3, %d4:%d5
; CHECK-SAME: encoding: [0x4c,0x43,0x50,0x04]
divul.l %d3, %d4:%d5
; CHECK:      divu.l  %d2, %d1:%d0
; CHECK-SAME: encoding: [0x4c,0x42,0x04,0x01]
divu.l %d2, %d1:%d0
; CHECK:      divs.l  %d3, %d4:%d5
; CHECK-SAME: encoding: [0x4c,0x43,0x5c,0x04]
divs.l %d3, %d4:%d5
; CHECK:      muls  %d1, %d0
; CHECK-SAME: encoding: [0xc1,0xc1]
muls	%d1, %d0
; CHECK:      mulu  %d1, %d0
; CHECK-SAME: encoding: [0xc0,0xc1]
mulu	%d1, %d0
; CHECK:      muls  #0, %d0
; CHECK-SAME: encoding: [0xc1,0xfc,0x00,0x00]
muls	#0, %d0
; CHECK:      mulu  #-1, %d0
; CHECK-SAME: encoding: [0xc0,0xfc,0xff,0xff]
mulu	#-1, %d0
; CHECK:      muls.l  %d1, %d0
; CHECK-SAME: encoding: [0x4c,0x01,0x08,0x00]
muls.l	%d1, %d0
; CHECK:      mulu.l  %d1, %d0
; CHECK-SAME: encoding: [0x4c,0x01,0x00,0x00]
mulu.l	%d1, %d0
; CHECK:      mulu.l  %d0, %d1:%d2
; CHECK-SAME: encoding: [0x4c,0x00,0x24,0x01]
mulu.l %d0, %d1:%d2
; CHECK:      muls.l  %d3, %d4:%d5
; CHECK-SAME: encoding: [0x4c,0x03,0x5c,0x04]
muls.l %d3, %d4:%d5
