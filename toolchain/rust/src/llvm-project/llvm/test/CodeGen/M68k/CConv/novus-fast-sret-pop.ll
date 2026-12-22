; RUN: llc -mtriple=m68k -mcpu=M68020 < %s | FileCheck %s
;
; Rust FastCC assigns the hidden sret pointer to A0 even without an `inreg`
; attribute. Neither callee nor caller may pop an absent stack argument.

%Triple = type { i32, i32, i32 }

define fastcc void @fast_sret(ptr sret(%Triple) %out) nounwind {
; CHECK-LABEL: fast_sret:
; CHECK-NOT: addq.l #4, %sp
; CHECK: rts
  store %Triple { i32 1, i32 2, i32 3 }, ptr %out
  ret void
}

define fastcc void @call_fast_sret(ptr sret(%Triple) %out) nounwind "disable-tail-calls"="true" {
; CHECK-LABEL: call_fast_sret:
; CHECK: jsr fast_sret
; CHECK-NOT: subq.l #4, %sp
; CHECK: rts
  call fastcc void @fast_sret(ptr sret(%Triple) %out)
  ret void
}

; C convention still places the hidden pointer on the stack.
define void @c_sret(ptr sret(%Triple) %out) nounwind {
; CHECK-LABEL: c_sret:
; CHECK: addq.l #4, %sp
; CHECK: rts
  store %Triple { i32 1, i32 2, i32 3 }, ptr %out
  ret void
}

define void @call_c_sret(ptr sret(%Triple) %out) nounwind "disable-tail-calls"="true" {
; CHECK-LABEL: call_c_sret:
; CHECK: jsr c_sret
; CHECK: subq.l #4, %sp
; CHECK: rts
  call void @c_sret(ptr sret(%Triple) %out)
  ret void
}
