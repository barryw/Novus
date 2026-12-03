; RUN: llvm-mc -triple=m68k -mcpu=M68020 -show-encoding %s | FileCheck %s
; RUN: llvm-mc -triple=m68k -mcpu=M68020 -filetype=obj %s -o %t.o
; RUN: llvm-objdump --mcpu=M68020 -d %t.o | FileCheck %s --check-prefix=DIS
; RUN: not llvm-mc -triple=m68k -mcpu=M68000 -filetype=obj %s -o %t.no.o 2>&1 | FileCheck %s --check-prefix=CPU
; CPU: instruction requires a CPU feature not currently enabled

; CHECK: bfextu %d0{10:12}, %d1
; CHECK-SAME: encoding: [0xe9,0xc0,0x12,0x8c]
; DIS: bfextu %d0{10:12}, %d1
bfextu %d0{10:12}, %d1

; CHECK: bfextu %d2{0:32}, %d3
; CHECK-SAME: encoding: [0xe9,0xc2,0x30,0x00]
; DIS: bfextu %d2{0:32}, %d3
bfextu %d2{0:32}, %d3
