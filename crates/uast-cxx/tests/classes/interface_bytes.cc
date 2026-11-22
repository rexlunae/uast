struct Shape {
    virtual int area() const = 0;
};
struct Square : Shape {
    int side;
    Square(int s) : side(s) {}
    int area() const override { return side * side; }
};
static int measure(const Shape& s) { return s.area(); }
int main() {
    Square q(3);
    unsigned char* raw = (unsigned char*)&q;
    raw[sizeof(void*)] = 5;
    return measure(q);
}
