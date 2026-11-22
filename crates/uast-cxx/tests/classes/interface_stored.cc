struct Shape {
    virtual int area() const = 0;
};
struct Square : Shape {
    int side;
    Square(int s) : side(s) {}
    int area() const override { return side * side; }
};
struct Rect : Shape {
    int w;
    int h;
    Rect(int a, int b) : w(a), h(b) {}
    int area() const override { return w * h; }
};
static const Shape* kept;
static void keep(const Shape* s) { kept = s; }
static int maybe(const Shape* s) { return s ? s->area() : 1; }
int main() {
    Square q(3);
    Rect r(2, 5);
    const Shape* all[2] = {&q, &r};
    int sum = 0;
    for (int i = 0; i < 2; i++) sum += all[i]->area();
    keep(&r);
    return sum + kept->area() + maybe(&q) + maybe(nullptr);
}
