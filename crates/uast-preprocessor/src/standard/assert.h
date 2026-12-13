/* uast's model of <assert.h>: a failed assertion aborts. */
#undef assert
#ifdef NDEBUG
#define assert(e) ((void)0)
#else
#ifdef __UAST_CXX
extern "C" void abort(void);
#else
void abort(void);
#endif
/* In C++ the global one, whatever a namespace of the caller's declares. */
#ifdef __UAST_CXX
#define assert(e) ((e) ? (void)0 : ::abort())
#else
#define assert(e) ((e) ? (void)0 : abort())
#endif
#endif
