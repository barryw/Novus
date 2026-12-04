; RUN: llvm-mc -triple=m68k -assemble -show-encoding -mcpu=M68040 %s | FileCheck %s
; RUN: llvm-mc -triple=m68k -mcpu=M68040 -filetype=obj -o %t %s
; RUN: llvm-objdump -d --mcpu=M68040 %t | FileCheck %s --check-prefix=DIS

; CHECK: fsqrt.x %fp0, %fp0
; CHECK-SAME: encoding: [0xf2,0x00,0x00,0x04]
; DIS: fsqrt.x %fp0, %fp0
fsqrt.x %fp0, %fp0

; CHECK: fssqrt.x %fp1, %fp2
; CHECK-SAME: encoding: [0xf2,0x00,0x05,0x41]
; DIS: fssqrt.x %fp1, %fp2
fssqrt.x %fp1, %fp2

; CHECK: fdsqrt.x %fp3, %fp4
; CHECK-SAME: encoding: [0xf2,0x00,0x0e,0x45]
; DIS: fdsqrt.x %fp3, %fp4
fdsqrt.x %fp3, %fp4
