#!/usr/bin/env python3
"""Development-only probe: CPU, latency, memory and a flat perf profile per case and engine.

It never scores a campaign. It reuses the benchmark's container limits and signed paths.
"""
import argparse, hashlib, json, os, statistics, subprocess, sys, threading, time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'scripts'))
import benchmark_runtime as R  # noqa: E402
import benchmark_v3_catalog as C  # noqa: E402


def sh(*a, check=True):
    return subprocess.run(a, check=check, capture_output=True, text=True).stdout


def environment(kind, extra):
    v = {'GOMAXPROCS': '2', 'VIPS_CONCURRENCY': '1', 'MALLOC_ARENA_MAX': '2'}
    if kind == 'imgproxy':
        v.update(IMGPROXY_BIND='0.0.0.0:8080', IMGPROXY_LOCAL_FILESYSTEM_ROOT='/images',
                 IMGPROXY_ALLOWED_SOURCES='local://', IMGPROXY_KEY=R.KEY.hex(), IMGPROXY_SALT=R.SALT.hex(),
                 IMGPROXY_SECRET=R.SECRET, IMGPROXY_LOG_LEVEL='error', IMGPROXY_MAX_CLIENTS='1')
    else:
        v.update(PIXSTRIDE_BIND='0.0.0.0', PIXSTRIDE_PORT='8080', PIXSTRIDE_LOCAL_ROOT='/images',
                 PIXSTRIDE_KEY=R.KEY.hex(), PIXSTRIDE_SALT=R.SALT.hex(), PIXSTRIDE_SECRET=R.SECRET,
                 PIXSTRIDE_ALLOWED_SOURCES='local://*', PIXSTRIDE_NATIVE_CONCURRENCY='1')
        if kind == 'pixstride_native':
            v['PIXSTRIDE_ENGINE'] = 'native'
    v.update(extra)
    return v


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--fixtures', required=True)
    ap.add_argument('--out', required=True)
    ap.add_argument('--cases', required=True)
    ap.add_argument('--engine', action='append', required=True,
                    help='label=kind=image[,KEY=VALUE...]; kind is imgproxy, pixstride_default or pixstride_native')
    ap.add_argument('--batches', type=int, default=4)
    ap.add_argument('--perf-seconds', type=float, default=0)
    ap.add_argument('--perf-top', type=int, default=140)
    a = ap.parse_args()
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    catalog = {c['id']: c for c in C.catalog()}
    ids = [l.split('#')[0].strip() for l in Path(a.cases).read_text().splitlines()]
    ids = [i for i in ids if i]
    engines = []
    for spec in a.engine:
        label, kind, rest = spec.split('=', 2)
        image, *env = rest.split(',')
        engines.append((label, kind, image, dict(e.split('=', 1) for e in env)))
    cpus = sorted(os.sched_getaffinity(0))[:2]
    os.sched_setaffinity(0, set(os.sched_getaffinity(0)) - set(cpus))
    rows = open(out / 'rows.jsonl', 'a')
    reference = {}
    for n, case_id in enumerate(ids):
        case = catalog.get(case_id) or dict(options='', format='', source='')
        path = '/health' if case_id == 'health' else R.signed_path(case)
        for label, kind, image, extra in engines:
            name = f'perf-lab-{os.getpid()}-{n}-{label}'
            port = R._free_port()
            cmd = ['docker', 'run', '-d', '--name', name, '--read-only', '--cap-drop=ALL',
                   '--security-opt=no-new-privileges', '--no-healthcheck', '--memory=1g', '--memory-swap=2g',
                   '--pids-limit=128', '--cpus=2', '--cpuset-cpus=' + ','.join(map(str, cpus)),
                   '-p', f'127.0.0.1:{port}:8080', '-v', str(Path(a.fixtures).resolve()) + ':/images:ro']
            for k, v in environment(kind, extra).items():
                cmd += ['-e', f'{k}={v}']
            cid = sh(*cmd, image).strip()
            row = dict(id=case_id, engine=label, options=case['options'], format=case['format'],
                       source=case['source'])
            try:
                deadline = time.time() + 45
                while True:
                    try:
                        if R.request(port, '/health')[0] == 200:
                            break
                    except Exception:
                        pass
                    if time.time() > deadline:
                        raise RuntimeError('not ready')
                    time.sleep(.1)
                pid = json.loads(sh('docker', 'inspect', name))[0]['State']['Pid']
                group = R.cgroup_location(pid, container_id=cid)

                def usec():
                    return int(next(l for l in (group / 'cpu.stat').read_text().splitlines()
                                    if l.startswith('usage_usec')).split()[1])
                body = b''
                for _ in range(2):
                    status, _, body, _ = R.request(port, path)
                    if status != 200:
                        raise RuntimeError(f'HTTP {status}: {body[:160]!r}')
                cpu, lat = [], []
                for _ in range(a.batches):
                    time.sleep(.05)
                    before = usec()
                    for _ in range(4):
                        lat.append(R.request(port, path)[3] / 1e6)
                    time.sleep(.05)
                    cpu.append((usec() - before) / 4000)
                lat.sort()
                row.update(cpu_ms=statistics.median(cpu), cpu_min=min(cpu), p50_ms=statistics.median(lat),
                           p95_ms=lat[(95 * len(lat) + 99) // 100 - 1],
                           peak_mib=int((group / 'memory.peak').read_text()) / 2 ** 20,
                           bytes=len(body), sha256=hashlib.sha256(body).hexdigest())
                if label == 'imgproxy':
                    reference[case_id] = body
                elif case_id in reference and case.get('quality'):
                    try:
                        from benchmark_metrics import pixel_agreement
                        from benchmark_v2_report import quality_failures
                        px = pixel_agreement(body, reference[case_id], explicit_bmp_alpha=True)
                        row.update(pixel_failures=quality_failures(case, dict(pixels_vs_imgproxy=px)),
                                   mae=max(px[k]['mae'] for k in ('black', 'white', 'alpha')),
                                   mae_limit=case['quality']['mae'])
                    except Exception as error:
                        row['pixel_error'] = repr(error)[:200]
                if False:
                    pids = (group / 'cgroup.procs').read_text().split()
                    trace = out / f'{case_id}.{label}.strace.txt'
                    tracer = subprocess.Popen(['sudo', 'strace', '-f', '-ttt', '-T', '-s', '48', '-o', str(trace)]
                                              + [x for p in pids for x in ('-p', p)],
                                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                    time.sleep(.5)
                    for _ in range(3):
                        R.request(port, path)
                        time.sleep(.05)
                    subprocess.run(['sudo', 'pkill', '-INT', 'strace'], check=False)
                    tracer.wait(timeout=20)
                    subprocess.run(['sudo', 'chmod', 'a+r', str(trace)], check=False)
                if a.perf_seconds:
                    data = out / f'{case_id}.{label}.perf.data'
                    stop = threading.Event()

                    def load():
                        while not stop.is_set():
                            R.request(port, path)
                    worker = threading.Thread(target=load)
                    worker.start()
                    subprocess.run(['sudo', 'perf', 'record', '-q', '-a', '-C', ','.join(map(str, cpus)),
                                    '-e', 'cpu-clock', '-F', '2999', '-o', str(data), '--',
                                    'sleep', str(a.perf_seconds)], check=False, capture_output=True)
                    stop.set()
                    worker.join()
                    report = subprocess.run(['sudo', 'perf', 'report', '-i', str(data), '--stdio', '--sort',
                                             'comm,dso,symbol', '--percent-limit', '0.1'],
                                            capture_output=True, text=True).stdout
                    lines = [l.rstrip() for l in report.splitlines() if l.strip() and not l.startswith('#')]
                    (out / f'{case_id}.{label}.perf.txt').write_text('\n'.join(lines[:a.perf_top]) + '\n')
                    subprocess.run(['sudo', 'rm', '-f', str(data)], check=False)
                graph_ids = Path(__file__).with_name('callgraph')
                if label == 'cand' and graph_ids.exists() and case_id in graph_ids.read_text().split():
                    pids = (group / 'cgroup.procs').read_text().split()
                    data = out / f'{case_id}.{label}.graph.data'
                    stop = threading.Event()

                    def load2():
                        while not stop.is_set():
                            R.request(port, path)
                    worker = threading.Thread(target=load2)
                    worker.start()
                    subprocess.run(['sudo', 'perf', 'record', '-q', '-e', 'cpu-clock', '-F', '1999',
                                    '--call-graph', 'dwarf,16384', '-p', ','.join(pids), '-o', str(data),
                                    '--', 'sleep', '2.5'], check=False, capture_output=True)
                    stop.set()
                    worker.join()
                    for mode in ('caller', 'callee'):
                        report = subprocess.run(['sudo', 'perf', 'report', '-i', str(data), '--stdio',
                                                 '--no-children', '--sort', 'dso,symbol', '--percent-limit', '1.5',
                                                 '-g', f'fractal,3,{mode}'],
                                                capture_output=True, text=True).stdout
                        lines = [l.rstrip() for l in report.splitlines() if l.strip() and not l.startswith('#')]
                        (out / f'{case_id}.{label}.graph-{mode}.txt').write_text('\n'.join(lines[:1500]) + '\n')
                    for name, flags in (('self', ['--no-children']), ('incl', ['--children'])):
                        report = subprocess.run(['sudo', 'perf', 'report', '-i', str(data), '--stdio', *flags,
                                                 '--sort', 'dso,symbol', '--percent-limit', '0.4', '-g', 'none'],
                                                capture_output=True, text=True).stdout
                        lines = [l.rstrip() for l in report.splitlines() if l.strip() and not l.startswith('#')]
                        (out / f'{case_id}.{label}.flat-{name}.txt').write_text('\n'.join(lines[:400]) + '\n')
                    subprocess.run(['sudo', 'rm', '-f', str(data)], check=False)
            except Exception as error:  # keep the other engines and cases
                row['error'] = repr(error)[:300]
            finally:
                subprocess.run(['docker', 'rm', '-f', name], capture_output=True)
            print(json.dumps(row), flush=True)
            rows.write(json.dumps(row) + '\n')
            rows.flush()


if __name__ == '__main__':
    main()
