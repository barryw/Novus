; Class library callbacks of #[amiga_class] and #[amiga_datatype]: each
; jumps through the ClassEntry table @ENTRY_SYMBOL@ with its stack arguments.
.text
.globl rust_library_init
.globl rust_library_open
.globl rust_library_close
.globl rust_library_expunge
.globl rust_library_value
.globl rust_class_dispatch
.globl rust_class_failed
rust_library_init:
    move.l @ENTRY_SYMBOL@,%a0
    jmp (%a0)
rust_library_open:
    move.l @ENTRY_SYMBOL@+4,%a0
    jmp (%a0)
rust_library_close:
    move.l @ENTRY_SYMBOL@+8,%a0
    jmp (%a0)
rust_library_expunge:
    move.l @ENTRY_SYMBOL@+12,%a0
    jmp (%a0)
rust_library_value:
    move.l @ENTRY_SYMBOL@+16,%a0
    jmp (%a0)
rust_class_dispatch:
    move.l @ENTRY_SYMBOL@+20,%a0
    jmp (%a0)
rust_class_failed:
    move.l @ENTRY_SYMBOL@+24,%a0
    jmp (%a0)
