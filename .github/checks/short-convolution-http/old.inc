static void
vips_convi_short_average(const int16_t *restrict in, int16_t *restrict out,
	int width, const int *weights, const int *offsets, int taps,
	int scale, uint64_t reciprocal)
{
	enum { block = 32 };
	for (int start = 0; start < width;) {
		const int count = VIPS_MIN(block, width - start);
		int32_t sums[block] = { 0 };
		for (int t = 0; t < taps; t++) {
			const int16_t *p = in + start + offsets[t];
			for (int i = 0; i < count; i++)
				sums[i] += weights[t] * p[i];
		}
		for (int i = 0; i < count; i++) {
			const int value = sums[i] + scale / 2;
			const uint32_t mag = value < 0 ? (uint32_t)-value : (uint32_t)value;
			/* floor(2^32 / scale) underestimates by at most one.
			 * Correct that quotient before restoring truncation toward zero. */
			uint32_t q = ((uint64_t)mag * reciprocal) >> 32;
			q += (mag - q * (uint32_t)scale >= (uint32_t)scale);
			out[start + i] = value < 0 ? -(int) q : (int) q;
		}
		start += count;
	}
}

