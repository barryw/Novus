#include <exec/types.h>
typedef long BPTR;
typedef long BSTR;
struct Holder { BPTR lock; BSTR name; };
#define RETURN_OK 0L
#define RETURN_ERROR 10L
#define RETURN_FAIL 20L
#define DOS_FLAG (1UL << 4)
#define DOS_TAG ((ULONG)0x80000001UL)
