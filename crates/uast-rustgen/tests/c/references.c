/* Pointers used as references to one value: each becomes a Rust reference,
   and the variable it reaches is read and written in place. */
#include <stdint.h>
#include <stddef.h>

struct pair {
    int16_t a;
    int64_t b;
};

struct crate {
    int tag;
    struct pair inner;
    int cells[3];
};

/* Reads only: a shared reference. */
static int64_t total(const struct pair *p) { return p->a + p->b; }

/* Writes: a mutable reference. */
static void bump(struct pair *p, int k) { p->b += k; }

/* Tested for null, and called with null: an optional reference. */
static void maybe(struct pair *p, int k) {
    if (p) {
        bump(p, k);
    }
}

/* A part of what a reference reaches, lent on. */
static void clear(struct crate *c) {
    c->tag = 0;
    c->cells[2] = 9;
    bump(&c->inner, 2);
    c->inner.a += (int16_t)c->cells[1];
}

static int first(const int *xs) { return xs ? *xs : -1; }

/* A field of what an optional reference reaches. */
static int64_t b_or(const struct pair *p, int64_t otherwise) { return p ? p->b : otherwise; }

static void swap(int *a, int *b) {
    int t = *a;
    *a = *b;
    *b = t;
}

/* A whole record written and read through a reference. */
static void reset(struct pair *p, const struct pair *from) { *p = *from; }

/* A pointer to a pointer: the reference reaches an address. */
static void advance(const char **cursor) { *cursor = *cursor + 1; }

static int64_t twice(struct pair *p) {
    bump(p, 1);
    bump(p, 1);
    return total(p);
}

int main(void) {
    struct pair x = {1, 2};
    bump(&x, 3);
    maybe(&x, 4);
    maybe(NULL, 4);
    struct crate c = {7, {1, 1}, {1, 2, 3}};
    clear(&c);
    int n = 5, m = 9;
    swap(&n, &m);
    swap(&c.cells[0], &n);
    struct pair y = {0, 0};
    reset(&y, &x);
    y.a += 2;
    const char *text = "abc";
    advance(&text);
    int64_t result = total(&x) + total(&c.inner) + c.cells[2] + c.cells[0] + n + m
        + first(NULL) + first(&m) + twice(&y) + text[0] + c.tag + b_or(&x, 1) + b_or(NULL, 3);
    return (int)(result % 251);
}
