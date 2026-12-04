long weighted_sum(long a, long b, long c) {
    return a * 3 + b * 5 + c;
}

unsigned long long wide_product(unsigned long long a, unsigned long long b) {
    return a * b;
}

double floating_sum(double a, double b) {
    return a + b;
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
