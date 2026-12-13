; RUN: llc -mtriple=m68k-linux -O2 < %s | FileCheck %s

; A volatile word MMIO load must not become a longword load when only one bit
; feeds a condition. The next register may have side effects or different bits.
define i32 @status_bit() {
; CHECK-LABEL: status_bit:
; CHECK: move.l #12059188, %a0
; CHECK: move.w (%a0),
; CHECK-NOT: move.l $b80234,
  %value = load volatile i16, ptr inttoptr (i32 12059188 to ptr), align 4
  %masked = and i16 %value, 1
  %test = icmp eq i16 %masked, 0
  %result = select i1 %test, i32 0, i32 5
  ret i32 %result
}

define void @status_store(i16 %value) {
; CHECK-LABEL: status_store:
; CHECK: move.w
  store volatile i16 %value, ptr inttoptr (i32 12059188 to ptr), align 2
  ret void
}
