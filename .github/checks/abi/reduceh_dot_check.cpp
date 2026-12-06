// Compare the deployed row kernel against independent fixed-point arithmetic.
#include <vips/vips.h>
#include "reduceh_dot.hpp"
#include <array>
#include <cstdio>
#include <vector>
#ifdef VIPS_REDUCEH_DOT_TARGET
#include <sys/mman.h>
#include <unistd.h>

static uint32_t next_value(uint32_t &state)
{
    state ^= state << 13;
    state ^= state >> 17;
    state ^= state << 5;
    return state;
}

static bool check_coefficients()
{
    for (int value = INT16_MIN; value <= INT16_MAX; ++value) {
        int16_t coefficients[7];
        std::fill_n(coefficients, 7, int16_t(value));
        ReducehWeights packed[2];
        const bool fits = value <= 32639;
        if (reduceh_pack_weights(coefficients, 7, packed) != fits)
            return false;
        if (!fits)
            continue;
        for (int group = 0; group < 2; ++group) {
            for (int lane = 0; lane < 4; ++lane) {
                const int lo = int8_t(packed[group].low >> (8 * lane));
                const int hi = int8_t(packed[group].high >> (8 * lane));
                const int expected = group == 1 && lane == 0 ? 0 : value;
                if (lo + 256 * hi != expected)
                    return false;
            }
        }
    }
    return true;
}

// The byte dot product and, on x86-64, the paired sixteen-bit product.
enum class Kernel { Dot, Pairs };

template<int bands>
static bool check_row(Kernel kernel, int taps, int width, double start, double scale,
    uint8_t *page, int page_size, bool at_end, uint32_t &seed)
{
    const int groups = (taps + 3) / 4;
    std::array<std::vector<int16_t>, VIPS_TRANSFORM_SCALE + 1> weights;
    std::vector<ReducehWeights> packed(weights.size() * groups);
#ifdef VIPS_REDUCEH_PAIR_TARGET
    std::vector<ReducehPairs> paired(weights.size() * groups);
#endif
    for (size_t phase = 0; phase < weights.size(); ++phase) {
        auto &row = weights[phase];
        row.resize(taps);
        for (auto &weight : row)
            weight = int(next_value(seed) % 10001) - 5000;
        if (!reduceh_pack_weights(row.data(), taps, &packed[phase * groups]))
            return false;
#ifdef VIPS_REDUCEH_PAIR_TARGET
        reduceh_pack_pairs(row.data(), taps, &paired[phase * groups]);
#endif
    }
    double last = start;
    for (int x = 1; x < width; ++x)
        last += scale;
    const int input_bytes = (int(last) + taps) * bands;
    if (input_bytes > page_size)
        return false;
    uint8_t *input = at_end ? page + page_size - input_bytes : page;
    for (int i = 0; i < input_bytes; ++i)
        input[i] = uint8_t(next_value(seed));

    std::vector<uint8_t> expected(width * bands + 2, 0xa5);
    auto actual = expected;
    double position = start;
    for (int x = 0; x < width; ++x, position += scale) {
        const int phase = ((int(position * (2 * VIPS_TRANSFORM_SCALE)) &
            (2 * VIPS_TRANSFORM_SCALE - 1)) + 1) / 2;
        for (int channel = 0; channel < bands; ++channel) {
            int sum = VIPS_INTERPOLATE_SCALE / 2;
            for (int tap = 0; tap < taps; ++tap)
                sum += input[(int(position) + tap) * bands + channel] * weights[phase][tap];
            expected[1 + x * bands + channel] = std::clamp(sum >> VIPS_INTERPOLATE_SHIFT, 0, 255);
        }
    }
    ReducehDotRow run = reduceh_dot_row<bands>(taps);
    const void *table = packed.data();
    (void) kernel;
#ifdef VIPS_REDUCEH_PAIR_TARGET
    if (kernel == Kernel::Pairs) {
        run = reduceh_pair_row<bands>(taps);
        table = paired.data();
    }
#endif
    if (!run)
        return false;
    run(actual.data() + 1, input, width, table, start, scale);
    return actual == expected;
}
#endif

int main()
{
#ifdef VIPS_REDUCEH_DOT_TARGET
    if (!check_coefficients() || reduceh_dot_row<3>(5) || reduceh_dot_row<4>(33))
        return 1;
    std::vector<Kernel> kernels;
    if (reduceh_has_dot())
        kernels.push_back(Kernel::Dot);
#ifdef VIPS_REDUCEH_PAIR_TARGET
    if (reduceh_pair_row<3>(5) || reduceh_pair_row<4>(33))
        return 1;
    if (reduceh_has_pairs())
        kernels.push_back(Kernel::Pairs);
#endif
    if (kernels.empty())
        return 0;
    const int page_size = int(sysconf(_SC_PAGESIZE));
    if (page_size <= 0)
        return 1;
    auto *memory = static_cast<uint8_t *>(mmap(nullptr, size_t(page_size) * 3,
        PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0));
    if (memory == MAP_FAILED || mprotect(memory + page_size, page_size, PROT_READ | PROT_WRITE) != 0)
        return 1;
    uint32_t seed = 38719;
    bool valid = true;
    for (Kernel kernel : kernels)
        for (int taps : {7, 9, 11, 13, 15, 17, 19, 21, 23, 25, 27, 31, 47})
            for (int width : {1, 2, 7, 31, 61})
                for (double scale : {1., 1.125, 1.917, 3.01})
                    for (bool end : {false, true}) {
                        const double start = end ? 3.99 : 0.;
                        valid &= check_row<3>(kernel, taps, width, start, scale,
                            memory + page_size, page_size, end, seed);
                        valid &= check_row<4>(kernel, taps, width, start, scale,
                            memory + page_size, page_size, end, seed);
                    }
    munmap(memory, size_t(page_size) * 3);
    if (!valid)
        return 1;
    printf("Horizontal reductions match scalar pixels at guarded row boundaries (%zu kernel%s)\n",
        kernels.size(), kernels.size() == 1 ? "" : "s");
#endif
    return 0;
}
