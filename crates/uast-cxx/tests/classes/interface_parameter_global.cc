static int count = 0;
static int by = 2;
struct Shape {
    virtual int area() const = 0;
    virtual void grow(int count) = 0;
    virtual void shrink(int by) = 0;
};
struct Square : Shape {
    int side;
    Square(int s) : side(s) {}
    int area() const override { return side * side; }
    void grow(int n) override {
        side += n;
        count += 1;
    }
    void shrink(int n) override { side -= n; }
};
static int grown(Shape& s) {
    s.grow(by);
    s.shrink(1);
    return s.area();
}
int main() {
    Square q(3);
    return grown(q) + count;
}
