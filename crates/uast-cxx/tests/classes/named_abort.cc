struct Stopper {
    virtual int stop(bool abort) = 0;
};
struct Hard : Stopper {
    int n;
    Hard() : n(2) {}
    int stop(bool abort) override { return abort ? n : 0; }
};
static int ask(Stopper& s) { return s.stop(true); }
int main() {
    Hard h;
    return ask(h);
}
