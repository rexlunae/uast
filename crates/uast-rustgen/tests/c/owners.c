#include <stdint.h>
#include <stddef.h>

struct point {
    int32_t x;
    int64_t y;
};

static void move_by(struct point *p, int32_t dx) { p->x += dx; }
static int64_t area(const struct point *p) { return p->x * p->y; }

/* Allocated, filled in, lent out, released: an owner. */
static int64_t boxed(int32_t x) {
    struct point *p = malloc(sizeof(struct point));
    if (!p) {
        return -1;
    }
    p->x = x;
    p->y = 3;
    move_by(p, 2);
    int64_t result = area(p);
    free(p);
    return result;
}

/* Zeroed memory for one value, released on each path out. */
static int32_t counted(int flag) {
    int32_t *n = calloc(1, sizeof(int32_t));
    *n += 5;
    if (flag) {
        int32_t early = *n + 1;
        free(n);
        return early;
    }
    int32_t late = *n;
    free(n);
    return late;
}

/* Memory for several values is not one value: it stays an address. */
static int32_t several(void) {
    int32_t *xs = malloc(4 * sizeof(int32_t));
    xs[0] = 7;
    xs[3] = 2;
    int32_t sum = xs[0] + xs[3];
    free(xs);
    return sum;
}

/* Returned to the caller: it stays an address. */
static struct point *make(int32_t x) {
    struct point *p = malloc(sizeof(struct point));
    p->x = x;
    p->y = 1;
    return p;
}

int main(void) {
    struct point *made = make(4);
    int64_t kept = made->x + made->y;
    free(made);
    return (int)(boxed(5) + counted(1) + counted(0) + several() + kept);
}
