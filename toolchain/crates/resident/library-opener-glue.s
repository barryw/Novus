.text
.globl rust_library_init
.globl rust_library_open
.globl rust_library_close
.globl rust_library_expunge
rust_library_init:
    moveq #1,%d0
    rts
; Per-opener bases: tail calls into the macro's open and close functions.
rust_library_open:
    move.l @OPEN_SYMBOL@,%a0
    jmp (%a0)
rust_library_close:
    move.l @CLOSE_SYMBOL@,%a0
    jmp (%a0)
rust_library_expunge:
    rts
