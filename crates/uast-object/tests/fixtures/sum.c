/* The program every object-file fixture is built from. */
int total;

int sum(const int *values, int count) {
    int result = 0;
    for (int i = 0; i < count; i++)
        result += values[i] * 3;
    total = result;
    return result;
}

#if defined(__arm__)
__attribute__((target("thumb"))) int twice(int value) { return value * 2; }
#endif
