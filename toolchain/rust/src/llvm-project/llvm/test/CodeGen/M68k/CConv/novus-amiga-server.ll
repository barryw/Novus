; RUN: llc -mtriple=m68k-unknown-none-elf -mcpu=M68020 -O2 < %s | FileCheck %s
;
; Exec passes is_Data in A1 and tests CCR.Z after RTS. The test calls a
; helper so an epilogue must finish before the final TST.

declare i32 @work(ptr)

define cc 128 i32 @server(ptr %data) {
entry:
  %result = call i32 @work(ptr %data)
  ret i32 %result
}

; CHECK-LABEL: server:
; CHECK: %a1
; CHECK: jsr
; CHECK: tst.l %d0
; CHECK-NEXT: rts
