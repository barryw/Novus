#include <stdint.h>
#include <stddef.h>

extern void *memcpy(void *, const void *, size_t);
extern void *memmove(void *, const void *, size_t);
extern void *memset(void *, int, size_t);

static unsigned char actual[384], expected[384];

static void reset(void) {
    for (unsigned i = 0; i < sizeof actual; ++i)
        actual[i] = expected[i] = (unsigned char)(i * 57u + 13u);
}

static int same(void) {
    for (unsigned i = 0; i < sizeof actual; ++i)
        if (actual[i] != expected[i]) return 0;
    return 1;
}

int check_memory(void) {
    for (unsigned length = 0; length <= 128; ++length) {
        for (unsigned source = 0; source < 4; ++source) {
            for (unsigned target = 0; target < 4; ++target) {
                reset();
                unsigned s = 16 + source, d = 192 + target;
                for (unsigned i = 0; i < length; ++i)
                    expected[d + i] = expected[s + i];
                if (memcpy(actual + d, actual + s, length) != actual + d || !same())
                    return 1;
            }
        }
    }
    for (unsigned length = 0; length <= 128; ++length) {
        for (unsigned source = 0; source < 4; ++source) {
            for (int delta = -16; delta <= 16; ++delta) {
                reset();
                unsigned s = 80 + source, d = (unsigned)((int)s + delta);
                if (d <= s) {
                    for (unsigned i = 0; i < length; ++i)
                        expected[d + i] = expected[s + i];
                } else {
                    for (unsigned i = length; i != 0; --i)
                        expected[d + i - 1] = expected[s + i - 1];
                }
                if (memmove(actual + d, actual + s, length) != actual + d || !same())
                    return 2;
            }
        }
    }
    const int fills[] = {0, 1, 0x7f, 0x80, 0xff, -1, 0x12345678};
    for (unsigned length = 0; length <= 128; ++length) {
        for (unsigned target = 0; target < 4; ++target) {
            for (unsigned fill = 0; fill < sizeof fills / sizeof fills[0]; ++fill) {
                reset();
                unsigned d = 16 + target;
                for (unsigned i = 0; i < length; ++i)
                    expected[d + i] = (unsigned char)fills[fill];
                if (memset(actual + d, fills[fill], length) != actual + d || !same())
                    return 3;
            }
        }
    }
    return 0;
}
