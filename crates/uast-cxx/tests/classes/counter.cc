struct Counter {
    int count;
    int step;
    Counter(int s) : count(0), step(s) {}
    void bump() { count += step; }
    int get() const { return count; }
};
int main() {
    Counter k(3);
    k.bump();
    k.bump();
    return k.get();
}
