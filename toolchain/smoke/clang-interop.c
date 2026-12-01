extern long increment(long value);

long add_after_increment(long a, long b) {
    return increment(a) + b;
}

unsigned long byte_swap(unsigned long value) {
    return __builtin_bswap32(value);
}

unsigned long rotate_halves(unsigned long value) {
    return __builtin_rotateleft32(value, 16);
}

unsigned long rotate_right_halves(unsigned long value) {
    return __builtin_rotateright32(value, 16);
}
