/* Compare the predictor's cached tile costs against the distribution's
 * integer reference for dense, sparse, and single-symbol populations. */
#include "src/dsp/lossless_enc.c"
#include "src/enc/predictor_enc.c"

static uint32_t next_value(uint32_t* state) {
  *state = *state * 1664525u + 1013904223u;
  return *state;
}

/* Walk each run independently to check streak counts as well as entropy. */
static int check_combined(const uint32_t* x, const uint32_t* y, int n) {
  VP8LBitEntropy actual, expected;
  VP8LStreaks streaks, reference = {0};
  GetCombinedEntropyUnrefined_C(x, y, n, &actual, &streaks);
  VP8LBitEntropyInit(&expected);
  int start = 0;
  uint32_t previous = x[0] + y[0];
  for (int i = 1; i < n; ++i) {
    const uint32_t sum = x[i] + y[i];
    if (sum != previous) {
      GetEntropyUnrefinedHelper(sum, i, &previous, &start, &expected, &reference);
    }
  }
  GetEntropyUnrefinedHelper(0, n, &previous, &start, &expected, &reference);
  expected.entropy = VP8LFastSLog2(expected.sum) - expected.entropy;
  return actual.entropy == expected.entropy && actual.sum == expected.sum &&
         actual.max_val == expected.max_val && actual.nonzeros == expected.nonzeros &&
         actual.nonzero_code == expected.nonzero_code &&
         memcmp(&reference, &streaks, sizeof(reference)) == 0;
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
      if (!check_combined(tile, accumulated, trial + 1)) return 2;
      for (int i = 0; i < 256; ++i) {
        tile[i] = (i / (mode + 1)) % 3 ? 0 : 83;
      }
      if (!check_combined(tile, tile, trial + 1)) return 3;
    }
  }
  return 0;
}
