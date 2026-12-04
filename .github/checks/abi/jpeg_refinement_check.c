#include <assert.h>
#include <stdint.h>
#include "jpeg_refinement_mask.h"

int main(void)
{
#if JPEG_HAS_REFINEMENT_MASK
    /* Enumerate the diagonals independently of the production lookup. */
    if (!refinement_mask_available()) return 0;
    uint32_t state = 7351;
    for (unsigned scenario = 0; scenario < 1600; scenario++) {
        int16_t block[64] = {0};
        uint64_t expected = 0;
        unsigned k = 0;
        for (int diagonal = 0; diagonal <= 14; diagonal++) {
            for (int step = 0; step < 8; step++) {
                int y = diagonal % 2 ? step : 7-step, x = diagonal-y;
                if (x < 0 || x >= 8) continue;
                state = state * UINT32_C(1664525) + UINT32_C(1013904223);
                int16_t sample = (int16_t)(state >> 16);
                if (scenario < 64 ? k == scenario : state % (1 + scenario % 11) == 0)
                    block[8*y+x] = sample;
                if (block[8*y+x]) expected |= UINT64_C(1) << k;
                k++;
            }
        }
        assert(k == 64 && refinement_mask(block) == expected);
    }
#endif
    return 0;
}
