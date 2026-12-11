    .globl _start
    .text
_start:
    move.l #overaligned,%d0
    move.l #__amiga_rebase_metadata,%d1
    rts

    .section .rodata
    .p2align 6
overaligned:
    .long 0x12345678
    .long overaligned+8
    .long _start

    .data
    .p2align 2
    .globl __amiga_rebase_metadata
__amiga_rebase_metadata:
    .space 28
