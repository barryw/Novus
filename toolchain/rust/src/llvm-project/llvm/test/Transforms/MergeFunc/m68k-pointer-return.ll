; REQUIRES: m68k-registered-target
; RUN: opt -S -passes=mergefunc < %s | FileCheck %s

; M68k returns pointers in A0 and integers in D0, so these two functions
; must stay separate even though a pointer is as wide as i32.

target datalayout = "E-m:e-p:32:16:32-i8:8:8-i16:16:16-i32:16:32-n8:16:32-a:0:16-S16"
target triple = "m68k-unknown-amigaos"

; CHECK-LABEL: define void @store_address(
; CHECK: call i32 %f(
define void @store_address(ptr %f, ptr %out) {
  %r = call i32 %f()
  store i32 %r, ptr %out
  ret void
}

; CHECK-LABEL: define void @store_pointer(
; CHECK: call ptr %f(
define void @store_pointer(ptr %f, ptr %out) {
  %r = call ptr %f()
  store ptr %r, ptr %out
  ret void
}
