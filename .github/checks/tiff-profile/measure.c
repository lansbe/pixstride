/* Time independent TIFF zlib strips after checking both decoded outputs. */
#include <isa-l/igzip_lib.h>
#include <libdeflate.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

struct strip { uint32_t size, raw; uint8_t *data; };
static double cpu(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &t)) exit(1);
    return t.tv_sec + t.tv_nsec / 1e9;
}
static int run(struct strip s, unsigned which, struct libdeflate_decompressor *d,
               struct inflate_state *state, uint8_t *out) {
    if (!which) {
        size_t consumed = 0, written = 0;
        return libdeflate_zlib_decompress_ex(d, s.data, s.size, out, s.raw, &consumed, &written)
            || consumed != s.size || written != s.raw;
    }
    isal_inflate_init(state);
    state->crc_flag = ISAL_ZLIB;
    state->next_in = s.data;
    state->avail_in = s.size;
    state->next_out = out;
    state->avail_out = s.raw;
    return isal_inflate_stateless(state) != ISAL_DECOMP_OK
        || state->avail_in || state->avail_out || state->block_state != ISAL_BLOCK_FINISH;
}
int main(int argc, char **argv) {
    if (argc != 2) return 1;
    FILE *f = fopen(argv[1], "rb");
    if (!f) return 2;
    struct strip *strips = NULL;
    size_t count = 0, bytes = 0, max = 0;
    uint32_t size, raw;
    while (fread(&size, sizeof(size), 1, f)) {
        if (!fread(&raw, sizeof(raw), 1, f) || !size || !raw || size > 1u<<26 || raw > 1u<<26 || count > 10000) return 3;
        struct strip *next = realloc(strips, (count + 1) * sizeof(*strips));
        if (!next) return 4;
        strips = next;
        strips[count] = (struct strip){size, raw, malloc(size)};
        if (!strips[count].data || fread(strips[count].data, 1, size, f) != size) return 5;
        ++count;
        bytes += raw;
        if (raw > max) max = raw;
    }
    if (ferror(f) || !feof(f) || !count) return 6;
    fclose(f);
    uint8_t *a = malloc(max), *b = malloc(max);
    struct libdeflate_decompressor *decoder = libdeflate_alloc_decompressor();
    struct inflate_state *state = malloc(sizeof(*state));
    if (!a || !b || !decoder || !state) return 7;
    for (size_t i=0; i<count; ++i)
        if (run(strips[i],0,decoder,state,a) || run(strips[i],1,decoder,state,b)
                || memcmp(a,b,strips[i].raw)) return 8;
    unsigned loops = 1 + (64u<<20) / bytes;
    for (unsigned rep=0; rep<8; ++rep) for (unsigned j=0; j<2; ++j) {
        unsigned which = (rep+j)%2;
        double start=cpu();
        for (unsigned n=0;n<loops;++n) for (size_t i=0;i<count;++i)
            if (run(strips[i],which,decoder,state,a)) return 9;
        double dt=cpu()-start;
        printf("%s %zu %u %s %.9f %zu\n",argv[1],count,rep,which?"isa-l":"libdeflate",dt,loops*bytes);
    }
    libdeflate_free_decompressor(decoder); free(state); free(a); free(b);
    for (size_t i=0;i<count;++i) free(strips[i].data);
    free(strips);
    return 0;
}
