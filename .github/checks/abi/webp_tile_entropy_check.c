/* Compare the predictor's cached tile costs against the distribution's
 * integer reference for dense, sparse, and single-symbol populations. */
#include "src/dsp/lossless_enc.c"
#include "src/enc/predictor_enc.c"

static uint32_t next_value(uint32_t* state) {
  *state = *state * 1664525u + 1013904223u;
  return *state;
}

int main(void) {
  uint32_t seed = 12983475;
  VP8LFastSLog2Slow = FastSLog2Slow_C;
  for (int trial = 0; trial < 256; ++trial) {
    uint32_t accumulated[256] = {0};
    PopulationCost baseline;
    for (int i = 0; i < 256; ++i) {
      if ((i + trial) % (1 + trial % 17) == 0) {
        accumulated[i] = next_value(&seed) % 1000000;
      }
    }
    if (trial == 0) memset(accumulated, 0, sizeof(accumulated));
    InitPopulationCost(accumulated, &baseline);
    for (int mode = 0; mode < 16; ++mode) {
      uint32_t tile[256] = {0};
      for (int i = 0; i < 256; ++i) {
        if (mode && (i + trial) % mode == 0) {
          tile[i] = next_value(&seed) % (1u << mode);
        }
      }
      if (mode == 15) {
        memset(tile, 0, sizeof(tile));
        tile[trial] = 65535;
      }
      if (CombinedTileCost(tile, accumulated, &baseline) !=
          CombinedShannonEntropy_C(tile, accumulated)) return 1;
    }
  }
  return 0;
}
