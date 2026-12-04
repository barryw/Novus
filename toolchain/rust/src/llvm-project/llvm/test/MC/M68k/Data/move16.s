; RUN: llvm-mc -triple=m68k -mcpu=M68040 -show-encoding %s | FileCheck %s
; RUN: llvm-mc -triple=m68k -mcpu=M68040 -filetype=obj %s -o %t.o
; RUN: llvm-objdump --mcpu=M68040 -d %t.o | FileCheck %s --check-prefix=DIS
; RUN: llvm-mc -triple=m68k -mcpu=M68060 -filetype=obj %s -o %t.060.o
; RUN: llvm-mc -triple=m68k -mcpu=M68080 -filetype=obj %s -o %t.080.o
; RUN: not llvm-mc -triple=m68k -mcpu=M68020 -filetype=obj %s -o %t.020.o 2>&1 | FileCheck %s --check-prefix=CPU
; CPU: unexpected token parsing operands

; CHECK: move16 (%a0)+, (%a1)+
; CHECK-SAME: encoding: [0xf6,0x20,0x90,0x00]
; DIS: move16 (%a0)+, (%a1)+
move16 (%a0)+,(%a1)+
