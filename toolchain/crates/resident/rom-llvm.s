; Cold-start Exec resource resident. Rust initializer installs a RAM resource.
    .globl _start

    .text
_start:
    moveq #-1,%d0
    rts

rom_tag:
    .short 0x4afc
    .long rom_tag,after_tag
    .byte 1,1,8,0             ; RTF_COLDSTART, version 1, NT_RESOURCE, priority 0
    .long module_name,id_string,module_init
after_tag:
    .p2align 1

module_init:
    move.l #module_name,-(%sp)
    jsr rust_rom_init
    adda.l #4,%sp
    move.l %a0,%d0              ; C returns the resource pointer in A0; InitResident reads D0
    rts

module_name:
    .asciz "@NAME@"
id_string:
    .ascii "@NAME@ 1.0 (Rust resource)"
    .byte 13,10,0
    .p2align 1

    .globl __amiga_release_hook
    .p2align 1,0
; Resident code has no program end: amiga_sys::exit lists nothing.
__amiga_release_hook:
    .long 1
