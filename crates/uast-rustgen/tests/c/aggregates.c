/* Structs, unions, arrays, globals, static locals and strings. */
#include <stdint.h>
#include <stddef.h>

struct point {
    int x;
    int y;
};

typedef struct {
    char tag;
    int64_t wide;
    struct point corners[2];
} box;

union bits {
    uint32_t word;
    uint8_t bytes[4];
};

struct node {
    int value;
    struct node *next;
};

static int counter = 7;
int table[5] = {1, 2, [4] = 9};
const char *greeting = "hi there";
char letters[] = "abc";
struct point origin = {.y = 3};
int *second = &table[1];
box shapes[2] = {{'a', 100, {{1, 2}, {3, 4}}}, {.tag = 'b', .corners = {[1] = {.x = 5}}}};

static struct point add(struct point a, struct point b) {
    struct point r = {a.x + b.x, a.y + b.y};
    return r;
}

static int length(const char *s) {
    int n = 0;
    while (s[n] != 0) {
        n++;
    }
    return n;
}

static int sum(const int *values, size_t n) {
    int total = 0;
    for (size_t i = 0; i < n; i++) {
        total += values[i];
    }
    return total;
}

static void scale(struct point *p, int k) {
    p->x *= k;
    p->y = p->y * k;
}

static int next_id(void) {
    static int id = 100;
    id++;
    return id;
}

static void bump(int *p) {
    (*p)++;
}

static int list_sum(struct node *head) {
    int total = 0;
    for (struct node *n = head; n != NULL; n = n->next) {
        total += n->value;
    }
    return total;
}

int main(void) {
    int result = 0;
    struct point a = {1, 2};
    struct point b;
    b.x = 10;
    b.y = 20;
    struct point c = add(a, b);
    result += c.x + c.y;

    int grid[3][4];
    for (int i = 0; i < 3; i++) {
        for (int j = 0; j < 4; j++) {
            grid[i][j] = i * 4 + j;
        }
    }
    result += grid[2][3] + sum(grid[1], 4);
    result += (int)(sizeof grid / sizeof grid[0]);

    scale(&a, 3);
    result += a.x * 100 + a.y;

    union bits u;
    u.word = 0x01020304;
    result += u.bytes[0] + u.bytes[3] * 2;

    result += length(greeting) + length(letters) + (int)sizeof letters;
    result += table[0] + table[1] + table[2] + table[4] + *second;
    result += origin.x + origin.y;
    result += shapes[0].corners[1].y + shapes[1].corners[1].x + shapes[0].tag + shapes[1].tag;
    result += (int)shapes[0].wide;

    counter += 5;
    result += counter;
    bump(&counter);
    result += counter;

    int local = 4;
    bump(&local);
    bump(&local);
    result += local;

    int values[4] = {5, 6, 7, 8};
    int *p = values;
    *p++ = 50;
    p[1] += 2;
    result += sum(values, 4);

    result += next_id() + next_id();

    struct node n3 = {3, NULL};
    struct node n2 = {2, &n3};
    struct node n1 = {1, &n2};
    result += list_sum(&n1);

    box copy = shapes[0];
    copy.corners[0].x = 42;
    result += copy.corners[0].x + shapes[0].corners[0].x;

    char word[8] = "xyz";
    word[1] = 'Y';
    result += word[0] + word[1] + word[3];

    struct point *pp = &c;
    pp->x = 1000;
    result += c.x;

    return result % 251;
}
