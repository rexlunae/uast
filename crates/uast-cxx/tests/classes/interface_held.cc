struct Shape {
    virtual int area() const = 0;
};
struct Square : Shape {
    int side;
    Square() : side(1) {}
    Square(int s) : side(s) {}
    int area() const override { return side * side; }
};
// A class with no interface of its own that holds an object of a class
// that implements one, and one that holds an array of them between
// members of other widths: each copied where it is made and where it
// is assigned, the object assigned to holding other values before, and
// every member of each copy read into what the program gives.
struct Holder {
    Square s;
    Holder(int v) : s(v) {}
};
struct Row {
    char mark;
    Square s[2];
    long weight;
    Row(int v) : mark('a' + v), weight(v * 3) {
        s[0].side = v;
        s[1].side = v + 2;
    }
};
static int measure(const Shape& s) { return s.area(); }
int main() {
    Holder a(3);
    Holder b = a;
    Holder c(5);
    c = a;
    Row r(2);
    Row t = r;
    Row u(4);
    u = r;
    Square x(2);
    Square y = u.s[1];
    return measure(x) + measure(y) + b.s.side + c.s.side * 2 + (t.mark - 'a') +
           t.s[0].side * 17 + t.s[1].side * 5 + (int)t.weight * 13 + (u.mark - 'a') * 11 +
           u.s[0].side * 7 + (int)u.weight;
}
