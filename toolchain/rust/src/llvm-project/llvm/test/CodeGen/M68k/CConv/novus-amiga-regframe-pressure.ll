; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68020 < %s | FileCheck %s
; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68060 < %s | FileCheck %s --check-prefix=M60

; P96 BlitRect occupies D0-D7, A0 and A1. Entry lowering must make room for
; a call even when all data registers arrive live in the callback frame.
declare i32 @consume_copy(i32, i32, i32, i32, i32, i32, i32, i32, i32, i32)

define cc 129 i32 @p96_copy_hook(i32 %d0, i32 %d1, i32 %d2, i32 %d3,
                                  i32 %d4, i32 %d5, i32 %d6, i32 %d7,
                                  i32 %a0, i32 %a1, i32 %a2, i32 %a3,
                                  i32 %a4, i32 %a5) {
; CHECK-LABEL: p96_copy_hook:
; CHECK: jsr consume_copy
entry:
  %result = call i32 @consume_copy(i32 %a0, i32 %a1,
      i32 %d0, i32 %d1, i32 %d2, i32 %d3, i32 %d4, i32 %d5,
      i32 %d6, i32 %d7)
  ret i32 %result
}

define cc 129 i32 @p96_copy_null_check(i32 %d0, i32 %d1, i32 %d2, i32 %d3,
                                        i32 %d4, i32 %d5, i32 %d6, i32 %d7,
                                        i32 %a0, i32 %a1, i32 %a2, i32 %a3,
                                        i32 %a4, i32 %a5) {
; CHECK-LABEL: p96_copy_null_check:
; CHECK: tst.l %a0
; CHECK: tst.l %a1
; CHECK: jsr consume_copy
; M60-LABEL: p96_copy_null_check:
; M60: cmpa.l #0, %a0
; M60: cmpa.l #0, %a1
; M60: jsr consume_copy
entry:
  %board_null = icmp eq i32 %a0, 0
  br i1 %board_null, label %done, label %board_ok
board_ok:
  %render_null = icmp eq i32 %a1, 0
  br i1 %render_null, label %done, label %copy
copy:
  %result = call i32 @consume_copy(i32 %a0, i32 %a1,
      i32 %d0, i32 %d1, i32 %d2, i32 %d3, i32 %d4, i32 %d5,
      i32 %d6, i32 %d7)
  br label %done
done:
  %value = phi i32 [ 0, %entry ], [ 0, %board_ok ], [ %result, %copy ]
  ret i32 %value
}
