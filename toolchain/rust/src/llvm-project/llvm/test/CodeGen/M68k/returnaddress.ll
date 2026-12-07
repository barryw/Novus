; RUN: llc -mtriple=m68k < %s | FileCheck %s

declare ptr @llvm.returnaddress(i32)
declare void @other(i32)

define ptr @leaf() {
; CHECK-LABEL: leaf:
; CHECK:       move.l (0,%sp), %a0
; CHECK-NEXT:  rts
  %address = call ptr @llvm.returnaddress(i32 0)
  ret ptr %address
}

; The outgoing argument makes a four-byte frame.
define ptr @with_frame() {
; CHECK-LABEL: with_frame:
; CHECK:       subq.l #4, %sp
; CHECK:       jsr other
; CHECK:       move.l (4,%sp), %a0
  call void @other(i32 5)
  %address = call ptr @llvm.returnaddress(i32 0)
  ret ptr %address
}
