struct Shape {
    virtual int area() const = 0;
};
struct Counter : Shape {
    unsigned long n;
    Counter(unsigned long v) : n(v) {}
    int area() const override { return (int)n; }
};
struct Other : Shape {
    unsigned long n;
    Other(unsigned long v) : n(v) {}
    int area() const override { return (int)n * 10; }
};
// Members narrower than eight bytes, padding after one, and a member
// with padding in it.
struct Pad {
    char c;
    int i;
};
struct Mixed : Shape {
    int side;
    char mark;
    Pad pad;
    Mixed(int s) : side(s), mark('a') { pad.c = 'b'; pad.i = s; }
    int area() const override { return side * side + (mark - 'a') + pad.i; }
};
static int measure(const Shape& s) { return s.area(); }
static void bump(int* k) { *k += 1; }
int main() {
    Counter a(2);
    Counter b = a;
    Counter c(7);
    c = a;
    Other o(1);
    Mixed m(3);
    Mixed p = m;
    Mixed q(1);
    q = m;
    int k = 0;
    bump(&k);
    return measure(a) + measure(b) + measure(c) + measure(o) + measure(m) + measure(p) +
           measure(q) + k;
}
