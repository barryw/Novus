extern long increment(long value);

long add_after_increment(long a, long b) {
    return increment(a) + b;
}
