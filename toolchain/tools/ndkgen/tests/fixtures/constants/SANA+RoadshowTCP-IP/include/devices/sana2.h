#ifndef FIXTURE_SANA2_H
#define FIXTURE_SANA2_H
#include <exec/types.h>
struct IOSana2Req { ULONG ios2_WireError; };
struct Sana2DeviceQuery { ULONG SizeAvailable; };
#define S2_DEVICEQUERY 16384
#endif
