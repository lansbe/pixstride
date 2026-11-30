# Benchmark V3

V3 compares published Pixstride 0.8.0 and imgproxy 4.0.25 on 10,000 signed HTTP image requests. Both services receive the same fixture bytes and transformation options. The catalog and image identities are fixed before collection. [Catalog lock](benchmarks/cases-v3.json) · [OCI image pins](benchmarks/versions-v3.json)

## What counts as a win

One case wins if all the following hold on **both AMD64 and ARM64**, in **both default and forced-native Pixstride**, in **each of three independent runs** against the corresponding imgproxy observation.

| Comparison | Required result for Pixstride |
| --- | --- |
| Output | HTTP 200, expected MIME, format, dimensions and static frame count, with decoded color and alpha inside the case's fixed error limits |
| Peak memory | At most 75% of imgproxy's peak cgroup bytes |
| CPU per request | Strictly lower |
| HTTP latency | Both p50 and p95 strictly lower |

Each case casts one vote. The target is **at least 9,001 of 10,000**. A tie in latency or CPU, an error from either service, an exceeded pixel budget or a missing successful measurement earns no win. A missing shard prevents a complete score. A 25% memory reduction is measured per case against the reference; averaging savings across unrelated cases would give a different answer. Encoded output bytes and the stronger 25%-lower latency and CPU comparison are reported separately.

## Published-image pilot

Pixstride 0.8.0 met the measured thresholds for **4 of 8 pilot cases** on both architectures and in both modes. AMD64 passed 4 of 8 and ARM64 passed 6 of 8. All eight produced valid outputs within the pixel budgets. Four missed the memory threshold, including two that also missed CPU and latency thresholds. The pilot measured one repetition and retained 1,152 timed responses. The separate AMD64 correctness check decoded all 10,000 imgproxy responses and confirmed the expected dimensions, format, MIME type and single-frame output for every case. Qualification requires timing all 10,000 cases in three repetitions. [Pilot run and raw artifacts](https://github.com/lansbe/pixstride/actions/runs/46349616851)

The repository retains both pilot shards, the reference checks, the Linux fixture manifest and the original summary in `benchmarks/results/v3/pilot-0.8.0/`. Recompute that historical pilot using harness commit `9e7eb14d4d6a094ca467541bf977db0ca83b7ecb`. The current reporter also reports CPU in milliseconds per request, latency in milliseconds and peak memory in MiB for each architecture and mode. It gives every case the same weight and reports the number of complete, quality-checked pairs behind each comparison.

## Intermediate runtime measurements

The first unreleased candidate, `177785a`, had **1,068 distinct confirmed losses** among 3,100 observed workloads. Even if every other workload passed, it could win at most **8,932 of 10,000**. Collection stopped after 87 completed AMD64 shards to free runners for the subsequent candidate. Those shards retained 626,400 timed responses. A final percentage requires all 600 shards. The archive gives one failing observation for each eliminated case, the original raw shards, their SHA-256 digests, the image pins and the input manifest. [Upper bound and loss witnesses](benchmarks/results/v3/interim-177785a/upper-bound.json) · [Collection run](https://github.com/lansbe/pixstride/actions/runs/46353008145)

Two subsequent diagnostic runs measured the same 200 cases in both Pixstride modes on both native architectures for one repetition. After the GIF, grayscale16 PNG and WebP changes, 147 of 200 cases met all four performance thresholds and their pixel budgets, up from 134. AMD64 moved from 148 to 162 joint passes and ARM64 from 141 to 152. On each architecture and mode, 196 of 200 met the pixel budgets in both runs. In the grayscale16 subset six more cases passed out of eight, and both eligible oriented WebPs became joint wins. Five net gains occurred outside the targeted cases. [First diagnostic](https://github.com/lansbe/pixstride/actions/runs/46355558457) · [Second diagnostic](https://github.com/lansbe/pixstride/actions/runs/46362720665)

The repository retains all four raw shards and independently built image pins for each diagnostic. Both used the same fixture manifest as the released-image pilot. [First diagnostic archive](benchmarks/results/v3/diagnostic-6c7ece4) · [Second diagnostic archive](benchmarks/results/v3/diagnostic-b497571)

The full candidate campaign includes the additional source-crop rounding correction. [Full candidate run for `4bcba68`](https://github.com/lansbe/pixstride/actions/runs/46366877154)

## Coverage

The suite combines source representations, geometry, encoder settings and transform chains. Boundary cases include single-pixel outputs, thin panoramas, odd dimensions and compressed sources up to the 50-million-pixel admission limit. The static output contract also exercises decoding of selected higher-precision and multi-frame inputs. Inspect any workload's source, transformation, expected dimensions and quality limits in the generated catalog. The scope is local-source sequential HTTP image processing. Remote acquisition, concurrent throughput, animation playback, cold-start latency and perceived visual quality require different measurements.

The matrix crosses 16 input representations, six source scales, 26 operation families and four variants, giving 9,984 requests. The other 16 test specific limits. Of the 10,000 cases, 2,395 have inputs of at least four megapixels and 939 have inputs of at least ten megapixels. Outputs include 20 QHD and 21 4K requests. The corpus covers EXIF orientation, 16-bit grayscale, a two-frame GIF, alpha, photographic content, high-entropy textures and SVG curves. JPEG, WebP and AVIF quality sweeps include 1 and 100. Output dimensions and codecs are fixed before either image service runs.

The quality-100 WebP cases exercise a difference between the engines. Pixstride 0.8.0 enables lossless WebP at this setting. imgproxy 4.0.25 passes quality 100 to libvips in its default lossy mode. The same URL can therefore produce different pixels, file sizes and encoding times. These cases keep their original pixel budgets and count toward the same 10,000-case total. [Pixstride WebP options](https://github.com/lansbe/pixstride/blob/v0.8.0/src/processing/native/encode.rs#L113-L126) · [imgproxy WebP options](https://github.com/imgproxy/imgproxy/blob/v4.0.25/vips/vips.c#L1300-L1308)

## Collection

Run `python3 scripts/benchmark_v3_catalog.py --expand` to list all 10,000 ranked requests and their expected outputs. The workflow also uploads that list as `v3-catalog`. The pilot checks all 10,000 reference requests on one warm imgproxy server and retains any contract failures in `v3-reference-contracts`. Only the separate native workers collect performance evidence.

Each shard runs on a native Linux VM. Each of the three engines starts in a fresh container for each case with the same two service CPUs, 1 GiB memory ceiling and PID limit. The client uses separate CPUs. The collector checks the first output independently and checks the response hash during timed requests. After two warmups, six balanced batches of four requests provide 24 latency samples per engine and case. The three repetitions stay separate so a noisy or losing run is visible.

Peak memory is the container's lifetime cgroup peak, including worker descendants, startup, file cache and kernel charges. It differs from process RSS or the encoded file size. Wall-clock latency includes the loopback HTTP request and response. The signed requests use local files without an application result cache. Shared runner hardware can vary across repetitions.

## Running the benchmark

Start the **Benchmark V3 (10,000 cases)** workflow in the Actions tab. Select `pilot` to time the fixed smoke set on both architectures, `preflight` to decode all 10,000 cases without scoring speed, or `measure` for the full performance campaign. On a commit that introduces the workflow, pushing an explicit `benchmark-v3-pilot-*` or `benchmark-v3-measure-*` Git tag starts the corresponding profile. Ordinary pushes and pull requests do not start a timing campaign. [Workflow](.github/workflows/benchmark-v3.yml)

To evaluate a runtime change before release, select **Build and measure the unreleased source at this commit**, or push a `benchmark-v3-candidate-pilot-*` or `benchmark-v3-candidate-measure-*` tag. Two native builders bind their image IDs to the same source revision, Dockerfile and Cargo.lock. Workers keep the published campaign’s imgproxy image, input bytes and thresholds. The report records the unreleased commit and scores it in `candidate_qualified`. To replay it, download `v3-candidate-pins` and pass `--versions candidate-pins.json --candidate-revision COMMIT_SHA` alongside the raw reports.

The full run uses 600 independent VM jobs: 100 shards on two architectures, three repetitions each. All successful trials together produce 4,320,000 timed HTTP responses. The workflow generates the image corpus once and distributes it to every runner. It retains compressed raw reports, including failed trials, and writes a JSON and Markdown summary. A pilot can validate the setup and identify bottlenecks. Its small, deliberately chosen sample cannot establish a 10,000-case win rate.

To inspect a finished measurement locally, download its raw artifacts into an empty directory and recompute the report from the same harness commit:

```sh
gh run download RUN_ID --repo lansbe/pixstride --pattern 'v3-raw-*' --dir /tmp/pixstride-v3-raw
python3 scripts/benchmark_v3_report.py \
  --reports /tmp/pixstride-v3-raw/v3-raw-*/report.json.gz \
  --output /tmp/pixstride-v3-result.json --markdown /tmp/pixstride-v3-result.md
```

Use `--pilot` when replaying pilot reports. Keep the complete set of raw artifacts together with the harness commit, catalog hash, fixture manifest and OCI pins when sharing a score. [Earlier 1,000-case measurements](BENCHMARKS_V2.md)
