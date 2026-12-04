/* Compare the distribution and private decoders on identical ALPH bitstreams. */
#include <dlfcn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <webp/decode.h>
#include <webp/encode.h>

typedef struct {
  VP8StatusCode (*decode)(const uint8_t *, size_t, WebPDecoderConfig *);
  WebPIDecoder *(*incremental)(const uint8_t *, size_t, WebPDecoderConfig *);
  VP8StatusCode (*append)(WebPIDecoder *, const uint8_t *, size_t);
  void (*destroy)(WebPIDecoder *);
} Decoder;

static uint8_t *alpha_header(uint8_t *data, size_t size) {
  for (size_t pos = 12; pos + 8 <= size;) {
    const uint8_t *p = data + pos + 4;
    size_t len = p[0] | (uint32_t)p[1] << 8 | (uint32_t)p[2] << 16 |
                 (uint32_t)p[3] << 24;
    if (len > size - pos - 8) return NULL;
    if (len && !memcmp(data + pos, "ALPH", 4)) return data + pos + 8;
    pos += 8 + len + (len & 1);
  }
  return NULL;
}

enum { W = 131, H = 197, CAPACITY = (2 * W + 4) * (2 * H + 4) * 4 };

static int decode(const Decoder *decoder, const WebPMemoryWriter *input,
                  WEBP_CSP_MODE mode, int geometry, int incremental,
                  uint8_t *out) {
  const int widths[] = {W, 1, W / 2, W * 2, W / 3};
  const int heights[] = {H, H / 2, 1, H * 2, H / 3};
  const int w = widths[geometry], h = heights[geometry];
  WebPDecoderConfig config;
  if (!WebPInitDecoderConfig(&config)) return 0;
  config.options.use_cropping = geometry == 4;
  config.options.crop_left = config.options.crop_top = 2;
  config.options.crop_width = W - 4;
  config.options.crop_height = H - 4;
  config.options.use_scaling = geometry != 0;
  config.options.scaled_width = w;
  config.options.scaled_height = h;
  config.options.use_threads = incremental;
  config.options.alpha_dithering_strength = 75;
  config.output.colorspace = mode;
  config.output.is_external_memory = 1;
  if (mode == MODE_YUVA) {
    WebPYUVABuffer *buf = &config.output.u.YUVA;
    const int chroma_stride = (w + 1) / 2;
    const size_t chroma_size = (size_t)chroma_stride * ((h + 1) / 2);
    buf->y = out;
    buf->y_stride = buf->a_stride = w;
    buf->y_size = buf->a_size = (size_t)w * h;
    buf->u = buf->y + buf->y_size;
    buf->u_stride = buf->v_stride = chroma_stride;
    buf->u_size = buf->v_size = chroma_size;
    buf->v = buf->u + chroma_size;
    buf->a = buf->v + chroma_size;
  } else {
    WebPRGBABuffer *buf = &config.output.u.RGBA;
    buf->rgba = out;
    buf->stride = w * (mode == MODE_RGBA_4444 ? 2 : 4);
    buf->size = (size_t)buf->stride * h;
  }
  if (!incremental) {
    return decoder->decode(input->mem, input->size, &config) == VP8_STATUS_OK;
  }
  WebPIDecoder *stream = decoder->incremental(NULL, 0, &config);
  if (!stream) return 0;
  VP8StatusCode status = VP8_STATUS_SUSPENDED;
  for (size_t pos = 0; pos < input->size && status == VP8_STATUS_SUSPENDED;) {
    const size_t remaining = input->size - pos;
    const size_t n = remaining < 257 ? remaining : 257;
    status = decoder->append(stream, input->mem + pos, n);
    pos += n;
  }
  decoder->destroy(stream);
  return status == VP8_STATUS_OK;
}

static int compare_pattern(const Decoder *stock, const Decoder *trial, int pattern) {
  static uint8_t rgba[W * H * 4], expected[CAPACITY], actual[CAPACITY];
  uint32_t rng = 73;
  for (int y = 0; y < H; ++y) {
    for (int x = 0; x < W; ++x) {
      uint8_t *pixel = rgba + (y * W + x) * 4;
      rng = rng * 1664525u + 1013904223u;
      pixel[0] = (uint8_t)(3 * x + y);
      pixel[1] = (uint8_t)(7 * y - x);
      pixel[2] = (uint8_t)(x ^ y);
      if (pattern == 5) {
        /* Many distinct levels with long row runs use plain green residuals. */
        pixel[3] = (uint8_t)(x < y % W ? y : 255 - y);
      } else {
        pixel[3] = (pattern & 1) ? (uint8_t)(rng >> 24)
                                 : (uint8_t)(((x / 9 + y / 7) % 4) * 85);
      }
    }
  }
  WebPConfig config;
  WebPPicture pic;
  WebPMemoryWriter input;
  if (!WebPConfigInit(&config) || !WebPPictureInit(&pic)) return 0;
  config.method = 3;
  if (pattern == 5) config.alpha_filtering = 0;
  config.alpha_compression = pattern >= 2;
  config.alpha_quality = pattern == 4 ? 75 : 100;
  pic.width = W;
  pic.height = H;
  WebPMemoryWriterInit(&input);
  pic.writer = WebPMemoryWrite;
  pic.custom_ptr = &input;
  int ok = WebPPictureImportRGBA(&pic, rgba, 4 * W) && WebPEncode(&config, &pic);
  uint8_t *header = ok ? alpha_header(input.mem, input.size) : NULL;
  ok = header != NULL;
  const WEBP_CSP_MODE modes[] = {MODE_RGBA, MODE_bgrA, MODE_RGBA_4444, MODE_YUVA};
  for (unsigned filter = 0; ok && filter < 4; ++filter) {
    /* The same residual bytes are valid for each ALPH unfilter. */
    *header = (uint8_t)((*header & ~12) | filter << 2);
    for (size_t m = 0; ok && m < sizeof(modes) / sizeof(modes[0]); ++m) {
      for (int g = 0; ok && g < 5; ++g) {
        for (int stream = 0; ok && stream <= 1; ++stream) {
          memset(expected, 23, sizeof(expected));
          memset(actual, 23, sizeof(actual));
          ok = decode(stock, &input, modes[m], g, stream, expected) &&
               decode(trial, &input, modes[m], g, stream, actual) &&
               !memcmp(expected, actual, sizeof(actual));
          if (!ok) fprintf(stderr, "ALPH comparison failed (%d %u %zu %d %d)\n",
                           pattern, filter, m, g, stream);
        }
      }
    }
  }
  if (ok && pattern == 5) {
    /* Compare partial deliveries of the same frame with the public decoder. */
    WebPMemoryWriter prefix = input;
    const size_t start = (size_t)(header - input.mem);
    const size_t ends[] = {start, start + 1, start + 8, input.size / 2, input.size - 1};
    for (size_t i = 0; ok && i < sizeof(ends) / sizeof(ends[0]); ++i) {
      prefix.size = ends[i];
      for (int stream = 0; ok && stream <= 1; ++stream) {
        memset(expected, 23, sizeof(expected));
        memset(actual, 23, sizeof(actual));
        int reference = decode(stock, &prefix, MODE_RGBA, 0, stream, expected);
        int candidate = decode(trial, &prefix, MODE_RGBA, 0, stream, actual);
        ok = reference == candidate && (!reference || !memcmp(expected, actual, CAPACITY));
      }
    }
  }
  WebPMemoryWriterClear(&input);
  WebPPictureFree(&pic);
  return ok;
}

int main(int argc, char **argv) {
  if (argc != 2) return 1;
  void *lib = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
  if (!lib) { fprintf(stderr, "%s\n", dlerror()); return 1; }
  const Decoder stock = {WebPDecode, WebPIDecode, WebPIAppend, WebPIDelete};
  const Decoder trial = {dlsym(lib, "WebPDecode"), dlsym(lib, "WebPIDecode"),
                         dlsym(lib, "WebPIAppend"), dlsym(lib, "WebPIDelete")};
  int ok = trial.decode && trial.incremental && trial.append && trial.destroy &&
           trial.decode != stock.decode;
  for (int pattern = 0; ok && pattern < 6; ++pattern) {
    ok = compare_pattern(&stock, &trial, pattern);
  }
  dlclose(lib);
  return ok ? 0 : 1;
}
