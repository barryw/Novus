; RUN: llc < %s -mtriple=m68k | FileCheck %s

; CMP sets C but leaves X unchanged. Code that reads X through SUBX or ADDX must
; get its flags from an instruction that also sets X.

define i32 @select_nonzero_or_all_ones(i32 %count, i32 %value) {
; CHECK-LABEL: select_nonzero_or_all_ones:
; CHECK-NOT: cmp
; CHECK: sub{{[qi]?}}.l #1, %d
; CHECK-NOT: cmp
; CHECK: subx.l
  %nonzero = icmp ne i32 %count, 0
  %result = select i1 %nonzero, i32 %value, i32 -1
  ret i32 %result
}

define i32 @select_zero_or_all_ones(i32 %count, i32 %value) {
; CHECK-LABEL: select_zero_or_all_ones:
; CHECK-NOT: cmp
; CHECK: sub{{[qi]?}}.l #1, %d
; CHECK-NOT: cmp
; CHECK: subx.l
  %zero = icmp eq i32 %count, 0
  %result = select i1 %zero, i32 -1, i32 %value
  ret i32 %result
}

define i32 @add_compare_carry(i32 %a, i32 %b, i32 %c) {
; CHECK-LABEL: add_compare_carry:
; CHECK: scs
; CHECK-NOT: {{addx|subx}}
; CHECK: rts
  %below = icmp ult i32 %a, %b
  %carry = zext i1 %below to i32
  %sum = add i32 %c, %carry
  ret i32 %sum
}

define i32 @subtract_compare_carry(i32 %a, i32 %b, i32 %c) {
; CHECK-LABEL: subtract_compare_carry:
; CHECK: scs
; CHECK-NOT: {{addx|subx}}
; CHECK: rts
  %below = icmp ult i32 %a, %b
  %carry = zext i1 %below to i32
  %difference = sub i32 %c, %carry
  ret i32 %difference
}
