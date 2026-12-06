#!/usr/bin/env python3
"""Development-only probe: which processes use the service CPUs when a steady request loop slows down.

It never scores a campaign. It reuses the benchmark's container limits and signed paths.
"""
import argparse, collections, json, os, statistics, subprocess, sys, threading, time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'scripts'))
import benchmark_runtime as R  # noqa: E402
import benchmark_v3_catalog as C  # noqa: E402


def sh(*a, check=True):
    return subprocess.run(a, check=check, capture_output=True, text=True).stdout


def per_cpu():
    out = {}
    for line in open('/proc/stat'):
        if line.startswith('cpu') and line[3].isdigit():
            f = line.split()
            v = list(map(int, f[1:9]))
            out[int(f[0][3:])] = (sum(v) - v[3] - v[4], v[7], v[5] + v[6])
    return out


def processes():
    out = {}
    for name in os.listdir('/proc'):
        if not name.isdigit():
            continue
        try:
            data = open(f'/proc/{name}/stat').read()
        except OSError:
            continue
        r = data.rfind(')')
        f = data[r + 2:].split()
        out[int(name)] = (data[data.find('(') + 1:r], int(f[11]) + int(f[12]), int(f[36]))
    return out


class Sampler(threading.Thread):
    def __init__(self):
        super().__init__(daemon=True)
        self.samples = collections.deque(maxlen=900)
        self.stop = False

    def run(self):
        while not self.stop:
            self.samples.append((time.monotonic(), per_cpu(), processes()))
            time.sleep(0.08)

    def window(self, start, end):
        samples = list(self.samples)
        before = [s for s in samples if s[0] <= start]
        after = [s for s in samples if s[0] >= end]
        if not before or not after:
            return None
        return before[-1], after[0]


def group_of(pid):
    try:
        return open(f'/proc/{pid}/cgroup').read().strip().split('::')[-1][-70:]
    except OSError:
        return '?'


def environment(kind):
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
    return v


def start(label, kind, image, fixtures, cpus):
    name = f'noise-lab-{os.getpid()}-{label}'
    port = R._free_port()
    cmd = ['docker', 'run', '-d', '--name', name, '--read-only', '--cap-drop=ALL',
           '--security-opt=no-new-privileges', '--no-healthcheck', '--memory=1g', '--memory-swap=2g',
           '--pids-limit=128', '--cpus=2', '--cpuset-cpus=' + ','.join(map(str, cpus)),
           '-p', f'127.0.0.1:{port}:8080', '-v', str(Path(fixtures).resolve()) + ':/images:ro']
    for k, v in environment(kind).items():
        cmd += ['-e', f'{k}={v}']
    sh(*cmd, image)
    deadline = time.time() + 45
    while True:
        try:
            if R.request(port, '/health')[0] == 200:
                break
        except Exception:
            pass
        if time.time() > deadline:
            raise RuntimeError('not ready: ' + label)
        time.sleep(0.1)
    pid = int(sh('docker', 'inspect', '-f', '{{.State.Pid}}', name).strip())
    group = Path('/sys/fs/cgroup') / open(f'/proc/{pid}/cgroup').read().strip().split('::')[-1].lstrip('/')
    return dict(name=name, port=port, group=group, label=label)


def usage(server):
    for line in (server['group'] / 'cpu.stat').read_text().splitlines():
        if line.startswith('usage_usec'):
            return int(line.split()[1])
    return 0


def loop(phase, seconds, probe, others, path, sampler, out, cpus):
    recent = collections.deque(maxlen=200)
    lat, events, open_event = [], [], None
    end = time.monotonic() + seconds
    hz = os.sysconf('SC_CLK_TCK')
    while time.monotonic() < end:
        before = usage(probe)
        started = time.monotonic()
        status, _, _, elapsed = R.request(probe['port'], path)
        finished = time.monotonic()
        cpu = usage(probe) - before
        if status != 200:
            raise RuntimeError('probe request failed')
        ms = elapsed / 1e6
        lat.append(ms)
        slow = len(recent) >= 30 and ms > 1.35 * statistics.median(recent)
        if not slow:
            recent.append(ms)
        if slow:
            if open_event is None:
                open_event = dict(phase=phase, start=started, requests=[], others={o['label']: usage(o) for o in others})
            open_event['end'] = finished
            open_event['requests'].append((round(ms, 1), round(cpu / 1e3, 1)))
        elif open_event is not None:
            time.sleep(0.2)
            w = sampler.window(open_event['start'], open_event['end'])
            ev = open_event
            open_event = None
            ev['median_ms'] = round(statistics.median(recent), 1)
            base = ev.pop('others')
            ev['others_cpu_ms'] = {o['label']: round((usage(o) - base[o['label']]) / 1e3, 1) for o in others}
            ev['uptime_s'] = float(open('/proc/uptime').read().split()[0])
            ev['clock'] = time.strftime('%H:%M:%S', time.gmtime())
            if w:
                (t0, c0, p0), (t1, c1, p1) = w
                ev['window_s'] = round(t1 - t0, 2)
                ev['cpu_busy_ms'] = {c: round((c1[c][0] - c0[c][0]) * 1000 / hz) for c in c1}
                ev['cpu_steal_ms'] = {c: round((c1[c][1] - c0[c][1]) * 1000 / hz) for c in c1}
                ev['cpu_irq_ms'] = {c: round((c1[c][2] - c0[c][2]) * 1000 / hz) for c in c1}
                top = sorted(((p1[p][1] - p0.get(p, (0, 0, 0))[1], p) for p in p1), reverse=True)[:10]
                ev['top'] = [dict(pid=p, comm=p1[p][0], ms=round(d * 1000 / hz), last_cpu=p1[p][2], group=group_of(p))
                             for d, p in top if d > 0]
            ev['duration_s'] = round(ev.pop('end') - ev.pop('start'), 2)
            ev['service_cpus'] = cpus
            events.append(ev)
            out.write(json.dumps(ev) + '\n')
            out.flush()
    s = sorted(lat)
    return dict(phase=phase, requests=len(lat), median=round(statistics.median(lat), 1),
                p95=round(s[int(len(s) * .95)], 1), p99=round(s[int(len(s) * .99)], 1), max=round(s[-1], 1),
                slow_requests=sum(len(e['requests']) for e in events), events=len(events))


def confine(client):
    units = set()
    for args in (('list-units', '--type=service', '--all'), ('list-timers', '--all')):
        for l in sh('systemctl', *args, '--plain', '--no-legend').splitlines():
            units |= {w for w in l.split() if w.endswith('.service')}
    done = []
    for unit in ['user.slice'] + sorted(units):
        r = subprocess.run(['sudo', 'systemctl', 'set-property', '--runtime', unit, 'AllowedCPUs=' + client],
                           capture_output=True, text=True)
        done.append((unit, r.returncode, r.stderr.strip()[:80]))
    mask = format(sum(1 << int(c) for c in client.split(',')), 'x')
    r = subprocess.run(['sudo', 'sh', '-c', f'echo {mask} > /sys/devices/virtual/workqueue/cpumask'],
                       capture_output=True, text=True)
    done.append(('workqueue', r.returncode, r.stderr.strip()[:80]))
    moved = 0
    for irq in os.listdir('/proc/irq'):
        if irq.isdigit():
            r = subprocess.run(['sudo', 'sh', '-c', f'echo {client} > /proc/irq/{irq}/smp_affinity_list'],
                               capture_output=True, text=True)
            moved += r.returncode == 0
    done.append(('irqs moved', moved, ''))
    return done


class Churn(threading.Thread):
    """Start and remove an idle container on the service processors, as a campaign does between cases."""

    def __init__(self, image, fixtures, cpus):
        super().__init__(daemon=True)
        self.args, self.stop, self.count = (image, fixtures, cpus), False, 0

    def run(self):
        while not self.stop:
            try:
                server = start(f'churn-{self.count}', 'pixstride_default', *self.args)
                R.request(server['port'], '/health')
                subprocess.run(['docker', 'rm', '-f', server['name']], capture_output=True)
                self.count += 1
            except Exception:
                pass
            time.sleep(12)


def allowed(cpus):
    wide = collections.Counter()
    for name in os.listdir('/proc'):
        if not name.isdigit():
            continue
        try:
            status = open(f'/proc/{name}/status').read()
            if 'VmSize' not in status:
                continue
            line = [l for l in status.splitlines() if l.startswith('Cpus_allowed_list')][0].split()[1]
            comm = status.splitlines()[0].split()[1]
        except (OSError, IndexError):
            continue
        ok = set()
        for part in line.split(','):
            a, _, b = part.partition('-')
            ok |= set(range(int(a), int(b or a) + 1))
        if ok & set(cpus):
            wide[comm] += 1
    return dict(wide.most_common(40))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--fixtures', required=True)
    ap.add_argument('--out', required=True)
    ap.add_argument('--case', required=True)
    ap.add_argument('--probe', required=True)
    ap.add_argument('--imgproxy', required=True)
    ap.add_argument('--seconds', type=float, default=600)
    a = ap.parse_args()
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    case = {c['id']: c for c in C.catalog()}[a.case]
    path = R.signed_path(case)
    available = sorted(os.sched_getaffinity(0))
    cpus = available[:2]
    client = sorted(set(available) - set(cpus))
    os.sched_setaffinity(0, set(client))
    sampler = Sampler()
    sampler.start()
    probe = start('probe', 'pixstride_native', a.probe, a.fixtures, cpus)
    others = [start('idle-default', 'pixstride_default', a.probe, a.fixtures, cpus),
              start('idle-imgproxy', 'imgproxy', a.imgproxy, a.fixtures, cpus)]
    for server in [probe] + others:
        for _ in range(3):
            R.request(server['port'], path)
    summary = dict(case=a.case, service_cpus=cpus, client_cpus=client,
                   siblings={c: open(f'/sys/devices/system/cpu/cpu{c}/topology/thread_siblings_list').read().strip()
                             for c in available},
                   allowed_before=allowed(cpus), phases=[])
    events = open(out / 'events.jsonl', 'a')
    try:
        summary['phases'].append(loop('open', a.seconds, probe, others, path, sampler, events, cpus))
        churn = Churn(a.probe, a.fixtures, cpus)
        churn.start()
        summary['phases'].append(loop('churn', a.seconds, probe, others, path, sampler, events, cpus))
        summary['confine'] = confine(','.join(map(str, client)))
        time.sleep(2)
        summary['allowed_after'] = allowed(cpus)
        summary['phases'].append(loop('confined-churn', a.seconds, probe, others, path, sampler, events, cpus))
        churn.stop = True
        summary['churned'] = churn.count
    finally:
        sampler.stop = True
        (out / 'summary.json').write_text(json.dumps(summary, indent=1))
        for server in [probe] + others:
            subprocess.run(['docker', 'rm', '-f', server['name']], capture_output=True)
    print(json.dumps(summary['phases']))


if __name__ == '__main__':
    main()
