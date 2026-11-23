struct Shape {
    virtual int area() const = 0;
    virtual void grow(int by) = 0;
};
struct Square : Shape {
    int side;
    Square(int s) : side(s) {}
    int area() const override { return side * side; }
    void grow(int by) override { side += by; }
};
static int maybe(const Shape* s) {
    if (s) return s->area();
    return 1;
}
static int either(const Shape* a, const Shape* b) { return maybe(a) + maybe(b); }
static void bump(Shape* s, int by) {
    if (s) s->grow(by);
}
int main() {
    Square q(3);
    bump(&q, 1);
    bump(nullptr, 5);
    return either(&q, nullptr) + maybe(&q);
}
