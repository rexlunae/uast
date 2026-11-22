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
static int measure(const Shape& s) { return s.area(); }
static void bump(int* k) { *k += 1; }
int main() {
    Counter a(2);
    Counter b = a;
    Counter c(7);
    c = a;
    Other o(1);
    int k = 0;
    bump(&k);
    return measure(a) + measure(b) + measure(c) + measure(o) + k;
}
