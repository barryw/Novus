; RUN: llvm-mc -triple=m68k -mcpu=M68040 -show-encoding %s | FileCheck %s
; RUN: llvm-mc -triple=m68k -mcpu=M68040 -filetype=obj %s | llvm-objdump -d --triple=m68k --mcpu=M68040 - | FileCheck %s --check-prefix=DIS
; Expected words cross-checked by hand against the M68000 Family Programmer's
; Reference Manual (FPU chapter: F-line coprocessor id 001; ext words
; 010/011|fmt|FPn for EA moves, opmodes FADD .22/.62/.66, FSUB .28/.68/.6C,
; FMUL .23/.63/.67, FDIV .20/.60/.64, FSQRT .04/.41/.45, FMOVE .00/.40/.44,
; FCMP .38, FTST .3A; FBcc = F280|cc, 32-bit displacement F2C0|cc).

fmove.s (4,%sp), %fp0
fmove.s (8,%sp), %fp1
fmove.d (4,%sp), %fp0
fmove.d (16,%sp), %fp1
fmove.s %fp0, (0,%sp)
fmove.d %fp1, (8,%sp)
fmove.s (%a0), %fp0
fmove.d %fp0, (%a0)
fmove.s %fp0, %d0
fmove.s %d0, %fp1
fmove.l %d0, %fp0
fmove.l %fp0, %d0
fmove.w %d0, %fp0
fmove.b %d0, %fp0
fsmove.l %d0, %fp0
fmove.x %fp1, %fp0
fsmove.x %fp0, %fp0
fsmove.x %fp1, %fp1
fdmove.x %fp1, %fp0
fsadd.x %fp0, %fp1
fdadd.x %fp0, %fp1
fssub.x %fp0, %fp1
fdsub.x %fp0, %fp1
fsmul.x %fp0, %fp1
fdmul.x %fp0, %fp1
fsdiv.x %fp0, %fp1
fddiv.x %fp0, %fp1
fssqrt.x %fp0, %fp1
fdsqrt.x %fp0, %fp1
fcmp.x %fp0, %fp1
ftst.x %fp1
fbf .Lnear
fbeq .Lnear
fbogt .Lnear
fboge .Lnear
fbolt .Lnear
fbole .Lnear
fbogl .Lnear
fbor .Lnear
fbun .Lnear
fbueq .Lnear
fbugt .Lnear
fbuge .Lnear
fbult .Lnear
fbule .Lnear
fbne .Lnear
fbt .Lnear
.Lnear:
  nop

; CHECK: fmove.s (4,%sp), %fp0 ; encoding: [0xf2,0x2f,0x44,0x00,0x00,0x04]
; CHECK: fmove.s (8,%sp), %fp1 ; encoding: [0xf2,0x2f,0x44,0x80,0x00,0x08]
; CHECK: fmove.d (4,%sp), %fp0 ; encoding: [0xf2,0x2f,0x54,0x00,0x00,0x04]
; CHECK: fmove.d (16,%sp), %fp1 ; encoding: [0xf2,0x2f,0x54,0x80,0x00,0x10]
; CHECK: fmove.s %fp0, (0,%sp) ; encoding: [0xf2,0x2f,0x64,0x00,0x00,0x00]
; CHECK: fmove.d %fp1, (8,%sp) ; encoding: [0xf2,0x2f,0x74,0x80,0x00,0x08]
; CHECK: fmove.s (%a0), %fp0 ; encoding: [0xf2,0x10,0x44,0x00]
; CHECK: fmove.d %fp0, (%a0) ; encoding: [0xf2,0x10,0x74,0x00]
; CHECK: fmove.s %fp0, %d0 ; encoding: [0xf2,0x00,0x64,0x00]
; CHECK: fmove.s %d0, %fp1 ; encoding: [0xf2,0x00,0x44,0x80]
; CHECK: fmove.l %d0, %fp0 ; encoding: [0xf2,0x00,0x40,0x00]
; CHECK: fmove.l %fp0, %d0 ; encoding: [0xf2,0x00,0x60,0x00]
; CHECK: fmove.w %d0, %fp0 ; encoding: [0xf2,0x00,0x50,0x00]
; CHECK: fmove.b %d0, %fp0 ; encoding: [0xf2,0x00,0x58,0x00]
; CHECK: fsmove.l %d0, %fp0 ; encoding: [0xf2,0x00,0x40,0x40]
; CHECK: fmove.x %fp1, %fp0 ; encoding: [0xf2,0x00,0x04,0x00]
; CHECK: fsmove.x %fp0, %fp0 ; encoding: [0xf2,0x00,0x00,0x40]
; CHECK: fsmove.x %fp1, %fp1 ; encoding: [0xf2,0x00,0x04,0xc0]
; CHECK: fdmove.x %fp1, %fp0 ; encoding: [0xf2,0x00,0x04,0x44]
; CHECK: fsadd.x %fp0, %fp1 ; encoding: [0xf2,0x00,0x00,0xe2]
; CHECK: fdadd.x %fp0, %fp1 ; encoding: [0xf2,0x00,0x00,0xe6]
; CHECK: fssub.x %fp0, %fp1 ; encoding: [0xf2,0x00,0x00,0xe8]
; CHECK: fdsub.x %fp0, %fp1 ; encoding: [0xf2,0x00,0x00,0xec]
; CHECK: fsmul.x %fp0, %fp1 ; encoding: [0xf2,0x00,0x00,0xe3]
; CHECK: fdmul.x %fp0, %fp1 ; encoding: [0xf2,0x00,0x00,0xe7]
; CHECK: fsdiv.x %fp0, %fp1 ; encoding: [0xf2,0x00,0x00,0xe0]
; CHECK: fddiv.x %fp0, %fp1 ; encoding: [0xf2,0x00,0x00,0xe4]
; CHECK: fssqrt.x %fp0, %fp1 ; encoding: [0xf2,0x00,0x00,0xc1]
; CHECK: fdsqrt.x %fp0, %fp1 ; encoding: [0xf2,0x00,0x00,0xc5]
; CHECK: fcmp.x %fp0, %fp1 ; encoding: [0xf2,0x00,0x00,0xb8]
; CHECK: ftst.x %fp1 ; encoding: [0xf2,0x00,0x04,0x3a]
; CHECK: fbf .Lnear ; encoding: [0xf2,0x80,A,A]
; CHECK: fbeq .Lnear ; encoding: [0xf2,0x81,A,A]
; CHECK: fbogt .Lnear ; encoding: [0xf2,0x82,A,A]
; CHECK: fboge .Lnear ; encoding: [0xf2,0x83,A,A]
; CHECK: fbolt .Lnear ; encoding: [0xf2,0x84,A,A]
; CHECK: fbole .Lnear ; encoding: [0xf2,0x85,A,A]
; CHECK: fbogl .Lnear ; encoding: [0xf2,0x86,A,A]
; CHECK: fbor .Lnear ; encoding: [0xf2,0x87,A,A]
; CHECK: fbun .Lnear ; encoding: [0xf2,0x88,A,A]
; CHECK: fbueq .Lnear ; encoding: [0xf2,0x89,A,A]
; CHECK: fbugt .Lnear ; encoding: [0xf2,0x8a,A,A]
; CHECK: fbuge .Lnear ; encoding: [0xf2,0x8b,A,A]
; CHECK: fbult .Lnear ; encoding: [0xf2,0x8c,A,A]
; CHECK: fbule .Lnear ; encoding: [0xf2,0x8d,A,A]
; CHECK: fbne .Lnear ; encoding: [0xf2,0x8e,A,A]
; CHECK: fbt .Lnear ; encoding: [0xf2,0x8f,A,A]
; CHECK: nop ; encoding: [0x4e,0x71]
; DIS: f2 2f 44 00 00 04 fmove.s (4,%sp), %fp0
; DIS: f2 00 04 44 fdmove.x %fp1, %fp0
; DIS: f2 00 00 e2 fsadd.x %fp0, %fp1
; DIS: f2 00 00 b8 fcmp.x %fp0, %fp1
; DIS: f2 00 04 3a ftst.x %fp1
; DIS: f2 8e 00 {{..}} fbne
