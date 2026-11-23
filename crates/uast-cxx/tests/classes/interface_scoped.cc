namespace geo {
struct Shape {
    virtual ~Shape() = default;
    virtual int area() const = 0;
};
struct Square : Shape {
    int side;
    Square(int s) : side(s) {}
    int area() const override { return side * side; }
};
}
template <typename T>
struct Box : geo::Shape {
    T v;
    Box(T x) : v(x) {}
    int area() const override { return (int)v * 2; }
};
static int measure(const geo::Shape& s) { return s.area(); }
int main() {
    geo::Square q(3);
    Box<int> b(4);
    Box<long> c(5);
    return measure(q) + measure(b) + measure(c);
}
