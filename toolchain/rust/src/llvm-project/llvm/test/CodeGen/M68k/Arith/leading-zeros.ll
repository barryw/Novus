; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68020 -O2 -verify-machineinstrs < %s | FileCheck %s --check-prefix=FAST
; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68030 -O2 -verify-machineinstrs < %s | FileCheck %s --check-prefix=FAST
; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68040 -O2 -verify-machineinstrs < %s | FileCheck %s --check-prefix=FAST
; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68060 -O2 -verify-machineinstrs < %s | FileCheck %s --check-prefix=FAST
; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68080 -O2 -verify-machineinstrs < %s | FileCheck %s --check-prefix=FAST
; RUN: llc -mtriple=m68k-unknown-amigaos -mcpu=M68000 -O2 -verify-machineinstrs < %s | FileCheck %s --check-prefix=OLD

declare i32 @llvm.ctlz.i32(i32, i1)

define fastcc i32 @leading_zeros(i32 %value) {
; FAST-LABEL: leading_zeros:
; FAST-NOT: beq
; FAST: bfffo %d0{0:32}, %d0
; OLD-LABEL: leading_zeros:
; OLD-NOT: bfffo
  %result = call i32 @llvm.ctlz.i32(i32 %value, i1 false)
  ret i32 %result
}

define fastcc i32 @leading_zeros_nonzero(i32 %value) {
; FAST-LABEL: leading_zeros_nonzero:
; FAST: bfffo %d0{0:32}, %d0
; OLD-LABEL: leading_zeros_nonzero:
; OLD-NOT: bfffo
  %result = call i32 @llvm.ctlz.i32(i32 %value, i1 true)
  ret i32 %result
}
