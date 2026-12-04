; RUN: llvm-mc -triple=m68k -assemble -show-encoding -mcpu=M68020 -mattr=+isa-68881 %s | FileCheck %s
; RUN: not llvm-mc -triple=m68k -assemble -mcpu=M68020 %s 2>&1 | FileCheck %s --check-prefix=NOFPU

; CHECK: fsqrt.x %fp0, %fp0
; CHECK-SAME: encoding: [0xf2,0x00,0x00,0x04]
; NOFPU: error: unexpected token parsing operands
fsqrt.x %fp0, %fp0
