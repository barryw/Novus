long weighted_sum(long a, long b, long c) {
    return a * 3 + b * 5 + c;
}

double floating_sum(double a, double b) {
    return a + b;
}

unsigned long byte_swap(unsigned long value) {
    return __builtin_bswap32(value);
}
