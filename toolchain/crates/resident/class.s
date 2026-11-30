; Private BOOPSI class library. Rust callback supplies superclass and methods.
; Generated output name replaces @NAME@ before assembly.
    machine 68000
    xdef _start
    xref rust_library_init,rust_library_open,rust_library_close
    xref rust_library_expunge,rust_library_value
    xref rust_class_dispatch
    xdef class_dispatch_entry
    xdef abort

    section .text,code
_start:
    moveq #-1,d0
    rts

rom_tag:
    dc.w $4afc
    dc.l rom_tag,after_tag
    dc.b $80,1,9,0
    dc.l module_name,id_string,init_table
after_tag:
    even

init_table:
    dc.l 52
    dc.l function_table
    dc.l 0
    dc.l module_init
function_table:
    dc.l module_open,module_close,module_expunge,module_reserved
    dc.l module_value,-1

module_init:
    move.l d0,a1
    move.b #9,8(a1)
    move.l #module_name,10(a1)
    move.w #1,20(a1)
    clr.w 22(a1)
    move.l #id_string,24(a1)
    clr.l 36(a1)              ; ClassLibrary.cl_Class
    move.l a0,40(a1)          ; loaded segment
    clr.l 44(a1)              ; optional superclass library
    clr.l 48(a1)              ; intuition.library
    move.l a1,-(sp)
    jsr rust_library_init
    move.l (sp)+,a1
    tst.l d0
    bne.s .ready
    movem.l d2/a2,-(sp)
    move.l a1,a2
    moveq #0,d2
    move.w 16(a2),d2
    sub.l d2,a1
    moveq #0,d0
    move.w 18(a2),d0
    add.l d2,d0
    move.l 4.w,a6
    jsr -210(a6)             ; exec FreeMem on rejected initialization
    movem.l (sp)+,d2/a2
    moveq #0,d0
    rts
.ready:
    move.l a1,d0
    rts

module_open:
    move.l a6,-(sp)
    jsr rust_library_open
    move.l (sp)+,a6
    tst.l d0
    beq.s .rejected
    addq.w #1,32(a6)
    bclr #3,14(a6)
    move.l a6,d0
    rts
.rejected:
    moveq #0,d0
    rts

module_close:
    move.l a6,-(sp)
    jsr rust_library_close
    move.l (sp)+,a6
    subq.w #1,32(a6)
    bne.s .still_open
    btst #3,14(a6)
    bne module_expunge
.still_open:
    moveq #0,d0
    rts

module_expunge:
    tst.w 32(a6)
    beq.s .free
    bset #3,14(a6)
    moveq #0,d0
    rts
.free:
    move.l a6,-(sp)
    jsr rust_library_expunge
    move.l (sp)+,a6
    tst.l d0
    beq.s .busy
    movem.l d2-d3/a2/a6,-(sp)
    move.l a6,a2
    move.l 40(a2),d2
    moveq #0,d3
    move.w 16(a2),d3
    moveq #0,d0
    move.w 18(a2),d0
    add.l d0,d3
    move.l a2,a1
    move.l 4.w,a6
    jsr -252(a6)             ; exec Remove
    move.l a2,a1
    moveq #0,d0
    move.w 16(a2),d0
    sub.l d0,a1
    move.l d3,d0
    jsr -210(a6)             ; exec FreeMem
    move.l d2,d0
    movem.l (sp)+,d2-d3/a2/a6
    rts
.busy:
    moveq #0,d0
    rts

module_reserved:
    moveq #0,d0
    rts

module_value:
    move.l a6,-(sp)
    jsr rust_library_value
    addq.l #4,sp
    rts

class_dispatch_entry:
    move.l a6,-(sp)
    move.l a1,-(sp)
    move.l a2,-(sp)
    move.l a0,-(sp)
    jsr rust_class_dispatch
    lea 12(sp),sp
    move.l (sp)+,a6
    rts

abort:
    illegal                    ; compiler-builtins fatal path

module_name:
    dc.b "@NAME@",0
id_string:
    dc.b "@NAME@ 1.0 (Rust stub)",13,10,0
    even
