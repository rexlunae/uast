static int ended = 0;
struct Shape {
    virtual ~Shape() {}
    virtual int area() const = 0;
};
struct Square : Shape {
    int side;
    Square(int s) : side(s) {}
    ~Square() { ended = ended * 10 + side; }
    int area() const override { return side * side; }
};
struct Dot : Shape {
    int n;
    Dot(int v) : n(v) {}
    int area() const override { return n; }
};
static int measure(const Shape& s) { return s.area(); }
static int run() {
    Square a(1);
    Dot d(4);
    {
        Square b(2);
        ended += measure(b);
    }
    return measure(a) + measure(d);
}
int main() {
    int r = run();
    return r + ended - 300;
}
