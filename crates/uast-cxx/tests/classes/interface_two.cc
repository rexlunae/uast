struct Shape {
    virtual int area() const = 0;
};
struct Square : Shape {
    int side;
    Square(int s) : side(s) {}
    int area() const override { return side * side; }
};
struct Named {
    virtual int length() const = 0;
};
struct Label : Named {
    int letters;
    Label(int n) : letters(n) {}
    int length() const override { return letters; }
};
static int measure(const Shape& s) { return s.area(); }
static int count(const Named& n) { return n.length(); }
static void bump(int* k) { *k += 1; }
int main() {
    Square q(3);
    Label l(4);
    int k = 0;
    bump(&k);
    return measure(q) + count(l) + k;
}
