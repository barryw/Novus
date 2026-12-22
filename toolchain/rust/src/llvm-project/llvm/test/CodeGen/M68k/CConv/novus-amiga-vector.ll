; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68020 -verify-machineinstrs < %s | FileCheck %s

; A6 is caller frame pointer here. Library base must occupy A6 only for the
; vector call, and D0 return must survive its restoration.
; CHECK-LABEL: call_vector:
; CHECK: link.w %a6
; CHECK: move.l (12,%a6), %d0
; CHECK: move.l %a6, (%sp)
; CHECK: move.l (16,%a6), %a0
; CHECK: move.l (8,%a6), %a6
; CHECK: jsr (-42,%a6)
; CHECK-NEXT: move.l (%sp), %a6
; CHECK: unlk %a6
define i32 @call_vector(ptr %base, i32 %d0, i32 %a0) #0 {
entry:
  %slot = alloca i32, align 4
  store i32 %d0, ptr %slot, align 4
  %value = load i32, ptr %slot, align 4
  %vector = inttoptr i32 -42 to ptr
  %baseword = ptrtoint ptr %base to i32
  %result = call cc 130 i32 %vector(
      i32 %baseword, i32 %value, i32 0, i32 0, i32 0,
      i32 0, i32 0, i32 0, i32 0, i32 %a0,
      i32 0, i32 0, i32 0, i32 0, i32 0)
  ret i32 %result
}

attributes #0 = { "frame-pointer"="all" }
