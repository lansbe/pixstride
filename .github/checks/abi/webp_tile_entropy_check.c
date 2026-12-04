/* Compare the predictor's cached tile costs against the distribution's
 * integer reference for dense, sparse, and single-symbol populations. */
#include "src/dsp/lossless_enc.c"
#include "src/enc/predictor_enc.c"

static uint32_t next_value(uint32_t* state) {
  *state = *state * 1664525u + 1013904223u;
  return *state;
}

// Count each run directly so the reference does not use the optimized helper.
static void reference_entropy(const uint32_t* a, const uint32_t* b, int n,
                              VP8LBitEntropy* e, VP8LStreaks* s) {
  VP8LBitEntropyInit(e);
  memset(s, 0, sizeof *s);
  for (int i = 0; i < n;) {
    uint32_t v = a[i] + (b ? b[i] : 0);
    int j = i + 1;
    while (j < n && a[j] + (b ? b[j] : 0) == v) ++j;
    int len = j - i;
    if (v) {
      e->sum += v * len;
      e->entropy += VP8LFastSLog2(v) * len;
      e->nonzeros += len;
      e->nonzero_code = i;
      if (e->max_val < v) e->max_val = v;
    }
    if (len > 3) ++s->counts[v != 0];
    s->streaks[v != 0][len > 3] += len;
    i = j;
  }
  e->entropy = VP8LFastSLog2(e->sum) - e->entropy;
}

static int check_entropy(const uint32_t* a, const uint32_t* b, int n) {
  for (int k = 0; k < 2; ++k) {
    VP8LBitEntropy w, e;
    VP8LStreaks s, t;
    reference_entropy(a, k ? b : NULL, n, &w, &t);
    if (k)
      GetCombinedEntropyUnrefined_C(a, b, n, &e, &s);
    else
      GetEntropyUnrefined_C(a, n, &e, &s);
    if (e.sum != w.sum || e.max_val != w.max_val || e.nonzeros != w.nonzeros ||
        e.entropy != w.entropy || e.nonzero_code != w.nonzero_code ||
        memcmp(&s, &t, sizeof s))
      return 0;
  }
  return 1;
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
          CombinedShannonEntropy_C(tile, accumulated))
        return 1;
      if (!check_entropy(tile, accumulated, trial + 1)) return 2;
      for (int i = 0; i < 256; ++i) {
        tile[i] = (i / (mode + 1)) % 3 ? 0 : 83;
      }
      if (!check_entropy(tile, tile, trial + 1)) return 3;
    }
  }
  uint32_t a[1024], b[1024];
  for (unsigned trial = 0; trial < 16000; ++trial) {
    int n = 1 + (next_value(&seed) >> 7) % 1024;
    for (int i = 0; i < n; ++i) {
      uint32_t v = next_value(&seed) >> 13, z = next_value(&seed) >> 15;
      switch (trial % 8) {
        case 0:
          a[i] = v % 5;
          b[i] = z % 5;
          break;
        case 1:
          a[i] = i % 16 < 4 ? 0 : 1 + i % 3;
          b[i] = 0;
          break;
        case 2:
          a[i] = (i / 4) % 3 + (v % 7 == 0);
          b[i] = 0;
          break;
        case 3:
          a[i] = v % 13 == 0 ? z : 0;
          b[i] = i == n - 1;
          break;
        case 4:
          a[i] = v % 120 + 1;
          b[i] = z % 5;
          break;
        case 5:
          a[i] = i % 32 ? 0 : v;
          b[i] = 0;
          break;
        case 6:
          a[i] = v % 20000;
          b[i] = z % 15000;
          break;
        default:
          a[i] = b[i] = trial % 16 == 7 ? 0 : 23;
          break;
      }
    }
    if (!check_entropy(a, b, n)) return 4;
  }
  return 0;
}
