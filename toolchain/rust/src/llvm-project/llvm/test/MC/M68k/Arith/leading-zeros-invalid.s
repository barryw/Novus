; RUN: not llvm-mc -triple=m68k -mcpu=M68020 %s -o /dev/null 2>&1 | FileCheck %s
; CHECK: BFFFO requires {0:32}
bfffo %d0{0:31}, %d1
