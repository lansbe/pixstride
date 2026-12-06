/* Compare lossy encodings at every method and across the quality range, and
 * lossless ones, to the distribution library: the private build may spend
 * less work but must choose the same predictions and write the same bytes.
 * The caller runs this program once with each shared library. */
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <webp/decode.h>
#include <webp/encode.h>

/* The lossless clustering search can change the bitstream for efforts 1–4.
 * Check every decoded RGBA sample, including RGB hidden by transparent alpha.
 * Other efforts must also retain the distribution encoder's identical bytes.
 */
static int check_lossless_efforts(void) {
  enum { W = 389, H = 301 };
  static uint8_t rgba[H][W][4];
  for (int y = 0; y < H; ++y) {
    for (int x = 0; x < W; ++x) {
      rgba[y][x][0] = (uint8_t)(x * 17 + y / 3);
      rgba[y][x][1] = (uint8_t)(x / 5 + (y ^ x));
      rgba[y][x][2] = (uint8_t)((x / 11) * (y / 13));
      rgba[y][x][3] = (x + y) % 17 ? (uint8_t)(x + 3 * y) : 0;
    }
  }
  for (int method = 0; method <= 6; ++method) {
    WebPConfig config;
    WebPPicture pic;
    WebPMemoryWriter writer;
    if (!WebPConfigInit(&config) || !WebPPictureInit(&pic)) return 1;
    config.lossless = 1;
    config.exact = 1;
    config.quality = 100.f;
    config.method = method;
    pic.use_argb = 1;
    pic.width = W;
    pic.height = H;
    WebPMemoryWriterInit(&writer);
    pic.writer = WebPMemoryWrite;
    pic.custom_ptr = &writer;
    if (!WebPPictureImportRGBA(&pic, &rgba[0][0][0], 4 * W) ||
        !WebPEncode(&config, &pic)) return 2;
    int width, height;
    uint8_t *decoded = WebPDecodeRGBA(writer.mem, writer.size, &width, &height);
    if (!decoded || width != W || height != H ||
        memcmp(decoded, rgba, sizeof(rgba)) != 0) return 3;
    WebPFree(decoded);
    if ((method == 0 || method >= 5) &&
        fwrite(writer.mem, 1, writer.size, stdout) != writer.size) return 4;
    WebPPictureFree(&pic);
    WebPMemoryWriterClear(&writer);
  }
  return 0;
}

int main(void) {
  enum { W = 67, H = 49 };
  uint8_t rgba[H][W][4];
  for (int y = 0; y < H; ++y) {
    for (int x = 0; x < W; ++x) {
      rgba[y][x][0] = (uint8_t)(x * 5 + y);
      rgba[y][x][1] = (uint8_t)(x ^ (y * 7));
      rgba[y][x][2] = (uint8_t)(x * y / 4);
      rgba[y][x][3] = (uint8_t)(67 + (x + 2 * y) % 189);
    }
  }
  for (int trial = 0; trial < 14; ++trial) {
    WebPConfig config;
    WebPPicture pic;
    WebPMemoryWriter writer;
    if (!WebPConfigInit(&config) || !WebPPictureInit(&pic)) return 1;
    config.quality = 82.f;
    switch (trial) {
      case 0: config.method = 0; break;
      case 1: config.method = 3; break;
      case 2: config.method = 5; break;
      case 3: config.quality = 49.5f; break;
      case 4: config.quality = 100.f; break;
      case 5: config.target_size = 1200; config.pass = 4; break;
      case 6: config.target_PSNR = 39.f; config.pass = 4; break;
      case 7: config.lossless = 1; break;
      case 8: break;
      case 9: config.quality = 50.f; break;
      case 10: config.quality = 61.f; break;
      case 11: config.quality = 75.f; break;
      case 12: config.quality = 94.f; break;
      case 13: config.quality = 99.5f; break;
    }
    if (!WebPValidateConfig(&config)) return 1;
    pic.width = W;
    pic.height = H;
    pic.use_argb = config.lossless;
    WebPMemoryWriterInit(&writer);
    pic.writer = WebPMemoryWrite;
    pic.custom_ptr = &writer;
    if (!WebPPictureImportRGBA(&pic, &rgba[0][0][0], 4 * W) ||
        !WebPEncode(&config, &pic)) return 2;
    int width, height;
    uint8_t *decoded = WebPDecodeRGBA(writer.mem, writer.size, &width, &height);
    if (!decoded || width != W || height != H) return 3;
    if (config.lossless && memcmp(decoded, rgba, sizeof(rgba))) return 4;
    WebPFree(decoded);
    if (fwrite(writer.mem, 1, writer.size, stdout) != writer.size) return 5;
    WebPPictureFree(&pic);
    WebPMemoryWriterClear(&writer);
  }
  return check_lossless_efforts();
}
