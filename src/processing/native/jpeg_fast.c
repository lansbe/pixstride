/* Reduced-size decoder for large baseline 4:4:4 or grayscale JPEG.
 *
 * It produces the samples libjpeg-turbo produces at 1/2, 1/4 and 1/8 (slow
 * integer IDCT, standard YCbCr conversion) and declines every other file, and
 * every file it finds irregular, so that libjpeg keeps deciding what is valid.
 *
 * Entropy decoding reads two coefficients per table lookup. At 1/8 only the DC
 * terms are needed: four decoders then walk four parts of the scan in one
 * thread, each from a guessed state. A Huffman stream resynchronises by itself,
 * so the decoder of the previous part continues until it reaches a block start
 * the next one also recorded; from there the recorded starts are exact. */
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#if (defined(__GNUC__) || defined(__clang__)) && defined(__BYTE_ORDER__) && \
    __BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__

#define LOOK 11 /* bits of the value tables */
#define SK 13   /* bits of the length-only tables */
#define PAD 1024
#define MIN_PIXELS 100000 /* below, building the tables costs more than it saves */
#define MAX_PIXELS (1 << 26)

typedef struct {
    uint32_t fast[1 << LOOK]; /* one symbol, value included when it fits */
    uint32_t raw[1 << LOOK];  /* one symbol: consumed, run, size, code length */
    uint64_t pair[1 << LOOK]; /* up to two AC symbols with their values */
    uint16_t skip[1 << SK];   /* several AC symbols, lengths only */
    uint32_t uni[1 << SK];    /* the same for the interleaved decoders */
    int32_t maxcode[18], valoff[18];
    uint8_t vals[256];
} Table;

static const uint8_t ZZ[64] = {
    0,  1,  8,  16, 9,  2,  3,  10, 17, 24, 32, 25, 18, 11, 4,  5,
    12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6,  7,  14, 21, 28,
    35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51,
    58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63};

/* Zigzag position to coefficient index; positions past the block share one
 * scratch entry so that stores need no test. */
static uint8_t ZP[512];
static void positions(void) {
    if (ZP[511]) return;
    for (int i = 0; i < 511; i++) ZP[i] = i < 64 ? ZZ[i] : 64;
    ZP[511] = 64;
}

static int one(const Table *h, uint32_t idx, int avail, int *run, int *val) {
    uint32_t e = h->fast[idx];
    int l = e & 31;
    if (!l || l > avail) return 0;
    if (e & (1 << 13)) {
        *run = (e >> 5) & 15;
        *val = (int16_t)(e >> 16);
        return l;
    }
    if ((e >> 9) & 15) return 0;
    *run = ((e >> 5) & 15) == 15 ? 15 : 64;
    *val = 0;
    return l;
}

static int build(Table *h, const uint8_t *cnt, const uint8_t *vals, int n, int ac, int lanes) {
    memcpy(h->vals, vals, n);
    memset(h->fast, 0, sizeof h->fast);
    memset(h->raw, 0, sizeof h->raw);
    int code = 0, k = 0;
    for (int l = 1; l <= 16; l++) {
        h->valoff[l] = k - code;
        for (int i = 0; i < cnt[l - 1]; i++, k++, code++) {
            if (code >= (1 << l)) return -1;
            int sym = vals[k], run = ac ? sym >> 4 : 0, size = ac ? sym & 15 : sym;
            if (size > (ac ? 10 : 11)) return -1;
            if (l > LOOK) continue;
            uint32_t base = (uint32_t)code << (LOOK - l);
            for (uint32_t f = 0; f < (1u << (LOOK - l)); f++) {
                uint32_t idx = base | f, e;
                if (size && l + size <= LOOK) {
                    int v = (idx >> (LOOK - l - size)) & ((1 << size) - 1);
                    if (v < (1 << (size - 1))) v -= (1 << size) - 1;
                    e = (l + size) | (run << 5) | (1 << 13) | ((uint32_t)(uint16_t)(int16_t)v << 16);
                } else {
                    e = l | (run << 5) | (size << 9);
                }
                h->fast[idx] = e;
                h->raw[idx] = (uint32_t)(l + size) | ((uint32_t)l << 24) |
                              ((uint32_t)((ac && size == 0 && run != 15) ? 64 : run) << 8) |
                              ((uint32_t)size << 16);
            }
        }
        h->maxcode[l] = cnt[l - 1] ? code - 1 : -1;
        code <<= 1;
    }
    h->maxcode[17] = 0x7fffffff;
    if (ac) {
        for (uint32_t i = 0; i < (1u << LOOK); i++) {
            int r1, v1, r2 = 0, v2 = 0, l2 = 0;
            int l1 = one(h, i, LOOK, &r1, &v1);
            if (!l1) {
                h->pair[i] = 0;
                continue;
            }
            if (r1 != 64) l2 = one(h, (i << l1) & ((1u << LOOK) - 1), LOOK - l1, &r2, &v2);
            h->pair[i] = (uint64_t)(l1 + l2) | ((uint64_t)l1 << 4) | ((uint64_t)r1 << 8) |
                         ((uint64_t)(l2 ? r2 : 160) << 16) |
                         ((uint64_t)(l2 ? (r2 == 64 ? 64 : r2 + 1) : 0) << 24) |
                         ((uint64_t)(uint16_t)v1 << 32) | ((uint64_t)(uint16_t)(l2 ? v2 : 0) << 48);
        }
        for (uint32_t i = 0; i < (1u << SK); i++) {
            int tot = 0, adv = 0, eob = 0;
            for (;;) {
                uint32_t e = h->raw[((i << tot) & ((1u << SK) - 1)) >> (SK - LOOK)];
                int l = e & 31, r = (e >> 8) & 255;
                if (!l || tot + l > SK) break;
                tot += l;
                if (r == 64) {
                    eob = 1;
                    break;
                }
                adv += r + 1;
                if (tot == SK) break;
            }
            h->skip[i] = (uint16_t)(tot | (adv << 4) | (eob << 15));
            h->uni[i] = (uint32_t)tot | ((uint32_t)adv << 9) | ((uint32_t)eob << 20);
        }
    } else if (lanes) {
        for (uint32_t i = 0; i < (1u << SK); i++) {
            uint32_t e = h->raw[i >> (SK - LOOK)];
            h->uni[i] = (e & 31) ? ((e & 31) | (1u << 9)) : 0;
        }
    }
    return 0;
}

/* Bit reader over a scan whose byte stuffing was removed and which is followed
 * by PAD zero bytes. Callers keep `p` within PAD of the end. */
typedef struct {
    uint64_t bits;
    int cnt;
    const uint8_t *p;
} Bits;

#define REFILL(b, c, p)                                                        \
    {                                                                          \
        uint64_t w_;                                                           \
        memcpy(&w_, p, 8);                                                     \
        b |= __builtin_bswap64(w_) >> c;                                       \
        p += (63 - c) >> 3;                                                    \
        c |= 56;                                                               \
    }

static inline int long_code(uint64_t *bits, int *cnt, const Table *h, int *sym) {
    int l = LOOK + 1;
    int32_t code = (int32_t)(*bits >> (64 - l));
    while (code > h->maxcode[l]) {
        if (++l > 16) return -1;
        code = (int32_t)(*bits >> (64 - l));
    }
    *sym = h->vals[(uint8_t)(code + h->valoff[l])];
    *bits <<= l;
    *cnt -= l;
    return 0;
}

static inline int extend(uint64_t x, int s) {
    int64_t m = (int64_t)x >> 63;
    int v = (int)((x >> 1) >> (63 - s));
    return v + ((int)(~m) & (1 - (1 << s)));
}

/* One block. `c` has 65 entries and is zero on entry; with `dc_only` the AC
 * symbols are stepped over. */
static inline int block(Bits *b, const Table *dc, const Table *ac, int *pred, int16_t *c, int dc_only) {
    uint64_t bits = b->bits;
    int cnt = b->cnt;
    const uint8_t *p = b->p;
    REFILL(bits, cnt, p);
    uint32_t e = dc->raw[bits >> (64 - LOOK)];
    int tot = e & 31, l = e >> 24, s = (e >> 16) & 15;
    if (__builtin_expect(!tot, 0)) {
        int sym;
        if (long_code(&bits, &cnt, dc, &sym) || sym > 11) return -1;
        REFILL(bits, cnt, p);
        s = sym;
        l = 0;
        tot = s;
    }
    *pred += extend(bits << l, s);
    bits <<= tot;
    cnt -= tot;
    c[0] = (int16_t)*pred;
    const uint64_t *t = ac->pair;
    const uint32_t *t1 = ac->raw;
    const uint16_t *sk = ac->skip;
    for (int k = 1; k < 64;) {
        if (cnt < 32) REFILL(bits, cnt, p);
        if (dc_only) {
            uint32_t g = sk[bits >> (64 - SK)];
            int n = g & 15, adv = (g >> 4) & 0x7ff;
            if (__builtin_expect(n && k + adv < 64, 1)) {
                bits <<= n;
                cnt -= n;
                if (g >> 15) break;
                k += adv;
                continue;
            }
        } else {
            uint64_t q = t[bits >> (64 - LOOK)];
            int n = q & 15;
            if (__builtin_expect(n != 0, 1)) {
                uint64_t before = bits;
                bits <<= n;
                k += (q >> 8) & 255;
                c[ZP[k]] = (int16_t)(q >> 32);
                k++;
                if (__builtin_expect(k > 63, 0)) {
                    /* The second symbol belongs to the next block. */
                    int l1 = (q >> 4) & 15;
                    if (((q >> 8) & 255) != 64 && k > 64) return -1;
                    bits = before << l1;
                    cnt -= l1;
                    break;
                }
                cnt -= n;
                c[ZP[k + ((q >> 16) & 255)]] = (int16_t)(q >> 48);
                const int step = (q >> 24) & 255;
                k += step;
                /* A run past the block is libjpeg's to interpret. */
                if (__builtin_expect(k > 64 && step != 64, 0)) return -1;
                continue;
            }
        }
        uint32_t e1 = t1[bits >> (64 - LOOK)];
        int r = (e1 >> 8) & 255;
        s = (e1 >> 16) & 15;
        l = e1 >> 24;
        tot = e1 & 31;
        if (__builtin_expect(!tot, 0)) {
            int sym;
            if (long_code(&bits, &cnt, ac, &sym)) return -1;
            s = sym & 15;
            r = sym >> 4;
            if (s > 10) return -1;
            if (!s && r != 15) r = 64;
            l = 0;
            tot = s;
            if (cnt < 16) REFILL(bits, cnt, p);
        }
        int v = extend(bits << l, s);
        bits <<= tot;
        cnt -= tot;
        if (r == 64) break;
        k += r;
        if (k > 63) return -1;
        if (!dc_only) c[ZZ[k]] = (int16_t)v;
        k++;
    }
    b->bits = bits;
    b->cnt = cnt;
    b->p = p;
    return 0;
}

#define CONST_BITS 13
#define PASS1_BITS 2
#define DESCALE(x, n) (((x) + (1 << ((n) - 1))) >> (n))
/* libjpeg indexes its range table with the low ten bits of a sample, so an
 * out-of-range sample of a damaged file wraps instead of saturating. */
static inline uint8_t level(int x) {
    x = (((x & 1023) ^ 512) - 512) + 128;
    return x < 0 ? 0 : x > 255 ? 255 : (uint8_t)x;
}

/* libjpeg computes in 64 bits. Dequantised terms up to LIMIT keep the same
 * sums within 32 bits; a file that exceeds it is left to libjpeg. */
#define LIMIT 1400

typedef int32_t v8 __attribute__((vector_size(32)));
typedef int16_t s8 __attribute__((vector_size(16)));
typedef uint16_t u8v __attribute__((vector_size(16)));
static inline v8 row(const int16_t *c, const uint16_t *q, v8 *largest) {
    s8 a;
    u8v b;
    memcpy(&a, c, 16);
    memcpy(&b, q, 16);
    v8 x = __builtin_convertvector(a, v8) * __builtin_convertvector(b, v8);
    *largest |= x ^ (x >> 31);
    return x;
}

/* The reductions follow jidctred.c. A column whose AC terms are zero
 * takes a shortcut there; the general formula gives the same value. */
static void idct2(const int16_t *c, const uint16_t *q, uint8_t *o, size_t stride, v8 *m) {
    v8 t10 = row(c, q, m) * (1 << (CONST_BITS + 2));
    v8 t0 = row(c + 56, q + 56, m) * -5906 + row(c + 40, q + 40, m) * 6967 +
            row(c + 24, q + 24, m) * -10426 + row(c + 8, q + 8, m) * 29692;
    const int n = CONST_BITS - PASS1_BITS + 2;
    v8 w[2] = {(t10 + t0 + (1 << (n - 1))) >> n, (t10 - t0 + (1 << (n - 1))) >> n};
    int ws[16];
    memcpy(ws, w, sizeof ws);
    for (int y = 0; y < 2; y++) {
        const int *r = ws + 8 * y;
        int a = r[0] * (1 << (CONST_BITS + 2));
        int b = r[7] * -5906 + r[5] * 6967 + r[3] * -10426 + r[1] * 29692;
        o[y * stride] = level(DESCALE(a + b, CONST_BITS + PASS1_BITS + 3 + 2));
        o[y * stride + 1] = level(DESCALE(a - b, CONST_BITS + PASS1_BITS + 3 + 2));
    }
}

static void idct4(const int16_t *c, const uint16_t *q, uint8_t *o, size_t stride, v8 *m) {
    v8 t0 = row(c, q, m) * (1 << (CONST_BITS + 1));
    v8 t2 = row(c + 16, q + 16, m) * 15137 + row(c + 48, q + 48, m) * -6270;
    v8 t10 = t0 + t2, t12 = t0 - t2;
    v8 z1 = row(c + 56, q + 56, m), z2 = row(c + 40, q + 40, m), z3 = row(c + 24, q + 24, m),
       z4 = row(c + 8, q + 8, m);
    t0 = z1 * -1730 + z2 * 11893 + z3 * -17799 + z4 * 8697;
    t2 = z1 * -4176 + z2 * -4926 + z3 * 7373 + z4 * 20995;
    const int n = CONST_BITS - PASS1_BITS + 1;
    v8 w[4] = {(t10 + t2 + (1 << (n - 1))) >> n, (t12 + t0 + (1 << (n - 1))) >> n,
               (t12 - t0 + (1 << (n - 1))) >> n, (t10 - t2 + (1 << (n - 1))) >> n};
    int ws[32];
    memcpy(ws, w, sizeof ws);
    const int f = CONST_BITS + PASS1_BITS + 3 + 1;
    for (int y = 0; y < 4; y++) {
        const int *r = ws + 8 * y;
        uint8_t *out = o + y * stride;
        int a0 = r[0] * (1 << (CONST_BITS + 1));
        int a2 = r[2] * 15137 + r[6] * -6270;
        int a10 = a0 + a2, a12 = a0 - a2;
        a0 = r[7] * -1730 + r[5] * 11893 + r[3] * -17799 + r[1] * 8697;
        a2 = r[7] * -4176 + r[5] * -4926 + r[3] * 7373 + r[1] * 20995;
        out[0] = level(DESCALE(a10 + a2, f));
        out[3] = level(DESCALE(a10 - a2, f));
        out[1] = level(DESCALE(a12 + a0, f));
        out[2] = level(DESCALE(a12 - a0, f));
    }
}

static inline void rgb(const uint8_t *y, const uint8_t *cb, const uint8_t *cr, uint8_t *o, size_t n) {
    for (size_t x = 0; x < n; x++) {
        int l = y[x], u = cb[x] - 128, v = cr[x] - 128;
        int r = l + ((91881 * v + 32768) >> 16);
        int g = l + ((-22554 * u - 46802 * v + 32768) >> 16);
        int b = l + ((116130 * u + 32768) >> 16);
        o[3 * x] = r < 0 ? 0 : r > 255 ? 255 : (uint8_t)r;
        o[3 * x + 1] = g < 0 ? 0 : g > 255 ? 255 : (uint8_t)g;
        o[3 * x + 2] = b < 0 ? 0 : b > 255 ? 255 : (uint8_t)b;
    }
}

typedef struct {
    Table dc[2], ac[2];
    uint16_t q[4][64];
    const Table *dcs[3], *acs[3];
    int tq[3], nc, width, height;
    const uint8_t *base; /* unstuffed scan */
    size_t length;
} Job;

/* The scan must end inside its last byte, immediately before EOI. */
static int ends_cleanly(const Job *j, int64_t bit) {
    return bit > 8 * ((int64_t)j->length - 1) && bit <= 8 * (int64_t)j->length;
}

static int sequential(const Job *j, int reduced, const int *rect, uint8_t *out) {
    const int nc = j->nc, mw = (j->width + 7) / 8, mh = (j->height + 7) / 8;
    void (*idct)(const int16_t *, const uint16_t *, uint8_t *, size_t, v8 *) = reduced == 2 ? idct2 : idct4;
    v8 largest = {0};
    const size_t stride = (size_t)mw * reduced;
    uint8_t *rows = malloc(stride * reduced * nc);
    if (!rows) return -1;
    const int left = rect[0], top = rect[1], w = rect[2], h = rect[3];
    const int first = left / reduced, last = (left + w - 1) / reduced;
    Bits b = {0, 0, j->base};
    int pred[3] = {0, 0, 0}, status = -1;
    int16_t c[80];
    memset(c, 0, sizeof c);
    for (int my = 0; my < mh; my++) {
        const int wanted = (my + 1) * reduced > top && my * reduced < top + h;
        for (int mx = 0; mx < mw; mx++) {
            const int keep = wanted && mx >= first && mx <= last;
            for (int i = 0; i < nc; i++) {
                if (block(&b, j->dcs[i], j->acs[i], &pred[i], c, !keep)) goto done;
                if (keep) {
                    idct(c, j->q[j->tq[i]], rows + stride * reduced * i + (size_t)mx * reduced, stride, &largest);
                    memset(c, 0, 65 * sizeof *c);
                }
            }
            if (b.p > j->base + j->length + 8) goto done;
        }
        if (!wanted) continue;
        for (int y = 0; y < reduced; y++) {
            const int oy = my * reduced + y;
            if (oy < top || oy >= top + h) continue;
            uint8_t *o = out + (size_t)(oy - top) * w * nc;
            const uint8_t *luma = rows + stride * y + left;
            if (nc == 1) memcpy(o, luma, w);
            else rgb(luma, luma + stride * reduced, luma + 2 * stride * reduced, o, w);
        }
    }
    int within = 1;
    for (int i = 0; i < 8; i++) within &= largest[i] <= LIMIT;
    if (within && ends_cleanly(j, 8 * (b.p - j->base) - b.cnt)) status = 0;
done:
    free(rows);
    return status;
}

/* One of the interleaved decoders. `bad` is one more than the index of the
 * last block in which it met an invalid code. */
typedef struct {
    uint64_t bits;
    int cnt;
    const uint8_t *p, *stop;
    int k, comp, done;
    uint32_t *pos;
    long n, bad;
} Lane;

/* One symbol with every case handled: table misses, and the walk that joins
 * two parts. An invalid code restarts the guess one bit further. */
static __attribute__((noinline)) void single(Lane *L, const Job *j) {
    REFILL(L->bits, L->cnt, L->p);
    if (L->k == 0) {
        L->pos[L->n] = ((uint32_t)(8 * (L->p - j->base) - L->cnt) << 2) | (uint32_t)L->comp;
        const Table *h = j->dcs[L->comp];
        uint32_t e = h->raw[L->bits >> (64 - LOOK)];
        int tot = e & 31;
        if (!tot) {
            int sym;
            if (long_code(&L->bits, &L->cnt, h, &sym) || sym > 11) {
                L->bits <<= 1;
                L->cnt -= 1;
                L->comp = 0;
                L->bad = L->n + 1;
                return;
            }
            REFILL(L->bits, L->cnt, L->p);
            tot = sym;
        }
        L->bits <<= tot;
        L->cnt -= tot;
        L->n++;
        L->k = 1;
        return;
    }
    const Table *h = j->acs[L->comp];
    uint32_t e = h->raw[L->bits >> (64 - LOOK)];
    int r = (e >> 8) & 255, tot = e & 31, k = L->k;
    if (!tot) {
        int sym;
        if (long_code(&L->bits, &L->cnt, h, &sym) || (sym & 15) > 10) goto invalid;
        tot = sym & 15;
        r = sym >> 4;
        if (!tot && r != 15) r = 64;
        REFILL(L->bits, L->cnt, L->p);
    }
    L->bits <<= tot;
    L->cnt -= tot;
    if (r == 64) {
        k = 64;
    } else {
        k += r + 1;
        if (k > 64) goto invalid;
    }
    if (k >= 64) {
        k = 0;
        L->comp = L->comp + 1 == j->nc ? 0 : L->comp + 1;
    }
    L->k = k;
    return;
invalid:
    L->bits <<= 1;
    L->cnt -= 1;
    L->comp = 0;
    L->k = 0;
    L->bad = L->n;
}

/* A step without data-dependent branches: a mispredicted branch would discard
 * the work in flight of every lane. The state lives in registers. */
#define ONE(L)                                                                 \
    {                                                                          \
        int isdc = L.k == 0;                                                   \
        uint32_t e = tabs[L.comp * 2 + !isdc][L.bits >> (64 - SK)];            \
        int tot = e & 31, kn = L.k + (int)((e >> 9) & 0x7ff), eob = (e >> 20) & 1; \
        if (__builtin_expect(!tot || kn >= 64, 0)) {   \
            Lane t_ = L;                                                       \
            single(&t_, j);                                                    \
            L = t_;                                                            \
        } else {                                                               \
            L.pos[L.n] = ((uint32_t)(8 * (L.p - base) - L.cnt) << 2) | (uint32_t)L.comp; \
            L.n += isdc;                                                       \
            L.bits <<= tot;                                                    \
            L.cnt -= tot;                                                      \
            L.k = kn & (eob - 1);                                              \
            int c2 = L.comp + eob;                                             \
            L.comp = c2 & -(c2 != nc);                                         \
        }                                                                      \
    }
#define STEP(L)                                                                \
    if (!L.done) {                                                             \
        if (__builtin_expect((L.p >= L.stop && L.k == 0) || L.n >= cap - 8, 0)) { \
            L.done = 1;                                                        \
            live--;                                                            \
        } else {                                                               \
            REFILL(L.bits, L.cnt, L.p);                                        \
            ONE(L) ONE(L)                                                      \
        }                                                                      \
    }

/* 1/8: only block starts and DC terms are needed. */
static int eighth(const Job *j, const int *rect, uint8_t *out) {
    enum { N = 4 };
    const int nc = j->nc, mw = (j->width + 7) / 8, mh = (j->height + 7) / 8;
    const long total = (long)mw * mh * nc, cap = total + 4096;
    const uint8_t *base = j->base;
    const size_t un = j->length;
    if (un < 4096 * N || un >= ((size_t)1 << 26)) return -1;
    const uint32_t *tabs[6];
    for (int i = 0; i < nc; i++) {
        tabs[2 * i] = j->dcs[i]->uni;
        tabs[2 * i + 1] = j->acs[i]->uni;
    }
    uint32_t *pos = malloc(sizeof *pos * (size_t)cap * N);
    uint32_t *starts = malloc(sizeof *starts * (size_t)(total + 1));
    int16_t *dc = malloc(sizeof *dc * (size_t)total);
    int status = -1;
    if (!pos || !starts || !dc) goto done;
    Lane L[N];
    for (int i = 0; i < N; i++) {
        const uint8_t *from = base + un * i / N;
        const uint8_t *to = (i + 1 < N ? base + un * (i + 1) / N : base + un) + 8;
        L[i] = (Lane){0, 0, from, to, 0, 0, 0, pos + (size_t)cap * i, 0, 0};
    }
    {
        int live = N;
        Lane A = L[0], B = L[1], C = L[2], D = L[3];
        while (live > 0) {
            STEP(A) STEP(B) STEP(C) STEP(D)
        }
        L[0] = A;
        L[1] = B;
        L[2] = C;
        L[3] = D;
    }
    /* Join the parts. Lane 0 started from the true state. */
    long n = 0;
    int64_t end = -1;
    if (L[0].bad) goto done;
    for (long i = 0; i < L[0].n && n < total; i++) starts[n++] = L[0].pos[i];
    if (n == total) end = L[0].n > total ? (int64_t)(L[0].pos[total] >> 2) : 8 * (L[0].p - base) - L[0].cnt;
    Lane walk = L[0];
    for (int i = 1; i < N && n < total; i++) {
        uint32_t at[2];
        long a = 0;
        walk.pos = at;
        walk.bad = 0;
        for (;;) {
            if (walk.k != 0 || walk.p > base + un + 16) goto done;
            uint32_t p = ((uint32_t)(8 * (walk.p - base) - walk.cnt) << 2) | (uint32_t)walk.comp;
            while (a < L[i].n && (L[i].pos[a] | 3) < p) a++;
            if (a < L[i].n && L[i].pos[a] == p) break;
            if (n >= total) break;
            walk.n = 0;
            do single(&walk, j);
            while (walk.k != 0 && !walk.bad);
            if (walk.bad || walk.n != 1) goto done;
            starts[n++] = at[0];
        }
        if (n >= total) {
            end = 8 * (walk.p - base) - walk.cnt;
            break;
        }
        long used = a;
        for (; used < L[i].n && n < total; used++) starts[n++] = L[i].pos[used];
        if (L[i].bad > a && L[i].bad <= used) goto done;
        if (n == total) end = used < L[i].n ? (int64_t)(L[i].pos[used] >> 2) : 8 * (L[i].p - base) - L[i].cnt;
        walk = L[i];
    }
    if (n < total || !ends_cleanly(j, end)) goto done;
    /* DC terms: each block is now independent of the others. */
    int pred[3] = {0, 0, 0};
    for (long i = 0; i < total; i++) {
        const int c = (int)(i % nc);
        if ((int)(starts[i] & 3) != c) goto done;
        uint32_t bp = starts[i] >> 2;
        uint64_t w;
        memcpy(&w, base + (bp >> 3), 8);
        w = __builtin_bswap64(w) << (bp & 7);
        const Table *h = j->dcs[c];
        uint32_t e = h->raw[w >> (64 - LOOK)];
        int l = e >> 24, s = (e >> 16) & 15;
        if (__builtin_expect(!(e & 31), 0)) {
            int left = 56, sym;
            if (long_code(&w, &left, h, &sym) || sym > 11) goto done;
            bp += 56 - left;
            memcpy(&w, base + (bp >> 3), 8);
            w = __builtin_bswap64(w) << (bp & 7);
            l = 0;
            s = sym;
        }
        pred[c] += extend(w << l, s);
        dc[i] = (int16_t)pred[c];
    }
    const int left = rect[0], top = rect[1], w = rect[2], h = rect[3];
    for (int y = 0; y < h; y++) {
        uint8_t *o = out + (size_t)y * w * nc;
        const int16_t *in = dc + ((size_t)(top + y) * mw + left) * nc;
        for (int x = 0; x < w; x++, in += nc, o += nc) {
            uint8_t v[3];
            for (int c = 0; c < nc; c++) v[c] = level(DESCALE(in[c] * j->q[j->tq[c]][0], 3));
            if (nc == 1) o[0] = v[0];
            else rgb(&v[0], &v[1], &v[2], o, 1);
        }
    }
    status = 0;
done:
    free(pos);
    free(starts);
    free(dc);
    return status;
}

/* Returns 0 when `out` holds the rectangle, -1 when libjpeg must decode. */
int pixstride_jpeg_fast(const unsigned char *src, size_t n, int shrink, const int *source,
                        const int *rect, int bands, unsigned char *out, size_t capacity) {
    if (shrink != 2 && shrink != 4 && shrink != 8) return -1;
    if (n < 4 || src[0] != 0xFF || src[1] != 0xD8) return -1;
    Job *j = malloc(sizeof *j);
    if (!j) return -1;
    int status = -1, id[3], td[3], ta[3], have_q[4] = {0}, have_dc[2] = {0}, have_ac[2] = {0};
    uint8_t *clean = NULL;
    const uint8_t *scan = NULL;
    j->nc = j->width = j->height = 0;
    positions();
    for (size_t p = 2;;) {
        if (p + 4 > n || src[p] != 0xFF) goto done;
        const int m = src[p + 1];
        const size_t len = ((size_t)src[p + 2] << 8) | src[p + 3];
        if (len < 2 || p + 2 + len > n) goto done;
        const uint8_t *s = src + p + 4;
        const size_t sl = len - 2;
        if (m == 0xC0) {
            if (sl < 6 || s[0] != 8 || j->width) goto done;
            j->height = (s[1] << 8) | s[2];
            j->width = (s[3] << 8) | s[4];
            j->nc = s[5];
            if (!j->width || !j->height || (j->nc != 1 && j->nc != 3) || sl != 6 + 3 * (size_t)j->nc ||
                j->nc != bands || j->width != source[0] || j->height != source[1] ||
                (int64_t)j->width * j->height < MIN_PIXELS || (int64_t)j->width * j->height > MAX_PIXELS)
                goto done;
            for (int i = 0; i < j->nc; i++) {
                id[i] = s[6 + 3 * i];
                j->tq[i] = s[8 + 3 * i];
                if (s[7 + 3 * i] != 0x11 || j->tq[i] > 3) goto done;
            }
            if (j->nc == 3 && !(id[0] == 1 && id[1] == 2 && id[2] == 3)) goto done;
        } else if (m == 0xC4) {
            const uint8_t *q = s, *e = s + sl;
            while (q < e) {
                if (e - q < 17) goto done;
                const int tc = q[0] >> 4, th = q[0] & 15;
                int count = 0;
                for (int i = 0; i < 16; i++) count += q[1 + i];
                if (tc > 1 || th > 1 || count > 256 || e - q < 17 + count) goto done;
                if (build(tc ? &j->ac[th] : &j->dc[th], q + 1, q + 17, count, tc, shrink == 8)) goto done;
                (tc ? have_ac : have_dc)[th] = 1;
                q += 17 + count;
            }
        } else if (m == 0xDB) {
            const uint8_t *q = s, *e = s + sl;
            while (q < e) {
                const int t = q[0] & 15;
                if ((q[0] >> 4) || t > 3 || e - q < 65) goto done;
                for (int i = 0; i < 64; i++) j->q[t][ZZ[i]] = q[1 + i];
                have_q[t] = 1;
                q += 65;
            }
        } else if (m == 0xDA) {
            const int nc = j->nc;
            if (!j->width || sl != 4 + 2 * (size_t)nc || s[0] != nc) goto done;
            for (int i = 0; i < nc; i++) {
                td[i] = s[2 + 2 * i] >> 4;
                ta[i] = s[2 + 2 * i] & 15;
                if (s[1 + 2 * i] != id[i] || td[i] > 1 || ta[i] > 1 || !have_dc[td[i]] ||
                    !have_ac[ta[i]] || !have_q[j->tq[i]])
                    goto done;
                j->dcs[i] = &j->dc[td[i]];
                j->acs[i] = &j->ac[ta[i]];
            }
            if (s[1 + 2 * nc] != 0 || s[2 + 2 * nc] != 63 || s[3 + 2 * nc] != 0) goto done;
            scan = src + p + 2 + len;
            break;
        } else if (m == 0xDD) {
            if (sl != 2 || s[0] || s[1]) goto done;
        } else if (m == 0xE0) {
            /* libjpeg warns about a JFIF revision it does not know. */
            if (sl >= 7 && !memcmp(s, "JFIF", 5) && s[5] != 1 && s[5] != 2) goto done;
        } else if (m == 0xEE) {
            goto done; /* Adobe: the colour transform is libjpeg's to read */
        } else if (m < 0xE0 && m != 0xFE) {
            goto done;
        }
        p += 2 + len;
    }
    const int reduced = 8 / shrink;
    const int ow = j->width / shrink, oh = j->height / shrink;
    if (rect[0] < 0 || rect[1] < 0 || rect[2] < 1 || rect[3] < 1 || rect[2] > ow || rect[3] > oh ||
        rect[0] > ow - rect[2] || rect[1] > oh - rect[3] ||
        (size_t)rect[2] * rect[3] * bands != capacity)
        goto done;
    /* Remove byte stuffing up to the first marker, which must be EOI. */
    const uint8_t *end = src + n;
    clean = malloc((size_t)(end - scan) + PAD);
    if (!clean) goto done;
    size_t un = 0;
    for (const uint8_t *q = scan;;) {
        const uint8_t *f = memchr(q, 0xFF, (size_t)(end - q));
        if (!f || f + 1 >= end) goto done;
        memcpy(clean + un, q, (size_t)(f - q) + 1);
        un += (size_t)(f - q) + 1;
        if (f[1] == 0) {
            q = f + 2;
            continue;
        }
        if (f[1] != 0xD9) goto done;
        un--;
        break;
    }
    memset(clean + un, 0, PAD);
    j->base = clean;
    j->length = un;
    if (un < 16) goto done;
    status = reduced == 1 ? eighth(j, rect, out) : -1;
    if (status && reduced == 1) {
        /* Not joined: decode the DC terms in order instead. */
        const int mw = (j->width + 7) / 8, mh = (j->height + 7) / 8, nc = j->nc;
        Bits b = {0, 0, j->base};
        int pred[3] = {0, 0, 0};
        int16_t c[80];
        memset(c, 0, sizeof c);
        uint8_t *line = malloc((size_t)mw * 3);
        if (!line) goto done;
        int bad = 0;
        for (int my = 0; my < mh && !bad; my++) {
            for (int mx = 0; mx < mw && !bad; mx++) {
                for (int i = 0; i < nc; i++) {
                    if (block(&b, j->dcs[i], j->acs[i], &pred[i], c, 1)) {
                        bad = 1;
                        break;
                    }
                    line[(size_t)mw * i + mx] = level(DESCALE(c[0] * j->q[j->tq[i]][0], 3));
                }
                if (b.p > j->base + j->length + 8) bad = 1;
            }
            if (bad || my < rect[1] || my >= rect[1] + rect[3]) continue;
            uint8_t *o = out + (size_t)(my - rect[1]) * rect[2] * nc;
            if (nc == 1) memcpy(o, line + rect[0], rect[2]);
            else rgb(line + rect[0], line + mw + rect[0], line + 2 * (size_t)mw + rect[0], o, rect[2]);
        }
        free(line);
        if (!bad && ends_cleanly(j, 8 * (b.p - j->base) - b.cnt)) status = 0;
    } else if (reduced != 1) {
        status = sequential(j, reduced, rect, out);
    }
done:
    free(clean);
    free(j);
    return status ? -1 : 0;
}

#else
int pixstride_jpeg_fast(const unsigned char *src, size_t n, int shrink, const int *source,
                        const int *rect, int bands, unsigned char *out, size_t capacity) {
    (void)src; (void)n; (void)shrink; (void)source; (void)rect; (void)bands; (void)out; (void)capacity;
    return -1;
}
#endif
