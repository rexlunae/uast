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
// Members narrower than eight bytes, padding after one, a member with
// padding in it, an enumeration, a pointer and floating point numbers:
// each made from what the constructor is given, so that an object
// assigned to holds another value in every member before, and each
// weighed apart in the area, so that a member the copy leaves out
// changes it. The pointer of the object copied reaches one number, and
// that of the object assigned to another before, and the area reads
// through it, so that a copy that leaves it null changes the area too.
enum Hue { red = 1, green = 2 };
struct Pad {
    char c;
    int i;
};
static int anchor = 5;
static int other = 9;
struct Mixed : Shape {
    int side;
    char mark;
    Pad pad;
    Hue hue;
    const int* seen;
    double weight;
    float scale;
    Mixed(int s)
        : side(s), mark('a' + s), hue(s > 2 ? green : red), seen(s > 2 ? &anchor : &other),
          weight(s), scale(s + 1) {
        pad.c = 'b' + s;
        pad.i = s;
    }
    int area() const override {
        return side * side + (mark - 'a') * 3 + (pad.c - 'b') * 5 + pad.i * 7 + hue * 11 +
               *seen * 13 + (int)(weight * 17) + (int)(scale * 19);
    }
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
