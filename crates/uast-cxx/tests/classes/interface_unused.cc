struct Shape {
    virtual int area() const = 0;
};
struct Square : Shape {
    int side;
    Square(int s) : side(s) {}
    int area() const override { return side * side; }
};
static int log(const Shape&) { return 7; }
static void twice(int* k) { *k *= 2; }
int main() {
    Square q(3);
    int k = 2;
    twice(&k);
    return log(q) + k + q.area();
}
