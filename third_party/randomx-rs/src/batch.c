#include "randomx.h"
#include <assert.h>

#if defined(__SSE__) || defined(__SSE2__) || defined(_M_X64) || (defined(_M_IX86_FP) && _M_IX86_FP > 0)
#define USE_CSR_INTRINSICS
#include <xmmintrin.h>
#else
#include <fenv.h>
#endif

// Keep the pipeline inside a single native call. The first/next/last API
// changes rounding modes, which must be restored before returning to Rust.
void orien_randomx_batch(randomx_vm* machine, const uint8_t* inputs, size_t width,
    size_t count, uint8_t* output) {
    assert(count > 0 && width > 0);
#ifdef USE_CSR_INTRINSICS
    const unsigned int fpstate = _mm_getcsr();
#else
    fenv_t fpstate;
    fegetenv(&fpstate);
#endif
    randomx_calculate_hash_first(machine, inputs, width);
    for (size_t i = 1; i < count; ++i) {
        randomx_calculate_hash_next(machine, inputs + i * width, width, output);
        output += RANDOMX_HASH_SIZE;
    }
    randomx_calculate_hash_last(machine, output);
#ifdef USE_CSR_INTRINSICS
    _mm_setcsr(fpstate);
#else
    fesetenv(&fpstate);
#endif
}
