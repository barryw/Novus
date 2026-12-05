; RUN: llvm-mc -triple=m68k -mcpu=M68040 -filetype=obj %s | llvm-objdump -d --triple=m68k --mcpu=M68040 - | FileCheck %s
; FBcc has no 8-bit form: near targets use the 16-bit displacement (F280|cc),
; far targets are relaxed to the 32-bit form (F2C0|cc).
fbeq .Lnear
.Lnear:
fbogt .Lfar
fbne .Lfar
.space 40000
.Lfar:
nop
; CHECK: f2 81 00 02 fbeq
; CHECK: f2 c2 00 00 9c {{..}} fbogt
; CHECK: f2 ce 00 00 9c {{..}} fbne
