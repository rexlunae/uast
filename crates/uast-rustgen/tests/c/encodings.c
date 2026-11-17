#include <stdint.h>
#include <stddef.h>

/* Reads up to its zero, which a string in Rust does not hold. */
static size_t length(const char *s) {
    size_t n = 0;
    while (s[n]) {
        n++;
    }
    return n;
}

/* Reads each byte, and has the library measure. */
static int vowels(const char *s) {
    int k = 0;
    for (size_t i = 0; i < strlen(s); i++) {
        if (s[i] == 'a' || s[i] == 'e' || s[i] == 'i') {
            k++;
        }
    }
    return k;
}

/* The bytes as numbers: of the encoding, not characters. */
static int raw(const char *s) {
    int sum = 0;
    for (size_t i = 0; s[i]; i++) {
        sum += (unsigned char)s[i];
    }
    return sum % 97;
}

/* Given bytes that are no text in UTF-8. */
static int weigh(const char *s) {
    return (unsigned char)s[0] + (int)strlen(s);
}

/* Two texts, each its own. */
static int pick(const char *name, const char *alt) {
    return name[0] == alt[0] ? (int)length(name) : (int)strlen(alt);
}

/* May be given nothing. */
static int maybe(const char *s) {
    if (!s) {
        return 7;
    }
    return s[0];
}

int main(void) {
    int seen = (int)length("na\xc3\xafve \"quoted\"\n");
    seen += vowels("recitative");
    seen += raw("\xe6\x97\xa5\xe6\x9c\xac");
    seen += raw("plain");
    seen += weigh("\xff\xfe!");
    seen += pick("left", "right");
    seen += maybe(NULL) + maybe("m");
    return seen % 251;
}
