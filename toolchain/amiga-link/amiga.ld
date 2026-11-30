ENTRY(_start)

PHDRS {
  image PT_LOAD FLAGS(7);
}

SECTIONS {
  . = 0;
  .text : { KEEP(*(.text.start)) *(.text .text.*) } :image
  .rodata : { *(.rodata .rodata.*) } :image
  .data : { *(.data .data.*) } :image
  .bss : { *(.bss .bss.*) *(COMMON) } :image
}
