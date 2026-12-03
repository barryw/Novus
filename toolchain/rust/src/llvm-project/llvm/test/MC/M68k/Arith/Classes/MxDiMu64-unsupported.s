; RUN: not llvm-mc -triple=m68k -mcpu=M68000 -filetype=obj -o %t %s 2>&1 | FileCheck %s
; RUN: not llvm-mc -triple=m68k -mcpu=M68060 -filetype=obj -o %t %s 2>&1 | FileCheck %s

divu.l %d2, %d1:%d0
; CHECK: error: unexpected token parsing operands
divs.l %d3, %d4:%d5
; CHECK: error: unexpected token parsing operands
