; RUN: llc < %s -mtriple=m68k -mcpu=M68020 -verify-machineinstrs | FileCheck %s

; A fastcc argument arrives in D0. Stack realignment must not overwrite it.
define fastcc i32 @preserve_d0(i32 %value) {
; CHECK-LABEL: preserve_d0:
; CHECK:       link.w %a6,
; CHECK:       move.l %d0, -(%sp)
; CHECK:       move.l %sp, %d0
; CHECK:       and.l #-16, %d0
; CHECK:       move.l %d0, %sp
; CHECK:       move.l ({{[-0-9]+}},%a6), %d0
; CHECK:       addq.l #7,
  %buffer = alloca [16 x i8], align 16
  call void @escape(ptr %buffer)
  %result = add i32 %value, 7
  ret i32 %result
}

declare void @escape(ptr)
