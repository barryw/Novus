; RUN: llc < %s -mtriple=m68k-pc-linux | FileCheck %s

define ptr @return_pointer(ptr %value) {
; CHECK-LABEL: return_pointer:
; CHECK: move.l {{.*}}, %d0
; CHECK: rts
  ret ptr %value
}

define ptr @call_pointer(ptr %fn) {
; CHECK-LABEL: call_pointer:
; CHECK: jsr
; CHECK-NOT: move.l %a0, %d0
; CHECK: rts
  %result = call ptr %fn()
  ret ptr %result
}

define fastcc ptr @return_fast_pointer(ptr %value) {
; CHECK-LABEL: return_fast_pointer:
; CHECK-NOT: move.l %a0, %d0
; CHECK: rts
  ret ptr %value
}
