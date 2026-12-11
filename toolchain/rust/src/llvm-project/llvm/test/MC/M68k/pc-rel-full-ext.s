; RUN: llvm-mc -triple=m68k -mcpu=M68020 -filetype=obj %s -o %t.o
; RUN: llvm-objdump -d --no-show-raw-insn %t.o | FileCheck -check-prefix=DIS %s
; RUN: llvm-objdump -d %t.o | FileCheck -check-prefix=RAW %s

; On 68020+ a PC-relative operand with a 32-bit base displacement uses the
; full extension word format. Its PC base is the address of the extension word,
; which is two bytes before the displacement field, so the displacement must be
; target - (address of extension word). Resolved displacements are checked as
; raw bytes. Offsets are noted per instruction.

; DIS: lea (32,%pc), %a0
; RAW: 0: 41 fb 09 70 00 00 00 20
; extension word at 2, target at 0x22: bd = 0x20
	lea	(tgt,%pc), %a0

; RAW: 8: 41 fb 09 30 00 00 00 18
; extension word at 0xa: bd = 0x18
	lea	(tgt,%pc,%d0), %a0

; RAW: 10: 41 fb 05 30 00 00 00 10
; extension word at 0x12: bd = 0x10
	lea	(tgt,%pc,%d0.w*4), %a0

; RAW: 18: 4e bb 09 70 00 00 00 08
; extension word at 0x1a: bd = 8
	jsr	(tgt,%pc)

	nop
tgt:
	rts

; RAW: 24: 41 fb 09 70 ff ff ff fc
; Backward reference. Extension word at 0x26: bd = 0x22 - 0x26 = -4
	lea	(tgt,%pc), %a0

; RAW: 2c: 41 fb 09 70 00 00 00 08
; A constant addend on the label is kept. Extension word at 0x2e, target is
; tgt + 0x14 = 0x36: bd = 8
	lea	(tgt+0x14,%pc), %a0
