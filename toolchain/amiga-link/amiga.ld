ENTRY(_start)

PHDRS {
  image PT_LOAD FLAGS(7);
}

SECTIONS {
  . = 0;
  .text : { KEEP(*(.text.start)) *(.text .text.*) } :image
  .rodata : { *(.rodata .rodata.*) } :image
  /* Unwind tables. std's unwinder finds them through __eh_frame_hdr. */
  .eh_frame_hdr : { __eh_frame_hdr = .; *(.eh_frame_hdr) } :image
  .eh_frame : { KEEP(*(.eh_frame)) } :image
  .gcc_except_table : { *(.gcc_except_table .gcc_except_table.*) } :image
  .data : { *(.data .data.*) } :image
  .bss : { *(.bss .bss.*) *(COMMON) } :image
}
