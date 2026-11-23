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
struct Rect : Shape {
    int w;
    int h;
    Rect(int a, int b) : w(a), h(b) {}
    int area() const override { return w * h; }
    void grow(int by) override { w += by; }
};
static int total(const Shape& a, const Shape& b) { return a.area() + b.area(); }
static int grown(Shape* s, int by) { s->grow(by); return s->area(); }
int main() {
    Square q(3);
    Rect r(2, 5);
    int g = grown(&q, 1);
    int t = total(q, r);
    return g + t + r.area() - 25;
}
