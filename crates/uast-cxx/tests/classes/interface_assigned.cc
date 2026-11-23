struct Shape {
    virtual int area() const = 0;
};
struct Name {
    int v;
    Name(int x) : v(x) {}
    Name& operator=(const Name& o) {
        v = o.v + 1;
        return *this;
    }
};
struct Square : Shape {
    int side;
    Name n;
    Square(int s) : side(s), n(s) {}
    int area() const override { return side * side + n.v; }
};
static int measure(const Shape& s) { return s.area(); }
int main() {
    Square a(2);
    Square b(3);
    b = a;
    return measure(a) + measure(b);
}
