extern long increment(long value);

long add_after_increment(long a, long b) {
    return increment(a) + b;
}

unsigned long byte_swap(unsigned long value) {
    return __builtin_bswap32(value);
}
