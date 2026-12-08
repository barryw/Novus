.text
.globl rust_library_init
.globl rust_library_open
.globl rust_library_close
.globl rust_library_expunge
rust_library_init:
    moveq #1,%d0
    rts
; One shared base: open and close return the base they were given, in A0
; as C returns pointers.
rust_library_open:
rust_library_close:
    move.l (4,%sp),%a0
    rts
rust_library_expunge:
    rts
