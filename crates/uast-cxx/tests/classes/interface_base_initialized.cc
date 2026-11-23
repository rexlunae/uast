struct Shape {
    virtual int area() const = 0;
};
static int copies = 0;
static int ended = 0;
struct Square : Shape {
    int side;
    Square(int s) : Shape(), side(s) {}
    Square(int s, const Square& from) : Shape((++copies, from)), side(s + from.side) {}
    Square(const Square& from, int more, int) : Shape(Square(from.side + more)), side(ended + more) {}
    ~Square() { ended += 1; }
    int area() const override { return side * side; }
};
static int measure(const Shape& s) { return s.area(); }
int main() {
    Square a(1);
    Square b(2, a);
    Square c(a, 2, 0);
    return measure(b) * 10 + measure(c) + copies * 100 + ended;
}
