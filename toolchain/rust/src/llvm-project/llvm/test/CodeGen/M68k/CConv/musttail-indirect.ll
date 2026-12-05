; RUN: llc -mtriple=m68k < %s | FileCheck %s

; The callee is loaded from memory and an outgoing argument is stored over an
; incoming one. Folding the load into the tail call made a cycle in the DAG.

@table = external constant [2 x ptr]

define i32 @dispatch(i32 %index, i32 %state) {
; CHECK-LABEL: dispatch:
; CHECK:       jmp (%a{{[01]}})
  %slot = getelementptr inbounds [2 x ptr], ptr @table, i32 0, i32 %index
  %callee = load ptr, ptr %slot
  %next = add i32 %state, 1
  %result = musttail call i32 %callee(i32 %index, i32 %next)
  ret i32 %result
}
