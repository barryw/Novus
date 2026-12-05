; Everything not explicitly inlined must fall back to the same library calls as
; the soft-float configuration (and never fail to select).
; RUN: llc < %s -mtriple=m68k-unknown-amigaos -mcpu=M68040 -mattr=+inline-fpu -verify-machineinstrs | FileCheck %s --implicit-check-not='{{fp[2-7]}}'

declare float @llvm.minimum.f32(float, float)
declare double @llvm.maximum.f64(double, double)
declare float @llvm.minimumnum.f32(float, float)
declare i32 @llvm.lrint.i32.f32(float)
declare i64 @llvm.llround.i64.f64(double)
declare float @llvm.experimental.constrained.fadd.f32(float, float, metadata, metadata)
declare i1 @llvm.experimental.constrained.fcmps.f32(float, float, metadata, metadata)
declare i16 @llvm.fptosi.sat.i16.f32(float)

; CHECK-LABEL: minimum:
; CHECK: jsr fminimumf
define float @minimum(float %a, float %b) {
  %r = call float @llvm.minimum.f32(float %a, float %b)
  ret float %r
}

; CHECK-LABEL: maximum64:
; CHECK: jsr fmaximum
define double @maximum64(double %a, double %b) {
  %r = call double @llvm.maximum.f64(double %a, double %b)
  ret double %r
}

; CHECK-LABEL: minimumnum:
; CHECK: jsr fminimum_numf
define float @minimumnum(float %a, float %b) {
  %r = call float @llvm.minimumnum.f32(float %a, float %b)
  ret float %r
}

; CHECK-LABEL: frem:
; CHECK: jsr fmodf
define float @frem(float %a, float %b) {
  %r = frem float %a, %b
  ret float %r
}

; CHECK-LABEL: lrint:
; CHECK: jsr lrintf
define i32 @lrint(float %a) {
  %r = call i32 @llvm.lrint.i32.f32(float %a)
  ret i32 %r
}

; CHECK-LABEL: llround:
; CHECK: jsr llround
define i64 @llround(double %a) {
  %r = call i64 @llvm.llround.i64.f64(double %a)
  ret i64 %r
}

; CHECK-LABEL: fptosi8:
; CHECK: jsr __fixsfsi
define i8 @fptosi8(float %a) {
  %r = fptosi float %a to i8
  ret i8 %r
}

; CHECK-LABEL: fptoui16:
; CHECK: jsr __fixunssfsi
define i16 @fptoui16(float %a) {
  %r = fptoui float %a to i16
  ret i16 %r
}

; CHECK-LABEL: sat16:
; CHECK: jsr __fixsfsi
define i16 @sat16(float %a) {
  %r = call i16 @llvm.fptosi.sat.i16.f32(float %a)
  ret i16 %r
}

; CHECK-LABEL: halfext:
; CHECK: jsr __extendhfsf2
define double @halfext(half %a) {
  %r = fpext half %a to double
  ret double %r
}

; CHECK-LABEL: halftrunc:
; CHECK: jsr __truncsfhf2
define half @halftrunc(float %a) {
  %r = fptrunc float %a to half
  ret half %r
}

; CHECK-LABEL: bftrunc:
; CHECK: jsr __truncsfbf2
define bfloat @bftrunc(float %a) {
  %r = fptrunc float %a to bfloat
  ret bfloat %r
}

; CHECK-LABEL: strict_cmp:
; CHECK: fcmp.x
define i1 @strict_cmp(float %a, float %b) strictfp {
  %r = call i1 @llvm.experimental.constrained.fcmps.f32(float %a, float %b, metadata !"olt", metadata !"fpexcept.strict") strictfp
  ret i1 %r
}
