#include <stdint.h>
#include <stddef.h>

/* Reads up to the first zero: given only literals, it is text. */
static size_t length(const char *s) {
    size_t n = 0;
    while (s[n]) {
        n++;
    }
    return n;
}

/* Hands what it is given on, and has the library measure it. */
static int count(const char *s, char c) {
    int k = 0;
    size_t n = length(s);
    for (size_t i = 0; i < n; i++) {
        if (s[i] == c) {
            k++;
        }
    }
    return k + (int)strlen(s);
}

/* Given a literal and an array of its caller's: bytes. */
static int total(const char *s) {
    int sum = 0;
    for (size_t i = 0; i < strlen(s); i++) {
        sum += s[i];
    }
    return sum;
}

/* Reads only the first: still all of what it is given. */
static int first(const char *s) {
    return s[0];
}

/* Writes: given a literal, which is not written, it is an address. */
static void stamp(char *s) {
    s[0] = 'X';
}

/* Given a pointer that a global holds: an address. */
static int initial(const char *s) {
    return s[0];
}

static const char *const greeting = "hello";

int main(void) {
    char local[4] = {'a', 'b', 'a', 0};
    int seen = (int)length("hello, world");
    seen += count("banana", 'a');
    seen += count("caf\xc3\xa9 \"au lait\"\n", 'a');
    seen += total("abc") % 50;
    seen += total(local) % 50;
    seen += first("zero\0inside");
    seen += (int)strlen(local);
    seen += (int)strlen("four");
    seen += initial(greeting);
    if (seen < 0) {
        stamp("never");
    }
    return seen % 251;
}
