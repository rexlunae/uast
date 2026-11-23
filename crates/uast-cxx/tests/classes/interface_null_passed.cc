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
static int of(const Square* q) { return maybe(q); }
static void bump(Shape* s, int by) {
    if (s) s->grow(by);
}
static void twice(Shape* s, int by) {
    bump(s, by);
    bump(s, by);
}
static void grown(Square* q, int by) { bump(q, by); }
static int lent = 1;
int main() {
    Square q(3);
    twice(&q, 1);
    twice(nullptr, 5);
    grown(&q, lent);
    grown(nullptr, 2);
    return of(&q) + of(nullptr);
}
