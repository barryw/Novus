; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68020 < %s | FileCheck %s
; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68000 < %s | FileCheck %s
;
; The FPGA exposes adjacent 16-bit registers. Even when an address is aligned
; to four bytes, a volatile word load must not become a longword load.

define i32 @sector_limit() {
; CHECK-LABEL: sector_limit:
; CHECK-NOT: move.l $b80154
; CHECK: move.w
; CHECK-NOT: move.l $b80154
; CHECK: move.w
; CHECK-NOT: move.l $b80154
; CHECK: rts
entry:
  %hi = load volatile i16, ptr inttoptr (i32 12058964 to ptr), align 4
  %hi32 = zext i16 %hi to i32
  %shift = shl i32 %hi32, 16
  %lo = load volatile i16, ptr inttoptr (i32 12058966 to ptr), align 2
  %lo32 = zext i16 %lo to i32
  %limit = or i32 %shift, %lo32
  ret i32 %limit
}

define i32 @shifted_word(ptr align 4 %address) {
; CHECK-LABEL: shifted_word:
; CHECK: move.w
; CHECK-NOT: move.l (
; CHECK: rts
entry:
  %word = load i16, ptr %address, align 4
  %extended = zext i16 %word to i32
  %shifted = shl i32 %extended, 16
  ret i32 %shifted
}

define i16 @shifted_byte() {
; CHECK-LABEL: shifted_byte:
; CHECK: move.b
; CHECK-NOT: move.w (
; CHECK: rts
entry:
  %byte = load volatile i8, ptr inttoptr (i32 12058964 to ptr), align 2
  %extended = zext i8 %byte to i16
  %shifted = shl i16 %extended, 8
  ret i16 %shifted
}
