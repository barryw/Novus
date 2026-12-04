; RUN: llvm-mc -triple=m68k -mcpu=M68040 -assemble -show-encoding %s | FileCheck %s
; RUN: llvm-mc -triple=m68k -mcpu=M68020 -mattr=+isa-68881 -assemble -show-encoding %s | FileCheck %s
; RUN: llvm-mc -triple=m68k -mcpu=M68040 -filetype=obj -o %t %s
; RUN: llvm-objdump -d --mattr=+isa-68881 %t | FileCheck %s --check-prefix=DIS

; CHECK: fmove.d (4,%sp), %fp0
; CHECK-SAME: encoding: [0xf2,0x2f,0x54,0x00,0x00,0x04]
fmove.d 4(%sp), %fp0
; DIS: fmove.d (4,%sp), %fp0

; CHECK: fmove.d (12,%sp), %fp1
; CHECK-SAME: encoding: [0xf2,0x2f,0x54,0x80,0x00,0x0c]
fmove.d 12(%sp), %fp1
; DIS: fmove.d (12,%sp), %fp1

; CHECK: fmove.d %fp0, -(%sp)
; CHECK-SAME: encoding: [0xf2,0x27,0x74,0x00]
fmove.d %fp0, -(%sp)
; DIS: fmove.d %fp0, -(%sp)
