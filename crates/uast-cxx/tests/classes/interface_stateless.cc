struct Shape {
    virtual int area() const = 0;
};
struct Square : Shape {
    int side;
    Square(int s) : side(s) {}
    int area() const override { return side * side; }
};
// No data of its own: its objects hold their class's number alone.
struct Unit : Shape {
    int area() const override { return 1; }
};
static int measure(const Shape& s) { return s.area(); }
int main() {
    Square q(3);
    Unit u;
    Unit v = u;
    return measure(q) + measure(u) + measure(v) - 11;
}
