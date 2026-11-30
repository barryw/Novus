; Shared Exec device ROMTag and vectors. Rust macro supplies optional hooks.
; Generated output name replaces @NAME@ before assembly.
    machine 68000
    xdef _start
    xref rust_device_init,rust_device_open,rust_device_close
    xref rust_device_expunge,rust_device_begin_io,rust_device_abort_io

    section .text,code
_start:
    moveq #-1,d0
    rts

rom_tag:
    dc.w $4afc
    dc.l rom_tag,after_tag
    dc.b $80,1,3,0
    dc.l module_name,id_string,init_table
after_tag:
    even

init_table:
    dc.l 44
    dc.l function_table
    dc.l 0
    dc.l module_init
function_table:
    dc.l module_open,module_close,module_expunge,module_reserved
    dc.l module_begin_io,module_abort_io,-1

module_init:
    move.l d0,a1
    move.b #3,8(a1)
    move.l #module_name,10(a1)
    move.w #1,20(a1)
    clr.w 22(a1)
    move.l #id_string,24(a1)
    move.l a0,36(a1)
    clr.l 40(a1)              ; application-owned state pointer
    move.l a1,-(sp)
    jsr rust_device_init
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
    move.l a6,20(a1)          ; io_Device is available to the Rust hook
    clr.l 24(a1)              ; default single-unit device
    move.l a6,-(sp)
    move.l a1,-(sp)
    move.l d1,-(sp)
    move.l d0,-(sp)
    move.l a1,-(sp)
    move.l a6,-(sp)
    jsr rust_device_open
    lea 16(sp),sp
    move.l (sp)+,a1
    move.l (sp)+,a6
    tst.l d0
    bne.s .rejected
    addq.w #1,32(a6)
    bclr #3,14(a6)
    clr.b 31(a1)              ; IORequest.io_Error
    moveq #0,d0
    rts
.rejected:
    clr.l 20(a1)
    clr.l 24(a1)
    move.b d0,31(a1)
    rts

module_close:
    move.l a6,-(sp)
    move.l a1,-(sp)
    move.l a1,-(sp)
    move.l a6,-(sp)
    jsr rust_device_close
    addq.l #8,sp
    move.l (sp)+,a1
    move.l (sp)+,a6
    clr.l 20(a1)
    clr.l 24(a1)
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
    jsr rust_device_expunge
    move.l (sp)+,a6
    movem.l d2-d3/a2/a6,-(sp)
    move.l a6,a2
    move.l 36(a2),d2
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

module_reserved:
    moveq #0,d0
    rts

module_begin_io:
    move.l a1,-(sp)           ; first Rust/C argument: IORequest pointer
    jsr rust_device_begin_io
    move.l (sp)+,a1
    move.b d0,31(a1)         ; IORequest.io_Error
    btst #0,30(a1)           ; IOF_QUICK
    bne.s .done
    move.l a6,-(sp)
    move.l 4.w,a6
    jsr -378(a6)             ; exec ReplyMsg
    move.l (sp)+,a6
.done:
    rts

module_abort_io:
    move.l a1,-(sp)
    jsr rust_device_abort_io
    addq.l #4,sp
    rts

module_name:
    dc.b "@NAME@",0
id_string:
    dc.b "@NAME@ 1.0 (Rust stub)",13,10,0
    even
