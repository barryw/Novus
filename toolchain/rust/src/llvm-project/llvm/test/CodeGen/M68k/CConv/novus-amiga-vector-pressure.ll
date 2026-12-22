; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68020 -O2 -verify-machineinstrs < %s | FileCheck %s

; A full vector frame followed by register-constrained asm must leave a
; reloadable address value even when all data registers carry arguments.
; CHECK-LABEL: vector_pressure:
; CHECK: jsr (-30,%a6)
; CHECK: jsr (-42,%a6)
define { i32, i32, i32, i32 } @vector_pressure() {
  %result = call cc130 i32 inttoptr (i32 -30 to ptr)(i32 1, i32 0, i32 0, i32 0, i32 0, i32 0, i32 0, i32 0, i32 0, i32 0, i32 0, i32 0, i32 0, i32 0, i32 0)
  %next = call { i32, i32, i32, i32 } asm sideeffect alignstack "move.l %a6, -(%sp)\0Amove.l ${4}, %a6\0Ajsr (-42, %a6)\0Amove.l (%sp)+, %a6", "={a0},={d0},={d1},={a1},r,{a0},{d0},~{ccr},~{memory}"(i32 1, i32 0, i32 0)
  ret { i32, i32, i32, i32 } %next
}

; Frame-derived arguments must be read while A6 still names the caller frame.
; CHECK-LABEL: vector_frame_values:
; CHECK: link.w %a6
; CHECK: move.l (8,%a6), %a6
; CHECK: jsr (-30,%a6)
; CHECK: unlk %a6
define i32 @vector_frame_values(i32 %base, i32 %size) {
  %frame = alloca i32, i32 %size, align 4
  store volatile i32 %size, ptr %frame
  %value = load volatile i32, ptr %frame
  %call = call cc130 i32 inttoptr (i32 -30 to ptr)(i32 %base, i32 %value, i32 0, i32 0, i32 0, i32 0, i32 0, i32 0, i32 0, i32 0, i32 0, i32 0, i32 0, i32 0, i32 0)
  ret i32 %call
}
