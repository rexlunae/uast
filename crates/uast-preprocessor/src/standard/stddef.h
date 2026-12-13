/* uast's model of <stddef.h>: the standard's declarations for the LP64
   data model translation targets. No system header is read. */
#ifndef __UAST_STDDEF_H
#define __UAST_STDDEF_H
typedef unsigned long size_t;
typedef long ptrdiff_t;
typedef long double max_align_t;
#ifndef __cplusplus
typedef int wchar_t;
#endif
#ifndef NULL
#ifdef __cplusplus
#define NULL nullptr
#else
#define NULL ((void *)0)
#endif
#endif
#define offsetof(type, member) __builtin_offsetof(type, member)
#ifdef __cplusplus
namespace std { typedef decltype(nullptr) nullptr_t; }
using std::nullptr_t;
#endif
#endif
