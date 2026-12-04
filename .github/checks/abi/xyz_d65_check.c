/* Check every significand for the fixed D65 reciprocals used by XYZ2Lab. */
#include <fenv.h>
#include <float.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <vips/vips.h>

int main(void)
{
#if FLT_RADIX == 2 && FLT_MANT_DIG == 24 && DBL_MANT_DIG == 53 && FLT_EVAL_METHOD == 0
    const double white[] = { VIPS_D65_X0, VIPS_D65_Y0, VIPS_D65_Z0 };
    if (fesetround(FE_TONEAREST) != 0)
        return 1;
    for (unsigned c = 0; c < 3; ++c) {
        volatile double divisor = white[c];
        const double reciprocal = 1.0 / divisor;
        /* Scaling by powers of two preserves normal rounding. Cover the
         * subnormal boundary separately. Signs are symmetric at nearest. */
        for (unsigned e = 0; e <= 10; ++e) {
            const uint32_t exponent = e == 10 ? 127 : e;
            for (uint32_t m = 0; m < (1u << 23); ++m) {
                const uint32_t bits = (exponent << 23) | m;
                float input;
                memcpy(&input, &bits, sizeof(input));
                const float expected = (double)input / divisor;
                const float actual = (double)input * reciprocal;
                if (expected != actual) {
                    fprintf(stderr, "D65 channel %u differs at input %08x\n", c, bits);
                    return 1;
                }
            }
        }
    }
#endif
    return 0;
}
