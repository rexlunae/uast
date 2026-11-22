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
static int measure(const Shape& s) { return s.area(); }
static int inner(Square& q, int by) { q.grow(by); return measure(q); }
static int outer(Square* q) { return inner(*q, 1) + q->area(); }
int shared(const Square& q) { return measure(q) + 1; }
int main() {
    Square q(2);
    Square r(5);
    return outer(&q) + shared(r);
}
