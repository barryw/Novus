; RUN: llvm-mc -triple=m68k -mcpu=M68040 -assemble -show-encoding %s | FileCheck %s
; RUN: llvm-mc -triple=m68k -mcpu=M68020 -mattr=+isa-68881 -assemble -show-encoding %s | FileCheck %s

; CHECK: fmove.s (4,%sp), %fp0
; CHECK-SAME: encoding: [0xf2,0x2f,0x44,0x00,0x00,0x04]
fmove.s 4(%sp), %fp0

; CHECK: fmove.s (8,%sp), %fp1
; CHECK-SAME: encoding: [0xf2,0x2f,0x44,0x80,0x00,0x08]
fmove.s 8(%sp), %fp1

; CHECK: fmove.s %fp0, -(%sp)
; CHECK-SAME: encoding: [0xf2,0x27,0x64,0x00]
fmove.s %fp0, -(%sp)
