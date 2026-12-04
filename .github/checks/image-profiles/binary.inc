/*
 * Copyright (c) 2020, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */
static inline int hog_binary(int dx,int dy) {
 const int32_t ratio = (dy * 65536) / dx;
static const int thresholds[BINS] = {
    -1334015, -441798, -261605, -183158, -138560, -109331, -88359, -72303,
    -59392,   -48579,  -39272,  -30982,  -23445,  -16400,  -9715,  -3194,
    3227,     9748,    16433,   23478,   31015,   39305,   48611,  59425,
    72336,    88392,   109364,  138593,  183191,  261638,  441831, INT32_MAX
  };
  int bin = ratio > thresholds[15] ? 16 : 0;
  bin += ratio > thresholds[bin + 7] ? 8 : 0;
  bin += ratio > thresholds[bin + 3] ? 4 : 0;
  bin += ratio > thresholds[bin + 1] ? 2 : 0;
  return bin + (ratio > thresholds[bin]);
}
