static int x__1(int a) { return a + 1; }
static int t__2(int a) { return a + 2; }
static int at__1(int a) { return a + 3; }
struct Point { int v; Point(int a) : v(a) {} int get() const { return v; } };
static int twice(const Point& p) { return p.get() * 2; }
int main() {
    int x = 3;
    Point p(x);
    int y = x__1(x) + t__2(x);
    return y + at__1(twice(p));
}
