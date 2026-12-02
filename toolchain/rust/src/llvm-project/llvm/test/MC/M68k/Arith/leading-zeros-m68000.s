; RUN: not llvm-mc -triple=m68k -mcpu=M68000 %s -o /dev/null 2>&1 | FileCheck %s
; CHECK: instruction requires a CPU feature not currently enabled
bfffo %d0{0:32}, %d1
