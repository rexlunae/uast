#include <stdint.h>
#include <stddef.h>

struct account {
    int32_t id;
    int64_t balance;
};

/* Written on every path before anything else: `&mut account`. */
void deposit(struct account *a, int64_t amount) { a->balance += amount; }

/* Read on every path: `&account`. */
int64_t balance(const struct account *a) { return a->balance; }

/* Compared with null: `Option<&i32>`. */
int32_t peek(const int32_t *p, int32_t fallback) {
    if (!p) {
        return fallback;
    }
    return *p;
}

/* Not written on every path, so a caller may pass null: `Option<&mut i32>`. */
void store_if(int32_t *p, int flag, int32_t v) {
    if (flag) {
        *p = v;
    }
}

/* Passes its reference on. */
int64_t transfer(struct account *from, struct account *to, int64_t amount) {
    deposit(from, -amount);
    deposit(to, amount);
    return balance(from) + balance(to);
}
