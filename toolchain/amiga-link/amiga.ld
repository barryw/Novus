ENTRY(_start)

PHDRS {
  image PT_LOAD FLAGS(7);
  /* Data for the custom chips: llvm-amiga-hunk makes this segment a data
     hunk that LoadSeg puts in chip RAM. */
  chip PT_LOAD FLAGS(6);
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
  /* llvm-amiga-hunk rounds the code hunk up to a long: BSS must start on
     one, or a BSS variable straddles the end of the code hunk. */
  . = ALIGN(4);
  .bss : { *(.bss .bss.*) *(COMMON) } :image
  /* A gap, so no address one past the end of the image is a chip address. */
  . = ALIGN(8) + 8;
  .chip : { *(.chip .chip.*) } :chip
}
