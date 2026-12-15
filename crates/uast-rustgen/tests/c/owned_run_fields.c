#include <stdint.h>
#include <stddef.h>

/* A record that owns a run of its values, which grows at its end. */
struct bag {
    int32_t *items;
    size_t len;
};

static void push(struct bag *b, int32_t v) {
    b->items = realloc(b->items, (b->len + 1) * sizeof(int32_t));
    b->items[b->len] = v;
    b->len += 1;
}

static int32_t at(const struct bag *b, size_t i) { return b->items[i]; }

int main(void) {
    struct bag b = {NULL, 0};
    push(&b, 5);
    push(&b, 7);
    int32_t r = (int32_t)b.len * 10 + at(&b, 1);
    free(b.items);
    return r;
}
