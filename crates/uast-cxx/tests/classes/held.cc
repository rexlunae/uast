static int trail = 0;
struct Tag {
    int id;
    explicit Tag(int i) : id(i) {}
    ~Tag() { trail = trail * 10 + id; }
};
struct Pair {
    Tag first;
    Tag second;
    Pair(int a, int b) : first(a), second(b) {}
};
int main() {
    {
        Tag lone(1);
        Pair both(2, 3);
    }
    return trail % 251;
}
