/* Integer code the lifting tables are checked against: loops, conditionals,
   calls, arrays, pointers, shifts and mixed widths. */
extern int external(int);

int sum(const int *values, int count) {
    int total = 0;
    for (int i = 0; i < count; i++) {
        total += values[i];
    }
    return total;
}

unsigned scale(unsigned x, unsigned shift) {
    if (x > 100) {
        return (x << shift) ^ (x >> 3);
    }
    return x * 3 + 7;
}

long widen(int a, short b, unsigned char c) {
    return (long)a + b - c;
}

int clamp(int x, int low, int high) {
    if (x < low) return low;
    if (x > high) return high;
    return x;
}

int call_twice(int x) {
    return external(x) + external(x + 1);
}

void copy(char *to, const char *from, unsigned n) {
    while (n--) {
        *to++ = *from++;
    }
}

int count_bits(unsigned x) {
    int n = 0;
    while (x) {
        n += x & 1;
        x >>= 1;
    }
    return n;
}
