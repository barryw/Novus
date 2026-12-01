extern __float128 novus_squareq(__float128);

__float128 c_squareq(__float128 value) { return value * value; }

int check_f128(void) {
    __float128 precise = 1.0Q + 0x1p-100Q;
    return novus_squareq(1.5Q) == 2.25Q &&
           novus_squareq(precise) == 1.0Q + 0x1p-99Q ? 0 : 1;
}
