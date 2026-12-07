; RUN: llc < %s -mtriple=m68k-unknown-amigaos -mcpu=M68020 -verify-machineinstrs | FileCheck %s

; The value loaded for the store is also the return value. The return reads
; d0, so the load must stay a load into d0 rather than fold into the store.
define i32 @returned_and_stored(i32 %value) nounwind {
; CHECK-LABEL: returned_and_stored:
; CHECK:       move.l (8,%sp), %d0
; CHECK-NEXT:  move.l %d0, (0,%sp)
; CHECK:       rts
  %first = alloca [4 x i8], align 2
  %second = alloca [4 x i8], align 1
  store i32 %value, ptr %first, align 2
  call void @llvm.memcpy.p0.p0.i32(ptr align 1 %second, ptr align 2 %first, i32 4, i1 false)
  %result = load i32, ptr %second, align 1
  ret i32 %result
}

; Nothing reads the register after the store, so one MOVE does both.
define void @stored_only(ptr %from, ptr %to) nounwind {
; CHECK-LABEL: stored_only:
; CHECK:       move.l (%a{{[0-9]}}), (%a{{[0-9]}})
; CHECK-NEXT:  rts
  %value = load i32, ptr %from, align 2
  store i32 %value, ptr %to, align 2
  ret void
}

declare void @llvm.memcpy.p0.p0.i32(ptr, ptr, i32, i1)
