; RUN: llc < %s -mtriple=m68k -mcpu=M68020 -mattr=+stack-check -verify-machineinstrs | FileCheck %s
; RUN: llc < %s -mtriple=m68k -mcpu=M68020 -verify-machineinstrs | FileCheck %s --check-prefix=OFF
; OFF-NOT: __amiga_stack_probe

; A function with the probe-stack attribute passes the stack it needs to
; __amiga_stack_probe before it allocates anything. A function that calls
; nothing and needs under 512 bytes does not.

declare void @use(ptr)

define void @calls() "probe-stack"="x" nounwind {
; CHECK-LABEL: calls:
; CHECK:         move.l #2004, -(%sp)
; CHECK-NEXT:    jsr __amiga_stack_probe
; CHECK-NEXT:    lea (-2004,%sp), %sp
  %a = alloca [2000 x i8], align 4
  call void @use(ptr %a)
  ret void
}

define void @calls_without_frame() "probe-stack"="x" nounwind {
; CHECK-LABEL: calls_without_frame:
; CHECK:         move.l #{{[0-9]+}}, -(%sp)
; CHECK-NEXT:    jsr __amiga_stack_probe
  call void @use(ptr null)
  call void @use(ptr null)
  ret void
}

define i8 @small_leaf(i32 %i) "probe-stack"="x" nounwind {
; CHECK-LABEL: small_leaf:
; CHECK-NOT:     __amiga_stack_probe
; CHECK:         rts
  %a = alloca [100 x i8], align 4
  store volatile i8 1, ptr %a
  %p = getelementptr i8, ptr %a, i32 %i
  %v = load volatile i8, ptr %p
  ret i8 %v
}

define i8 @large_leaf(i32 %i) "probe-stack"="x" nounwind {
; CHECK-LABEL: large_leaf:
; CHECK:         move.l #600, -(%sp)
; CHECK-NEXT:    jsr __amiga_stack_probe
  %a = alloca [600 x i8], align 4
  store volatile i8 1, ptr %a
  %p = getelementptr i8, ptr %a, i32 %i
  %v = load volatile i8, ptr %p
  ret i8 %v
}

define void @unprobed() nounwind {
; CHECK-LABEL: unprobed:
; CHECK-NOT:     __amiga_stack_probe
; CHECK:         rts
  %a = alloca [2000 x i8], align 4
  call void @use(ptr %a)
  ret void
}

define void @with_frame_pointer() "probe-stack"="x" "frame-pointer"="all" nounwind {
; CHECK-LABEL: with_frame_pointer:
; CHECK:         move.l #2008, -(%sp)
; CHECK-NEXT:    jsr __amiga_stack_probe
; CHECK-NEXT:    link.w %a6, #-2004
  %a = alloca [2000 x i8], align 4
  call void @use(ptr %a)
  ret void
}
