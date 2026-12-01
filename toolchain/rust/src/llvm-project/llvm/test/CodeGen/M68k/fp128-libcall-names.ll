; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68020 < %s | FileCheck %s

declare fp128 @llvm.sqrt.f128(fp128)
declare fp128 @llvm.sin.f128(fp128)
declare fp128 @llvm.ceil.f128(fp128)
declare fp128 @llvm.roundeven.f128(fp128)
declare fp128 @llvm.rint.f128(fp128)
declare fp128 @llvm.fma.f128(fp128, fp128, fp128)

define fp128 @sqrt_quad(fp128 %x) {
; CHECK-LABEL: sqrt_quad:
; CHECK: jsr sqrtf128
  %result = call fp128 @llvm.sqrt.f128(fp128 %x)
  ret fp128 %result
}

define fp128 @sin_quad(fp128 %x) {
; CHECK-LABEL: sin_quad:
; CHECK: jsr sinf128
  %result = call fp128 @llvm.sin.f128(fp128 %x)
  ret fp128 %result
}

define fp128 @ceil_quad(fp128 %x) {
; CHECK-LABEL: ceil_quad:
; CHECK: jsr ceilf128
  %result = call fp128 @llvm.ceil.f128(fp128 %x)
  ret fp128 %result
}

define fp128 @roundeven_quad(fp128 %x) {
; CHECK-LABEL: roundeven_quad:
; CHECK: jsr roundevenf128
  %result = call fp128 @llvm.roundeven.f128(fp128 %x)
  ret fp128 %result
}

define fp128 @rint_quad(fp128 %x) {
; CHECK-LABEL: rint_quad:
; CHECK: jsr rintf128
  %result = call fp128 @llvm.rint.f128(fp128 %x)
  ret fp128 %result
}

define fp128 @fma_quad(fp128 %x, fp128 %y, fp128 %z) {
; CHECK-LABEL: fma_quad:
; CHECK: jsr fmaf128
  %result = call fp128 @llvm.fma.f128(fp128 %x, fp128 %y, fp128 %z)
  ret fp128 %result
}
