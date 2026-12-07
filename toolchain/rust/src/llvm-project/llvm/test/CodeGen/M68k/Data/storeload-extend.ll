; RUN: llc < %s -mtriple=m68k -mcpu=M68020 -verify-machineinstrs | FileCheck %s

define void @copy_zero_extended_word(ptr %dst, ptr %src) {
; CHECK-LABEL: copy_zero_extended_word:
; CHECK: moveq #0,
; CHECK-NEXT: move.w (94,
; CHECK-NOT: move.l (94,
  %field = getelementptr inbounds i8, ptr %src, i32 94
  %word = load i16, ptr %field, align 2
  %wide = zext i16 %word to i32
  store i32 %wide, ptr %dst, align 2
  ret void
}

define void @copy_zero_extended_byte(ptr %dst, ptr %src) {
; CHECK-LABEL: copy_zero_extended_byte:
; CHECK: moveq #0,
; CHECK-NEXT: move.b (94,
; CHECK-NOT: move.l (94,
  %field = getelementptr inbounds i8, ptr %src, i32 94
  %byte = load i8, ptr %field, align 1
  %wide = zext i8 %byte to i32
  store i32 %wide, ptr %dst, align 2
  ret void
}

define void @copy_word(ptr %dst, ptr %src) {
; CHECK-LABEL: copy_word:
; CHECK: move.w (94,
  %field = getelementptr inbounds i8, ptr %src, i32 94
  %word = load i16, ptr %field, align 2
  store i16 %word, ptr %dst, align 2
  ret void
}

define void @copy_long(ptr %dst, ptr %src) {
; CHECK-LABEL: copy_long:
; CHECK: move.l (94,
  %field = getelementptr inbounds i8, ptr %src, i32 94
  %long = load i32, ptr %field, align 2
  store i32 %long, ptr %dst, align 2
  ret void
}
