; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68020 -O2 -verify-machineinstrs < %s | FileCheck %s --check-prefix=FAST
; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68030 -O2 -verify-machineinstrs < %s | FileCheck %s --check-prefix=FAST
; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68040 -O2 -verify-machineinstrs < %s | FileCheck %s --check-prefix=FAST
; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68060 -O2 -verify-machineinstrs < %s | FileCheck %s --check-prefix=FAST
; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68080 -O2 -verify-machineinstrs < %s | FileCheck %s --check-prefix=FAST
; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68000 -O2 -verify-machineinstrs < %s | FileCheck %s --check-prefix=OLD

declare i8 @llvm.ctlz.i8(i8, i1)
declare i16 @llvm.ctlz.i16(i16, i1)
declare i8 @llvm.cttz.i8(i8, i1)
declare i16 @llvm.cttz.i16(i16, i1)

define fastcc i8 @leading_zeros8(i8 %value) {
; FAST-LABEL: leading_zeros8:
; FAST-NOT: beq
; FAST: bfffo
; OLD-LABEL: leading_zeros8:
; OLD-NOT: bfffo
  %result = call i8 @llvm.ctlz.i8(i8 %value, i1 false)
  ret i8 %result
}

define fastcc i16 @leading_zeros16(i16 %value) {
; FAST-LABEL: leading_zeros16:
; FAST-NOT: beq
; FAST: bfffo
; OLD-LABEL: leading_zeros16:
; OLD-NOT: bfffo
  %result = call i16 @llvm.ctlz.i16(i16 %value, i1 false)
  ret i16 %result
}

define fastcc i8 @trailing_zeros8(i8 %value) {
; FAST-LABEL: trailing_zeros8:
; FAST-NOT: beq
; FAST: bfffo
; OLD-LABEL: trailing_zeros8:
; OLD-NOT: bfffo
  %result = call i8 @llvm.cttz.i8(i8 %value, i1 false)
  ret i8 %result
}

define fastcc i16 @trailing_zeros16(i16 %value) {
; FAST-LABEL: trailing_zeros16:
; FAST-NOT: beq
; FAST: bfffo
; OLD-LABEL: trailing_zeros16:
; OLD-NOT: bfffo
  %result = call i16 @llvm.cttz.i16(i16 %value, i1 false)
  ret i16 %result
}

define fastcc i16 @leading_zeros16_nonzero(i16 %value) {
; FAST-LABEL: leading_zeros16_nonzero:
; FAST: bfffo
; OLD-LABEL: leading_zeros16_nonzero:
; OLD-NOT: bfffo
  %result = call i16 @llvm.ctlz.i16(i16 %value, i1 true)
  ret i16 %result
}

define fastcc i16 @trailing_zeros16_nonzero(i16 %value) {
; FAST-LABEL: trailing_zeros16_nonzero:
; FAST: bfffo
; OLD-LABEL: trailing_zeros16_nonzero:
; OLD-NOT: bfffo
  %result = call i16 @llvm.cttz.i16(i16 %value, i1 true)
  ret i16 %result
}
