static unsigned short_average_shift(unsigned scale)
{
    unsigned s = 31;
    for (unsigned v = scale - 1; v; v >>= 1)
        ++s;
    return s;
}

static uint32_t short_average_factor(unsigned scale, unsigned shift)
{
    return (uint32_t)(((UINT64_C(1) << shift) + scale - 1) / scale);
}

