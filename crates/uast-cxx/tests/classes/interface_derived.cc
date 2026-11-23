struct Shape {
    virtual int area() const = 0;
};
struct Square : Shape {
    int side;
    Square(int s) : side(s) {}
    int area() const override { return side * side; }
};
struct Cube : Square {
    int depth;
    Cube(int s, int d) : Square(s), depth(d) {}
    int area() const override { return side * side * depth; }
};
static int measure(const Shape& s) { return s.area(); }
int main() {
    Square q(3);
    Cube c(2, 5);
    return measure(q) + measure(c);
}
