; RUN: llvm-mc -triple=m68k -show-encoding %s | FileCheck %s
; RUN: llvm-mc -triple=m68k -filetype=obj %s | llvm-objdump -d - | FileCheck --check-prefix=DIS %s

loop:
  dbra %d1, loop
; CHECK: dbra %d1, loop
; CHECK-SAME: encoding: [0x51,0xc9,A,A]
; DIS: dbra %d1, $fffe
2:
  dbra %d0, 2b
; CHECK: dbra %d0, .Ltmp0
; CHECK-SAME: encoding: [0x51,0xc8,A,A]
; DIS: dbra %d0, $fffe
