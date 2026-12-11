; AmigaOS process startup for Rust executables. Linked first.
; Stays 68000-clean so unsupported CPUs exit instead of hitting 68020 code.


    .globl    _start
    .globl    __amiga_exit
    .globl    abort
    .globl    __amiga_dos_base
    .globl    __amiga_command_line
    .globl    __amiga_command_length
    .globl    __amiga_wb_message
    .globl    __amiga_at_exit
    .globl    __amiga_register_exit_handlers
    .globl    __amiga_crash_hook
    .globl    __amiga_stack_base
    .globl    __amiga_no_divide64
    .globl    __amiga_trap_handler
    .globl    __amiga_abort_hook
    .globl    __amiga_thread_entry
    .globl    __amiga_thread_leave
    .globl    __amiga_rebase_metadata
    .globl    __amiga_main_task
    .globl    __amiga_tls_destructor_hook
    .globl    __amiga_tls_cleanup_hook
    .globl    __amiga_release_hook
    .globl    __amiga_startup_refusal

    ; STACK_SIZE comes from the linker: `--stack=BYTES`, or its default.
    .set STACK_GUARD, 0xDEADC0DE
    .set STACK_GUARD_LONGS, 16
    .set RETURN_FAIL, 20
    .set MAX_RELEASE_ENTRIES, 16
    .set MIN_KICKSTART, 37
    .set LIB_VERSION, 20
    .set ATTN_FLAGS, 296
    .set AFB_68020, 1
    .set AFB_68060, 7
    .set PR_MSG_PORT, 92
    .set PR_CLI, 172
    .set SM_NUM_ARGS, 28
    .set SM_ARG_LIST, 36
    .set TC_TRAP_CODE, 50
    .set TC_SP_LOWER, 58
    .set TC_SP_UPPER, 62
    .set TC_USER_DATA, 88
    .set CONTROL_STACK_POINTER, 24
    .set CONTROL_ENTRY, 28
    .set MAX_EXIT_HANDLERS, 8
    .set TRAP_REGISTERS, 60
    .set EXEC_THIS_TASK, 276
    .set EXEC_ID_NEST, 294
    .set EXEC_TD_NEST, 295
    .set EXEC_TASK_TRAP_CODE, 304
    .set CRASH_TRAP, 0
    .set CRASH_PC, 4
    .set CRASH_FAULT, 8
    .set CRASH_REGISTERS, 12
    .set CRASH_SR, 76
    .set CRASH_FORMAT, 78
    .set CRASH_STACK_COUNT, 80
    .set CRASH_STACK, 84
    .set CRASH_STACK_LONGS, 256
    .set CRASH_SIZE, CRASH_STACK+CRASH_STACK_LONGS*4
    .set LVO_CURRENT_DIR, -126
    .set LVO_OUTPUT, -60
    .set LVO_WRITE, -48
    .set LVO_FORBID, -132
    .set LVO_ENABLE, -126
    .set LVO_PERMIT, -138
    .set LVO_WAIT, -318
    .set LVO_ALLOC_MEM, -198
    .set LVO_FREE_MEM, -210
    .set LVO_FIND_TASK, -294
    .set LVO_PUT_MSG, -366
    .set LVO_GET_MSG, -372
    .set LVO_REPLY_MSG, -378
    .set LVO_WAIT_PORT, -384
    .set LVO_CLOSE_LIBRARY, -414
    .set LVO_TYPE_OF_MEM, -534
    .set LVO_OPEN_LIBRARY, -552
    .set LVO_STACK_SWAP, -732
.set LVO_CACHE_CLEAR_U, -636
    .set LN_NAME, 10
    .set DP_PORT, 4
    .set DP_RES1, 12
    .set DP_RES2, 16
    .set ERROR_NO_FREE_STORE, 103
    .set ERROR_FILE_NOT_OBJECT, 121
    .set ERROR_OBJECT_IN_USE, 202

    .text

_start:
    ; AmigaDOS aligns each hunk to eight bytes. Data that needs more is in a
    ; hunk of its own with room after it (llvm-amiga-hunk): move the data up
    ; to its alignment and correct the addresses that point into it.
    movem.l %d0-%d7/%a0-%a6,-(%sp)
    ; A loaded program starts once: its statics keep what the first run left
    ; (std's arguments among them) and nothing sets them up again. A second
    ; start from the same segments, as a Resident added with FORCE gives, or
    ; a handler image that two DOS units share, ends here. One instruction,
    ; so two tasks cannot both see it clear.
    lea     __amiga_started,%a5
    bset    #0,(%a5)
    bne     .second_start
    lea     __amiga_rebase_metadata,%a5
    move.l  (%a5),%d1
    beq     .start_in_place
    move.l  4(%a5),%a1
    ; Only a hunk on eight bytes is sure to have the room.
    move.l  %a1,%d2
    and.l   #7,%d2
    bne     .rebase_failed
    move.l  %a1,%d2
    neg.l   %d2
    sub.l   #1,%d1
    and.l   %d1,%d2
    beq     .rebase_done
    ; Backwards, as the data moves up over itself.
    move.l  8(%a5),%d0
    lea     (0,%a1,%d0.l),%a0
    lea     (0,%a0,%d2.l),%a2
    lsr.l   #2,%d0
.move_data:
    move.l  -(%a0),-(%a2)
    sub.l   #1,%d0
    bne     .move_data
    ; The table lists addresses in the image, then addresses in the data.
    lea     _start(%pc),%a3
    move.l  12(%a5),%d0
    lea     (0,%a3,%d0.l),%a0
    move.l  16(%a5),%d1
    beq     .image_corrected
.correct_image:
    move.l  (%a0)+,%d0
    add.l   %d2,(0,%a3,%d0.l)
    sub.l   #1,%d1
    bne     .correct_image
.image_corrected:
    adda.l  %d2,%a1
    move.l  20(%a5),%d1
    beq     .data_corrected
.correct_data:
    move.l  (%a0)+,%d0
    add.l   %d2,(0,%a1,%d0.l)
    sub.l   #1,%d1
    bne     .correct_data
.data_corrected:
    ; Some of the addresses are in instructions. Before 2.04 the program
    ; stops at the version check below, without running them.
    move.l  4,%a6
    cmpi.w  #MIN_KICKSTART,(LIB_VERSION,%a6)
    bcs     .rebase_done
    jsr     (LVO_CACHE_CLEAR_U,%a6)
.rebase_done:
    ; A program run again from this segment list finds its data in place.
    move.l  #0,(%a5)
    bra     .start_in_place
.second_start:
    lea     second_start_error,%a4
    move.l  #second_start_error_end-second_start_error,%d4
    move.l  #ERROR_OBJECT_IN_USE,%d5
    bra     .start_failed
.rebase_failed:
    lea     rebase_error,%a4
    move.l  #rebase_error_end-rebase_error,%d4
    move.l  #ERROR_FILE_NOT_OBJECT,%d5
.start_failed:
    move.l  4,%a6
    lea     dos_name,%a1
    moveq   #MIN_KICKSTART,%d0
    jsr     (LVO_OPEN_LIBRARY,%a6)
    move.l  %d0,%a5
    beq     .reply_failed_start
    move.l  %d0,%a6
    jsr     (LVO_OUTPUT,%a6)
    move.l  %d0,%d1
    beq     .close_failed_dos
    move.l  %a4,%d2
    move.l  %d4,%d3
    jsr     (LVO_WRITE,%a6)
.close_failed_dos:
    move.l  4,%a6
    move.l  %a5,%a1
    jsr     (LVO_CLOSE_LIBRARY,%a6)
.reply_failed_start:
    .ifdef HANDLER_MODE
    move.l  %d5,%d1
    jsr     refuse_startup
    .else
    move.l  4,%a6
    move.l  #0,%a1
    jsr     (LVO_FIND_TASK,%a6)
    move.l  %d0,%a2
    cmpi.l  #0,(PR_CLI,%a2)
    bne     .failed_return
    lea     (PR_MSG_PORT,%a2),%a0
    jsr     (LVO_WAIT_PORT,%a6)
    lea     (PR_MSG_PORT,%a2),%a0
    jsr     (LVO_GET_MSG,%a6)
    move.l  %d0,%a1
    jsr     (LVO_REPLY_MSG,%a6)
    .endif
.failed_return:
    movem.l (%sp)+,%d0-%d7/%a0-%a6
    moveq   #RETURN_FAIL,%d0
    rts
.start_in_place:
    movem.l (%sp)+,%d0-%d7/%a0-%a6
.real_start:
    movem.l %d2-%d7/%a2-%a6,-(%sp)
    .ifdef HANDLER_MODE
    move.l #0,__amiga_command_length
    move.l #0,__amiga_command_line
    ; Until the program takes DOS's ACTION_STARTUP packet, an end refuses
    ; it with this error (return_to_dos).
    move.l #ERROR_FILE_NOT_OBJECT,__amiga_startup_refusal
    .else
    move.l  %d0,__amiga_command_length
    move.l  %a0,__amiga_command_line
    .endif
    moveq   #RETURN_FAIL,%d7
    move.l  4,%a6

    ; Workbench waits for this message, so collect it before anything can fail.
    move.l #0,%a1
    jsr     (LVO_FIND_TASK,%a6)
    move.l  %d0,%a2
    .ifndef HANDLER_MODE
    cmpi.l #0,(PR_CLI,%a2)
    bne   .check_system
    lea     (PR_MSG_PORT,%a2),%a0
    jsr     (LVO_WAIT_PORT,%a6)
    lea     (PR_MSG_PORT,%a2),%a0
    jsr     (LVO_GET_MSG,%a6)
    move.l  %d0,__amiga_wb_message
    .endif

.check_system:
    btst    #AFB_68020,(ATTN_FLAGS+1,%a6)
    beq     return_to_dos
    ; The 68060 lacks the 64/32 divide that int-divide.s uses.
    btst    #AFB_68060,(ATTN_FLAGS+1,%a6)
    sne     %d0
    move.b  %d0,__amiga_no_divide64
    cmpi.w #MIN_KICKSTART,(LIB_VERSION,%a6)
    bcs     return_to_dos

    lea     dos_name,%a1
    moveq   #MIN_KICKSTART,%d0
    jsr     (LVO_OPEN_LIBRARY,%a6)
    move.l  %d0,__amiga_dos_base
    beq     return_to_dos

    .ifdef HANDLER_MODE
    move.l  #ERROR_NO_FREE_STORE,__amiga_startup_refusal
    .endif
    move.l  #STACK_SIZE,%d0
    moveq   #0,%d1
    jsr     (LVO_ALLOC_MEM,%a6)
    cmpi.l #0,%d0
    beq     close_dos

    lea     stack_swap,%a0
    move.l  %d0,__amiga_stack_base
    move.l  %d0,(%a0)
    ; std checks these words at exit. A damaged guard means the stack overflowed.
    move.l  %d0,%a1
    moveq   #STACK_GUARD_LONGS-1,%d1
.fill_guard:
    move.l  #STACK_GUARD,(%a1)+
    sub.w #1,%d1
    cmpi.w #-1,%d1
    bne .fill_guard
    add.l   #STACK_SIZE,%d0
    move.l  %d0,(4,%a0)
    move.l  %d0,(8,%a0)
    move.l  %d0,stack_top
    jsr     (LVO_STACK_SWAP,%a6)

    ; System trap handlers live in ROM. A handler in RAM is a debugger, so it stays in charge.
    move.l  %a2,this_task
    move.l  (TC_TRAP_CODE,%a2),%d2
    cmp.l   (EXEC_TASK_TRAP_CODE,%a6),%d2
    beq   .install_trap
    move.l  %d2,%a1
    jsr     (LVO_TYPE_OF_MEM,%a6)
    cmpi.l #0,%d0
    bne   .trap_ready

.install_trap:
    move.l  %d2,original_trap_code
    move.l  #__amiga_trap_handler,(TC_TRAP_CODE,%a2)

.trap_ready:
    ; Workbench programs run from their own drawer. Workbench keeps ownership of the lock.
    move.l  __amiga_wb_message,%d0
    beq   .run_main
    move.l  %d0,%a0
    cmpi.l #0,(SM_NUM_ARGS,%a0)
    ble   .run_main
    move.l  (SM_ARG_LIST,%a0),%d0
    beq   .run_main
    move.l  %d0,%a0
    move.l  (%a0),%d1
    move.l  __amiga_dos_base,%a6
    jsr     (LVO_CURRENT_DIR,%a6)
    move.l  %d0,original_directory
    move.l  #1,directory_changed

.run_main:
    ; finish gives back any Forbid or Disable the program ends inside.
    move.l  4,%a0
    move.b  (EXEC_ID_NEST,%a0),start_nest
    move.b  (EXEC_TD_NEST,%a0),start_nest+1
    .ifdef HANDLER_MODE
    ; The program's statics are used from here: a later failure leaves the
    ; image to this start alone.
    lea     __amiga_started,%a0
    bset    #1,(%a0)
    .endif
    ; std reads the command line from the globals above, so argc and argv are empty.
    move.l #0,-(%sp)
    move.l #0,-(%sp)
    jsr     main

finish:
    move.l  %d0,%d7
    ; The program ends on its main task only. Another task that gets here
    ; (an exit or a panic in a process the program started without std) is
    ; offered to the abort handlers, which end a task they own; one that
    ; nobody owns waits for ever rather than ending the program on its stack.
    move.l  4,%a6
    move.l  (EXEC_THIS_TASK,%a6),%d0
    lea     this_task,%a0
    cmp.l   (%a0),%d0
    beq     .main_finish
    move.l  exit_handler_count,%d6
    beq     .park_task
    lea     exit_handlers,%a5
.offer_task:
    move.l  8(%a5),%a0
    jsr     (%a0)
    adda.l  #12,%a5
    sub.l   #1,%d6
    bne     .offer_task
.park_task:
    move.l  4,%a6
    moveq   #0,%d0
    jsr     (LVO_WAIT,%a6)
    bra     .park_task
.main_finish:
    move.l  stack_top,%sp
    ; A Shell command runs in the Shell's process: one that ends inside
    ; Forbid or Disable (a panic, exit or Ctrl-C within a guard's scope, or
    ; a forgotten guard) would leave the Shell there. Each is given back
    ; through exec: Disable here, before anything below waits; Forbid once
    ; what the program still holds is released (.legacy_exit).
    move.l  4,%a6
.give_back_disable:
    lea     start_nest,%a0
    move.b  (EXEC_ID_NEST,%a6),%d0
    cmp.b   (%a0),%d0
    ble     .nesting_given_back
    jsr     (LVO_ENABLE,%a6)
    bra     .give_back_disable
.nesting_given_back:
    ; Shell commands share the Shell's process, so the handler must not outlive them.
    move.l  original_trap_code,%d0
    beq   .trap_restored
    move.l  this_task,%a0
    move.l  %d0,(TC_TRAP_CODE,%a0)

.trap_restored:
    ; Quiesce every std instance before any instance releases shared resources.
    move.l  exit_handler_count,%d6
    beq     .release_compact
    lea     exit_handlers,%a5
.quiesce_handlers:
    move.l  (%a5),%a0
    jsr     (%a0)
    adda.l  #12,%a5
    sub.l   #1,%d6
    bne     .quiesce_handlers
    ; All std copies are alive while process-wide TLS destructors run.
    move.l  __amiga_tls_destructor_hook,%d0
    beq     .cleanup_start
    move.l  %d0,%a0
    jsr     (%a0)
.cleanup_start:
    ; What the program still holds goes while the threads are stopped and
    ; before std frees the heap that some of it may use.
    jsr     release_resources
    ; Reverse order restores nested tc_UserData ownership on the main task.
    move.l  exit_handler_count,%d6
.cleanup_handlers:
    suba.l  #12,%a5
    move.l  4(%a5),%a0
    jsr     (%a0)
    sub.l   #1,%d6
    bne     .cleanup_handlers
    bra     .legacy_exit

.release_compact:
    ; Without std, before the runtime's exit callback frees the heap.
    jsr     release_resources

.legacy_exit:
    .ifndef HANDLER_MODE
    ; A lock on the DOS list holds a Forbid of its own: LockDosList
    ; forbids, and UnLockDosList, called above for one still held, permits.
    ; Given back before that, the program's Forbids would be permitted twice,
    ; leaving TDNestCnt below where it started, so that the process's next
    ; Forbid (exec's own in CloseLibrary or ObtainSemaphore among them)
    ; forbids nothing. A DOS handler is its own process, started by DOS: it
    ; ends inside Forbid on purpose, so that no packet reaches its port
    ; between the last one it drains and the end of the process.
    move.l  4,%a6
.give_back_forbid:
    lea     start_nest,%a0
    move.b  (EXEC_TD_NEST,%a6),%d0
    cmp.b   (1,%a0),%d0
    ble     .forbid_given_back
    jsr     (LVO_PERMIT,%a6)
    bra     .give_back_forbid
.forbid_given_back:
    .endif
    move.l  __amiga_tls_cleanup_hook,%d0
    beq     .legacy_callback
    move.l  %d0,%a0
    jsr     (%a0)
.legacy_callback:
    move.l  __amiga_at_exit,%d0
    beq   .restore_directory
    move.l  %d0,%a0
    jsr     (%a0)

.restore_directory:
    cmpi.l #0,directory_changed
    beq   .release_stack
    move.l  __amiga_dos_base,%a6
    move.l  original_directory,%d1
    jsr     (LVO_CURRENT_DIR,%a6)

.release_stack:
    move.l  4,%a6
    lea     stack_swap,%a0
    jsr     (LVO_STACK_SWAP,%a6)
    move.l  __amiga_stack_base,%a1
    move.l  #STACK_SIZE,%d0
    jsr     (LVO_FREE_MEM,%a6)

close_dos:
    move.l  __amiga_dos_base,%a1
    jsr     (LVO_CLOSE_LIBRARY,%a6)

return_to_dos:
    .ifdef HANDLER_MODE
    ; DOS waits for the answer to ACTION_STARTUP. A start that ends before
    ; the program took the packet refuses it.
    move.l  __amiga_startup_refusal,%d1
    beq     .exit
    ; Ended before main, it used none of the image's statics, so another
    ; start may run from it. No static is read once one may.
    lea     __amiga_started,%a0
    btst    #1,(%a0)
    bne     .image_used
    bclr    #0,(%a0)
.image_used:
    jsr     refuse_startup
    .else
    move.l  __amiga_wb_message,%d0
    beq   .exit
    ; Forbid stays active so Workbench cannot unload this code before it returns.
    jsr     (LVO_FORBID,%a6)
    move.l  __amiga_wb_message,%a1
    jsr     (LVO_REPLY_MSG,%a6)
    .endif

.exit:
    move.l  %d7,%d0
    movem.l (%sp)+,%d2-%d7/%a2-%a6
    rts

; Drops what the program still holds (amiga_sys::exit). The slot is zero
; when nothing was listed. A fault while releasing ends the program again and
; comes back here; each state is unlisted before it is dropped, so the next
; entry goes on with the rest. Entries are limited in case the list is broken.
release_resources:
    move.l  __amiga_release_hook,%d0
    cmpi.l  #1,%d0
    bls     .release_done
    cmpi.l  #MAX_RELEASE_ENTRIES,release_entries
    bcc     .release_done
    move.l  release_entries,%d1
    add.l   #1,%d1
    move.l  %d1,release_entries
    movem.l %d0-%d7/%a0-%a6,-(%sp)
    move.l  %d0,%a0
    jsr     (%a0)
    movem.l (%sp)+,%d0-%d7/%a0-%a6
.release_done:
    rts

    .ifdef HANDLER_MODE
; Answers the ACTION_STARTUP packet DOS sent this handler as ReplyPkt
; would, with exec alone, as dos.library may not be open: DOSFALSE, the
; error in D1, and this process's port as the packet's. DOS waits for the
; answer and takes DOSFALSE as a start that failed.
refuse_startup:
    movem.l %d2/%a2/%a6,-(%sp)
    move.l  %d1,%d2
    move.l  4,%a6
    move.l  #0,%a1
    jsr     (LVO_FIND_TASK,%a6)
    move.l  %d0,%a2
    adda.l  #PR_MSG_PORT,%a2
    move.l  %a2,%a0
    jsr     (LVO_WAIT_PORT,%a6)
    move.l  %a2,%a0
    jsr     (LVO_GET_MSG,%a6)
    move.l  %d0,%a1
    move.l  (LN_NAME,%a1),%a0
    move.l  #0,(DP_RES1,%a0)
    move.l  %d2,(DP_RES2,%a0)
    move.l  (DP_PORT,%a0),%d0
    move.l  %a2,(DP_PORT,%a0)
    move.l  %d0,%a0
    jsr     (LVO_PUT_MSG,%a6)
    movem.l (%sp)+,%d2/%a2/%a6
    rts
    .endif

; extern "C" fn __amiga_exit(code: i32) -> !
__amiga_exit:
    move.l  4(%sp),%d0
    bra     finish

; Referenced by compiler_builtins. std's hook ends the thread if this is not the main task.
abort:
    move.l  exit_handler_count,%d6
    beq     .legacy_abort
    lea     exit_handlers,%a5
.abort_handlers:
    move.l  8(%a5),%a0
    jsr     (%a0)
    adda.l  #12,%a5
    sub.l   #1,%d6
    bne     .abort_handlers
.legacy_abort:
    move.l  __amiga_abort_hook,%d0
    beq   .main_task
    move.l  %d0,%a0
    jsr     (%a0)
.main_task:
    moveq   #RETURN_FAIL,%d0
    bra     finish

; DOS starts each std thread here. std receives the stack pointer that ends the thread.
__amiga_thread_entry:
    movem.l %d2-%d7/%a2-%a6,-(%sp)
    move.l  %sp,%d2
    move.l  4,%a6
    suba.l  %a1,%a1
    jsr     (LVO_FIND_TASK,%a6)
    move.l  %d0,%a2
    adda.l  #PR_MSG_PORT,%a2
    move.l  %a2,%a0
    jsr     (LVO_WAIT_PORT,%a6)
    move.l  %a2,%a0
    jsr     (LVO_GET_MSG,%a6)
    move.l  %d0,%a2
    move.l  (CONTROL_ENTRY,%a2),%a0
    move.l  %a2,-(%sp)
    move.l  %d2,-(%sp)
    jsr     (%a0)
    adda.l  #8,%sp
thread_return:
    movem.l (%sp)+,%d2-%d7/%a2-%a6
    moveq   #0,%d0
    rts

; extern "C" fn __amiga_thread_leave(stack_pointer: u32) -> !
__amiga_thread_leave:
    move.l  4(%sp),%sp
    bra   thread_return

; extern "C" fn __amiga_register_exit_handlers(quiesce, cleanup, abort_worker) -> bool
; Caller holds Exec Forbid while appending this triplet.
__amiga_register_exit_handlers:
    movem.l %d2/%a2,-(%sp)
    move.l  exit_handler_count,%d2
    cmpi.l  #MAX_EXIT_HANDLERS,%d2
    bcc     .exit_handler_full
    lea     exit_handlers,%a2
    move.l  %d2,%d0
    lsl.l   #1,%d0
    add.l   %d2,%d0
    lsl.l   #2,%d0
    adda.l  %d0,%a2
    move.l  12(%sp),(%a2)
    move.l  16(%sp),4(%a2)
    move.l  20(%sp),8(%a2)
    add.l   #1,%d2
    move.l  %d2,exit_handler_count
    moveq   #1,%d0
    bra     .exit_handler_done
.exit_handler_full:
    moveq   #0,%d0
.exit_handler_done:
    movem.l (%sp)+,%d2/%a2
    rts

; exec enters here in supervisor mode with the vector number above the exception frame.
; Faults that cannot be reported safely go to the handler that was installed before us.
__amiga_trap_handler:
    btst    #5,4(%sp)
    bne   .chain
    cmpi.l #0,__amiga_crash_hook
    beq   .chain
    movem.l %d0-%d7/%a0-%a6,-(%sp)
    moveq   #0,%d0
    moveq   #0,%d1
    move.b  TRAP_REGISTERS+10(%sp),%d0
    lsr.b   #4,%d0
    lea     frame_sizes(%pc),%a0
    move.b  (0,%a0,%d0.w),%d1
    beq   .restore_and_chain
    move.l  4,%a6
    move.l  (EXEC_THIS_TASK,%a6),%a5
    move.l  crash_task,%d2
    beq   .capture
    ; Another thread crashed first. Keep its report and just stop this one.
    cmp.l   %a5,%d2
    bne     .leave_supervisor
.restore_and_chain:
    movem.l (%sp)+,%d0-%d7/%a0-%a6
.chain:
    move.l  original_trap_code,-(%sp)
    rts

.capture:
    move.l  %a5,crash_task
    lea     __amiga_crash,%a1
    move.l  %sp,%a0
    lea     (CRASH_REGISTERS,%a1),%a2
    moveq   #TRAP_REGISTERS/4-1,%d2
.copy_registers:
    move.l  (%a0)+,(%a2)+
    sub.w #1,%d2
    cmpi.w #-1,%d2
    bne .copy_registers
    ; A0 now points at the vector number.
    move.l  (%a0),(CRASH_TRAP,%a1)
    move.w  (4,%a0),(CRASH_SR,%a1)
    move.l  (6,%a0),(CRASH_PC,%a1)
    move.w  %d0,(CRASH_FORMAT,%a1)
    cmpi.b #2,%d0
    bne   .not_format_2
    ; Format 2 stacks the next PC and holds the faulting instruction's address.
    move.l  (12,%a0),(CRASH_PC,%a1)
    bra   .frame_read
.not_format_2:
    cmpi.b #4,%d0
    bne   .not_format_4
    move.l  (12,%a0),(CRASH_FAULT,%a1)
    bra   .frame_read
.not_format_4:
    cmpi.b #7,%d0
    bne   .not_format_7
    move.l  (24,%a0),(CRASH_FAULT,%a1)
    bra   .frame_read
.not_format_7:
    cmpi.b #0xA,%d0
    beq   .bus_fault
    cmpi.b #0xB,%d0
    bne   .frame_read
.bus_fault:
    move.l  (20,%a0),(CRASH_FAULT,%a1)

.frame_read:
    ; Recovery reuses the stack, so keep a copy of the words at the fault.
    .short 0x4e68
    move.l  %a0,(CRASH_REGISTERS+15*4,%a1)
    lea     (CRASH_STACK,%a1),%a2
    moveq   #0,%d3
    move.l  (TC_SP_UPPER,%a5),%d4
    move.l  %a0,%d5
    cmp.l   (TC_SP_LOWER,%a5),%d5
    bcs   .stack_copied
    btst    #0,%d5
    bne   .stack_copied
.copy_stack:
    move.l  %a0,%d5
    add.l  #4,%d5
    cmp.l   %d4,%d5
    bhi   .stack_copied
    cmpi.w #CRASH_STACK_LONGS,%d3
    bcc   .stack_copied
    move.l  (%a0)+,(%a2)+
    add.w  #1,%d3
    bra   .copy_stack
.stack_copied:
    move.l  %d3,(CRASH_STACK_COUNT,%a1)

.leave_supervisor:
    ; Discard the frame so RTE cannot retry the faulting access.
    lea     TRAP_REGISTERS+4(%sp),%sp
    adda.l %d1,%sp
    ; A thread must keep the entry frame that returns it to DOS.
    move.l  stack_top,%a0
    move.l this_task,%d5
    move.l %a5,%d0
    cmp.l %d5,%d0
    beq   .recovery_stack
    move.l  (TC_USER_DATA,%a5),%a0
    move.l  (CONTROL_STACK_POINTER,%a0),%a0
.recovery_stack:
    .short 0x4e60
    move.b (EXEC_ID_NEST,%a6),%d0
    bmi   .interrupts_enabled
    move.b  #-1,(EXEC_ID_NEST,%a6)
    move.l #0xDFF09A,%a0
    move.w #0xC000,(%a0)
.interrupts_enabled:
    move.b  #-1,(EXEC_TD_NEST,%a6)
    move.w #0,-(%sp)
    move.l #crash_resume,-(%sp)
    move.w #0,-(%sp)
    rte

crash_resume:
    ; Only the first crashing task gets a report. Others pass null.
    move.l  4,%a0
    move.l  (EXEC_THIS_TASK,%a0),%d0
    moveq   #0,%d1
    move.l crash_task,%d5
    cmp.l %d5,%d0
    bne   .call_hook
    move.l  #__amiga_crash,%d1
.call_hook:
    move.l  %d1,-(%sp)
    move.l  __amiga_crash_hook,%a0
    jsr     (%a0)
    moveq   #RETURN_FAIL,%d0
    bra     finish

; Exception frame sizes by format. Zero marks a format this handler cannot unwind.
frame_sizes:
    .byte    8,0,12,12,16,0,0,60,0,20,32,92,0,0,0,0

dos_name:
    .asciz   "dos.library"
    .p2align 1
    .data
rebase_error:
    .ascii   "Novus: program hunk is not on eight bytes"
    .byte    10
rebase_error_end:
second_start_error:
    .ascii   "Novus: this program is not pure; load it again to run it again"
    .byte    10
second_start_error_end:
; Bit 0: a start from these segments has begun. Bit 1, in a handler: its
; main has been called.
__amiga_started:
    .byte    0
    ; Written by llvm-amiga-hunk: the alignment of the over-aligned hunk, or
    ; zero when there is nothing to align; that hunk (LoadSeg relocates it);
    ; the bytes to move; the table's offset from _start; the counts of its
    ; image and data addresses.
    .p2align 2
__amiga_rebase_metadata:
    .space 4*    7

    .bss

__amiga_dos_base:
    .space 4*    1
__amiga_command_line:
    .space 4*    1
__amiga_command_length:
    .space 4*    1
__amiga_wb_message:
    .space 4*    1
__amiga_at_exit:
    .space 4*    1
__amiga_release_hook:
    .space 4*    1
; A handler's: the error that refuses ACTION_STARTUP if the program ends
; before it takes the packet; zero once it has (amiga_core::handler).
__amiga_startup_refusal:
    .space 4*    1
release_entries:
    .space 4*    1
exit_handler_count:
    .space 4*    1
exit_handlers:
    .space 12*MAX_EXIT_HANDLERS
stack_swap:
    .space 4*    3
__amiga_stack_base:
    .space 4*    1
__amiga_no_divide64:
    .space 4*    1
stack_top:
    .space 4*    1
original_directory:
    .space 4*    1
directory_changed:
    .space 4*    1
this_task:
__amiga_main_task:
    .space 4*    1
__amiga_tls_destructor_hook:
    .space 4*    1
__amiga_tls_cleanup_hook:
    .space 4*    1
original_trap_code:
    .space 4*    1
; IDNestCnt and TDNestCnt when main is called.
start_nest:
    .space 4*    1
crash_task:
    .space 4*    1
__amiga_crash_hook:
    .space 4*    1
__amiga_abort_hook:
    .space 4*    1
__amiga_crash:
    .space     CRASH_SIZE
