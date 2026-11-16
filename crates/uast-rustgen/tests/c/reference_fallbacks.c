/* Pointers that are not known to be references to one value stay
   addresses, and the program still runs as the C compiler's does. */
#include <stdint.h>
#include <stddef.h>

struct pair {
    int16_t a;
    int64_t b;
};

static int *kept;

/* Moved along an array: not one value. */
static int sum(const int *p, int n) {
    int t = 0;
    while (n-- > 0) {
        t += *p++;
    }
    return t;
}

/* Kept after the call. */
static void keep(int *p) { kept = p; }

/* Returned. */
static int *same(int *p) { return p; }

/* Read as bytes that are not a part of what it points at. */
static int low_byte(const int *p) { return *(const unsigned char *)p; }

/* Called with one variable twice: two references to it cannot both write. */
static void both(int *a, int *b) {
    *a += 1;
    *b += 2;
}

/* A reference, although a function that keeps addresses is also given the
   variable: only the variable is no longer used in place. */
static void set(int *p, int v) { *p = v; }

int main(void) {
    int values[4] = {1, 2, 3, 4};
    int x = 7;
    keep(&x);
    *kept += 1;
    set(&x, x + 1);
    int y = 3;
    both(&y, &y);
    int z = 258;
    int w = 40;
    set(&w, 41);
    return sum(values, 4) + x + *same(&y) + low_byte(&z) + w;
}
