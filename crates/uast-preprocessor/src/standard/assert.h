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
#define assert(e) ((e) ? (void)0 : abort())
#endif
