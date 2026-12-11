; RUN: llc < %s -mtriple=m68k -mcpu=M68020 -filetype=obj -o %t.o
; RUN: llvm-objdump -d %t.o | FileCheck %s

; Compiler-selected PC-relative addresses use the (d16,PC) form, whose
; displacement starts at the PC base, so the addend is 0 and the opcode word is
; 41fa.
@arr = internal global [100 x i32] zeroinitializer

; CHECK-LABEL: <addr>:
; CHECK:       41 fa 00 00 lea
define ptr @addr() {
  ret ptr @arr
}

; Inline assembly is parsed by the assembler, and on 68020+ the parser picks the
; full extension word format for a symbolic (bd,PC) operand. The displacement
; is relative to the extension word at offset 2 and the target at offset 0xa, so 8.
; CHECK-LABEL: <inline_lea>:
; CHECK:       41 fb 09 70 00 00 00 08 lea (8,%pc), %a0
; CHECK-NEXT:  4e 71 nop
; CHECK-NEXT:  4e 75 rts
define void @inline_lea() naked {
  call void asm sideeffect "lea (1f,%pc),%a0\0A\09nop\0A1:\09rts", ""()
  unreachable
}
