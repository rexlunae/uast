struct Shape {
    virtual int area() const = 0;
    virtual int more(const Shape& other) const = 0;
    virtual void take(Shape* from, int* count) = 0;
};
struct Square : Shape {
    int side;
    Square(int s) : side(s) {}
    int area() const override { return side * side; }
    int more(const Shape& other) const override { return area() - other.area(); }
    void take(Shape* from, int* count) override { side += from->area(); *count += 1; }
};
struct Rect : Shape {
    int w;
    int h;
    Rect(int a, int b) : w(a), h(b) {}
    int area() const override { return w * h; }
    int more(const Shape& other) const override { return area() - other.area(); }
    void take(Shape* from, int* count) override { w += from->area(); *count += 2; }
};
static int compare(const Shape& a, const Shape& b) { return a.more(b); }
int main() {
    Square q(4);
    Rect r(2, 5);
    int count = 0;
    Shape& s = q;
    s.take(&r, &count);
    r.take(&q, &count);
    return compare(q, r) + count + 100;
}
