	.file	"fallback.ll"
	.text
	.globl	minimum                         ; -- Begin function minimum
	.p2align	1
	.type	minimum,@function
minimum:                                ; @minimum
	.cfi_startproc
; %bb.0:
	suba.l	#12, %sp
	.cfi_def_cfa_offset 16
	move.l	(20,%sp), %d0
	move.l	%d0, (4,%sp)
	move.l	(16,%sp), %d0
	move.l	%d0, (%sp)
	jsr	fminimumf
	adda.l	#12, %sp
	rts
.Lfunc_end0:
	.size	minimum, .Lfunc_end0-minimum
	.cfi_endproc
                                        ; -- End function
	.globl	maximum64                       ; -- Begin function maximum64
	.p2align	1
	.type	maximum64,@function
maximum64:                              ; @maximum64
	.cfi_startproc
; %bb.0:
	suba.l	#60, %sp
	.cfi_def_cfa_offset 64
	fmove.d	(72,%sp), %fp0
	fmove.d	%fp0, (24,%sp)
	fmove.d	(64,%sp), %fp0
	fmove.d	%fp0, (16,%sp)
	move.l	(28,%sp), (12,%sp)
	move.l	(24,%sp), (8,%sp)
	move.l	(20,%sp), (4,%sp)
	move.l	(16,%sp), (%sp)
	jsr	fmaximum
	move.l	%d0, (32,%sp)
	move.l	%d1, (36,%sp)
	fmove.d	(32,%sp), %fp0
	fmove.d	%fp0, (48,%sp)
	move.l	(48,%sp), %d0
	move.l	(52,%sp), %d1
	adda.l	#60, %sp
	rts
.Lfunc_end1:
	.size	maximum64, .Lfunc_end1-maximum64
	.cfi_endproc
                                        ; -- End function
	.globl	minimumnum                      ; -- Begin function minimumnum
	.p2align	1
	.type	minimumnum,@function
minimumnum:                             ; @minimumnum
	.cfi_startproc
; %bb.0:
	suba.l	#12, %sp
	.cfi_def_cfa_offset 16
	move.l	(20,%sp), %d0
	move.l	%d0, (4,%sp)
	move.l	(16,%sp), %d0
	move.l	%d0, (%sp)
	jsr	fminimum_numf
	adda.l	#12, %sp
	rts
.Lfunc_end2:
	.size	minimumnum, .Lfunc_end2-minimumnum
	.cfi_endproc
                                        ; -- End function
	.globl	frem                            ; -- Begin function frem
	.p2align	1
	.type	frem,@function
frem:                                   ; @frem
	.cfi_startproc
; %bb.0:
	suba.l	#12, %sp
	.cfi_def_cfa_offset 16
	move.l	(20,%sp), %d0
	move.l	%d0, (4,%sp)
	move.l	(16,%sp), %d0
	move.l	%d0, (%sp)
	jsr	fmodf
	adda.l	#12, %sp
	rts
.Lfunc_end3:
	.size	frem, .Lfunc_end3-frem
	.cfi_endproc
                                        ; -- End function
	.globl	lrint                           ; -- Begin function lrint
	.p2align	1
	.type	lrint,@function
lrint:                                  ; @lrint
	.cfi_startproc
; %bb.0:
	subq.l	#4, %sp
	.cfi_def_cfa_offset 8
	move.l	(8,%sp), %d0
	move.l	%d0, (%sp)
	jsr	lrintf
	addq.l	#4, %sp
	rts
.Lfunc_end4:
	.size	lrint, .Lfunc_end4-lrint
	.cfi_endproc
                                        ; -- End function
	.globl	llround                         ; -- Begin function llround
	.p2align	1
	.type	llround,@function
llround:                                ; @llround
	.cfi_startproc
; %bb.0:
	suba.l	#20, %sp
	.cfi_def_cfa_offset 24
	fmove.d	(24,%sp), %fp0
	fmove.d	%fp0, (8,%sp)
	move.l	(12,%sp), (4,%sp)
	move.l	(8,%sp), (%sp)
	jsr	llround
	adda.l	#20, %sp
	rts
.Lfunc_end5:
	.size	llround, .Lfunc_end5-llround
	.cfi_endproc
                                        ; -- End function
	.globl	fptosi8                         ; -- Begin function fptosi8
	.p2align	1
	.type	fptosi8,@function
fptosi8:                                ; @fptosi8
	.cfi_startproc
; %bb.0:
	subq.l	#4, %sp
	.cfi_def_cfa_offset 8
	move.l	(8,%sp), %d0
	move.l	%d0, (%sp)
	jsr	__fixsfsi
                                        ; kill: def $bd0 killed $bd0 killed $d0
	addq.l	#4, %sp
	rts
.Lfunc_end6:
	.size	fptosi8, .Lfunc_end6-fptosi8
	.cfi_endproc
                                        ; -- End function
	.globl	fptoui16                        ; -- Begin function fptoui16
	.p2align	1
	.type	fptoui16,@function
fptoui16:                               ; @fptoui16
	.cfi_startproc
; %bb.0:
	subq.l	#4, %sp
	.cfi_def_cfa_offset 8
	move.l	(8,%sp), %d0
	move.l	%d0, (%sp)
	jsr	__fixunssfsi
                                        ; kill: def $wd0 killed $wd0 killed $d0
	addq.l	#4, %sp
	rts
.Lfunc_end7:
	.size	fptoui16, .Lfunc_end7-fptoui16
	.cfi_endproc
                                        ; -- End function
	.section	.rodata.cst4,"aM",@progbits,4
	.p2align	2, 0x0                          ; -- Begin function sat16
.LCPI8_0:
	.long	0xc7000000                      ; float -32768
.LCPI8_1:
	.long	0x46fffe00                      ; float 32767
	.text
	.globl	sat16
	.p2align	1
	.type	sat16,@function
sat16:                                  ; @sat16
	.cfi_startproc
; %bb.0:
	suba.l	#12, %sp
	.cfi_def_cfa_offset 16
	move.l	(.LCPI8_0,%pc), %d0
	move.l	%d0, (4,%sp)
	fmove.s	(16,%sp), %fp0
	fmove.s	%fp0, (8,%sp)                   ; 4-byte Folded Spill
	fmove.s	%fp0, %d0
	move.l	%d0, (%sp)
	jsr	fmaximumf
	move.l	(.LCPI8_1,%pc), %d1
	move.l	%d1, (4,%sp)
	move.l	%d0, (%sp)
	jsr	fminimumf
	move.l	%d0, (%sp)
	jsr	__fixsfsi
	moveq	#0, %d1
	fmove.s	(8,%sp), %fp0                   ; 4-byte Folded Reload
	fcmp.x	%fp0, %fp0
	fbun	.LBB8_2
; %bb.1:
	move.w	%d0, %d1
.LBB8_2:
	move.w	%d1, %d0
	adda.l	#12, %sp
	rts
.Lfunc_end8:
	.size	sat16, .Lfunc_end8-sat16
	.cfi_endproc
                                        ; -- End function
	.globl	halfext                         ; -- Begin function halfext
	.p2align	1
	.type	halfext,@function
halfext:                                ; @halfext
	.cfi_startproc
; %bb.0:
	suba.l	#20, %sp
	.cfi_def_cfa_offset 24
	move.w	(26,%sp), %d0
	and.l	#65535, %d0
	move.l	%d0, (%sp)
	jsr	__extendhfsf2
	fmove.s	%d0, %fp0
	fmove.d	%fp0, (8,%sp)
	move.l	(8,%sp), %d0
	move.l	(12,%sp), %d1
	adda.l	#20, %sp
	rts
.Lfunc_end9:
	.size	halfext, .Lfunc_end9-halfext
	.cfi_endproc
                                        ; -- End function
	.globl	halftrunc                       ; -- Begin function halftrunc
	.p2align	1
	.type	halftrunc,@function
halftrunc:                              ; @halftrunc
	.cfi_startproc
; %bb.0:
	subq.l	#4, %sp
	.cfi_def_cfa_offset 8
	move.l	(8,%sp), %d0
	move.l	%d0, (%sp)
	jsr	__truncsfhf2
	addq.l	#4, %sp
	rts
.Lfunc_end10:
	.size	halftrunc, .Lfunc_end10-halftrunc
	.cfi_endproc
                                        ; -- End function
	.section	.rodata.cst4,"aM",@progbits,4
	.p2align	2, 0x0                          ; -- Begin function bftrunc
.LCPI11_0:
	.long	0x3f800000                      ; float 1
	.text
	.globl	bftrunc
	.p2align	1
	.type	bftrunc,@function
bftrunc:                                ; @bftrunc
	.cfi_startproc
; %bb.0:
	lea	(.LCPI11_0,%pc), %a0
	fmove.s	(%a0), %fp0
	fmove.s	(4,%sp), %fp1
	fsmul.x	%fp0, %fp1
	fmove.s	%fp1, %d0
	and.l	#-65536, %d0
	rts
.Lfunc_end11:
	.size	bftrunc, .Lfunc_end11-bftrunc
	.cfi_endproc
                                        ; -- End function
	.globl	strict_cmp                      ; -- Begin function strict_cmp
	.p2align	1
	.type	strict_cmp,@function
strict_cmp:                             ; @strict_cmp
	.cfi_startproc
; %bb.0:
	fmove.s	(8,%sp), %fp0
	fmove.s	(4,%sp), %fp1
	moveq	#-1, %d0
	fcmp.x	%fp0, %fp1
	fbolt	.LBB12_2
; %bb.1:
	moveq	#0, %d0
.LBB12_2:
	rts
.Lfunc_end12:
	.size	strict_cmp, .Lfunc_end12-strict_cmp
	.cfi_endproc
                                        ; -- End function
	.section	".note.GNU-stack","",@progbits
