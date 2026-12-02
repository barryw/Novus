; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68020 -verify-machineinstrs < %s | FileCheck %s
; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68030 -verify-machineinstrs < %s | FileCheck %s
; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68040 -verify-machineinstrs < %s | FileCheck %s
; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68060 -verify-machineinstrs < %s | FileCheck %s
; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68080 -verify-machineinstrs < %s | FileCheck %s

define fastcc i32 @add_one(i32 %x) {
; CHECK-LABEL: add_one:
; CHECK: addq.l #1, %d0
; CHECK-NOT: add.l #1
  %result = add i32 %x, 1
  ret i32 %result
}

define fastcc i32 @add_eight(i32 %x) {
; CHECK-LABEL: add_eight:
; CHECK: addq.l #8, %d0
  %result = add i32 %x, 8
  ret i32 %result
}

define fastcc i32 @add_nine(i32 %x) {
; CHECK-LABEL: add_nine:
; CHECK: add.l #9, %d0
  %result = add i32 %x, 9
  ret i32 %result
}

define fastcc i32 @sub_eight(i32 %x) {
; CHECK-LABEL: sub_eight:
; CHECK: subq.l #8, %d0
  %result = sub i32 %x, 8
  ret i32 %result
}

define fastcc i32 @sub_nine(i32 %x) {
; CHECK-LABEL: sub_nine:
; CHECK: add.l #-9, %d0
  %result = sub i32 %x, 9
  ret i32 %result
}

define fastcc i8 @add_byte(i8 %x) {
; CHECK-LABEL: add_byte:
; CHECK: addq.b #1, %d0
  %result = add i8 %x, 1
  ret i8 %result
}

define fastcc i16 @sub_word(i16 %x) {
; CHECK-LABEL: sub_word:
; CHECK: subq.w #8, %d0
  %result = sub i16 %x, 8
  ret i16 %result
}
