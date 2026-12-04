/* Differential check against the upstream VP8 writer, including long carry
 * runs and alternating between ordinary and batched writes. */
#include "src/utils/bit_writer_utils.h"

#include <stdint.h>
#include <stdio.h>
#include <string.h>

static uint32_t random_state = 4271;
static uint32_t next_random(void) {
    random_state = random_state * 1664525u + 1013904223u;
    return random_state;
}

int main(void) {
    uint64_t total_bits = 0;
    int longest_run = 0;
    for (int trial = 0; trial < 12000; ++trial) {
        VP8BitWriter reference, actual;
        if (!VP8BitWriterInit(&reference, trial % 17) || !VP8BitWriterInit(&actual, trial % 17))
            return 1;
        const int groups = 1 + next_random() % 30;
        for (int group = 0; group < groups; ++group) {
            const int length = next_random() % 180;
            VP8BlockWriter batch = VP8BlockStart(&actual);
            for (int i = 0; i < length; ++i) {
                uint32_t value = next_random();
                int bit = value >> 31;
                int probability = (value >> 8) & 255;
                switch (trial % 6) {
                case 1: bit = 1; probability = 128; break;
                case 2: probability = (i & 1) ? 0 : 255; break;
                case 3: bit = 0; probability = 0; break;
                case 4: bit = 1; probability = 255; break;
                case 5: bit = (value >> 24) % 7 != 0; break;
                }
                VP8PutBit(&reference, bit, probability);
                if (group % 3 == 0)
                    VP8PutBit(&actual, bit, probability);
                else
                    VP8BlockBit(&actual, &batch, bit, probability);
                ++total_bits;
            }
            if (group % 3 != 0)
                VP8BlockFinish(&actual, &batch);
            if (reference.range_ != actual.range_ || reference.nb_bits_ != actual.nb_bits_ ||
                VP8BitWriterPos(&reference) != VP8BitWriterPos(&actual))
                return 2;
            if (reference.run_ > longest_run)
                longest_run = reference.run_;
        }
        VP8BitWriterFinish(&reference);
        VP8BitWriterFinish(&actual);
        if (reference.error_ || actual.error_ || reference.pos_ != actual.pos_ ||
            memcmp(reference.buf_, actual.buf_, actual.pos_))
            return 3;
        VP8BitWriterWipeOut(&reference);
        VP8BitWriterWipeOut(&actual);
    }
    printf("VP8 bitstream equivalence: %llu bits, longest pending carry run %d\n",
           (unsigned long long)total_bits, longest_run);
    return longest_run < 256;
}
