struct Square {
    int side;
    Square(int s) : side(s) {}
    int area() const { return side * side; }
};
extern Square g;
static int measure() { return g.area(); }
Square g(3);
int main() {
    g.side += 1;
    return measure() + g.side;
}
