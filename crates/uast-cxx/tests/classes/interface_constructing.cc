struct Shape {
    virtual int area() const = 0;
};
static int measure(const Shape& s) { return s.area(); }
struct Square : Shape {
    int side;
    int first;
    Square(int s) : side(s) { first = measure(*this) + area(); }
    int area() const override { return side * side; }
};
int main() {
    Square q(3);
    return q.first + measure(q);
}
