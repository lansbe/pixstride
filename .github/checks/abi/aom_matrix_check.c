/* Compile the original low-bit-depth reference functions and Pixstride's
 * matrix implementation in one binary, using the configured AOM headers. */
#include "av1/encoder/av1_quantize.c"
#include <stdio.h>
#include <string.h>

#if defined(__GNUC__) && (defined(__aarch64__) || defined(__SSE2__))
static uint32_t state = 1342;
static uint32_t random_word(void) {
  state ^= state << 13;
  state ^= state >> 17;
  state ^= state << 5;
  return state;
}

int main(void) {
  static QUANTS tables;
  static Dequants steps;
  static tran_low_t coeff[1024], level[2][1024], recon[2][1024];
  static int16_t scan[1024], inverse[1024];
  static qm_val_t weights[1024], inverse_weights[1024];
  size_t checked = 0;
  for (int sharpness = 0; sharpness <= 7; ++sharpness) {
    av1_build_quantizer(AOM_BITS_8, sharpness * 3 - 8, 0, 0, 0, 0, &tables,
                        &steps, sharpness);
    for (int q = 0; q < QINDEX_RANGE; ++q) {
      MACROBLOCK_PLANE plane = { 0 };
      plane.quant_QTX = tables.y_quant[q];
      plane.quant_fp_QTX = tables.y_quant_fp[q];
      plane.round_QTX = tables.y_round[q];
      plane.round_fp_QTX = tables.y_round_fp[q];
      plane.quant_shift_QTX = tables.y_quant_shift[q];
      plane.zbin_QTX = tables.y_zbin[q];
      plane.dequant_QTX = steps.y_dequant_QTX[q];
      for (int scale = 0; scale <= 2; ++scale) {
        const int n = 16 << (random_word() % 7);
        for (int i = 0; i < n; i++) {
          scan[i] = i;
          unsigned data = random_word();
          coeff[i] = (data & 1) ? (int)(random_word() % 131071) - 65535
                                : (int)(random_word() % 65) - 32;
          if (((q % 9) == 0 && (data & 7)) || ((q % 17) == 0 && i > 0) ||
              ((q % 31) == 0))
            coeff[i] = 0;
          weights[i] = random_word() & 255;
          inverse_weights[i] = random_word() & 255;
        }
        for (int i = n - 1; i > 1; i--) {
          int j = 1 + random_word() % i;
          int16_t swap = scan[i];
          scan[i] = scan[j];
          scan[j] = swap;
        }
        for (int i = 0; i < n; i++) inverse[scan[i]] = i;
        QUANT_PARAM params = { 0 };
        params.log_scale = scale;
        params.qmatrix = weights;
        params.iqmatrix = inverse_weights;
        for (int fast = 0; fast <= 1; fast++) {
          uint16_t end[2] = { 0 };
          if (fast)
            quantize_fp_helper_c(coeff, n, plane.zbin_QTX, plane.round_fp_QTX,
                                 plane.quant_fp_QTX, plane.quant_shift_QTX,
                                 level[0], recon[0], plane.dequant_QTX, &end[0],
                                 scan, inverse, weights, inverse_weights,
                                 scale);
          else
            aom_quantize_b_helper_c(
                coeff, n, plane.zbin_QTX, plane.round_QTX, plane.quant_QTX,
                plane.quant_shift_QTX, level[0], recon[0], plane.dequant_QTX,
                &end[0], scan, inverse, weights, inverse_weights, scale);
          memset(level[1], 0xdd, sizeof(level[1]));
          memset(recon[1], 0xdd, sizeof(recon[1]));
          quantize_matrix_lanes(coeff, n, &plane, level[1], recon[1], &end[1],
                                inverse, &params, fast);
          if (end[0] != end[1] ||
              memcmp(level[0], level[1], n * sizeof(coeff[0])) ||
              memcmp(recon[0], recon[1], n * sizeof(coeff[0]))) {
            fprintf(stderr,
                    "Mismatched AV1 coefficients (q %d, scale %d, fast %d, eob "
                    "%d vs %d)\n",
                    q, scale, fast, end[0], end[1]);
            return 1;
          }
          checked += n;
        }
      }
    }
  }
  printf("Verified %zu AV1 matrix coefficients against scalar AOM.\n", checked);
  return 0;
}
#else
int main(void) { return 0; }
#endif
