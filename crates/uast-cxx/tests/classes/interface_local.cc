struct Shape {
    virtual int area() const = 0;
    virtual void grow(int by) = 0;
    virtual int area(int scale) const = 0;
};
struct Square : Shape {
    int side;
    Square(int s) : side(s) {}
    int area() const override { return side * side; }
    void grow(int by) override { side += by; }
    int area(int scale) const override { return side * side * scale; }
};
struct Dot : Shape {
    int n;
    Dot() : n(0) {}
    int area() const override { return n; }
    void grow(int by) override { n += by; }
    int area(int scale) const override { return n + scale; }
};
static int twice(const Shape& s) { return s.area() + s.area(2); }
static int through(Shape& s) { s.grow(1); return twice(s); }
int main() {
    Square q(2);
    Dot d;
    Shape* p = &q;
    p->grow(1);
    int a = p->area();
    Shape& r = d;
    r.grow(4);
    return a + through(q) + through(d) + r.area(1);
}
