#!/usr/bin/env python3
"""Nonqualifying cgroup-v2 diagnostic for the frozen AMD64 candidate worker.

Each settings string came from the signed V3 path parsed by the candidate's Rust
request::parse and native::copy_worker_options with an empty source, no watermark,
and base_opacity 1.0. The bytes are serde_json's native serialization. The runner
uses the same frozen bytes in every trial and validates every encoded response.

Request deltas exclude the waiting client and Docker daemon. Memory peaks cover
the whole cgroup lifetime. The last sample measures retention after a small image
and a fixed idle period. Worker fault counts from /proc supplement cgroup memory
statistics, whose kernel accounting can update in batches.
"""
import argparse
import contextlib
import gzip
import json
import os
from pathlib import Path
import platform
from statistics import mean, median
import struct
import subprocess
import time
import uuid

from benchmark import host_metadata, isolate_client, write_report
from benchmark_fixtures import ROOT, sha256
from benchmark_metrics import cgroup_location, read_counters
from benchmark_runtime import Docker, MEMORY_BYTES, cleanup_container, require_native_image, signed_path
from benchmark_v2_collect import DeadlineExpired, deadline
from benchmark_v3_fixtures import verify_manifest

REVISION = '177785a4fc17702da945984fbb63b57cb217426e'
IMAGE = 'sha256:bb17b313e2b8e043c53cfa0b2a75b04fb0da877a1d8453c6a3c43b82dc92561f'
SOURCE_RUN = '46353008145'
CASES = ('jpeg', 'rotated-webp', 'rgb-png', 'tiff', 'small')
THRESHOLDS = (4, 16, 32)
SETTINGS = ROOT / 'benchmarks/worker-pages-v3.json'
HEADER = struct.Struct('<4sQQQQB')
SIZE = struct.Struct('<Q')
FORMAT_IDS = {'png': 0, 'jpg': 1, 'webp': 2, 'bmp': 4, 'avif': 7}
IDLE_SECONDS = 2.25
COUNTERS = ('cpu_usec', 'user_usec', 'system_usec', 'minor_faults', 'major_faults',
            'process_minor_faults', 'process_major_faults', 'nr_throttled', 'throttled_usec')


def select_inputs(raw, manifest, pins, recipes):
    image = raw['images']['pixstride']
    canonical = json.loads((ROOT / 'benchmarks/versions-v3.json').read_text())
    expected = dict(harness_revision=REVISION, harness_dirty=False, workflow_run_id=SOURCE_RUN,
                    workflow_run_attempt=1, mode='measure', status='complete', repetition=1, shard_index=0)
    if (any(raw[key] != value for key, value in expected.items()) or raw['versions'] != pins
            or raw['host']['architecture'] != 'amd64' or image['image_id'] != IMAGE
            or image['candidate']['revision'] != REVISION or pins['pixstride']['images']['amd64'] != IMAGE
            or raw['fixtures'] != manifest or raw['catalog_sha256'] != pins['catalog_sha256']
            or pins['corpus_sha256'] != canonical['corpus_sha256']
            or pins['catalog_sha256'] != canonical['catalog_sha256']
            or manifest['corpus_sha256'] != pins['corpus_sha256']
            or manifest['catalog_sha256'] != pins['catalog_sha256']):
        raise ValueError('Input provenance differs from the frozen AMD64 candidate shard')
    verify_manifest(manifest)
    if set(recipes) != set(CASES):
        raise ValueError('Unexpected diagnostic case set')
    rows = {row['id']: row for row in raw['cases']}
    selected = {}
    for name in CASES:
        recipe = recipes[name]
        row = rows[recipe['id']]
        engine = row['engines']['pixstride_native']
        if (row['status'] != 'complete' or engine['status'] != 'success' or
                engine['output']['sha256'] != recipe['output_sha256'] or
                signed_path(row) != recipe['signed_path']):
            raise ValueError(f'{name}: forced-native HTTP result or signed request differs')
        selected[name] = dict(id=row['id'], source=row['source'], source_dimensions=row['source_dimensions'],
                              format=row['format'], output=engine['output'], signed_path=recipe['signed_path'],
                              input_sha256=manifest['files'][row['source']]['sha256'],
                              settings_sha256=sha256(recipe['settings'].encode()))
    return selected


def inputs(fixtures, raw_path, pins_path):
    with gzip.open(raw_path, 'rt') as stream:
        raw = json.load(stream)
    manifest = json.loads((fixtures / 'manifest.json').read_text())
    recipes = json.loads(SETTINGS.read_text())
    selected = select_inputs(raw, manifest, json.loads(pins_path.read_text()), recipes)
    frames = {}
    for name, info in selected.items():
        source = (fixtures / info['source']).read_bytes()
        if sha256(source) != info['input_sha256']:
            raise ValueError(f'{name}: fixture checksum differs')
        # Three u64-length-prefixed blobs: serialized Request, source, empty watermark.
        settings = recipes[name]['settings'].encode()
        frames[name] = SIZE.pack(len(settings)) + settings + SIZE.pack(len(source)) + source + SIZE.pack(0)
    return selected, frames


def reply(stdin, stdout, frame, case):
    def read_exact(size):
        data = stdout.read(size)  # BufferedReader fills the request or reaches EOF.
        if len(data) != size:
            raise EOFError('Worker exited before completing its reply')
        return data

    expected = case['output']
    try:
        with deadline(10):
            stdin.write(frame)
            stdin.flush()
            length, = SIZE.unpack(read_exact(SIZE.size))
            if not HEADER.size < length <= 64 * 1024 ** 2 + HEADER.size:
                raise ValueError(f'Worker reply size outside protocol bounds: {length}')
            magic, w, h, original_w, original_h, fmt = HEADER.unpack(read_exact(HEADER.size))
            body = read_exact(length - HEADER.size)
    except DeadlineExpired as error:
        raise TimeoutError('Worker request exceeded its 10 second processing deadline') from error
    digest = sha256(body)
    if ((magic, fmt) != (b'PXN2', FORMAT_IDS[case['format']])
            or [w, h] != expected['dimensions'] or [original_w, original_h] != case['source_dimensions']
            or len(body) != expected['bytes'] or digest != expected['sha256']):
        raise ValueError(f'{case["id"]}: worker {w}×{h}, origin {original_w}×{original_h}, format {fmt}, '
                         f'{len(body)} bytes, sha256 {digest}; expected HTTP output {expected}')
    return digest


def worker_environment(image_env, mib):
    inherited = {'PATH', 'LANG', 'LC_ALL', 'LD_LIBRARY_PATH', 'DYLD_LIBRARY_PATH', 'VIPS_PLUGIN_PATH',
                 'FONTCONFIG_PATH', 'FONTCONFIG_FILE'}
    env = {k: v for k, v in (item.split('=', 1) for item in image_env) if k in inherited}
    env.update(VIPS_CONCURRENCY='1', VIPS_DISC_THRESHOLD=str(1024 ** 3), PIXSTRIDE_PROCESS_TIMEOUT='10',
               MALLOC_ARENA_MAX='1', GLIBC_TUNABLES='glibc.malloc.hugetlb=0',
               MALLOC_MMAP_THRESHOLD_=str(mib * 1024 ** 2), MALLOC_TRIM_THRESHOLD_=str(mib * 1024 ** 2))
    return env


def proc_status(pid):
    return dict(line.split(':', 1) for line in (Path('/proc') / str(pid) / 'status').read_text().splitlines())


def snapshot(group, pid):
    stats = dict(line.split() for line in (group / 'memory.stat').read_text().splitlines())
    major = int(stats['pgmajfault'])
    # /proc/<pid>/stat fields after comm start at field 3 (state).
    process = (Path('/proc') / str(pid) / 'stat').read_text().rsplit(')', 1)[1].split()
    result = read_counters(group)
    result.update(major_faults=major, minor_faults=int(stats['pgfault']) - major,
                  process_minor_faults=int(process[7]), process_major_faults=int(process[9]),
                  memory_current_bytes=int((group / 'memory.current').read_text()),
                  anon_bytes=int(stats['anon']), file_bytes=int(stats['file']),
                  kernel_bytes=int(stats['kernel']), anon_thp_bytes=int(stats['anon_thp']),
                  process_rss_anon_bytes=int(proc_status(pid)['RssAnon'].split()[0]) * 1024)
    if result['oom_kill'] or result['anon_thp_bytes']:
        raise ValueError(f'Worker has unexpected OOM/huge page counters: {result}')
    return result


def changes(before, after):
    result = {key: after[key] - before[key] for key in COUNTERS}
    if min(result.values()) < 0 or after['memory_peak_bytes'] < before['memory_peak_bytes']:
        raise ValueError('Worker cumulative counters decreased')
    return result


@contextlib.contextmanager
def worker(docker, image_env, cpus, owner, index, mib):
    name = f'pixstride-pages-{owner}-{index}'
    env = worker_environment(image_env, mib)
    cpuset = ','.join(map(str, cpus))
    child = None
    try:
        # env -i execs the binary in place, matching Worker::spawn's cleared environment.
        docker.run('create', '-i', '--name', name, '--label', 'io.pixstride.benchmark.run=' + owner,
                   '--network=none', '--read-only', '--cap-drop=ALL', '--security-opt=no-new-privileges',
                   '--no-healthcheck', '--memory=' + str(MEMORY_BYTES), '--memory-swap=' + str(MEMORY_BYTES),
                   '--pids-limit=128', '--cpus=2', '--cpuset-cpus=' + cpuset, '--entrypoint=/usr/bin/env',
                   IMAGE, '-i', *(f'{k}={v}' for k, v in env.items()), '/usr/local/bin/pixstride', 'native-worker-pool')
        child = subprocess.Popen([docker.executable, 'start', '-ai', name], stdin=subprocess.PIPE,
                                 stdout=subprocess.PIPE)
        end = time.monotonic() + 15
        while time.monotonic() < end and child.poll() is None:
            info = docker.inspect(name)
            pid = info['State']['Pid']
            if pid:
                status = proc_status(pid)
                if status['Name'].strip() == 'pixstride' and status['THP_enabled'].strip() == '0':
                    break
            time.sleep(.05)
        else:
            raise RuntimeError('Native worker failed to start with THP disabled')
        group = cgroup_location(pid, container_id=info['Id'])
        host = info['HostConfig']
        if (info['Image'] != IMAGE or host['Memory'] != MEMORY_BYTES or host['MemorySwap'] != MEMORY_BYTES
                or host['NanoCpus'] != 2_000_000_000 or host['CpusetCpus'] != cpuset
                or host['PidsLimit'] != 128 or host['NetworkMode'] != 'none'
                or (group / 'cpuset.cpus.effective').read_text().strip() != status['Cpus_allowed_list'].strip()
                or os.sched_getaffinity(pid) != set(cpus)):
            raise ValueError('Native worker resource limits or affinity differ')
        time.sleep(.1)
        yield child, group, pid
        child.stdin.close()
        if child.wait(timeout=5) != 0:
            raise RuntimeError('Native worker failed at EOF')
    finally:
        # Remove the cgroup before closing buffered stdin on a failed exchange.
        try:
            cleanup_container(docker, name, owner)
        finally:
            if child:
                if child.poll() is None:
                    child.kill()
                child.wait(timeout=5)
                with contextlib.suppress(BrokenPipeError):
                    child.stdin.close()
                child.stdout.close()


def sequence(profile):
    if profile == 'mixed':
        return [('mixed', case) for _ in range(2) for big in CASES[:-1] for case in (big, 'small')]
    return [('fresh', profile)] + [('warm', profile)] * 5 + [('after-warm', 'small')]


def run_session(docker, image_env, cpus, owner, index, selected, frames, row):
    with worker(docker, image_env, cpus, owner, index, row['threshold_mib']) as (process, group, pid):
        row.update(pid=pid, cgroup=group.name, baseline=snapshot(group, pid), requests=[])
        before = row['baseline']
        for label, case in sequence(row['profile']):
            start = time.monotonic_ns()
            digest = reply(process.stdin, process.stdout, frames[case], selected[case])
            elapsed = time.monotonic_ns() - start
            after = snapshot(group, pid)
            row['requests'].append(dict(phase=label, case=case, output_sha256=digest,
                                        exchange_ns=elapsed, delta=changes(before, after), after=after))
            before = after
        time.sleep(IDLE_SECONDS)
        row['retained_after_small'] = snapshot(group, pid)
        changes(before, row['retained_after_small'])


def summarize(sessions):
    # Equal weight for each of three new worker cgroups. Warm and mixed counters
    # are first averaged per request within that cgroup.
    rows = []
    for profile in (*CASES, 'mixed'):
        for mib in THRESHOLDS:
            group = [s for s in sessions if s['profile'] == profile and s['threshold_mib'] == mib]
            row = dict(profile=profile, threshold_mib=mib)
            for phase in (('mixed',) if profile == 'mixed' else ('fresh', 'warm', 'after-warm')):
                samples = [[r for r in s['requests'] if r['phase'] == phase] for s in group]
                row[phase] = {k: median(mean(r['delta'][k] for r in requests) for requests in samples)
                              for k in COUNTERS}
            row['retained_after_small'] = {k: median(s['retained_after_small'][k] for s in group)
                                           for k in ('memory_peak_bytes', 'memory_current_bytes',
                                                     'anon_bytes', 'process_rss_anon_bytes')}
            rows.append(row)
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('fixtures', 'raw', 'pins', 'output'):
        parser.add_argument('--' + name, type=Path, required=True)
    args = parser.parse_args()
    owner = 'worker-pages-' + uuid.uuid4().hex
    docker = Docker()
    report = dict(kind='native-worker-page-diagnostic', qualifying=False, revision=REVISION, image_id=IMAGE,
                  source_run=SOURCE_RUN, diagnostic_run=os.environ.get('GITHUB_RUN_ID'),
                  diagnostic_revision=os.environ.get('GITHUB_SHA'), owner=owner, status='running',
                  idle_after_small_seconds=IDLE_SECONDS, sessions=[])
    write_report(args.output, report)
    try:
        if platform.system() != 'Linux' or platform.machine() != 'x86_64':
            raise ValueError('Use a native AMD64 Linux host')
        selected, frames = inputs(args.fixtures, args.raw, args.pins)
        image = json.loads(docker.run('image', 'inspect', IMAGE))[0]
        require_native_image(image['Architecture'], image['Os'])
        if (image['Id'] != IMAGE or image['Config']['Labels']['org.opencontainers.image.revision'] != REVISION
                or image['Config']['Entrypoint'] != ['pixstride']):
            raise ValueError('Loaded image differs from candidate')
        available = sorted(os.sched_getaffinity(0))
        cpus = available[:2]
        image_env = image['Config']['Env']
        report.update(cases=selected, baseline_environment=worker_environment(image_env, 4),
                      settings_file_sha256=sha256(SETTINGS.read_bytes()),
                      raw_artifact='v3-raw-amd64-r1-s0-a1', raw_gzip_sha256=sha256(args.raw.read_bytes()),
                      pins_file_sha256=sha256(args.pins.read_bytes()))
        with isolate_client(cpus) as clients:
            report['host'] = host_metadata(cpus, available, clients)
            report['host']['docker'] = docker.run('version', '--format', '{{.Server.Version}}')
            # Each threshold occupies every order position once per workload.
            for repetition in range(3):
                for position, profile in enumerate((*CASES, 'mixed')):
                    offset = (position + repetition) % len(THRESHOLDS)
                    for mib in THRESHOLDS[offset:] + THRESHOLDS[:offset]:
                        row = dict(repetition=repetition + 1, profile=profile, threshold_mib=mib)
                        report['sessions'].append(row)
                        print(f'repetition {repetition + 1}, {profile}, {mib} MiB', flush=True)
                        run_session(docker, image_env, cpus, owner, len(report['sessions']), selected, frames, row)
                        write_report(args.output, report)
        if docker.run('ps', '-aq', '--filter', 'label=io.pixstride.benchmark.run=' + owner):
            raise RuntimeError('An owned diagnostic container remains')
        report['median_across_repetitions'] = summarize(report['sessions'])
        report['status'] = 'complete'
    except BaseException as error:
        report.update(status='failed', error=str(error))
        raise
    finally:
        write_report(args.output, report)


if __name__ == '__main__':
    main()
