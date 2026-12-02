; RUN: not llvm-mc -triple=m68k -filetype=obj %s -o /dev/null 2>&1 | FileCheck %s

; CHECK: error: invalid operand for instruction
addq.l #0, %d0
; CHECK: error: invalid operand for instruction
subq.l #9, %d0
