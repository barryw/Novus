; AmigaOS process startup for Rust executables. Linked first.
; Stays 68000-clean so unsupported CPUs exit instead of hitting 68020 code.

    machine 68000

    xdef    _start
    xdef    __amiga_exit
    xdef    abort
    xdef    __amiga_dos_base
    xdef    __amiga_command_line
    xdef    __amiga_command_length
    xdef    __amiga_wb_message
    xdef    __amiga_at_exit
    xdef    __amiga_crash_hook
    xdef    __amiga_stack_base
    xdef    __amiga_trap_handler
    xdef    __amiga_abort_hook
    xdef    __amiga_thread_entry
    xdef    __amiga_thread_leave
    xdef    __amiga_thread_main
    xref    main

STACK_SIZE          equ 65536
STACK_GUARD         equ $DEADC0DE
STACK_GUARD_LONGS   equ 16
RETURN_FAIL         equ 20
MIN_KICKSTART       equ 37
LIB_VERSION         equ 20
ATTN_FLAGS          equ 296
AFB_68020           equ 1
PR_MSG_PORT         equ 92
PR_CLI              equ 172
SM_NUM_ARGS         equ 28
SM_ARG_LIST         equ 36
TC_TRAP_CODE        equ 50
TC_SP_LOWER         equ 58
TC_SP_UPPER         equ 62
TC_USER_DATA        equ 88
CONTROL_STACK_POINTER equ 24
TRAP_REGISTERS      equ 60
EXEC_THIS_TASK      equ 276
EXEC_ID_NEST        equ 294
EXEC_TD_NEST        equ 295
EXEC_TASK_TRAP_CODE equ 304
CRASH_TRAP          equ 0
CRASH_PC            equ 4
CRASH_FAULT         equ 8
CRASH_REGISTERS     equ 12
CRASH_SR            equ 76
CRASH_FORMAT        equ 78
CRASH_STACK_COUNT   equ 80
CRASH_STACK         equ 84
CRASH_STACK_LONGS   equ 256
CRASH_SIZE          equ CRASH_STACK+CRASH_STACK_LONGS*4
LVO_CURRENT_DIR     equ -126
LVO_FORBID          equ -132
LVO_ALLOC_MEM       equ -198
LVO_FREE_MEM        equ -210
LVO_FIND_TASK       equ -294
LVO_GET_MSG         equ -372
LVO_REPLY_MSG       equ -378
LVO_WAIT_PORT       equ -384
LVO_CLOSE_LIBRARY   equ -414
LVO_TYPE_OF_MEM     equ -534
LVO_OPEN_LIBRARY    equ -552
LVO_STACK_SWAP      equ -732

    section .text,code

_start:
    movem.l d2-d7/a2-a6,-(sp)
    ifd HANDLER_MODE
    clr.l   __amiga_command_length
    clr.l   __amiga_command_line
    else
    move.l  d0,__amiga_command_length
    move.l  a0,__amiga_command_line
    endif
    moveq   #RETURN_FAIL,d7
    move.l  4.w,a6

    ; Workbench waits for this message, so collect it before anything can fail.
    sub.l   a1,a1
    jsr     LVO_FIND_TASK(a6)
    move.l  d0,a2
    ifnd HANDLER_MODE
    tst.l   PR_CLI(a2)
    bne.s   .check_system
    lea     PR_MSG_PORT(a2),a0
    jsr     LVO_WAIT_PORT(a6)
    lea     PR_MSG_PORT(a2),a0
    jsr     LVO_GET_MSG(a6)
    move.l  d0,__amiga_wb_message
    endif

.check_system:
    btst    #AFB_68020,ATTN_FLAGS+1(a6)
    beq     return_to_dos
    cmp.w   #MIN_KICKSTART,LIB_VERSION(a6)
    blo     return_to_dos

    lea     dos_name,a1
    moveq   #MIN_KICKSTART,d0
    jsr     LVO_OPEN_LIBRARY(a6)
    move.l  d0,__amiga_dos_base
    beq     return_to_dos

    move.l  #STACK_SIZE,d0
    moveq   #0,d1
    jsr     LVO_ALLOC_MEM(a6)
    tst.l   d0
    beq     close_dos

    lea     stack_swap,a0
    move.l  d0,__amiga_stack_base
    move.l  d0,(a0)
    ; std checks these words at exit. A damaged guard means the stack overflowed.
    move.l  d0,a1
    moveq   #STACK_GUARD_LONGS-1,d1
.fill_guard:
    move.l  #STACK_GUARD,(a1)+
    dbra    d1,.fill_guard
    add.l   #STACK_SIZE,d0
    move.l  d0,4(a0)
    move.l  d0,8(a0)
    move.l  d0,stack_top
    jsr     LVO_STACK_SWAP(a6)

    ; System trap handlers live in ROM. A handler in RAM is a debugger, so it stays in charge.
    move.l  a2,this_task
    move.l  TC_TRAP_CODE(a2),d2
    cmp.l   EXEC_TASK_TRAP_CODE(a6),d2
    beq.s   .install_trap
    move.l  d2,a1
    jsr     LVO_TYPE_OF_MEM(a6)
    tst.l   d0
    bne.s   .trap_ready

.install_trap:
    move.l  d2,original_trap_code
    move.l  #__amiga_trap_handler,TC_TRAP_CODE(a2)

.trap_ready:
    ; Workbench programs run from their own drawer. Workbench keeps ownership of the lock.
    move.l  __amiga_wb_message,d0
    beq.s   .run_main
    move.l  d0,a0
    tst.l   SM_NUM_ARGS(a0)
    ble.s   .run_main
    move.l  SM_ARG_LIST(a0),d0
    beq.s   .run_main
    move.l  d0,a0
    move.l  (a0),d1
    move.l  __amiga_dos_base,a6
    jsr     LVO_CURRENT_DIR(a6)
    move.l  d0,original_directory
    move.l  #1,directory_changed

.run_main:
    ; std reads the command line from the globals above, so argc and argv are empty.
    clr.l   -(sp)
    clr.l   -(sp)
    jsr     main

finish:
    move.l  d0,d7
    move.l  stack_top,sp
    ; Shell commands share the Shell's process, so the handler must not outlive them.
    move.l  original_trap_code,d0
    beq.s   .trap_restored
    move.l  this_task,a0
    move.l  d0,TC_TRAP_CODE(a0)

.trap_restored:
    ; std registers this hook so it can release tracked memory and locks.
    move.l  __amiga_at_exit,d0
    beq.s   .restore_directory
    move.l  d0,a0
    jsr     (a0)

.restore_directory:
    tst.l   directory_changed
    beq.s   .release_stack
    move.l  __amiga_dos_base,a6
    move.l  original_directory,d1
    jsr     LVO_CURRENT_DIR(a6)

.release_stack:
    move.l  4.w,a6
    lea     stack_swap,a0
    jsr     LVO_STACK_SWAP(a6)
    move.l  __amiga_stack_base,a1
    move.l  #STACK_SIZE,d0
    jsr     LVO_FREE_MEM(a6)

close_dos:
    move.l  __amiga_dos_base,a1
    jsr     LVO_CLOSE_LIBRARY(a6)

return_to_dos:
    move.l  __amiga_wb_message,d0
    beq.s   .exit
    ; Forbid stays active so Workbench cannot unload this code before it returns.
    jsr     LVO_FORBID(a6)
    move.l  __amiga_wb_message,a1
    jsr     LVO_REPLY_MSG(a6)

.exit:
    move.l  d7,d0
    movem.l (sp)+,d2-d7/a2-a6
    rts

; extern "C" fn __amiga_exit(code: i32) -> !
__amiga_exit:
    move.l  4(sp),d0
    bra     finish

; Referenced by compiler_builtins. std's hook ends the thread if this is not the main task.
abort:
    move.l  __amiga_abort_hook,d0
    beq.s   .main_task
    move.l  d0,a0
    jsr     (a0)
.main_task:
    moveq   #RETURN_FAIL,d0
    bra     finish

; DOS starts each std thread here. std receives the stack pointer that ends the thread.
__amiga_thread_entry:
    movem.l d2-d7/a2-a6,-(sp)
    move.l  sp,d0
    move.l  d0,-(sp)
    move.l  __amiga_thread_main,a0
    jsr     (a0)
    addq.l  #4,sp
thread_return:
    movem.l (sp)+,d2-d7/a2-a6
    moveq   #0,d0
    rts

; extern "C" fn __amiga_thread_leave(stack_pointer: u32) -> !
__amiga_thread_leave:
    move.l  4(sp),sp
    bra.s   thread_return

; exec enters here in supervisor mode with the vector number above the exception frame.
; Faults that cannot be reported safely go to the handler that was installed before us.
__amiga_trap_handler:
    btst    #5,4(sp)
    bne.s   .chain
    tst.l   __amiga_crash_hook
    beq.s   .chain
    movem.l d0-d7/a0-a6,-(sp)
    moveq   #0,d0
    moveq   #0,d1
    move.b  TRAP_REGISTERS+10(sp),d0
    lsr.b   #4,d0
    lea     frame_sizes(pc),a0
    move.b  0(a0,d0.w),d1
    beq.s   .restore_and_chain
    move.l  4.w,a6
    move.l  EXEC_THIS_TASK(a6),a5
    move.l  crash_task,d2
    beq.s   .capture
    ; Another thread crashed first. Keep its report and just stop this one.
    cmp.l   a5,d2
    bne     .leave_supervisor
.restore_and_chain:
    movem.l (sp)+,d0-d7/a0-a6
.chain:
    move.l  original_trap_code,-(sp)
    rts

.capture:
    move.l  a5,crash_task
    lea     __amiga_crash,a1
    move.l  sp,a0
    lea     CRASH_REGISTERS(a1),a2
    moveq   #TRAP_REGISTERS/4-1,d2
.copy_registers:
    move.l  (a0)+,(a2)+
    dbra    d2,.copy_registers
    ; A0 now points at the vector number.
    move.l  (a0),CRASH_TRAP(a1)
    move.w  4(a0),CRASH_SR(a1)
    move.l  6(a0),CRASH_PC(a1)
    move.w  d0,CRASH_FORMAT(a1)
    cmp.b   #2,d0
    bne.s   .not_format_2
    ; Format 2 stacks the next PC and holds the faulting instruction's address.
    move.l  12(a0),CRASH_PC(a1)
    bra.s   .frame_read
.not_format_2:
    cmp.b   #4,d0
    bne.s   .not_format_4
    move.l  12(a0),CRASH_FAULT(a1)
    bra.s   .frame_read
.not_format_4:
    cmp.b   #7,d0
    bne.s   .not_format_7
    move.l  24(a0),CRASH_FAULT(a1)
    bra.s   .frame_read
.not_format_7:
    cmp.b   #$A,d0
    beq.s   .bus_fault
    cmp.b   #$B,d0
    bne.s   .frame_read
.bus_fault:
    move.l  20(a0),CRASH_FAULT(a1)

.frame_read:
    ; Recovery reuses the stack, so keep a copy of the words at the fault.
    move.l  usp,a0
    move.l  a0,CRASH_REGISTERS+15*4(a1)
    lea     CRASH_STACK(a1),a2
    moveq   #0,d3
    move.l  TC_SP_UPPER(a5),d4
    move.l  a0,d5
    cmp.l   TC_SP_LOWER(a5),d5
    blo.s   .stack_copied
    btst    #0,d5
    bne.s   .stack_copied
.copy_stack:
    move.l  a0,d5
    addq.l  #4,d5
    cmp.l   d4,d5
    bhi.s   .stack_copied
    cmp.w   #CRASH_STACK_LONGS,d3
    bhs.s   .stack_copied
    move.l  (a0)+,(a2)+
    addq.w  #1,d3
    bra.s   .copy_stack
.stack_copied:
    move.l  d3,CRASH_STACK_COUNT(a1)

.leave_supervisor:
    ; Discard the frame so RTE cannot retry the faulting access.
    lea     TRAP_REGISTERS+4(sp),sp
    add.l   d1,sp
    ; A thread must keep the entry frame that returns it to DOS.
    move.l  stack_top,a0
    cmp.l   this_task,a5
    beq.s   .recovery_stack
    move.l  TC_USER_DATA(a5),a0
    move.l  CONTROL_STACK_POINTER(a0),a0
.recovery_stack:
    move.l  a0,usp
    tst.b   EXEC_ID_NEST(a6)
    bmi.s   .interrupts_enabled
    move.b  #-1,EXEC_ID_NEST(a6)
    move.w  #$C000,$DFF09A
.interrupts_enabled:
    move.b  #-1,EXEC_TD_NEST(a6)
    clr.w   -(sp)
    pea     crash_resume(pc)
    clr.w   -(sp)
    rte

crash_resume:
    ; Only the first crashing task gets a report. Others pass null.
    move.l  4.w,a0
    move.l  EXEC_THIS_TASK(a0),d0
    moveq   #0,d1
    cmp.l   crash_task,d0
    bne.s   .call_hook
    move.l  #__amiga_crash,d1
.call_hook:
    move.l  d1,-(sp)
    move.l  __amiga_crash_hook,a0
    jsr     (a0)
    moveq   #RETURN_FAIL,d0
    bra     finish

; Exception frame sizes by format. Zero marks a format this handler cannot unwind.
frame_sizes:
    dc.b    8,0,12,12,16,0,0,60,0,20,32,92,0,0,0,0

dos_name:
    dc.b    "dos.library",0
    even

    section .bss,bss

__amiga_dos_base:
    ds.l    1
__amiga_command_line:
    ds.l    1
__amiga_command_length:
    ds.l    1
__amiga_wb_message:
    ds.l    1
__amiga_at_exit:
    ds.l    1
stack_swap:
    ds.l    3
__amiga_stack_base:
    ds.l    1
stack_top:
    ds.l    1
original_directory:
    ds.l    1
directory_changed:
    ds.l    1
this_task:
    ds.l    1
original_trap_code:
    ds.l    1
crash_task:
    ds.l    1
__amiga_crash_hook:
    ds.l    1
__amiga_abort_hook:
    ds.l    1
__amiga_thread_main:
    ds.l    1
__amiga_crash:
    ds.b    CRASH_SIZE
