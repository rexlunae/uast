struct Point {
    int x;
    int y;
    Point(int a, int b) : x(a), y(b) {}
    int dot(const Point& o) const { return x * o.x + y * o.y; }
    void scale(int k) { x *= k; y *= k; }
    static int origin() { return 0; }
    Point plus(const Point& o) const { return Point(x + o.x, y + o.y); }
};
struct Rect {
    Point lo;
    Point hi;
    Rect(int a, int b, int c, int d) : lo(a, b), hi(c, d) {}
    int area() const { return (hi.x - lo.x) * (hi.y - lo.y); }
    ~Rect() { lo.x = 0; }
};
static int twice(Point* p) { p->scale(2); return p->x; }
static void bump(int& n) { n += 1; }
int main() {
    Point a(1, 2);
    Point b(3, 4);
    a.scale(2);
    Point c = a.plus(b);
    Rect r(0, 0, c.x, c.y);
    int n = twice(&b);
    bump(n);
    return a.dot(b) + r.area() + n + Point::origin();
}
