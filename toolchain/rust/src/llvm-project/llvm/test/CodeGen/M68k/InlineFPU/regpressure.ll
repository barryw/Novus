; RUN: llc < %s -mtriple=m68k-unknown-amigaos -mcpu=M68040 -mattr=+inline-fpu -verify-machineinstrs | FileCheck %s --implicit-check-not='{{fp[2-7]}}'
; RUN: llc < %s -O0 -mtriple=m68k-unknown-amigaos -mcpu=M68040 -mattr=+inline-fpu | FileCheck %s --check-prefix=O0 --implicit-check-not='{{fp[2-7]}}'
; Selecting FP values on an FP compare must not need more than FP0/FP1 (RA once ran out of registers in compiler-builtins __divsc3).
define { float, float } @cdiv(float %a, float %b, float %c, float %d) {
  %x = fcmp olt float %c, %d
  %e = select i1 %x, float %a, float %b
  %f = fcmp ogt float %a, %b
  %g = select i1 %f, float %e, float %c
  %h = fmul float %g, %e
  %i = fadd float %h, %d
  %r0 = insertvalue { float, float } undef, float %i, 0
  %r1 = insertvalue { float, float } %r0, float %e, 1
  ret { float, float } %r1
}
define double @seld(double %a, double %b, double %c, double %d) {
  %x = fcmp ult double %a, %b
  %e = select i1 %x, double %c, double %d
  ret double %e
}
; Three FP values live at an FBcc (one live-through): region splitting used to
; make the allocator run out of registers (compiler-builtins __divsc3).
define float @livethrough(float %a, i1 %p) {
  br i1 %p, label %e, label %b
b:
  %x = fcmp oeq float %a, 3.0
  %y = and i1 false, %x
  br i1 %y, label %r, label %e
r:
  ret float 0.0
e:
  %v = phi float [ 1.0, %b ], [ 0.0, %0 ]
  ret float %v
}

; CHECK-LABEL: cdiv:
; CHECK: fcmp.x
; CHECK: fsmul.x
; CHECK-LABEL: seld:
; CHECK: fcmp.x
; O0-LABEL: cdiv:
; O0: fsmul.x
; O0-LABEL: seld:
; O0: rts
; CHECK-LABEL: livethrough:
; CHECK: rts
; O0-LABEL: livethrough:
; O0: rts
