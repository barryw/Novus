; Shared Exec library ROMTag and vectors. Rust macro supplies optional hooks.
; Generated output name replaces @NAME@ before assembly.
    .globl _start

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
    .long 44
    .long function_table
    .long 0
    .long module_init
function_table:
    .long module_open,module_close,module_expunge,module_reserved
@LIBRARY_VECTOR_TABLE@

module_init:
    move.l %d0,%a1
    move.b #9,(8,%a1)
    move.l #module_name,(10,%a1)
    move.w #@VERSION@,(20,%a1)
    move.w #@REVISION@,(22,%a1)
    move.l #id_string,(24,%a1)
    move.l %a0,(36,%a1)
    move.l #0,(40,%a1)              ; application-owned state pointer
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

; rust_library_open returns, in A0 as C returns pointers, the base for this
; opener (A6, or a per-opener copy), or 0 to reject. The count rises first so
; memory it allocates cannot expunge the library meanwhile.
module_open:
    move.w (32,%a6),%d0
    add.w #1,%d0
    move.w %d0,(32,%a6)
    move.l %a6,-(%sp)
    move.l %a6,-(%sp)
    jsr rust_library_open
    addq.l #4,%sp
    move.l (%sp)+,%a6
    move.l %a0,%d0
    beq .rejected
    bclr #3,(14,%a6)
    rts
.rejected:
    move.w (32,%a6),%d0
    sub.w #1,%d0
    move.w %d0,(32,%a6)
    moveq #0,%d0
    rts

; rust_library_close returns, in A0, the shared base whose count drops.
module_close:
    move.l %a6,-(%sp)
    move.l %a6,-(%sp)
    jsr rust_library_close
    addq.l #4,%sp
    move.l %a0,%a6
    move.w (32,%a6),%d0
    sub.w #1,%d0
    move.w %d0,(32,%a6)
    bne .still_open
    btst #3,(14,%a6)
    beq .still_open
    jsr module_expunge
    move.l (%sp)+,%a6
    rts
.still_open:
    move.l (%sp)+,%a6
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
    movem.l %d2-%d3/%a2/%a6,-(%sp)
    move.l %a6,%a2
    move.l (36,%a2),%d2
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

module_reserved:
    moveq #0,%d0
    rts

@LIBRARY_VECTOR_BODIES@

module_name:
    .asciz "@NAME@"
id_string:
    .ascii "@NAME@ @VERSION@.@REVISION@ (Novus)"
    .byte 13,10,0
    .p2align 1

    .globl __amiga_release_hook
    .p2align 1,0
; Resident code has no program end: amiga_sys::exit lists nothing.
__amiga_release_hook:
    .long 1
