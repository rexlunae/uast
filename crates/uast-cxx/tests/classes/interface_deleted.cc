struct Shape {
    virtual ~Shape() {}
    virtual int area() const = 0;
};
struct Square : Shape {
    int side;
    Square(int s) : side(s) {}
    int area() const override { return side * side; }
};
static int measure(const Shape* s) { return s->area(); }
int main() {
    Shape* p = new Square(4);
    int a = measure(p);
    delete p;
    Square q(3);
    return a + measure(&q);
}
