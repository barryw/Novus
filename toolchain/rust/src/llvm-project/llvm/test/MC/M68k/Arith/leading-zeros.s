; RUN: llvm-mc -triple=m68k -mcpu=M68020 -show-encoding %s | FileCheck %s
; RUN: llvm-mc -triple=m68k -mcpu=M68020 -filetype=obj %s -o - | llvm-objdump -d --mcpu=M68020 - | FileCheck %s --check-prefix=DIS

; CHECK: bfffo %d1{0:32}, %d0
; CHECK-SAME: encoding: [0xed,0xc1,0x00,0x00]
; DIS: bfffo %d1{0:32}, %d0
bfffo %d1{0:32}, %d0

; CHECK: bfffo %d7{0:32}, %d6
; CHECK-SAME: encoding: [0xed,0xc7,0x60,0x00]
; DIS: bfffo %d7{0:32}, %d6
bfffo %d7{0:32}, %d6
