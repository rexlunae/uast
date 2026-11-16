#include <stdint.h>
#include <stddef.h>

struct point {
    int32_t x;
    int64_t y;
};

/* Reads the elements it is lent. */
static int64_t sum(const int32_t *xs, size_t n) {
    int64_t total = 0;
    for (size_t i = 0; i < n; i++) {
        total += xs[i];
    }
    return total;
}

/* Writes them. */
static void scale(int32_t *xs, int n, int32_t by) {
    for (int i = 0; i < n; i++) {
        xs[i] *= by;
    }
}

/* Hands its view on. */
static int64_t scaled_sum(int32_t *xs, int n, int32_t by) {
    scale(xs, n, by);
    return sum(xs, (size_t)n);
}

/* Elements that are records, read and written by their fields. */
static int64_t area(struct point *ps, int n) {
    int64_t total = 0;
    for (int i = 0; i < n; i++) {
        ps[i].x += 1;
        total += ps[i].x * ps[i].y;
    }
    return total;
}

/* Elements of one byte, where the index is the number of bytes. */
static uint32_t checksum(const uint8_t *bytes, size_t n) {
    uint32_t total = 0;
    for (size_t i = 0; i < n; i++) {
        total = total * 31 + bytes[i];
    }
    return total;
}

/* Constant indices past the first element. */
static int32_t first_two(const int32_t *xs) { return xs[0] + xs[1]; }

/* A view that may be of nothing. */
static int64_t sum_or(const int32_t *xs, size_t n, int64_t otherwise) {
    if (!xs) {
        return otherwise;
    }
    return sum(xs, n);
}

/* A pointer to the array of its own function, indexed. */
static int64_t local(void) {
    int32_t cells[3] = {7, 8, 9};
    int32_t *p = cells;
    int64_t total = 0;
    for (int i = 0; i < 3; i++) {
        p[i] += i;
        total += p[i];
    }
    return total;
}

/* Given the middle of an array: an index before its start would be in
   the array, which a run from there has no element for. It stays an
   address. */
static int64_t tail(const int32_t *xs, size_t n) {
    int64_t total = 0;
    for (size_t i = 0; i < n; i++) {
        total += xs[i];
    }
    return total;
}

/* Moved along as it goes: an address. */
static int64_t walk(const int32_t *xs, const int32_t *end) {
    int64_t total = 0;
    while (xs < end) {
        total += *xs++;
    }
    return total;
}

int main(void) {
    int32_t a[4] = {1, 2, 3, 4};
    int32_t one = 5;
    struct point ps[2] = {{1, 2}, {3, 4}};
    uint8_t bytes[3] = {1, 2, 3};
    int64_t seen = scaled_sum(a, 4, 3);
    seen += sum(&one, 1);
    seen += sum(&a[0], 2);
    seen += area(ps, 2);
    seen += checksum(bytes, 3) % 7;
    seen += first_two(a);
    seen += sum_or(NULL, 0, 2) + sum_or(a, 1, 0);
    seen += local();
    int32_t b[4] = {4, 3, 2, 1};
    seen += tail(&b[1], 2) + tail(b + 2, 1);
    seen += walk(b, b + 4);
    return (int)(seen % 251);
}
