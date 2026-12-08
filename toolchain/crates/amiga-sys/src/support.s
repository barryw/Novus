; C entry points of the NDK link libraries amiga.lib, debug.lib and
; ddebug.lib, declared in amiga_sys::alib, debug and ddebug. Each is under its
; NDK link name (_NewList) and, weak so that a program's own definition wins,
; its clang C name (NewList). C ABI: arguments on the stack, result in d0,
; a pointer in a0 as LLVM returns it; d0-d1/a0-a1 are scratch. Hook ABI:
; a0 hook, a2 object, a1 message. Operands in braces are the Rust functions
; of support.rs that implement an entry, which jumps to them with the
; caller's frame. DoMethodA, DoSuperMethodA and CoerceMethodA are in
; amiga-link's alib-llvm.s; here they get their clang C names only.

.macro alib_entry name
    .globl _\name
    .weak \name
_\name:
\name:
.endm

.macro alib_section name
    .pushsection .text.alib.\name,"ax"
    .p2align 1
.endm

; An entry implemented in Rust.
.macro alib_jump name, target
    alib_section \name
    alib_entry \name
    lea \target,%a0
    jmp (%a0)
    .popsection
.endm

; A clang C name for an entry that has only its NDK link name.
.macro alib_alias name
    alib_section \name
    .weak \name
\name:
    lea _\name,%a0
    jmp (%a0)
    .popsection
.endm

    alib_alias DoMethodA
    alib_alias DoSuperMethodA
    alib_alias CoerceMethodA

; amiga.lib, exec support.
    alib_jump NewList, {new_list}
    alib_jump CreatePort, {create_port}
    alib_jump DeletePort, {delete_port}
    alib_jump CreateExtIO, {create_ext_io}
    alib_jump CreateStdIO, {create_std_io}
    alib_jump CreateTask, {create_task}
    alib_jump DeleteTask, {delete_task}
    alib_jump LibCreatePool, {lib_create_pool}
    alib_jump LibDeletePool, {lib_delete_pool}
    alib_jump LibAllocPooled, {lib_alloc_pooled}
    alib_jump LibFreePooled, {lib_free_pooled}
    alib_jump FastRand, {fast_rand}
    alib_jump RangeRand, {range_rand}
    alib_jump waitbeam, {wait_beam}
    alib_jump TimeDelay, {time_delay}
    alib_jump afp, {afp}
    alib_jump fpa, {fpa}
    alib_jump dbf, {dbf}
    alib_jump arnd, {arnd}
    alib_jump ArgArrayInit, {arg_array_init}
    alib_jump ArgArrayDone, {arg_array_done}
    alib_jump ArgString, {arg_string}
    alib_jump ArgInt, {arg_int}
    alib_jump HotKey, {hot_key}
    alib_jump InvertString, {invert_string}
    alib_jump FreeIEvents, {free_ievents}
    alib_jump CheckRexxMsg, {check_rexx_msg}
    alib_jump ACrypt, {a_crypt}

    alib_section DeleteExtIO
    alib_entry DeleteExtIO
    alib_entry DeleteStdIO
    lea {delete_ext_io},%a0
    jmp (%a0)
    .popsection

; The seed RangeRand steps; C programs may set it.
    .pushsection .data.alib.RangeSeed,"aw"
    .p2align 1
    alib_entry RangeSeed
    .long 0
    .popsection

    alib_section BeginIO
    alib_entry BeginIO
    move.l (4,%sp),%a1
    move.l %a6,-(%sp)
    move.l (20,%a1),%a6         ; io_Device
    jsr (-30,%a6)               ; DEV_BEGINIO
    move.l (%sp)+,%a6
    rts
    .popsection

; AddTOF(i, p, a): i becomes a VERTB server that calls p(a).
    alib_section AddTOF
    alib_entry AddTOF
    move.l %a6,-(%sp)
    move.l (8,%sp),%a1
    lea .Ltof_server,%a0
    move.l %a0,(18,%a1)         ; is_Code
    move.l %a1,(14,%a1)         ; is_Data: the Isrvstr itself
    move.l (12,%sp),(22,%a1)    ; ccode
    move.l (16,%sp),(26,%a1)    ; Carg
    moveq #5,%d0                ; INTB_VERTB
    move.l 4,%a6
    jsr (-168,%a6)              ; AddIntServer
    move.l (%sp)+,%a6
    rts
.Ltof_server:
    move.l (22,%a1),%a0
    move.l (26,%a1),-(%sp)
    jsr (%a0)
    addq.l #4,%sp
    moveq #0,%d0                ; Z set: the next server runs too
    rts
    .popsection

    alib_section RemTOF
    alib_entry RemTOF
    move.l %a6,-(%sp)
    move.l (8,%sp),%a1
    moveq #5,%d0                ; INTB_VERTB
    move.l 4,%a6
    jsr (-174,%a6)              ; RemIntServer
    move.l (%sp)+,%a6
    rts
    .popsection

; Hooks and BOOPSI. a6 is saved as amiga.lib does, for hooks that lose it.
    alib_section CallHook
    alib_entry CallHookA
    movem.l %a2-%a3/%a6,-(%sp)
    move.l (16,%sp),%a0
    move.l (20,%sp),%a2
    move.l (24,%sp),%a1
    bra .Lcall_hook
    alib_entry CallHook
    movem.l %a2-%a3/%a6,-(%sp)
    move.l (16,%sp),%a0
    move.l (20,%sp),%a2
    lea (24,%sp),%a1            ; the message on the stack
.Lcall_hook:
    move.l (8,%a0),%a3          ; h_Entry
    jsr (%a3)
    movem.l (%sp)+,%a2-%a3/%a6
    rts
    .popsection

    alib_section HookEntry
    alib_entry HookEntry
    move.l %a1,-(%sp)
    move.l %a2,-(%sp)
    move.l %a0,-(%sp)
    move.l (12,%a0),%a0         ; h_SubEntry(hook, object, message)
    jsr (%a0)
    lea (12,%sp),%sp
    rts
    .popsection

; DoMethod(obj, id, ...), DoSuperMethod(cl, obj, id, ...),
; CoerceMethod(cl, obj, id, ...), SetSuperAttrs(cl, obj, tag, ...):
; 0 for a NULL class or object.
    alib_section DoMethod
    alib_entry DoMethod
    movem.l %a2-%a3/%a6,-(%sp)
    move.l (16,%sp),%a2
    lea (20,%sp),%a1
    move.l %a2,%d0
    beq .Lmethod_null
    move.l (-4,%a2),%a0         ; OCLASS(obj)
    bra .Lmethod_send
    alib_entry DoSuperMethod
    movem.l %a2-%a3/%a6,-(%sp)
    jsr .Lmethod_class
    beq .Lmethod_null
    move.l (24,%a0),%a0         ; cl_Super
    bra .Lmethod_send
    alib_entry CoerceMethod
    movem.l %a2-%a3/%a6,-(%sp)
    jsr .Lmethod_class
    beq .Lmethod_null
.Lmethod_send:
    move.l %a0,%d0
    beq .Lmethod_null
    move.l (8,%a0),%a3          ; cl_Dispatcher.h_Entry
    jsr (%a3)
    movem.l (%sp)+,%a2-%a3/%a6
    rts
.Lmethod_null:
    moveq #0,%d0
    movem.l (%sp)+,%a2-%a3/%a6
    rts
    alib_entry SetSuperAttrs
    movem.l %a2-%a3/%a6,-(%sp)
    jsr .Lmethod_class
    beq .Lmethod_null
    move.l (24,%a0),%a0         ; cl_Super
    move.l %a0,%d0
    beq .Lmethod_null
    move.l #0,-(%sp)            ; ops_GInfo
    move.l %a1,-(%sp)           ; ops_AttrList: the tags on the stack
    move.l #259,-(%sp)          ; OM_SET
    move.l %sp,%a1
    move.l (8,%a0),%a3
    jsr (%a3)
    lea (12,%sp),%sp
    movem.l (%sp)+,%a2-%a3/%a6
    rts
; a0 class, a2 object, a1 the arguments after them; Z for a NULL one.
.Lmethod_class:
    move.l (20,%sp),%a0
    move.l (24,%sp),%a2
    lea (28,%sp),%a1
    move.l %a2,%d0
    beq .Lmethod_class_done
    move.l %a0,%d0
.Lmethod_class_done:
    rts
    .popsection

; GetRexxVar(message, name, result) and SetRexxVar(message, name, value,
; length) through rexxsyslib.library's private symbol table entries, as
; amiga.lib does. Out of memory, ARexx jumps to the task block's rt_ErrTrap
; with the stack at rt_StackPtr: both entries set those for their call, so
; it ends the call with error 3.
    alib_section RexxVar
    alib_entry GetRexxVar
    movem.l %d2-%d4/%a2-%a6,-(%sp)  ; 32 bytes
    jsr .Lrexx_enter            ; a2 message, a3 name, a4 environment
    bne .Lrexx_done
    move.l %a3,%a0
    jsr .Lrexx_symbol
    bne .Lrexx_exit
    move.l %a4,%a0
    move.l %d1,%d0
    moveq #0,%d1
    jsr (-72,%a6)               ; FetchValue: a1 value, d1 set for no value
    addq.l #8,%a1               ; ns_Buff
    tst.l %d1
    beq .Lrexx_value
    move.l #0,%a1
.Lrexx_value:
    move.l (56,%sp),%a0         ; result
    move.l %a1,(%a0)
    moveq #0,%d0
    bra .Lrexx_exit

    alib_entry SetRexxVar
    movem.l %d2-%d4/%a2-%a6,-(%sp)
    jsr .Lrexx_enter
    bne .Lrexx_done
    moveq #9,%d0                ; ERR10_009: string too long
    move.l (60,%sp),%d1         ; length
    cmpi.l #65535,%d1
    bhi .Lrexx_exit
    move.l %a3,%a0
    jsr .Lrexx_symbol
    bne .Lrexx_exit
    move.l %a4,%a0
    move.l %d1,%d0
    jsr (-66,%a6)               ; EnterSymbol: d0 the variable
    move.l %d0,%d4
    move.l %a4,%a0
    move.l (56,%sp),%a1         ; value
    move.l (60,%sp),%d0         ; length
    jsr .Lrexx_string
    beq .Lrexx_nomem
    move.l %a4,%a0
    move.l %d0,%a1
    move.l %d4,%d0
    jsr (-84,%a6)               ; SetValue
    moveq #0,%d0
    bra .Lrexx_exit

; The error trap: the stack is as .Lrexx_enter left it.
.Lrexx_trap:
.Lrexx_nomem:
    moveq #3,%d0                ; ERR10_003: no memory
.Lrexx_exit:
    move.l (%sp)+,%a1           ; the task block
    move.l (%sp)+,(252,%a1)     ; rt_ErrTrap and rt_StackPtr back
    move.l (%sp)+,(256,%a1)
.Lrexx_done:
    movem.l (%sp)+,%d2-%d4/%a2-%a6
    rts

; Checks the message, finds its environment and sets the trap. Returns with
; NE and d0 10 for a message not from ARexx; else EQ and three longs pushed
; under the return address, which .Lrexx_exit takes off: the task block and
; its old rt_ErrTrap and rt_StackPtr.
.Lrexx_enter:
    move.l (40,%sp),%a2         ; message
    move.l (44,%sp),%a3         ; name
    move.l %a2,-(%sp)
    jsr _CheckRexxMsg
    addq.l #4,%sp
    tst.w %d0                   ; BOOL
    beq .Lrexx_invalid
    move.l (%sp)+,%d0           ; the return address
    move.l (20,%a2),%a0         ; rm_TaskBlock
    move.l (256,%a0),-(%sp)
    move.l (252,%a0),-(%sp)
    move.l %a0,-(%sp)
    move.l %sp,(256,%a0)        ; rt_StackPtr
    lea .Lrexx_trap,%a1
    move.l %a1,(252,%a0)        ; rt_ErrTrap
    move.l %d0,-(%sp)
    move.l (24,%a2),%a6         ; rm_LibBase
    jsr (-108,%a6)              ; CurrentEnv: a0 the environment
    move.l %a0,%a4
    moveq #0,%d0
    rts
.Lrexx_invalid:
    moveq #10,%d0               ; ERR10_010: invalid message
    rts

; The NexxStr of the variable named at a0 and a3: in a1 the name, or for a
; compound symbol (stem.tail) its stem, with the whole name in d1, else
; d1 0. d0 0, or an error with NE. a4 environment, a6 rexxsyslib.
.Lrexx_symbol:
    movem.l %d2-%d3/%a2,-(%sp)
    moveq #0,%d3
    jsr (-288,%a6)              ; Strlen: d0
    move.l %a3,%a1
    move.l %a4,%a0
    jsr .Lrexx_string
    beq .Lsymbol_nomem
    move.l %d0,%a2
    lea (8,%a2),%a1
    moveq #0,%d0
    move.w (4,%a2),%d0          ; ns_Length
.Lsymbol_scan:
    subq.l #1,%d0
    bmi .Lsymbol_check
    move.b (%a1)+,%d1
    cmpi.b #46,%d1              ; '.'
    bne .Lsymbol_scan
    move.l %a2,%d3              ; compound: the stem is up to the '.'
    move.l %a1,%d0
    lea (8,%a2),%a1
    sub.l %a1,%d0
    move.l %a4,%a0
    jsr .Lrexx_string
    beq .Lsymbol_nomem
    move.l %d0,%a2
.Lsymbol_check:
    lea (8,%a2),%a0
    jsr (-102,%a6)              ; IsSymbol: d1 the symbol's length
    moveq #0,%d2
    cmp.w (4,%a2),%d1
    beq .Lsymbol_done
    moveq #40,%d2               ; ERR10_040: invalid variable name
    move.l %a2,%a1
    jsr .Lrexx_free
    move.l %d3,%a1
    jsr .Lrexx_free
    bra .Lsymbol_done
.Lsymbol_nomem:
    moveq #3,%d2                ; ERR10_003: no memory
    move.l %d3,%a1
    jsr .Lrexx_free
.Lsymbol_done:
    move.l %a2,%a1
    move.l %d3,%d1
    move.l %d2,%d0
    movem.l (%sp)+,%d2-%d3/%a2
    tst.l %d0
    rts

; A NexxStr of the d0 bytes at a1 in environment a0: d0, or 0 with EQ.
.Lrexx_string:
    movem.l %d0/%a1,-(%sp)
    addq.l #8,%d0
    addq.l #1,%d0               ; header, bytes and NUL
    jsr (-114,%a6)              ; GetSpace: a0
    movem.l (%sp)+,%d0/%a1
    move.l %a0,-(%sp)
    beq .Lstring_done
    move.l #0,(%a0)+            ; ns_Ivalue
    move.w %d0,(%a0)+           ; ns_Length
    move.b #2,(%a0)+            ; ns_Flags: NSF_STRING
    addq.l #1,%a0
    adda.l %d0,%a0
    move.b #0,(%a0)             ; NUL
    suba.l %d0,%a0
    jsr (-270,%a6)              ; StrcpyN: a0 to, a1 from, d0 bytes; d0 hash
    move.l (%sp),%a0
    move.b %d0,(7,%a0)          ; ns_Hash
.Lstring_done:
    move.l (%sp)+,%d0
    rts

; Frees NexxStr a1 unless 0 or kept (NSF_KEEP); a4 environment.
.Lrexx_free:
    move.l %a1,%d0
    beq .Lfree_done
    btst #0,(6,%a1)
    bne .Lfree_done
    moveq #0,%d0
    move.w (4,%a1),%d0
    addq.l #8,%d0
    addq.l #1,%d0
    move.l %a4,%a0
    jsr (-120,%a6)              ; FreeSpace: a0 environment, a1, d0 bytes
.Lfree_done:
    rts
    .popsection

; debug.lib: exec's raw serial routines.
    alib_section KPutChar
    alib_entry KPutChar
    alib_entry kputc
    alib_entry kputchar
    alib_entry kputch
    alib_entry KPutCh
    move.l (4,%sp),%d0
; RawDoFmt's output procedure too: d0 the character.
.Lk_putch:
    move.l %a6,-(%sp)
    move.l 4,%a6
    jsr (-516,%a6)              ; RawPutChar
    move.l (%sp)+,%a6
    rts
    alib_entry KPutStr
    alib_entry kputs
    alib_entry KPutS
    move.l %a2,-(%sp)
    move.l (8,%sp),%a2
.Lk_puts:
    move.b (%a2)+,%d0
    beq .Lk_puts_done
    jsr .Lk_putch
    bra .Lk_puts
.Lk_puts_done:
    move.l (%sp)+,%a2
    rts
    alib_entry KGetChar
    alib_entry kgetc
    alib_entry kgetchar
    alib_entry kgetch
    alib_entry KGetCh
.Lk_getch:
    jsr .Lk_maygetch
    tst.l %d0
    bmi .Lk_getch
    rts
    alib_entry KMayGetChar
    alib_entry KMayGetCh
.Lk_maygetch:
    move.l %a6,-(%sp)
    move.l 4,%a6
    jsr (-510,%a6)              ; RawMayGetChar
    move.l (%sp)+,%a6
    rts
    alib_entry KPutFmt
    move.l (4,%sp),%a0
    move.l (8,%sp),%a1
    bra .Lk_fmt
    alib_entry KPrintF
    alib_entry kprintf
    move.l (4,%sp),%a0
    lea (8,%sp),%a1
.Lk_fmt:
    movem.l %a2/%a6,-(%sp)
    lea .Lk_putch,%a2
    move.l 4,%a6
    jsr (-522,%a6)              ; RawDoFmt
    movem.l (%sp)+,%a2/%a6
    rts
    .popsection

    alib_section KGetNum
    alib_entry KGetNum
    alib_entry kgetnum
    lea {k_get_num},%a0
    jmp (%a0)
    .popsection

    alib_section KCmpStr
    alib_entry KCmpStr
    alib_entry cmpstrexec
    lea {k_cmp_str},%a0
    jmp (%a0)
    .popsection

; KDoFmt and DDoFmt: RawDoFmt with the caller's procedure, as documented.
; (ddebug.lib's DDoFmt sends to the parallel port instead.)
    alib_section KDoFmt
    alib_entry KDoFmt
    alib_entry DDoFmt
    movem.l %a2-%a3/%a6,-(%sp)
    move.l (16,%sp),%a0
    move.l (20,%sp),%a1
    move.l (24,%sp),%a2
    move.l (28,%sp),%a3
    move.l 4,%a6
    jsr (-522,%a6)              ; RawDoFmt
    movem.l (%sp)+,%a2-%a3/%a6
    rts
    .popsection

; ddebug.lib: the parallel port.
    alib_section DPutChar
    alib_entry DPutChar
    alib_entry dputchar
    alib_entry dputch
    alib_entry DPutCh
    alib_entry dputc
    lea {d_put_char},%a0
    jmp (%a0)
    alib_entry DPutFmt
    move.l (4,%sp),%a0
    move.l (8,%sp),%a1
    bra .Ld_fmt
    alib_entry DPrintF
    alib_entry dprintf
    move.l (4,%sp),%a0
    lea (8,%sp),%a1
.Ld_fmt:
    movem.l %a2/%a6,-(%sp)
    lea .Ld_putch,%a2
    move.l 4,%a6
    jsr (-522,%a6)              ; RawDoFmt
    movem.l (%sp)+,%a2/%a6
    rts
.Ld_putch:                       ; keeps every register, as ddebug.lib's does
    movem.l %d0-%d1/%a0-%a1,-(%sp)
    move.l %d0,-(%sp)
    jsr {d_put_char}
    addq.l #4,%sp
    movem.l (%sp)+,%d0-%d1/%a0-%a1
    rts
    .popsection

    alib_section DPutStr
    alib_entry DPutStr
    alib_entry dputstr
    alib_entry dputs
    alib_entry DPutS
    lea {d_put_str},%a0
    jmp (%a0)
    .popsection

; ddebug.lib reads nothing from the parallel port: DMayGetChar is always
; -1, so DGetChar, and DGetNum, which starts with it, wait for ever.
    alib_section DGetChar
    alib_entry DMayGetChar
    alib_entry DMayGetCh
    moveq #-1,%d0
    rts
    alib_entry DGetChar
    alib_entry dgetchar
    alib_entry dgetch
    alib_entry DGetCh
    alib_entry dgetc
    alib_entry DGetNum
    alib_entry dgetnum
.Ld_wait:
    bra .Ld_wait
    .popsection
