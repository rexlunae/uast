/* Objects whose address is taken, read and written both directly and
   through pointers. */
#include <stdint.h>
#include <stddef.h>

struct pair {
    int16_t a;
    int64_t b;
};

struct pair global_pair = {3, 4};
int buffer[6];
int cursor;

static struct pair make(int k) {
    struct pair p = {(int16_t)k, k * 2};
    return p;
}

static void fill(int *begin, int *end, int v) {
    while (begin != end) {
        *begin = v;
        begin++;
        v++;
    }
}

static int64_t total(const struct pair *p, int n) {
    int64_t t = 0;
    for (int i = 0; i < n; i++) {
        t += p[i].a + p[i].b;
    }
    return t;
}

static int *slot(void) {
    cursor++;
    return &buffer[cursor];
}

static const char *pick(int k) {
    return k ? "yes" : "no";
}

int main(void) {
    int64_t result = 0;
    struct pair items[3];
    for (int i = 0; i < 3; i++) {
        items[i] = make(i + 1);
    }
    struct pair *last = &items[2];
    last->b = 100;
    items[2].a += 7;
    result += total(items, 3) + items[2].a + last->a;

    fill(buffer, &buffer[6], 10);
    *slot() += 1000;
    *slot() = 5;
    result += buffer[1] + buffer[2] + buffer[5] + cursor;

    int16_t *pa = &global_pair.a;
    *pa = 9;
    global_pair.b += *pa;
    result += global_pair.a + global_pair.b;

    result += make(6).b;
    struct pair chosen = result > 0 ? make(2) : global_pair;
    result += chosen.b;

    int x = 1;
    int *px = &x;
    x = 41;
    *px += 1;
    result += x;

    const char *s = pick(1);
    result += s[0] + pick(0)[1];

    static int history[4];
    history[cursor % 4] = 77;
    result += history[2] + (int)(sizeof history);

    return (int)(result % 253);
}
