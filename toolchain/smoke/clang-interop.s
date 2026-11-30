.section .text.start,"ax"
.globl _start
_start:
    move.l #3, -(%sp)
    move.l #2, -(%sp)
    jsr add_after_increment
    adda.l #8, %sp
    cmpi.l #6, %d0
    beq success
    moveq #1, %d0
    rts
success:
    moveq #0, %d0
    rts

.text
.globl increment
increment:
    move.l 4(%sp), %d0
    add.l #1, %d0
    rts
