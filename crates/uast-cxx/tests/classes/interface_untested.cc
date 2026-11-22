struct Shape {
    virtual int area() const = 0;
};
struct Square : Shape {
    int side;
    Square(int s) : side(s) {}
    int area() const override { return side * side; }
};
static int measure(const Shape& s) { return s.area(); }
// Called with null where it is not used: no test of `s` comes before
// the virtual call.
static int maybe(const Shape* s, bool use) {
    if (use) return s->area();
    return 1;
}
static void bump(int* k) { *k += 1; }
int main() {
    Square q(3);
    Square r(4);
    int k = 0;
    bump(&k);
    return measure(q) + maybe(&r, true) + maybe(nullptr, false) + k;
}
