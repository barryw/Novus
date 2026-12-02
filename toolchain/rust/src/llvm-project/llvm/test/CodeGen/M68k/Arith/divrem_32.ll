; RUN: llc -mtriple=m68k -mcpu=M68020 %s -o - | FileCheck %s --check-prefix=HW
; RUN: llc -mtriple=m68k -mcpu=M68030 %s -o - | FileCheck %s --check-prefix=HW
; RUN: llc -mtriple=m68k -mcpu=M68040 %s -o - | FileCheck %s --check-prefix=HW
; RUN: llc -mtriple=m68k -mcpu=M68060 %s -o - | FileCheck %s --check-prefix=HW
; RUN: llc -mtriple=m68k -mcpu=M68080 %s -o - | FileCheck %s --check-prefix=HW
; RUN: llc -mtriple=m68k -mcpu=M68000 %s -o - | FileCheck %s --check-prefix=SOFT

define i32 @signed_rem(i32 %a, i32 %b) {
; HW-LABEL: signed_rem:
; HW: divsl.l
; HW-NOT: __modsi3
; SOFT-LABEL: signed_rem:
; SOFT: __modsi3
  %r = srem i32 %a, %b
  ret i32 %r
}

define i32 @unsigned_rem(i32 %a, i32 %b) {
; HW-LABEL: unsigned_rem:
; HW: divul.l
; HW-NOT: __umodsi3
; SOFT-LABEL: unsigned_rem:
; SOFT: __umodsi3
  %r = urem i32 %a, %b
  ret i32 %r
}

define i32 @signed_divrem(i32 %a, i32 %b, ptr %out) {
; HW-LABEL: signed_divrem:
; HW: divsl.l
; HW-NOT: divs.l
  %q = sdiv i32 %a, %b
  %r = srem i32 %a, %b
  store i32 %r, ptr %out
  ret i32 %q
}

define i32 @unsigned_divrem(i32 %a, i32 %b, ptr %out) {
; HW-LABEL: unsigned_divrem:
; HW: divul.l
; HW-NOT: divu.l
  %q = udiv i32 %a, %b
  %r = urem i32 %a, %b
  store i32 %r, ptr %out
  ret i32 %q
}
