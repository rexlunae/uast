void* operator new(unsigned long, void* p) noexcept { return p; }
struct Shape {
    virtual int area() const = 0;
};
struct Small : Shape {
    int n;
    Small(int v) : n(v) {}
    int area() const override { return n; }
};
struct Big : Shape {
    int n;
    Big(int v) : n(v) {}
    int area() const override { return n * 100; }
};
static int measure(const Shape& s) { return s.area(); }
static int bump(int* k) { return *k += 1; }
int main() {
    Small a(1);
    int first = measure(a);
    // Of the same size, and neither has a destructor that does anything.
    Big* b = new (&a) Big(2);
    int k = 0;
    bump(&k);
    return first + measure(*b) + k - 202;
}
