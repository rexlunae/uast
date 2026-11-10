int counter = 5;
const int table[4] = {10, 20, 30, 40};
unsigned char bytes[3] = {1, 2, 255};
long long big = 0x123456789LL;
int zeroed[8];
const char greeting[] = "hi";

int bump(int by) {
    counter += by;
    return counter;
}

int lookup(int i) {
    return table[i & 3];
}

int sum_bytes(void) {
    return bytes[0] + bytes[1] + bytes[2];
}

int store(int i, int v) {
    zeroed[i & 7] = v;
    return zeroed[0] + zeroed[i & 7];
}

long long get_big(void) { return big; }

int nth_char(int i) { return greeting[i & 1]; }
