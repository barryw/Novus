.text
.globl rust_library_init
.globl rust_library_open
.globl rust_library_close
.globl rust_library_expunge
rust_library_init:
    moveq #1,%d0
    rts
; One shared base: open and close return the base they were given, in A0
; as C returns pointers. Once a function has panicked the library is broken
; (amiga_core::resident::broken) and open returns 0 to refuse the opener.
rust_library_open:
    move.l #__novus_resident_broken,%a0
    tst.b (%a0)
    bne .refuse_open
    move.l (4,%sp),%a0
    rts
.refuse_open:
    suba.l %a0,%a0
    rts
rust_library_close:
    move.l (4,%sp),%a0
    rts
rust_library_expunge:
    rts
