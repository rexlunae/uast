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

/* Returned to the caller, which every caller holds as an owner: the
   function gives an owner. */
static struct point *make(int32_t x) {
    struct point *p = malloc(sizeof(struct point));
    p->x = x;
    p->y = 1;
    return p;
}

/* Hands on what it was given by another. */
static struct point *make_moved(int32_t x, int32_t dx) {
    struct point *p = make(x);
    move_by(p, dx);
    return p;
}

/* Null on one path: what it returns is not always an owner, so it and
   what its caller holds stay addresses. */
static struct point *maybe_make(int32_t x) {
    if (x < 0) {
        return NULL;
    }
    struct point *p = malloc(sizeof(struct point));
    p->x = x;
    p->y = 2;
    return p;
}

/* Ends what it is given on every path: a call moves the owner in. */
static int64_t finish(struct point *p) {
    int64_t a = area(p);
    free(p);
    return a;
}

/* Hands what it is given on to one that ends it. */
static int64_t finish_moved(struct point *p, int32_t dx) {
    move_by(p, dx);
    return finish(p);
}

/* Ends what it is given on one path only, so its caller may hold it
   after: an address, and so is what the caller passes. */
static int release_if(struct point *p, int flag) {
    if (flag) {
        free(p);
        return 1;
    }
    return 0;
}

int main(void) {
    struct point *made = make(4);
    int64_t kept = made->x + made->y;
    free(made);
    struct point *moved = make_moved(1, 6);
    kept += area(moved);
    free(moved);
    struct point *last = make(2);
    kept += finish_moved(last, 1);
    struct point *held = malloc(sizeof(struct point));
    held->x = 9;
    held->y = 0;
    if (!release_if(held, 0)) {
        kept += held->x;
        free(held);
    }
    struct point *perhaps = maybe_make(3);
    if (perhaps) {
        kept += perhaps->x;
        free(perhaps);
    }
    return (int)(boxed(5) + counted(1) + counted(0) + several() + kept);
}
