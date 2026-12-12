// The first/next/last API can change the caller's rounding mode. Keep
// all three inside one native call and restore it before returning to Rust.
#include "randomx.h"
#if defined(__SSE__) || defined(_M_X64)
#include <xmmintrin.h>
#else
#include <fenv.h>
#endif

void orien_randomx_batch(randomx_vm *vm, const uint8_t *input, size_t stride,
                         size_t count, uint8_t *output) {
#if defined(__SSE__) || defined(_M_X64)
    const unsigned int saved = _mm_getcsr();
#else
    fenv_t saved;
    if (fegetenv(&saved) != 0) {
        for (size_t i = 0; i < count; ++i)
            randomx_calculate_hash(vm, input + i * stride, stride, output + i * RANDOMX_HASH_SIZE);
        return;
    }
#endif
    randomx_calculate_hash_first(vm, input, stride);
    for (size_t i = 1; i < count; ++i) {
        randomx_calculate_hash_next(vm, input + i * stride, stride, output);
        output += RANDOMX_HASH_SIZE;
    }
    randomx_calculate_hash_last(vm, output);
#if defined(__SSE__) || defined(_M_X64)
    _mm_setcsr(saved);
#else
    fesetenv(&saved);
#endif
}
