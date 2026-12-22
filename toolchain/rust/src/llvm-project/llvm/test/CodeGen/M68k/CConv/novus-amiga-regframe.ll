; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68020 < %s | FileCheck %s

; A P96 callback can receive sparse A0/D7 arguments without assembly glue.
define cc 129 i32 @p96_hook(i32 %d0, i32 %d1, i32 %d2, i32 %d3,
                             i32 %d4, i32 %d5, i32 %d6, i32 %d7,
                             i32 %a0, i32 %a1, i32 %a2, i32 %a3,
                             i32 %a4, i32 %a5) {
; CHECK-LABEL: p96_hook:
; CHECK: move.l %a0, %d0
; CHECK-NEXT: add.l %d7, %d0
; CHECK-NEXT: rts
entry:
  %sum = add i32 %a0, %d7
  ret i32 %sum
}

declare cc 129 i32 @other_hook(i32, i32, i32, i32, i32, i32, i32,
                               i32, i32, i32, i32, i32, i32, i32)

define i32 @call_hook(i32 %board, i32 %format) {
; CHECK-LABEL: call_hook:
; CHECK: move.l {{.*}}, %d7
; CHECK: move.l {{.*}}, %a0
; CHECK: jsr other_hook
entry:
  %result = call cc 129 i32 @other_hook(
      i32 0, i32 0, i32 0, i32 0, i32 0, i32 0, i32 0,
      i32 %format, i32 %board, i32 0, i32 0, i32 0, i32 0, i32 0)
  ret i32 %result
}

; An indirect register-frame call uses every ordinary address register.
; Save the target in the call frame and load it into A6 only after arguments
; have been materialized; A6 may still be this function's frame pointer.
define i32 @call_indirect_with_frame(ptr %target, i32 %size, i32 %x) {
; CHECK-LABEL: call_indirect_with_frame:
; CHECK: link.w %a6
; CHECK: move.l (8,%a6), (4,%sp)
; CHECK: move.l %a6, (%sp)
; CHECK: move.l (16,%a6), %d0
; CHECK: move.l (4,%sp), %a6
; CHECK-NEXT: jsr (%a6)
; CHECK: move.l (%sp), %a6
entry:
  %buf = alloca i8, i32 %size, align 4
  store volatile i8 1, ptr %buf
  %result = call cc 129 i32 %target(
    i32 %x, i32 %size, i32 3, i32 4, i32 5, i32 6, i32 7,
    i32 8, i32 9, i32 10, i32 11, i32 12, i32 13, i32 14)
  %first = load volatile i8, ptr %buf
  %first32 = zext i8 %first to i32
  %sum = add i32 %result, %first32
  ret i32 %sum
}
