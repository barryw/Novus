; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68020 -stop-after=finalize-isel %s -o - | FileCheck %s --check-prefix=MIR
; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68020 %s -o - | FileCheck %s --check-prefix=ASM

; Clang emits ~{cc} for inline assembly. M68k must map that spelling to CCR
; so a comparison result cannot remain live across a call inside the asm.
define i32 @cc_clobber(ptr %value, ptr %target) {
; MIR-LABEL: name: cc_clobber
; MIR: INLINEASM
; MIR-SAME: implicit-def early-clobber $ccr
; ASM-LABEL: cc_clobber:
; ASM: seq
; ASM: jsr
  %observed = load volatile i32, ptr %value
  call void asm sideeffect "jsr ($0)", "a,~{d0},~{cc},~{memory}"(ptr %target)
  %zero = icmp eq i32 %observed, 0
  %result = select i1 %zero, i32 2, i32 1
  ret i32 %result
}
