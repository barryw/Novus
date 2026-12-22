; RUN: llc -mtriple=m68k-unknown-none-elf -mcpu=M68020 -O2 < %s | FileCheck %s
;
; Novus m68k-fastcall uses LLVM fastcc. SANA-II copy needs A0/A1/D0;
; filter passes hook/packet/request in A0/A1/A2 respectively.

define i32 @copy_call(ptr %fn, ptr %dest, ptr %source, i32 %length) {
entry:
  %result = call fastcc i32 %fn(ptr %dest, ptr %source, i32 %length)
  ret i32 %result
}

; CHECK-LABEL: copy_call:
; CHECK: move.l {{.*}}, %a0
; CHECK: move.l {{.*}}, %a1
; CHECK: move.l {{.*}}, %d0
; CHECK: jsr

define i32 @filter_call(ptr %fn, ptr %hook, ptr %packet, ptr %request) {
entry:
  %result = call fastcc i32 %fn(ptr %hook, ptr %packet, ptr %request)
  ret i32 %result
}

; CHECK-LABEL: filter_call:
; CHECK: move.l {{.*}}, %a0
; CHECK: move.l {{.*}}, %a1
; CHECK: move.l {{.*}}, %a2
; CHECK: jsr
