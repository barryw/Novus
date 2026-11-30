; RUN: llc -mtriple=m68k -mcpu=M68020 -O0 -verify-machineinstrs < %s | FileCheck %s
; RUN: llc -mtriple=m68k -mcpu=M68060 -O0 -verify-machineinstrs < %s | FileCheck %s
;
; A 16-bit enum tag in a 14-byte aggregate can be loaded as the high half of
; a 32-bit register. BTST must receive immediate bit 16, not a register holding
; 16, or the encoder may silently test the wrong bit.

declare void @llvm.memcpy.p0.p0.i32(ptr, ptr, i32, i1)

define i32 @test_pair_tags(ptr %a, ptr %b, ptr %out) {
; CHECK-LABEL: test_pair_tags:
; CHECK: btst{{[ \t]+}}#16,
entry:
  %pair = alloca [28 x i8], align 2
  call void @llvm.memcpy.p0.p0.i32(ptr align 2 %pair, ptr align 2 %a, i32 14, i1 false)
  %second = getelementptr inbounds i8, ptr %pair, i32 14
  call void @llvm.memcpy.p0.p0.i32(ptr align 2 %second, ptr align 2 %b, i32 14, i1 false)
  %tag = load i16, ptr %pair, align 2
  %wide = zext i16 %tag to i32
  %bit = trunc i32 %wide to i1
  br i1 %bit, label %internal, label %leaf
internal:
  %other = load i16, ptr %second, align 2
  %other_bit = trunc i16 %other to i1
  br i1 %other_bit, label %match, label %mismatch
leaf:
  %other_leaf = load i16, ptr %second, align 2
  %other_leaf_bit = trunc i16 %other_leaf to i1
  br i1 %other_leaf_bit, label %mismatch, label %match
match:
  call void @llvm.memcpy.p0.p0.i32(ptr align 2 %out, ptr align 2 %pair, i32 28, i1 false)
  ret i32 0
mismatch:
  ret i32 1
}
