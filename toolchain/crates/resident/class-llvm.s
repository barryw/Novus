; Private BOOPSI class library. Rust callback supplies superclass and methods.
; Generated output name replaces @NAME@ before assembly.
    .globl _start
    .globl class_dispatch_entry

    .text
_start:
    moveq #-1,%d0
    rts

rom_tag:
    .short 0x4afc
    .long rom_tag,after_tag
    .byte 0x80,@VERSION@,9,0
    .long module_name,id_string,init_table
after_tag:
    .p2align 1

init_table:
    .long 52
    .long function_table
    .long 0
    .long module_init
function_table:
    .long module_open,module_close,module_expunge,module_reserved
    .long module_value,-1

module_init:
    move.l %d0,%a1
    move.b #9,(8,%a1)
    move.l #module_name,(10,%a1)
    move.w #@VERSION@,(20,%a1)
    move.w #@REVISION@,(22,%a1)
    move.l #id_string,(24,%a1)
    move.l #0,(36,%a1)              ; ClassLibrary.cl_Class
    move.l %a0,(40,%a1)          ; loaded segment
    move.l #0,(44,%a1)              ; optional superclass library
    move.l #0,(48,%a1)              ; intuition.library
    move.l %a1,-(%sp)
    jsr rust_library_init
    move.l (%sp)+,%a1
    cmpi.l #0,%d0
    bne .ready
    movem.l %d2/%a2,-(%sp)
    move.l %a1,%a2
    moveq #0,%d2
    move.w (16,%a2),%d2
    suba.l %d2,%a1
    moveq #0,%d0
    move.w (18,%a2),%d0
    add.l %d2,%d0
    move.l 4,%a6
    jsr (-210,%a6)             ; exec FreeMem on rejected initialization
    movem.l (%sp)+,%d2/%a2
    moveq #0,%d0
    rts
.ready:
    move.l %a1,%d0
    rts

module_open:
    move.l %a6,-(%sp)
    jsr rust_library_open
    move.l (%sp)+,%a6
    cmpi.l #0,%d0
    beq .rejected
    move.w (32,%a6),%d0
    add.w #1,%d0
    move.w %d0,(32,%a6)
    bclr #3,(14,%a6)
    move.l %a6,%d0
    rts
.rejected:
    moveq #0,%d0
    rts

module_close:
    move.l %a6,-(%sp)
    jsr rust_library_close
    move.l (%sp)+,%a6
    move.w (32,%a6),%d0
    sub.w #1,%d0
    move.w %d0,(32,%a6)
    bne .still_open
    btst #3,(14,%a6)
    bne module_expunge
.still_open:
    moveq #0,%d0
    rts

module_expunge:
    cmpi.w #0,(32,%a6)
    beq .free
    bset #3,(14,%a6)
    moveq #0,%d0
    rts
.free:
    move.l %a6,-(%sp)
    jsr rust_library_expunge
    move.l (%sp)+,%a6
    cmpi.l #0,%d0
    beq .busy
    movem.l %d2-%d3/%a2/%a6,-(%sp)
    move.l %a6,%a2
    move.l (40,%a2),%d2
    moveq #0,%d3
    move.w (16,%a2),%d3
    moveq #0,%d0
    move.w (18,%a2),%d0
    add.l %d0,%d3
    move.l %a2,%a1
    move.l 4,%a6
    jsr (-252,%a6)             ; exec Remove
    move.l %a2,%a1
    moveq #0,%d0
    move.w (16,%a2),%d0
    suba.l %d0,%a1
    move.l %d3,%d0
    jsr (-210,%a6)             ; exec FreeMem
    move.l %d2,%d0
    movem.l (%sp)+,%d2-%d3/%a2/%a6
    rts
.busy:
    moveq #0,%d0
    rts

module_reserved:
    moveq #0,%d0
    rts

module_value:
    move.l %a6,-(%sp)
    jsr rust_library_value
    adda.l #4,%sp
    rts

; Hook entry: A0 the class, A2 the object, A1 the message. One guarded call
; per method (amiga_core::resident::guard) runs rust_class_dispatch with three
; cleared words the method notes what it holds in. After a panic,
; rust_class_failed reads them, gives back what it can, and returns the
; method's failure value.
class_dispatch_entry:
    moveq #0,%d0
    move.l %d0,-(%sp)
    move.l %d0,-(%sp)
    move.l %d0,-(%sp)
    move.l %sp,-(%sp)               ; the address of those words, before the push
    move.l %a1,-(%sp)
    move.l %a2,-(%sp)
    move.l %a0,-(%sp)
    move.l #rust_class_dispatch,-(%sp)
    jsr __novus_guarded_call
    addq.l #4,%sp
    tst.l %d1
    bne .method_failed
    lea 28(%sp),%sp
    rts
.method_failed:
    jsr rust_class_failed
    lea 28(%sp),%sp
    rts

; `abort`, which compiler-builtins calls when it cannot go on, is in
; amiga_core::resident: it fails the current call as a panic does.

module_name:
    .asciz "@NAME@"
id_string:
    .ascii "@NAME@ @VERSION@.@REVISION@ (Rust)"
    .byte 13,10,0
    ; Zero fill: llvm-mc m68k hangs filling one odd byte with NOPs.
    .p2align 1,0

    .globl __amiga_release_hook
    .p2align 1,0
; Resident code has no program end: amiga_sys::exit lists nothing.
__amiga_release_hook:
    .long 1
