#include <stdint.h>
#include <stddef.h>

struct point {
    int32_t x;
    int64_t y;
};

struct holder {
    struct point *inner;
    int32_t tag;
};

static int64_t area(const struct point *p) { return p->x * p->y; }

/* Gives the field a new value of its own. */
static void fill(struct holder *h, int32_t x) {
    h->inner = malloc(sizeof(struct point));
    h->inner->x = x;
    h->inner->y = 2;
    h->tag += 1;
}

/* Hands the field what it made. */
static void adopt(struct holder *h, int32_t x) {
    struct point *p = malloc(sizeof(struct point));
    p->x = x;
    p->y = 3;
    h->inner = p;
}

/* Reads through the field when something is there. */
static int64_t total(const struct holder *h) {
    if (h->inner == NULL) {
        return -1;
    }
    return area(h->inner) + h->inner->x;
}

/* Ends what the field holds. */
static void empty(struct holder *h) {
    free(h->inner);
    h->inner = NULL;
}

/* A record the program copies whole: were its field an owner the copy
   would be a second holder, so the field stays an address. */
struct kept {
    struct point *inner;
};

static int64_t copied(void) {
    struct kept a = {0};
    a.inner = malloc(sizeof(struct point));
    a.inner->x = 2;
    a.inner->y = 5;
    struct kept b = a;
    int64_t product = b.inner->x * b.inner->y;
    free(a.inner);
    return product;
}

/* A field whose pointer is read into a variable of its own, to walk a
   chain: the variable and the field would both hold it, so it stays an
   address. */
struct node {
    int32_t value;
    struct node *next;
};

static int64_t walked(void) {
    struct node *second = malloc(sizeof(struct node));
    second->value = 30;
    second->next = NULL;
    struct node *first = malloc(sizeof(struct node));
    first->value = 12;
    first->next = second;
    int64_t sum = 0;
    for (struct node *n = first; n; n = n->next) {
        sum += n->value;
    }
    free(second);
    free(first);
    return sum;
}

int main(void) {
    struct holder h = {0};
    int64_t seen = total(&h);
    fill(&h, 4);
    seen += total(&h);
    empty(&h);
    seen += total(&h);
    adopt(&h, 5);
    seen += total(&h);
    seen += h.inner->y + h.tag;
    free(h.inner);
    return (int)(seen + copied() + walked());
}
