static int total(int a) { return a + 1; }
static int by(int a) { return a + 2; }
struct Shape {
    virtual int grow(int total, int by) = 0;
};
struct Square : Shape {
    int side;
    Square(int s) : side(s) {}
    int grow(int total, int by) override { side += total + by; return side; }
};
static int ask(Shape& s) { return s.grow(total(1), by(1)); }
int main() {
    Square q(3);
    return ask(q);
}
