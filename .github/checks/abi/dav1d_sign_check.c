/* Compare the coefficient reader with the distribution decoder's unmodified
 * entropy DSP, including refill and end-of-buffer states. */
#include "config.h"
#include "src/msac.h"
#include <stdio.h>

static int match(MsacContext *reference, MsacContext *candidate) {
    unsigned bit = dav1d_msac_decode_bool_equi(reference);
    return dav1d_msac_decode_coeff_sign(candidate) == bit &&
           candidate->dif == reference->dif && candidate->rng == reference->rng &&
           candidate->cnt == reference->cnt && candidate->buf_pos == reference->buf_pos &&
           candidate->buf_end == reference->buf_end;
}

int main(void) {
    uint8_t bytes[129];
    unsigned checked = 0;
    for (unsigned pattern = 0; pattern < 4; ++pattern) {
        uint32_t state = 0x89abc7;
        for (unsigned i = 0; i < sizeof(bytes); ++i) {
            state = state * 1664525u + 1013904223u;
            bytes[i] = pattern == 0 ? 0 : pattern == 1 ? 255 :
                       pattern == 2 ? (i % 2 ? 0x55 : 0xaa) : (uint8_t)(state >> 24);
        }
        for (size_t length = 0; length <= sizeof(bytes); ++length) {
            MsacContext ref;
            dav1d_msac_init(&ref, bytes, length, 0);
            MsacContext candidate = ref;
            for (size_t bit = 0; bit < length * 8 + 32; ++bit, ++checked) {
                if (!match(&ref, &candidate)) return 1;
            }
        }
    }
    /* Check both interval boundaries for every valid normalized range. */
    const unsigned shift = sizeof(ec_win) * 8 - 16;
    for (unsigned range = 32768; range <= 65535; ++range) {
        const ec_win edge = (ec_win)(((range >> 8) << 7) + 4) << shift;
        const ec_win differences[] = {0, edge - 1, edge, ((ec_win)range << shift) - 1};
        for (unsigned i = 0; i < 4; ++i, ++checked) {
            MsacContext ref = {.buf_pos = bytes, .buf_end = bytes + sizeof(bytes),
                               .rng = range, .cnt = 24, .dif = differences[i]};
            MsacContext candidate = ref;
            if (!match(&ref, &candidate)) return 2;
        }
    }
    printf("Matched %u coefficient signs and reader states\n", checked);
    return 0;
}
