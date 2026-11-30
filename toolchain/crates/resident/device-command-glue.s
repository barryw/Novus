.text
.globl rust_device_init
.globl rust_device_open
.globl rust_device_close
.globl rust_device_expunge
.globl rust_device_begin_io
.globl rust_device_abort_io
rust_device_init:
    moveq #1,%d0
    rts
rust_device_open:
    move.l (12,%sp),%d0
    cmpi.l #0,%d0
    beq open_ok
    moveq #-1,%d0
    rts
open_ok:
    moveq #0,%d0
    rts
rust_device_close:
rust_device_expunge:
    rts
rust_device_begin_io:
    move.l (4,%sp),%a1
    moveq #0,%d0
    move.w (28,%a1),%d0
    move.l %d0,-(%sp)
    move.l @DISPATCH_SYMBOL@,%a0
    jsr (%a0)
    adda.l #4,%sp
    rts
rust_device_abort_io:
    moveq #-3,%d0
    rts
