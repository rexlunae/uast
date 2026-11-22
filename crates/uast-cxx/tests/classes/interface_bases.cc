struct Shape {
    virtual int area() const = 0;
};
struct Named {
    virtual int length() const = 0;
};
// Two bases.
struct Square : Shape, Named {
    int side;
    Square(int s) : side(s) {}
    int area() const override { return side * side; }
    int length() const override { return side; }
};
// A virtual base.
struct Dot : virtual Shape {
    int n;
    Dot(int v) : n(v) {}
    int area() const override { return n; }
};
// A base with a member that is not a pure virtual function.
struct Sized {
    virtual int size() const = 0;
    int twice() const { return size() * 2; }
};
struct Crate : Sized {
    int n;
    Crate(int v) : n(v) {}
    int size() const override { return n; }
};
static int measure(const Shape& s) { return s.area(); }
static int count(const Named& n) { return n.length(); }
static int sized(const Sized& s) { return s.size(); }
int main() {
    Square q(3);
    Dot d(4);
    Crate c(5);
    return measure(q) + count(q) + measure(d) + sized(c) + c.twice();
}
