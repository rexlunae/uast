/* A shared library that exports `greet` and imports `puts`, stripped to its dynamic
   symbol table. */
int puts(const char *text);

int greet(void) { return puts("hello"); }
