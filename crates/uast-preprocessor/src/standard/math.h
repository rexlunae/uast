/* uast's model of <math.h>. No system header is read. */
#ifndef __UAST_MATH_H
#define __UAST_MATH_H
#define HUGE_VAL (__builtin_huge_val())
#define INFINITY (__builtin_inff())
#define NAN (__builtin_nanf(""))
#define M_PI 3.14159265358979323846
#define M_E 2.7182818284590452354
#ifdef __cplusplus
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
#ifdef __cplusplus
}
#endif
#endif
