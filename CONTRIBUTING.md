# Contributing

Use English names, comments and documentation. Keep pull requests focused and preserve image fidelity, resource bounds and explicit failure for unsupported behavior. Contributions are licensed under MIT.

The code is divided into `src/codecs` (formats and metadata), `src/processing` (geometry/effects/pipeline), `src/network` (HTTP, sources, admission), and `src/security` (signatures). `config.rs`, `buffer.rs`, and `os.rs` own startup, aligned memory, and administrator-selected file reads. First-party modules in `src/` should stay below 500 lines; split by responsibility, not arbitrary fragments. Imported generated dependency code retains its upstream layout and must include license, provenance and a documented minimal patch. Every unsafe operation needs a verifiable bounds, ownership or platform-ABI argument.

Run `cargo fmt --check`, `cargo clippy --locked --offline -- -D warnings`, and build/run the Docker image. Validate supported platforms and compare decoded pixels for codec changes; include bounded synthetic regression cases in the pull request. Never submit personal images, machine paths, secret values, private URLs, private research archives or unsanitized benchmark dumps. Public benchmark evidence follows the restrictions below. External libraries and Rust crates are permitted; document their purpose, license, supported platforms and resource behavior, and commit the updated lockfile.

Benchmarks must state hardware, compiler or immutable tested image/binary identity, output bytes and decoded-pixel differences, cache state, concurrency, CPU accounting, HTTP percentiles and peak memory with its accounting scope. Process RSS and cgroup charges are different metrics and must be named explicitly. A faster different output is not an equal-quality win. Report security issues privately as described in [SECURITY.md](SECURITY.md).

Use obviously fictitious credentials in synthetic tests, without real provider key prefixes or token formats, so fixtures do not trigger secret-scanning alerts.

## Branches and pull requests

Weekly Dependabot version updates for Cargo, Docker and GitHub Actions target `develop`. Dependabot security updates still target the default branch. Synchronize a security hotfix back into `develop` after release. [Dependabot target branch](https://docs.github.com/en/code-security/reference/supply-chain-security/dependabot-options-reference#target-branch).

`master` is the default, stable branch. `develop` is the integration branch. Both are permanent and protected against deletion and force-pushes. Changes go through pull requests with the documentation check and both container checks passing. Merge commits preserve ancestry across these two lines and make branch cleanup verifiable. No extra permanent `beta` branch is needed.

Create a short-lived descriptive branch from `develop` (for example `feature/png-option`, `fix/header-limit` or `codex/task-name`) and target `develop`. Hotfixes can start from `master`; merge them back into `develop` after release. Keep changes small and use [Conventional Commit](https://www.conventionalcommits.org/en/v1.0.0/) PR titles such as `fix(http): preserve the write deadline`. Include breaking changes and validation evidence in the PR description.

GitHub automatically deletes merged head branches in this repository; permanent branch protection prevents deleting `master` and `develop`. Fork branches remain controlled by their owners. Never delete a branch with unique work or one checked out in another worktree. After merging, synchronize your checkout and clean local merged branches:

```sh
python3 scripts/cleanup_branches.py          # fetch/prune, then preview
python3 scripts/cleanup_branches.py --apply  # delete only eligible local branches
```

The cleanup command checks ancestry against fresh `origin/master` and `origin/develop`; `git branch -d` rechecks the chosen upstream and protects checked-out worktrees. It does not force-delete or remove files. Repository-local `git config fetch.prune true` also removes stale remote-tracking references during fetches.

## Documentation

The documentation job has ten minutes for the project tests, generated documents and archived benchmark checks. The 0.6.0 integration run took almost four minutes for the tests alone, before it finished checking the retained measurements.

Project scripts require Python 3.11 or newer (including the standard-library `tomllib`).

Update user-visible behavior, limitations and configuration in the relevant Markdown files in the same PR. Add notable changes under `CHANGELOG.md` / `Unreleased`, grouped as Added, Changed, Deprecated, Removed, Fixed or Security. Explain compatibility changes and migration steps. Do not paste a commit log or unverified performance claims into release notes.

```sh
python3 scripts/project.py sync
python3 scripts/project.py check
python3 -m unittest discover -s .github/checks/project -v
```

Generated blocks synchronize the stable Docker example, Rust requirement, configuration-name inventory and supported stable version from Cargo, the sources and the changelog. CI fails if they drift or local Markdown links break. It also requires changelog and user-documentation updates with runtime changes, and workflow documentation with infrastructure changes. Review is still required: automation cannot verify that prose accurately describes image quality, security guarantees or benchmark results. Edit prose outside generated blocks; never invent results to satisfy a check.

## Rust toolchain updates

The builder and native CI use Rust 1.100.0; Cargo declares Rust 1.100 as the minimum. Install the matching toolchain with `rustup toolchain install 1.100.0 --profile minimal --component rustfmt,clippy`, then use `cargo +1.100.0` for local checks. Version 0.4.0 Docker builds copy the toolchain from the digest-pinned Rust slim-trixie image into the digest-pinned Ubuntu 26.04 build stage; the runtime also uses Ubuntu 26.04. Published 0.3.0 images retain Alpine 3.24.

The Rust builder index refresh from `e9d95b74` to `6f14b2b4` adds a RISC-V manifest and attestation to `1.100.0-slim-trixie`. Both supported Linux platforms retain the same toolchain manifest, so the compiler version and local setup above still apply. [Upstream image manifests](https://github.com/docker-library/repo-info/blob/9df4f1576f77bd3bf6781ddb8a6e29b2765a27f9/repos/rust/remote/1.100.0-slim-trixie.md).

The [Rust 1.99.1 and 1.100.0 release notes](https://doc.rust-lang.org/1.100.0/releases.html) and [Cargo 1.100 changelog](https://doc.rust-lang.org/cargo/CHANGELOG.html#cargo-1100-2026-11-12) were reviewed for this upgrade. Rust 1.99.1 fixes C-ABI boolean returns on x86-64, a missing `wcslen` fallback and macOS linker library discovery. Rust 1.100 changes never-type fallback on all editions, closure capture in `if let`, trait-object checks and allocator-related inference; compile and test every feature set rather than changing the edition or opting into new APIs. Cargo changes its internal build-cache layout: project scripts use the stable `target/debug/pixstride` and `target/release/pixstride` executables, not internal dependency/cache paths. Keep FFI probes, Clippy with warnings denied, both feature configurations and the native platform checks enabled when updating the compiler.

The Ubuntu 26.04 index refresh from `065aa862` to `d66b366d` covers the codec build, libvips build and runtime stages. Only the RISC-V image and its attestation changed. The Linux AMD64 and ARM64 base manifests are identical across these pins. [Upstream image manifests](https://github.com/docker-library/repo-info/blob/0ec0237bbe89ea673969c536bdcfca58f103516a/repos/ubuntu/remote/26.04.md).

## Compatibility qualification

The optional `native-codecs`, `cloud-sources`, `cloud-config`, `s3-decryption`, `source-cookies` and `telemetry` features are described in [COMPATIBILITY.md](COMPATIBILITY.md), including dependency licensing and intentional migration differences. Fetch locked dependencies once before running offline checks. All source builds require a C compiler for bundled libdeflate. The 0.4.0 Dockerfile uses Ubuntu 26.04/glibc and pinned Rust 1.100.0; published 0.3.0 containers retain Alpine/musl. Native checks also require libjxl headers; native builds require libvips 8.18 development files and the enabled codecs (HEIF AV1/HEVC and JXL included for the full checks). S3 cryptographic checks need OpenSSL 3 development files, its CLI and pkg-config. Inspect `pixstride capabilities`; then test actual encoders, not only registered operations. `config_sources` stages administrator-selected configuration before any server threads and keeps the bootstrap SDK transport separate from image-source policy.

The container builds/checks both feature configurations and includes all optional features. Its native round-trip check runs during the build; runtime smoke tests/scans continue to use the exact image manifest. The workflow also checks native macOS ARM64 and Intel, builds the pinned reference, compares decoded outputs, runs HTTP/Unix/keep-alive/framing/OTLP, secret-manager bootstrap and real TLS S3/KMS tests, and bounded mutation/soak smoke. On macOS, CI adds the Homebrew libvips, MozJPEG, libarchive and OpenSSL 3 pkg-config directories to `PKG_CONFIG_PATH` and checks for libvips 8.18 or newer before compiling. The fixture generator uses the installed C API. These jobs gate tagged promotion; they do not publish from branch pushes. Keep generated reports, corpora, temporary certificates/keys and logs untracked. See the compatibility guide for reproducible commands and the limits of this evidence.

Unreleased Linux builds compile pinned libvips 8.18.7 and quantizr 1.4.3 with [build_native_vips.sh](scripts/build_native_vips.sh), alongside libheif 1.23.7 and AOM 3.15.3 from [build_native_codecs.sh](scripts/build_native_codecs.sh). Release archives are checksum-verified; Git sources are fetched by verified commit, then archived with corresponding source and license notices. Native build jobs are bounded to two compiler jobs for these libraries. Build and runtime stages use the same private library prefix and required system dependencies; [native_codecs_check.py](scripts/native_codecs_check.py) verifies the libraries actually loaded and real codec roundtrips, including the palette quantizer. Codec-specific integration tests run in Linux Docker stages rather than being counted as successful on a host without the stack. Headers, compilers and the test interpreter stay outside the final runtime image.

The Linux image uses Ubuntu's `libdav1d7` to decode AVIF and AOM 3.15.3 to encode it. The private libheif registers both AV1 decoders. Its dav1d adapter uses one thread when libvips leaves the codec thread count unspecified. The codec build compares default, explicit dav1d and explicit AOM decoding on 8-bit RGBA and 10-bit BT.2020 PQ images with alpha. The final runtime check records the AV1 decoder priority, package version and loaded library hash. [Upstream adapter](https://github.com/strukturag/libheif/blob/v1.23.7/libheif/plugins/decoder_dav1d.cc).

Ordinary Linux container validation and tagged-image build jobs have a 60-minute administrative bound to include the native codec compilation and all application checks. This does not alter the service CPU/memory limits or benchmark case budgets. Compilation/tests and functional native checks retain separate Docker layers so a functional failure can reuse the validated compiler output.

## Performance benchmarks

For unreleased source comparisons, use [the V2 candidate workflow](.github/workflows/benchmark-v2-candidate.yml). It builds once per native architecture, distributes local Docker image artifacts and generates explicit source/image pins outside the checkout. Keep `benchmarks/versions-v2.json` as published-release pins. Run 80 preflight shards before the 240-shard timing mode, retain all failed observations and verify complete-cohort aggregation before updating candidate summary markers. With the corrected native preflight archived, pushes to `codex/performance-v2-*` now run full measurements; manual dispatch can select either mode. Candidate indices and history remain separate from published release evidence. See [the candidate protocol and commands](BENCHMARKS_V2.md#unreleased-candidates); no candidate result is a published 0.4.0 measurement. Native jobs have a 300-minute administrative bound. Current protocol 2.3 reads explicit BMP V5 alpha during pixel comparison and keeps the 3,600-second case budget and resource, sampling, quality-threshold and victory rules of 2.2. Do not relabel or mix protocol revisions.

For V3, freeze the workload definitions, pixel budgets, image pins and qualification rule before collecting measurements. Start with the two-architecture pilot, then run the complete campaign. Retain service failures and raw evidence for every shard. [V3 protocol and commands](BENCHMARKS_V3.md).

The previous published comparison uses [benchmark v2](BENCHMARKS_V2.md): 1,000 canonical workloads, 20 families and ten nominal work tiers. The catalog is generated/checkable with `scripts/benchmark_v2_catalog.py`; v2 pins live in `benchmarks/versions-v2.json`. Prepare one shared 120-file corpus with `benchmark_v2_fixtures.py` and run `benchmark_v2.py` on native Linux with disjoint service/client CPUs. The CLI defaults to decoded preflight. The [published-image workflow](.github/workflows/benchmark.yml) distributes all 40 shards across both architectures; its full three-repeat measurements are manual and involve 240 VM jobs / up to 2,592,000 timed responses.

Aggregate all 80 preflight or 240 measured reports with `benchmark_v2_report.py`; preserve the whole cohort with `benchmark_v2_snapshot.py --record ... --mode preflight|measure`. Failures, missing samples, quality errors and output-size increases must remain visible. The validator rejects incomplete/mixed/replayed evidence and recalculates raw statistics. Only measured all-case/both-mode/all-repeat wins can qualify; preflight has no performance score. Ordinary CI installs Pillow 13.0.0 including AVIF and checks the catalog, raw snapshots and generated documentation. Numerical error budgets are frozen before observing results and do not certify perceptual equivalence.

For a new target version, edit only v2 pins and run `benchmark_v2_snapshot.py --init` before collecting: the target becomes pending while older recorded cohorts remain valid against their own pinned identities. Preserve v1 data and pins. See the guide for exact commands, limits, corpus attribution and workflow retention.

### Retained v1 benchmark tools

The v1 published-image pins live in `benchmarks/released-versions.json`; `benchmarks/versions.json` remains the immutable 0.3.0 baseline. The runner defaults to the published pins and requires Docker buildx for read-only OCI inspection. Before measuring, it binds raw index/platform manifest digests, release version/source annotations, native image config identity and runtime capabilities. This proof is independent of the harness commit and is retained without rebuilding the published image.

The retained [Benchmarks v1 workflow](.github/workflows/benchmark-v1.yml) runs three fresh native VMs per architecture with the same shared corpus. Its six published-image reports are checked with `python3 scripts/release_snapshot.py --qualify released-*/report.json --output qualification.json --markdown qualification.md`. The gate returns failure for any metric/quality loss and retains its JSON/Markdown artifacts. Record all six reports, including losses, with `python3 scripts/release_snapshot.py --record released-*/report.json`; `--check` verifies archive hashes, OCI proof, derived results and generated docs. Ordinary `candidate_snapshot.py --check` also checks this separate published-release snapshot. No new candidate, registry image or software release is created by these commands.

Native changes must also pass `python3 scripts/native_pool_check.py --binary target/debug/pixstride`. It exercises reuse without image caching, mixed requests, invalid input, child crashes, wall-clock timeouts, bounded recycling/concurrency, cumulative CPU-budget renewal and shutdown cleanup. This check runs in native CI and the container build.

Use the reusable [25-case Linux benchmark](BENCHMARKS.md) for performance comparisons. Its shared public corpus, immutable image pins, signed HTTP requests, balanced batches, child-inclusive cgroup CPU and peak-memory accounting are separate from compatibility qualification. Compare the complete case set and include pixel differences/output sizes; do not turn a fast error or different-quality output into a win. Run the same prepared inputs on native AMD64 and ARM64 hosts. The standalone workflow retains raw measurements and does not impose noisy timing thresholds on ordinary PRs.

Regenerate Markdown tables with `python3 scripts/benchmark_report.py --update-docs` after installing reviewed raw evidence in `benchmarks/results`. Run `python3 scripts/benchmark_report.py --check` to verify their consistency. Commit only public sanitized JSON summaries and losslessly compressed raw evidence, with image/corpus/harness identities and workflow provenance. Keep downloaded media, caches, logs and personal host paths untracked. See the guide for setup, all 25 cases and full rerun/publication commands.

New runs require at least three available logical CPUs: two shared by the services and the remaining CPUs reserved for the benchmark client. New both-mode qualification verifies disjoint client/service affinity; historical published evidence retains its original placement.

Qualified repeated candidates use `python3 scripts/candidate_snapshot.py --publish amd64-*/report.json arm64-*/report.json`, preserving the release baseline. `python3 scripts/candidate_snapshot.py --check` recomputes qualification from every retained archive and checks generated candidate tables. Failed cohorts stay in workflow artifacts. The optional memory diagnostics run in new containers after all formal measurements; their process aggregates omit addresses, PIDs and file paths and never qualify performance.

To retain a complete measured cohort even when its target fails, run `python3 scripts/candidate_observations.py --record amd64-*/report.json arm64-*/report.json`. It requires all three runs per architecture and records every loss in a separate observed index and both-mode tables. It never replaces the qualified index. `candidate_snapshot.py --check` also verifies these observed raw hashes, recomputed results and documentation; `candidate_observations.py --check` checks them separately. The observed command records evidence successfully even when it prints `target not met`; use the qualification command as the performance gate.

## Releases

1. Keep human-written notes in `Unreleased`. For a stable release after betas, include all changes since the previous stable version, not only changes since the last beta.
2. On a short-lived branch, run `python3 scripts/project.py prepare 0.2.0-beta.1` (example). This updates `Cargo.toml`, `Cargo.lock`, the dated changelog, compare links and generated Markdown. It neither commits nor publishes.
3. Review and merge prerelease preparation into `develop`. Stable preparation (for example `0.2.0`) goes into `master`, including the tested `develop` changes. Synchronize release/hotfix changes back into `develop` through a PR. Delete temporary branches after merge.
4. At the merged commit, create and push an annotated tag matching Cargo, for example `git tag -a v0.2.0-beta.1 -m 'Release 0.2.0-beta.1'` then `git push origin v0.2.0-beta.1`. Never move or reuse a published tag.
5. CI verifies tag ancestry, matching versions, an empty `Unreleased`, tests and scans on both native architectures, then promotes the exact tested manifests. Only after that does it create the GitHub release from the changelog.

Stable `vX.Y.Z` tags publish the version, commit SHA and (when newer) `latest`. Prereleases use `vX.Y.Z-alpha.N`, `-beta.N` or `-rc.N`, with N starting at 1; they publish only their own moving channel and a GitHub prerelease. These channels are created by their first successful publication; branch pushes only validate code. Publication is serialized and compares existing GitHub releases and the channel image's version so an older release cannot move a channel backwards, including after partial publication failures. Re-running a failed publish can reuse the same validated digest; a different digest cannot overwrite an existing version. If publication partially fails, rerun only the failed job, inspect existing tags, and do not rebuild/relabel an existing version. GitHub concurrency can replace an older pending promotion when several releases queue up; rerun a canceled release if it is still needed.

The HTTP URL/options, environment variables, CLI and supported image behavior form the public contract. Stable releases follow SemVer; during 0.x, document incompatibilities and increment the minor version. Changes to validation limits can affect previously valid inputs and must be disclosed even when made for security.

This lightweight two-line workflow adapts [GitHub flow](https://docs.github.com/en/get-started/using-github/github-flow) to a separately tested integration line. It avoids the full collection of long-lived Gitflow branches. Version and changelog conventions: [SemVer](https://semver.org/spec/v2.0.0.html), [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

Ordinary and tagged container CI both run `scripts/container_check.py --image pixstride:check --engine auto`, alongside the native-mode check, then verify fail-closed startup. HTTP checks execute from Python on the host; they require no BusyBox or other test client inside the runtime image.

New candidate qualification and publication require CPU, p50, p95 and peak cgroup wins for both default and forced-native modes in every retained run. Schema2 snapshots expose per-mode counts and tables. Historical schema1 default-only snapshots are restricted to their recorded source revisions; they cannot be published as new both-mode successes. Retain the complete three-run cohort on each architecture, every loss and the original pixel envelope. GNU native tests include real Rust/C heap ownership and a separate-process address-space admission check; ordinary concurrent tests do not assert global RSS deltas.

GNU Linux native allocator-policy changes must retain System ownership across Rust/libc/dynamic GLib, alignment/reallocation contracts, pre-exec configuration and worker address-space admission. Verify the release binary does not introduce custom allocation exports, run actual GNU ownership/base-page/AS/source-sized reclamation child tests, and requalify the complete native benchmark cohort. Keep allocator-probe licenses in diagnostic images. Other platforms keep System allocation.

The optional [allocator-policy diagnostic](BENCHMARKS.md#allocator-diagnostics) compares fresh limited native containers after formal measurements. Its primitive timings exclude HTTP and Rust IPC and have no imgproxy reference; do not substitute them for full-cohort qualification. It requires a clean committed native Linux checkout and checks output checksums across policies.
