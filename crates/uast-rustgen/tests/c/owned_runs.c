#include <stdint.h>
#include <stddef.h>

struct point {
    int32_t x;
    int64_t y;
};

static int64_t sum(const int32_t *xs, size_t n) {
    int64_t total = 0;
    for (size_t i = 0; i < n; i++) {
        total += xs[i];
    }
    return total;
}

/* Allocates a count of values, fills them, lends them and frees them. */
static int64_t squares(int n) {
    int32_t *v = malloc(n * sizeof(int32_t));
    for (int i = 0; i < n; i++) {
        v[i] = i * i;
    }
    int64_t total = sum(v, (size_t)n) + v[1];
    free(v);
    return total;
}

/* Zeroed, with records for elements. */
static int64_t zeroed(size_t n) {
    struct point *ps = calloc(n, sizeof(struct point));
    ps[1].x = 3;
    ps[1].y = 4;
    int64_t total = ps[0].x + ps[1].x * ps[1].y;
    free(ps);
    return total;
}

/* Gives what it made to its caller. */
static int32_t *iota(int n) {
    int32_t *v = malloc(sizeof(int32_t) * n);
    for (int i = 0; i < n; i++) {
        v[i] = i + 1;
    }
    return v;
}

/* Takes it, and ends it. */
static int64_t consume(int32_t *v, int n) {
    int64_t total = sum(v, (size_t)n);
    free(v);
    return total;
}

/* A number of bytes that is a constant: so many elements. */
static int64_t fixed(void) {
    uint8_t *bytes = malloc(16);
    bytes[0] = 7;
    bytes[15] = 9;
    int64_t total = bytes[0] + bytes[15];
    free(bytes);
    return total;
}

/* Freed twice on one path: an address, as it was. */
static int64_t twice(int n, int flag) {
    int32_t *v = malloc(n * sizeof(int32_t));
    v[0] = 5;
    int64_t first = v[0];
    if (flag) {
        free(v);
        return first;
    }
    free(v);
    if (flag) {
        free(v);
    }
    return first + 1;
}

int main(void) {
    int64_t seen = squares(5);
    seen += zeroed(2);
    int32_t *given = iota(4);
    seen += given[3];
    seen += consume(given, 4);
    seen += fixed();
    seen += twice(2, 0);
    return (int)(seen % 251);
}
