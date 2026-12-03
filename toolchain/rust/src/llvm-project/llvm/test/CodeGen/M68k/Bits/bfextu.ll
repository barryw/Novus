; RUN: llc -mtriple=m68k -mcpu=M68020 -verify-machineinstrs < %s | FileCheck %s --check-prefix=BF
; RUN: llc -mtriple=m68k -mcpu=M68030 -verify-machineinstrs < %s | FileCheck %s --check-prefix=BF
; RUN: llc -mtriple=m68k -mcpu=M68040 -verify-machineinstrs < %s | FileCheck %s --check-prefix=BF
; RUN: llc -mtriple=m68k -mcpu=M68060 -verify-machineinstrs < %s | FileCheck %s --check-prefix=BASE
; RUN: llc -mtriple=m68k -mcpu=M68080 -verify-machineinstrs < %s | FileCheck %s --check-prefix=BF
; RUN: llc -mtriple=m68k -mcpu=M68000 -verify-machineinstrs < %s | FileCheck %s --check-prefix=BASE

define i32 @middle_twelve(i32 %x) {
; BF-LABEL: middle_twelve:
; BF: bfextu %d0{10:12}, %d0
; BASE-LABEL: middle_twelve:
; BASE-NOT: bfextu
  %shift = lshr i32 %x, 10
  %field = and i32 %shift, 4095
  ret i32 %field
}

define i32 @crosses_word(i32 %x) {
; BF-LABEL: crosses_word:
; BF-NOT: bfextu
  %shift = lshr i32 %x, 28
  %field = and i32 %shift, 255
  ret i32 %field
}

define i32 @sparse_mask(i32 %x) {
; BF-LABEL: sparse_mask:
; BF-NOT: bfextu
  %shift = lshr i32 %x, 10
  %field = and i32 %shift, 257
  ret i32 %field
}
