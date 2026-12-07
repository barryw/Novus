#include <stdint.h>
#include <stddef.h>

extern void *memcpy(void *, const void *, size_t);
extern void *memmove(void *, const void *, size_t);
extern void *memset(void *, int, size_t);
extern int memcmp(const void *, const void *, size_t);
extern int bcmp(const void *, const void *, size_t);

static unsigned char actual[384], expected[384];
static unsigned char big_actual[4096], big_expected[4096];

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
    const unsigned big_lengths[] = {129, 255, 256, 257, 511, 512, 1024, 1536};
    for (unsigned length_index = 0; length_index < sizeof big_lengths / sizeof big_lengths[0]; ++length_index) {
        unsigned length = big_lengths[length_index];
        for (unsigned offset = 0; offset < 16; ++offset) {
            for (unsigned mismatch = 0; mismatch < 2; ++mismatch) {
                for (unsigned i = 0; i < sizeof big_actual; ++i)
                    big_actual[i] = big_expected[i] = (unsigned char)(i * 57u + 13u);
                unsigned s = 64 + offset;
                unsigned d = 2048 + ((offset + mismatch) & 15);
                for (unsigned i = 0; i < length; ++i)
                    big_expected[d + i] = big_expected[s + i];
                if (memcpy(big_actual + d, big_actual + s, length) != big_actual + d)
                    return 4;
                for (unsigned i = 0; i < sizeof big_actual; ++i)
                    if (big_actual[i] != big_expected[i]) return 4;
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
    /* memcmp and bcmp: every length to 70, every alignment pair, a difference at each
       position in both directions, and bytes past the end that must be ignored. */
    for (unsigned length = 0; length <= 70; ++length) {
        for (unsigned left = 0; left < 4; ++left) {
            for (unsigned right = 0; right < 4; ++right) {
                unsigned char *a = actual + 16 + left, *b = expected + 100 + right;
                for (unsigned i = 0; i < length + 4; ++i) a[i] = b[i] = (unsigned char)(i * 29u + 3u);
                a[length] = 1; b[length] = 2;
                if (memcmp(a, b, length) != 0 || bcmp(a, b, length) != 0) return 5;
                for (unsigned at = 0; at < length; ++at) {
                    unsigned char saved = a[at];
                    a[at] = (unsigned char)(saved + 1);
                    int wanted = a[at] > b[at] ? 1 : -1;
                    int got = memcmp(a, b, length);
                    if ((got > 0) - (got < 0) != wanted || bcmp(a, b, length) == 0) return 6;
                    got = memcmp(b, a, length);
                    if ((got > 0) - (got < 0) != -wanted) return 7;
                    a[at] = saved;
                }
            }
        }
    }
    return 0;
}
