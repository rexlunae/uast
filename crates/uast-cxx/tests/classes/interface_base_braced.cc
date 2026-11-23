struct Shape {
    virtual int area() const = 0;
};
static int noted = 0;
static int ended = 0;
struct Tracker {
    int n;
    Tracker() : n(1) {}
    ~Tracker() { ended += n; }
};
struct Square : Shape {
    int side;
    Square(int s) : side(s) {}
    Square(const Square& from) : Shape({from}), side(from.side) {}
    Square(const Square& from, int more) : Shape({(++noted, from)}), side(from.side + more) {}
    Square(const Square& from, int more, int) : Shape{from}, side(more) {}
    Square(const Square& from, int, int, int) : Shape({(Tracker(), from)}), side(from.side + ended) {}
    int area() const override { return side * side; }
};
static int measure(const Shape& s) { return s.area(); }
int main() {
    Square a(3);
    Square b(a);
    Square c(a, 1);
    Square d(a, 5, 0);
    Square e(a, 0, 0, 0);
    return measure(b) + measure(c) * 2 + measure(d) + noted * 10 + measure(e) + ended * 50;
}
