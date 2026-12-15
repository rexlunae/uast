/* uast's model of <stddef.h>: the standard's declarations for the LP64
   data model translation targets. No system header is read. */
#ifndef __UAST_STDDEF_H
#define __UAST_STDDEF_H
typedef unsigned long size_t;
typedef long ptrdiff_t;
/* As glibc declares it for x86-64: 32 bytes, aligned to 16. */
typedef struct {
  long long __uast_max_align_ll;
  long double __uast_max_align_ld;
} max_align_t;
#ifndef __UAST_CXX
typedef int wchar_t;
#endif
#ifndef NULL
#ifdef __UAST_CXX
#define NULL nullptr
#else
#define NULL ((void *)0)
#endif
#endif
#define offsetof(type, member) __builtin_offsetof(type, member)
#ifdef __UAST_CXX
namespace std { typedef decltype(nullptr) nullptr_t; }
using std::nullptr_t;
#endif
#endif
