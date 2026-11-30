; Cold-start Exec resource resident. Rust initializer installs a RAM resource.
    machine 68000
    xdef _start
    xref rust_rom_init

    section .text,code
_start:
    moveq #-1,d0
    rts

rom_tag:
    dc.w $4afc
    dc.l rom_tag,after_tag
    dc.b 1,1,8,0             ; RTF_COLDSTART, version 1, NT_RESOURCE, priority 0
    dc.l module_name,id_string,module_init
after_tag:
    even

module_init:
    pea module_name
    jsr rust_rom_init
    addq.l #4,sp
    rts

module_name:
    dc.b "@NAME@",0
id_string:
    dc.b "@NAME@ 1.0 (Rust resource)",13,10,0
    even
