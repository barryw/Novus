.text
.globl rust_library_init
.globl rust_library_open
.globl rust_library_close
.globl rust_library_expunge
rust_library_init:
rust_library_open:
    moveq #1,%d0
    rts
rust_library_close:
rust_library_expunge:
    rts
