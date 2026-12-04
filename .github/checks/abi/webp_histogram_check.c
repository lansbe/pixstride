/* Compare lossless cluster decisions with full, untrimmed histograms. */
#include <stdint.h>
#include <stdio.h>
#include "src/dsp/lossless_enc.c"
#include "src/enc/histogram_enc.c"

static uint32_t sample(uint32_t *state) {
  *state = *state * 1664525u + 1013904223u;
  return *state;
}

static uint32_t *channel(VP8LHistogram *h, int c, int *n) {
  *n = NUM_LITERAL_CODES;
  switch (c) {
    case 0: *n = VP8LHistogramNumCodes(h->palette_code_bits_); return h->literal_;
    case 1: return h->red_;
    case 2: return h->blue_;
    case 3: return h->alpha_;
    default: *n = NUM_DISTANCE_CODES; return h->distance_;
  }
}

static void populate(VP8LHistogram *h, int trial, uint32_t *state) {
  for (int c = 0; c < 5; ++c) {
    int n;
    uint32_t *bins = channel(h, c, &n);
    int pad = trial % 18;
    for (int i = 0; i < n; ++i) {
      uint32_t value = 0;
      switch ((trial + c) % 8) {
        case 0: break;
        case 1: value = (i == 0 || i == n - 1) ? 257 : 0; break;
        case 2: value = i == pad ? 65535 : 0; break;
        case 3: value = i == n - 1 - pad ? 2048 : 0; break;
        case 4: value = i >= pad && i < n - pad ? (uint32_t)(1 + i / 4) : 0; break;
        case 5: value = (i % 7 < 3) ? 0 : 83; break;
        case 6: value = (sample(state) >> 24) < 32 ? sample(state) % 10000 : 0; break;
        default: value = sample(state) % 4096; break;
      }
      bins[i] = value;
    }
  }
  UpdateHistogramCost(h);
}

/* Scan every original bin and use the upstream scalar extra-bit costs. */
static int check_merge(VP8LHistogram *a, VP8LHistogram *b, VP8LHistogram *out) {
  uint64_t expected = 0, found = 0;
  for (int c = 0; c < 5; ++c) {
    int n;
    uint32_t *x = channel(a, c, &n), *y = channel(b, c, &n);
    VP8LBitEntropy entropy;
    VP8LStreaks stats;
    GetCombinedEntropyUnrefined_C(x, y, n, &entropy, &stats);
    uint64_t cost = BitsEntropyRefine(&entropy) + FinalHuffmanCost(&stats);
    if (cost != GetCombinedEntropy(x, y, n, a->used_bins_[c], b->used_bins_[c])) return 0;
    expected += cost;
  }
  expected += (uint64_t)ExtraCostCombined_C(a->literal_ + NUM_LITERAL_CODES,
                b->literal_ + NUM_LITERAL_CODES, NUM_LENGTH_CODES) << LOG_2_PRECISION_BITS;
  expected += (uint64_t)ExtraCostCombined_C(a->distance_, b->distance_,
                NUM_DISTANCE_CODES) << LOG_2_PRECISION_BITS;
  if (GetCombinedHistogramEntropy(a, b, expected - 1, &found) ||
      GetCombinedHistogramEntropy(a, b, expected, &found) ||
      !GetCombinedHistogramEntropy(a, b, expected + 1, &found) ||
      found != expected) return 0;
  HistogramAdd(a, b, out);
  for (int c = 0; c < 5; ++c) {
    int n;
    uint32_t *bins = channel(out, c, &n);
    VP8LBinRange range = ActiveBins(bins, n), cached = out->used_bins_[c];
    if (range.begin != cached.begin || range.end != cached.end) return 0;
  }
  return out->extra_length_ == ExtraCost_C(out->literal_ + NUM_LITERAL_CODES, NUM_LENGTH_CODES)
      && out->extra_distance_ == ExtraCost_C(out->distance_, NUM_DISTANCE_CODES);
}

int main(void) {
  uint32_t state = 115501;
  VP8LFastSLog2Slow = FastSLog2Slow_C;
  VP8LGetEntropyUnrefined = GetEntropyUnrefined_C;
  VP8LGetCombinedEntropyUnrefined = GetCombinedEntropyUnrefined_C;
  VP8LExtraCost = ExtraCost_C;
  VP8LAddVector = AddVector_C;
  VP8LAddVectorEq = AddVectorEq_C;
  for (int bits = 0; bits <= 11; ++bits) {
    VP8LHistogram *a = VP8LAllocateHistogram(bits);
    VP8LHistogram *b = VP8LAllocateHistogram(bits);
    VP8LHistogram *out = VP8LAllocateHistogram(bits);
    if (!a || !b || !out) return 2;
    for (int trial = 0; trial < 180; ++trial) {
      populate(a, trial, &state);
      populate(b, trial / 8, &state);
      if (!check_merge(a, b, out) || !check_merge(b, out, out)) {
        fprintf(stderr, "lossless merge differs at cache bits %d, trial %d\n", bits, trial);
        return 1;
      }
    }
    VP8LFreeHistogram(out);
    VP8LFreeHistogram(b);
    VP8LFreeHistogram(a);
  }
  return 0;
}
