/* C client of library-opener-smoke.library through its generated
 * proto/inline headers. Checks per-opener state, register arguments, open
 * counts, expunge, and that memory returns to its level after expunge.
 * Freestanding: exec and dos calls are local inline assembly. */

#include <proto/library-opener-smoke.h>

struct Library *LibraryOpenerSmokeBase;

static struct Library *SysBase;
static struct Library *DOSBase;

#define CALL_PROLOGUE "move.l %%a6,-(%%sp)\n\tmove.l %[base],%%a6\n\t"
#define CALL_EPILOGUE "\n\tmove.l (%%sp)+,%%a6"

static struct Library *open_library(const char *name, ULONG version)
{
    register ULONG d0 __asm("d0") = version;
    register const char *a1 __asm("a1") = name;
    __asm volatile (CALL_PROLOGUE "jsr (-552,%%a6)" CALL_EPILOGUE
        : "+r" (d0), "+r" (a1) : [base] "r" (SysBase) : "d1", "a0", "cc", "memory");
    return (struct Library *)d0;
}

static void close_library(struct Library *library)
{
    register struct Library *a1 __asm("a1") = library;
    __asm volatile (CALL_PROLOGUE "jsr (-414,%%a6)" CALL_EPILOGUE
        : "+r" (a1) : [base] "r" (SysBase) : "d0", "d1", "a0", "cc", "memory");
}

static ULONG avail_mem(void)
{
    register ULONG d1 __asm("d1") = 0;
    register ULONG d0 __asm("d0");
    __asm volatile (CALL_PROLOGUE "jsr (-216,%%a6)" CALL_EPILOGUE
        : "=r" (d0), "+r" (d1) : [base] "r" (SysBase) : "a0", "a1", "cc", "memory");
    return d0;
}

/* A request Exec cannot satisfy makes it expunge every unused library. */
static void flush_libraries(void)
{
    register ULONG d0 __asm("d0") = 0x7ffffff0;
    register ULONG d1 __asm("d1") = 1;
    __asm volatile (CALL_PROLOGUE "jsr (-198,%%a6)" CALL_EPILOGUE
        : "+r" (d0), "+r" (d1) : [base] "r" (SysBase) : "a0", "a1", "cc", "memory");
}

/* Open count of the shared base in SysBase->LibList, or -1 if not loaded. */
static LONG shared_open_count(const char *name)
{
    register void *a0 __asm("a0") = (UBYTE *)SysBase + 378;
    register const char *a1 __asm("a1") = name;
    register struct Library *d0 __asm("d0");
    LONG count;
    __asm volatile (CALL_PROLOGUE "jsr (-132,%%a6)" CALL_EPILOGUE
        : : [base] "r" (SysBase) : "d0", "d1", "a0", "a1", "cc", "memory");
    __asm volatile (CALL_PROLOGUE "jsr (-276,%%a6)" CALL_EPILOGUE
        : "=r" (d0), "+r" (a0), "+r" (a1) : [base] "r" (SysBase) : "d1", "cc", "memory");
    count = d0 ? (LONG)d0->lib_OpenCnt : -1;
    __asm volatile (CALL_PROLOGUE "jsr (-138,%%a6)" CALL_EPILOGUE
        : : [base] "r" (SysBase) : "d0", "d1", "a0", "a1", "cc", "memory");
    return count;
}

static void print(const char *format, const LONG *arguments)
{
    register const char *d1 __asm("d1") = format;
    register const LONG *d2 __asm("d2") = arguments;
    __asm volatile (CALL_PROLOGUE "jsr (-954,%%a6)" CALL_EPILOGUE
        : "+r" (d1) : [base] "r" (DOSBase), "r" (d2) : "d0", "a0", "a1", "cc", "memory");
}

static int failures;

static void check(const char *what, LONG got, LONG want)
{
    LONG arguments[2] = { got, want };
    if (got != want) {
        failures++;
        print("FAIL ", 0);
        print(what, 0);
        print(": got %ld, want %ld\n", arguments);
    }
}

static const char name[] = "library-opener-smoke.library";

static void exercise(void)
{
    struct Library *first = open_library(name, 1);
    struct Library *second = open_library(name, 1);
    check("both opens", first && second, 1);
    if (!first || !second) {
        if (first) close_library(first);
        if (second) close_library(second);
        return;
    }
    check("separate bases", first != second, 1);
    check("shared open count", shared_open_count(name), 2);

    LibraryOpenerSmokeBase = first;
    check("first Add(5)", Add(5), 5);
    check("first Add(7)", Add(7), 12);
    LibraryOpenerSmokeBase = second;
    check("second Add(100)", Add(100), 100);
    check("second Calls()", Calls(), 1);
    check("Mix(a0, d2, a3)", Mix(1000, -3, 7), 1021);
    check("Mix again", Mix(0xffffffff, 2, 255), -511);
    LibraryOpenerSmokeBase = first;
    check("first Calls()", Calls(), 2);
    Clear();
    check("first after Clear", Add(1), 1);
    LibraryOpenerSmokeBase = second;
    check("second untouched", Add(0), 100);

    close_library(first);
    check("count after one close", shared_open_count(name), 1);
    close_library(second);
    check("count after last close", shared_open_count(name), 0);
}

__attribute__((section(".text.start"))) LONG _start(void)
{
    SysBase = *(struct Library **)4;
    DOSBase = open_library("dos.library", 37);
    if (!DOSBase)
        return 20;
    /* The first run loads the library and settles one-time allocations. */
    exercise();
    flush_libraries();
    ULONG before = avail_mem();
    exercise();
    flush_libraries();
    check("expunged", shared_open_count(name), -1);
    ULONG after = avail_mem();
    check("memory after expunge", (LONG)(before - after), 0);
    print(failures ? "FAIL C caller\n" : "PASS C caller: per-opener state, register arguments, open counts, expunge, memory\n", 0);
    close_library(DOSBase);
    return failures ? 20 : 0;
}
