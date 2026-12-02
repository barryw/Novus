; RUN: llvm-mc -triple=m68k -show-encoding %s | FileCheck %s
; RUN: llvm-mc -triple=m68k -filetype=obj %s -o - | llvm-objdump -d - | FileCheck %s --check-prefix=DIS

; CHECK: addq.b #1, %d0
; CHECK-SAME: encoding: [0x52,0x00]
; DIS: addq.b #1, %d0
addq.b #1, %d0
; CHECK: addq.w #8, %d7
; CHECK-SAME: encoding: [0x50,0x47]
; DIS: addq.w #8, %d7
addq.w #8, %d7
; CHECK: addq.l #4, %d2
; CHECK-SAME: encoding: [0x58,0x82]
; DIS: addq.l #4, %d2
addq.l #4, %d2
; CHECK: subq.l #8, %d1
; CHECK-SAME: encoding: [0x51,0x81]
; DIS: subq.l #8, %d1
subq.l #8, %d1
; CHECK: addq.l #8, %sp
; CHECK-SAME: encoding: [0x50,0x8f]
; DIS: addq.l #8, %sp
addq.l #8, %a7
; CHECK: subq.l #4, %sp
; CHECK-SAME: encoding: [0x59,0x8f]
; DIS: subq.l #4, %sp
subq.l #4, %a7
