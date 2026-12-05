; Without +inline-fpu, or below 68040, f32/f64 are pure soft-float library calls.
; RUN: llc < %s -mtriple=m68k-unknown-amigaos -mcpu=M68040 -verify-machineinstrs | FileCheck %s --implicit-check-not='{{fp[0-7]}}'
; RUN: llc < %s -mtriple=m68k-unknown-amigaos -mcpu=M68020 -mattr=+inline-fpu -verify-machineinstrs | FileCheck %s --implicit-check-not='{{fp[0-7]}}'
; RUN: llc < %s -mtriple=m68k-unknown-amigaos -mcpu=M68030 -mattr=+inline-fpu -verify-machineinstrs | FileCheck %s --implicit-check-not='{{fp[0-7]}}'
; RUN: llc < %s -mtriple=m68k-unknown-amigaos -mcpu=M68040 -mattr=+inline-fpu,-inline-fpu -verify-machineinstrs | FileCheck %s --implicit-check-not='{{fp[0-7]}}'

; CHECK-LABEL: fadd32:
; CHECK: jsr __addsf3
define float @fadd32(float %a, float %b) {
  %r = fadd float %a, %b
  ret float %r
}

; CHECK-LABEL: fmul64:
; CHECK: jsr __muldf3
define double @fmul64(double %a, double %b) {
  %r = fmul double %a, %b
  ret double %r
}

; CHECK-LABEL: fdiv64:
; CHECK: jsr __divdf3
define double @fdiv64(double %a, double %b) {
  %r = fdiv double %a, %b
  ret double %r
}

; CHECK-LABEL: ext:
; CHECK: jsr __extendsfdf2
define double @ext(float %a) {
  %r = fpext float %a to double
  ret double %r
}

; CHECK-LABEL: trunc:
; CHECK: jsr __truncdfsf2
define float @trunc(double %a) {
  %r = fptrunc double %a to float
  ret float %r
}

; CHECK-LABEL: si32:
; CHECK: jsr __floatsisf
define float @si32(i32 %a) {
  %r = sitofp i32 %a to float
  ret float %r
}

; CHECK-LABEL: cmp_f32:
; CHECK: jsr __
define i32 @cmp_f32(float %a, float %b) {
  %c = fcmp olt float %a, %b
  %r = select i1 %c, i32 5, i32 7
  ret i32 %r
}
