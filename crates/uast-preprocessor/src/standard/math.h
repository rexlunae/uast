/* uast's model of <math.h>. No system header is read. */
#ifndef __UAST_MATH_H
#define __UAST_MATH_H
#define HUGE_VAL (__builtin_huge_val())
#define INFINITY (__builtin_inff())
#define NAN (__builtin_nanf(""))
#define M_PI 3.14159265358979323846
#define M_E 2.7182818284590452354
#ifdef __UAST_CXX
extern "C" {
#endif
double fabs(double);
double sqrt(double);
double cbrt(double);
double pow(double, double);
double exp(double);
double exp2(double);
double log(double);
double log2(double);
double log10(double);
double sin(double);
double cos(double);
double tan(double);
double asin(double);
double acos(double);
double atan(double);
double atan2(double, double);
double sinh(double);
double cosh(double);
double tanh(double);
double floor(double);
double ceil(double);
double round(double);
double trunc(double);
double fmod(double, double);
double hypot(double, double);
double fmin(double, double);
double fmax(double, double);
double copysign(double, double);
double ldexp(double, int);
double frexp(double, int *);
double modf(double, double *);
long lround(double);
float ldexpf(float, int);
long double ldexpl(long double, int);
float frexpf(float, int *);
long double frexpl(long double, int *);
float modff(float, float *);
long double modfl(long double, long double *);
long lroundf(float);
long lroundl(long double);
float fabsf(float);
float sqrtf(float);
float powf(float, float);
float floorf(float);
float ceilf(float);
float roundf(float);
float truncf(float);
float fmodf(float, float);
float sinf(float);
float cosf(float);
float expf(float);
float logf(float);
float fminf(float, float);
float fmaxf(float, float);
float cbrtf(float);
float exp2f(float);
float log2f(float);
float log10f(float);
float tanf(float);
float asinf(float);
float acosf(float);
float atanf(float);
float atan2f(float, float);
float sinhf(float);
float coshf(float);
float tanhf(float);
float hypotf(float, float);
float copysignf(float, float);
long double fabsl(long double);
long double sqrtl(long double);
long double cbrtl(long double);
long double powl(long double, long double);
long double expl(long double);
long double exp2l(long double);
long double logl(long double);
long double log2l(long double);
long double log10l(long double);
long double sinl(long double);
long double cosl(long double);
long double tanl(long double);
long double asinl(long double);
long double acosl(long double);
long double atanl(long double);
long double atan2l(long double, long double);
long double sinhl(long double);
long double coshl(long double);
long double tanhl(long double);
long double floorl(long double);
long double ceill(long double);
long double roundl(long double);
long double truncl(long double);
long double fmodl(long double, long double);
long double hypotl(long double, long double);
long double fminl(long double, long double);
long double fmaxl(long double, long double);
long double copysignl(long double, long double);
#ifdef __UAST_CXX
}
#endif
#endif
