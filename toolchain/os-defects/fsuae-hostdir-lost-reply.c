/*
 * FS-UAE: a packet to a host-directory volume can stay unanswered until
 * another packet to that volume completes
 *
 * Emulator  FS-UAE 3.2.35 (Linux x86-64), warp mode on or off, with a
 *           host directory as hard drive (hard_drive_0 = a directory). Not an
 *           AmigaOS defect: the handler is the emulator's own (its filesys
 *           code, with its packets done by a host thread).
 *
 * Source    FS-UAE src/filesys.cpp: the host thread marks a finished packet
 *           (msg + 4 = -1), counts it in cmds_sent and sets bit 0 of
 *           uae_int_requested, which makes PORTS interrupts until
 *           exter_int_helper() clears it. The interrupt clears the bit with
 *           a plain read-modify-write from the emulation thread
 *           (uae_int_requested &= ~1) and then compares cmds_sent, read
 *           without a lock or barrier, with cmds_acked to decide whether to
 *           send the handler its dummy message. The likely fault, not
 *           proven: a completion whose bit is cleared in that window and
 *           whose count is not yet seen leaves nothing to send the message
 *           later. The handler waits for its next packet, and the caller
 *           for its reply. The next packet that completes on a host
 *           directory sets the bit again, and the handler then replies to
 *           both.
 *
 * Steps     Open FILE (default DEVS:clipboard.device) on a host-directory
 *           volume with ACTION_FINDINPUT, read it to its end with
 *           ACTION_READ and close it with ACTION_END, over and over. The
 *           packets go with SendPkt(), one at a time, to the handler of
 *           FILE's directory, while a one-second timer.device (UNIT_VBLANK)
 *           request counts the seconds without a reply. Nothing else in the
 *           program touches the volume. If a reply is LIMIT seconds late
 *           (default 600), send ACTION_IS_FILESYSTEM to the same handler,
 *           and see which replies come.
 *
 * Expected  Every packet is answered; PACKETS packets (default 1000000)
 *           take a few minutes.
 *
 * Observed  A packet stays unanswered for good: its message
 *           is marked done by the emulator (ln_Pred $FFFFFFFF) with its
 *           result set, and the handler and the caller both wait. The
 *           second packet is answered at once, and the late one with it.
 *           Seen in Novus's test runs about once in ten full checks, at
 *           whatever packet was then in flight (LoadSeg of a device from
 *           DEVS:, EndNotify, reads), and in each of 4 boots of a loop of
 *           LoadSeg and Open/Read/Close of FILE, after 8,000 to 32,000
 *           rounds. In 16 such stops (ACTION_FINDINPUT, ACTION_FINDOUTPUT,
 *           ACTION_READ, ACTION_END) a write to another file of the volume,
 *           some 600 emulated seconds later, ended the stop at once. This
 *           program, four runs on two hosts: packets 300644, 750102 and
 *           1339164 (ACTION_READ) unanswered after 600, 120 and 600 s,
 *           and without warp packet 1185264 after 120 s, each with
 *           ln_Pred $FFFFFFFF; the second packet and the late one
 *           answered within 1 s.
 *
 * Seen on   FS-UAE 3.2.35 on Linux x86-64 hosts (A1200, 68020, Kickstart
 *           3.2 ROM 47.96, exec 47.7), mostly with warp_mode = 1.
 *
 * Build     SAS/C:  sc fsuae-hostdir-lost-reply.c LINK NOSTACKCHECK
 *           GCC:    m68k-amigaos-gcc -noixemul -o fsuae-hostdir-lost-reply fsuae-hostdir-lost-reply.c
 *           vbcc:   vc +aos68k -o fsuae-hostdir-lost-reply fsuae-hostdir-lost-reply.c
 *
 * Run       fsuae-hostdir-lost-reply [FILE] [PACKETS n] [LIMIT seconds]
 *           Its output is buffered and written at the end, so it may go to
 *           the same volume. It prints DEFECT PRESENT, or DEFECT ABSENT
 *           when every packet was answered.
 */

#include <exec/execbase.h>
#include <exec/memory.h>
#include <devices/timer.h>
#include <dos/dos.h>
#include <dos/dosextens.h>
#include <dos/rdargs.h>
#include <proto/exec.h>
#include <proto/dos.h>

extern struct ExecBase *SysBase;
extern struct DosLibrary *DOSBase;

#define BUFFER 4096

static void ShowLib(struct Library *lib)
{
    char id[80];
    const char *s = lib->lib_IdString ? (const char *)lib->lib_IdString : "";
    int i;

    for (i = 0; i < 79 && s[i] && s[i] != '\r' && s[i] != '\n'; i++)
        id[i] = s[i];
    id[i] = 0;
    Printf("%s %ld.%ld, %s\n", (LONG)lib->lib_Node.ln_Name, (LONG)lib->lib_Version, (LONG)lib->lib_Revision, (LONG)id);
}

/* A one-second timer request, sent again each time it ends. */
static void Tick(struct timerequest *t)
{
    t->tr_node.io_Command = TR_ADDREQUEST;
    t->tr_time.tv_secs = 1;
    t->tr_time.tv_micro = 0;
    SendIO((struct IORequest *)t);
}

/* Takes a packet's reply off its port, if it has come. */
static BOOL Answered(struct MsgPort *port)
{
    return GetMsg(port) != NULL;
}

static const char *Action(LONG type)
{
    return type == ACTION_FINDINPUT ? "ACTION_FINDINPUT" : type == ACTION_READ ? "ACTION_READ" : "ACTION_END";
}

int main(void)
{
    LONG args[3] = { 0, 0, 0 };
    const char *file = "DEVS:clipboard.device", *part;
    ULONG packets = 1000000, limit = 600, sent = 0, late = 0, length;
    struct RDArgs *rda;
    struct MsgPort *reply = NULL, *second = NULL, *tport = NULL, *handler;
    struct DosPacket *pkt = NULL, *probe = NULL;
    struct timerequest *timer = NULL;
    struct FileHandle *fh = NULL;
    UBYTE *buffer = NULL, *name = NULL;
    BPTR lock, dir = 0;
    LONG type = ACTION_FINDINPUT;
    BOOL open = FALSE, stuck = FALSE;
    int result = RETURN_FAIL;

    ShowLib(&SysBase->LibNode);
    ShowLib(&DOSBase->dl_lib);

    rda = ReadArgs("FILE,PACKETS/N,LIMIT/N", args, NULL);
    if (!rda) {
        PrintFault(IoErr(), NULL);
        return RETURN_FAIL;
    }
    if (args[0]) file = (const char *)args[0];
    if (args[1]) packets = *(ULONG *)args[1];
    if (args[2]) limit = *(ULONG *)args[2];

    /* The packets name the file by its directory and its name (a BSTR). */
    lock = Lock((STRPTR)file, SHARED_LOCK);
    if (lock) {
        dir = ParentDir(lock);
        UnLock(lock);
    }
    part = (const char *)FilePart((STRPTR)file);
    for (length = 0; part[length]; length++)
        ;
    buffer = AllocMem(BUFFER, MEMF_PUBLIC);
    name = AllocMem(256, MEMF_PUBLIC);
    fh = AllocDosObject(DOS_FILEHANDLE, NULL);
    reply = CreateMsgPort();
    second = CreateMsgPort();
    tport = CreateMsgPort();
    pkt = AllocDosObject(DOS_STDPKT, NULL);
    probe = AllocDosObject(DOS_STDPKT, NULL);
    if (tport)
        timer = (struct timerequest *)CreateIORequest(tport, sizeof(struct timerequest));
    if (!dir || length > 255 || !buffer || !name || !fh || !reply || !second || !pkt || !probe || !timer
        || OpenDevice(TIMERNAME, UNIT_VBLANK, (struct IORequest *)timer, 0)) {
        Printf("cannot find %s or allocate: test not valid\n", (LONG)file);
        if (timer) timer->tr_node.io_Device = NULL;
        goto out;
    }
    name[0] = (UBYTE)length;
    CopyMem((APTR)part, name + 1, length);
    handler = ((struct FileLock *)BADDR(dir))->fl_Task;
    Printf("opening, reading and closing %s with %lu packets, %lu s allowed for each reply\n", (LONG)file, packets, limit);

    Tick(timer);
    result = RETURN_OK;
    while (sent < packets) {
        ULONG seconds = 0;

        pkt->dp_Type = type;
        if (type == ACTION_FINDINPUT) {
            pkt->dp_Arg1 = MKBADDR(fh);
            pkt->dp_Arg2 = dir;
            pkt->dp_Arg3 = MKBADDR(name);
        } else if (type == ACTION_READ) {
            pkt->dp_Arg1 = fh->fh_Arg1;
            pkt->dp_Arg2 = (LONG)buffer;
            pkt->dp_Arg3 = BUFFER;
        } else {
            pkt->dp_Arg1 = fh->fh_Arg1;
        }
        SendPkt(pkt, handler, reply);
        sent++;
        for (;;) {
            ULONG got = Wait((1UL << reply->mp_SigBit) | (1UL << tport->mp_SigBit));
            BOOL done = (got & (1UL << reply->mp_SigBit)) && Answered(reply);

            /* Both may come at once: the tick is sent again either way. */
            if ((got & (1UL << tport->mp_SigBit)) && GetMsg(tport)) {
                Tick(timer);
                if (!done)
                    seconds++;
            }
            if (done || seconds >= limit)
                break;
        }
        if (seconds >= limit) {
            /* Late: the second packet to the same handler. Nothing is
             * printed before it: a write to the volume is a packet too. */
            struct Message *m = pkt->dp_Link;
            ULONG pred = (ULONG)m->mn_Node.ln_Pred, waited = 0, first = 0;
            BOOL both = FALSE;

            late = sent;
            probe->dp_Type = ACTION_IS_FILESYSTEM;
            SendPkt(probe, handler, second);
            while (waited < limit && !both) {
                ULONG got = Wait((1UL << reply->mp_SigBit) | (1UL << second->mp_SigBit) | (1UL << tport->mp_SigBit));

                if ((got & (1UL << reply->mp_SigBit)) && Answered(reply))
                    first = waited + 1;
                if ((got & (1UL << second->mp_SigBit)) && Answered(second))
                    both = TRUE;
                if ((got & (1UL << tport->mp_SigBit)) && GetMsg(tport)) {
                    Tick(timer);
                    waited++;
                }
            }
            if (!first && both) {
                /* The late reply may come just after the second one. */
                ULONG got = Wait((1UL << reply->mp_SigBit) | (1UL << tport->mp_SigBit));
                if ((got & (1UL << reply->mp_SigBit)) && Answered(reply))
                    first = waited + 1;
            }
            Printf("packet %lu (%s) unanswered after %lu s; its message's ln_Pred was $%08lx, dp_Res1 %ld\n",
                sent, (LONG)Action(type), seconds, pred, pkt->dp_Res1);
            Printf("ACTION_IS_FILESYSTEM to the same handler: %s within %lu s; packet %lu: %s\n",
                (LONG)(both ? "answered" : "unanswered"), waited + 1, sent,
                (LONG)(first ? "answered with it" : "still unanswered"));
            result = RETURN_WARN;
            /* A packet still out must not be freed, nor its port, nor
             * anything sent to that handler again. */
            if (first)
                open = type == ACTION_FINDINPUT ? pkt->dp_Res1 != DOSFALSE : type == ACTION_READ;
            else {
                pkt = NULL;
                reply = NULL;
                stuck = TRUE;
            }
            if (!both) {
                probe = NULL;
                second = NULL;
                stuck = TRUE;
            }
            break;
        }
        if (type == ACTION_FINDINPUT) {
            if (pkt->dp_Res1 == DOSFALSE) {
                Printf("cannot open %s (error %ld): test not valid\n", (LONG)file, pkt->dp_Res2);
                result = RETURN_FAIL;
                break;
            }
            open = TRUE;
            type = ACTION_READ;
        } else if (type == ACTION_READ) {
            if (pkt->dp_Res1 <= 0)
                type = ACTION_END;
        } else {
            open = FALSE;
            type = ACTION_FINDINPUT;
        }
    }
    if (open && !stuck) {
        pkt->dp_Type = ACTION_END;
        pkt->dp_Arg1 = fh->fh_Arg1;
        SendPkt(pkt, handler, reply);
        WaitPort(reply);
        GetMsg(reply);
    }

out:
    if (timer && timer->tr_node.io_Device) {
        AbortIO((struct IORequest *)timer);
        WaitIO((struct IORequest *)timer);
        CloseDevice((struct IORequest *)timer);
    }
    if (timer) DeleteIORequest((struct IORequest *)timer);
    if (tport) DeleteMsgPort(tport);
    if (probe) FreeDosObject(DOS_STDPKT, probe);
    if (pkt) FreeDosObject(DOS_STDPKT, pkt);
    if (second) DeleteMsgPort(second);
    if (reply) DeleteMsgPort(reply);
    if (!stuck) {
        if (fh) FreeDosObject(DOS_FILEHANDLE, fh);
        if (name) FreeMem(name, 256);
        if (buffer) FreeMem(buffer, BUFFER);
        if (dir) UnLock(dir);
    }
    FreeArgs(rda);

    if (result == RETURN_WARN) {
        Printf("%lu packets sent; packet %lu was late\n", sent, late);
        PutStr("DEFECT PRESENT\n");
    } else if (result == RETURN_OK) {
        Printf("%lu packets sent, every one answered\n", sent);
        PutStr("DEFECT ABSENT\n");
    }
    return result;
}
