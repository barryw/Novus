; RUN: llvm-mc -triple m68k --mcpu=M68020 -filetype=obj %s -o - \
; RUN:   | llvm-readobj -r - | FileCheck -check-prefix=RELOC %s
; RUN: llvm-mc -triple m68k --mcpu=M68020 -show-encoding %s -o - \
; RUN:   | FileCheck -check-prefix=INSTR %s

; The PC base of a full-format (bd,PC) or (bd,PC,Xn) operand is the address of
; the extension word, two bytes before the 32-bit base displacement that the
; relocation patches. The addend therefore carries +2, as it carries +1 for the
; brief-format byte displacement (see data-pc-rel.s).

; RELOC:      0x4 R_68K_PC32 ext 0x2
; INSTR:      lea (ext,%pc), %a0
; INSTR-NEXT: fixup A - offset: 4, value: ext+2, kind: FK_PCRel_4
lea	(ext,%pc), %a0

; RELOC: 0xC R_68K_PC32 ext 0xA
; INSTR:      lea (ext+8,%pc,%d1.L), %a0
; INSTR-NEXT: fixup A - offset: 4, value: ext+8+2, kind: FK_PCRel_4
lea	(ext+8,%pc,%d1), %a0

; RELOC: 0x14 R_68K_PLT32 ext 0x2
; INSTR:      jsr (ext@PLT,%pc)
; INSTR-NEXT: fixup A - offset: 4, value: ext@PLT+2, kind: FK_PCRel_4
jsr	(ext@PLT,%pc)

; RELOC: 0x1C R_68K_GOTPCREL32 ext 0x2
; INSTR:      lea (ext@GOTPCREL,%pc), %a2
; INSTR-NEXT: fixup A - offset: 4, value: ext@GOTPCREL+2, kind: FK_PCRel_4
lea	(ext@GOTPCREL,%pc), %a2

; A symbol in another section: the addend is the offset in that section + 2.
; RELOC: 0x24 R_68K_PC32 .data 0x6
lea	(dat,%pc), %a1

	.data
	.long 0
dat:
	.long 0
