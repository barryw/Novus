.text
.globl rust_device_init
.globl rust_device_open
.globl rust_device_close
.globl rust_device_expunge
.globl rust_device_begin_io
.globl rust_device_abort_io
; #[amiga_device]: tail calls into the macro's runtime entry points.
rust_device_init:
    moveq #1,%d0
    rts
rust_device_open:
    move.l @OPEN_SYMBOL@,%a0
    jmp (%a0)
rust_device_close:
    move.l @CLOSE_SYMBOL@,%a0
    jmp (%a0)
rust_device_expunge:
    rts
rust_device_begin_io:
    move.l @BEGIN_IO_SYMBOL@,%a0
    jmp (%a0)
rust_device_abort_io:
    move.l @ABORT_IO_SYMBOL@,%a0
    jmp (%a0)
