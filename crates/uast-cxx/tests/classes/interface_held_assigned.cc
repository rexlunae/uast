struct Shape {
    virtual int area() const = 0;
};
struct Square : Shape {
    int side;
    Square() : side(1) {}
    Square(int s) : side(s) {}
    int area() const override { return side * side; }
};
// A member with an assignment of its own, so that the assignment of the
// class that holds it is written out member by member.
struct Name {
    int v;
    Name(int x) : v(x) {}
    Name& operator=(const Name& o) {
        v = o.v + 1;
        return *this;
    }
};
// A class with no interface of its own that holds an array of objects
// of a class that implements one, assigned where it holds other values.
struct Row {
    Name n;
    Square s[2];
    Row(int v) : n(v) {
        s[0].side = v;
        s[1].side = v + 1;
    }
};
static int measure(const Shape& s) { return s.area(); }
int main() {
    Row a(2);
    Row b(5);
    b = a;
    Square x(3);
    return measure(x) + b.s[0].side * 3 + b.s[1].side * 5 + b.n.v * 7;
}
