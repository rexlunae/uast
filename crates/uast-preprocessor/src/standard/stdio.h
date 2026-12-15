/* uast's model of <stdio.h>: the C standard's functions by name, kept as
   the system's. No system header is read. */
#ifndef __UAST_STDIO_H
#define __UAST_STDIO_H
#include <stddef.h>
typedef struct __uast_FILE FILE;
typedef long fpos_t;
#define EOF (-1)
#define BUFSIZ 8192
#define SEEK_SET 0
#define SEEK_CUR 1
#define SEEK_END 2
#ifdef __UAST_CXX
extern "C" {
#endif
/* stdin, stdout and stderr are not modelled: they are objects of the C
   library that a translated program has no way to name yet, and a null
   stand-in would be wrong, so a program that names one is refused. */
int printf(const char *, ...);
int fprintf(FILE *, const char *, ...);
int sprintf(char *, const char *, ...);
int snprintf(char *, size_t, const char *, ...);
int scanf(const char *, ...);
int fscanf(FILE *, const char *, ...);
int sscanf(const char *, const char *, ...);
int puts(const char *);
int fputs(const char *, FILE *);
int putchar(int);
int fputc(int, FILE *);
int putc(int, FILE *);
int getchar(void);
int fgetc(FILE *);
int getc(FILE *);
int ungetc(int, FILE *);
char *fgets(char *, int, FILE *);
FILE *fopen(const char *, const char *);
FILE *freopen(const char *, const char *, FILE *);
FILE *fdopen(int, const char *);
int fclose(FILE *);
int fflush(FILE *);
size_t fread(void *, size_t, size_t, FILE *);
size_t fwrite(const void *, size_t, size_t, FILE *);
int fseek(FILE *, long, int);
long ftell(FILE *);
void rewind(FILE *);
int feof(FILE *);
int ferror(FILE *);
void clearerr(FILE *);
int fileno(FILE *);
void perror(const char *);
int remove(const char *);
int rename(const char *, const char *);
FILE *tmpfile(void);
int setvbuf(FILE *, char *, int, size_t);
void setbuf(FILE *, char *);
#ifdef __UAST_CXX
}
#endif
#endif
