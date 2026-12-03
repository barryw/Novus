; RUN: not llvm-mc -triple=m68k -mcpu=M68020 -filetype=obj %s -o %t.o 2>&1 | FileCheck %s

; CHECK: BFEXTU offset must be 0..31
bfextu %d0{32:1}, %d1

; CHECK: BFEXTU width must be 1..32
bfextu %d0{0:0}, %d1

; CHECK: BFEXTU width must be 1..32
bfextu %d0{0:33}, %d1

; CHECK: BFEXTU requires {offset:width}
bfextu %d0{0,8}, %d1
