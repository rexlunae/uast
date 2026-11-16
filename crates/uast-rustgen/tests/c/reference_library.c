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
void credit(struct account *a, int64_t amount) { deposit(a, amount); }

/* A caller this file does not show may pass one account twice, and both
   are written: both stay addresses. */
int64_t transfer(struct account *from, struct account *to, int64_t amount) {
    from->balance -= amount;
    to->balance += amount;
    return from->balance + to->balance;
}

/* Neither is written, so one account passed twice is two shared
   references. */
int64_t total(const struct account *a, const struct account *b) {
    return a->balance + b->balance;
}

/* An account has no 16-bit part, so the two reach different values. */
void add_small(struct account *a, const int16_t *n) { a->balance += *n; }

/* An account has a 32-bit part, which `id` may be: both stay addresses. */
void rename_to(struct account *a, const int32_t *id) { a->id = *id; }
