#!/usr/bin/env python3
"""Development-only: replay refused V4 workloads on the candidate and show how the worker ended."""
import json, os, subprocess, sys, time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'scripts'))
import benchmark_runtime as R  # noqa: E402
import benchmark_v4_catalog as C  # noqa: E402

fixtures, ids, probes, image, out = sys.argv[1:6]
out = Path(out)
out.mkdir(parents=True, exist_ok=True)
catalog = {case['id']: case for case in C.catalog()}
cases = [catalog[line.strip()] for line in open(ids) if line.strip() and not line.startswith('#')]
for number, line in enumerate(open(probes)):
    if line.strip() and not line.startswith('#'):
        options, source, fmt = line.strip().split('|')
        cases.append(dict(id=f'probe-{number}', options=options, source=source, format=fmt, dimensions=None))
docker = R.Docker()
owner = f'diag{os.getpid()}'
rows = []
for index, engine in enumerate(('pixstride_native', 'pixstride_default')):
    with R.Server(docker, engine, image, fixtures, [0, 1], owner, index) as server:
        for case in cases:
            row = dict(id=case['id'], engine=engine, options=case['options'], source=case['source'], format=case['format'])
            try:
                status, headers, body, elapsed = R.request(server.port, R.signed_path(case))
                row.update(status=status, bytes=len(body), ms=round(elapsed / 1e6, 1))
                if status == 200 and case['dimensions']:
                    try:
                        R.validate_response(case, status, headers, body)
                    except Exception as error:
                        row['invalid'] = str(error)[:200]
                elif status != 200:
                    row['reason'] = body[:160].decode(errors='replace')
                row['peak_mib'] = round(int((server.group / 'memory.peak').read_text()) / 2 ** 20, 1)
                row['events'] = (server.group / 'memory.events').read_text().split()
            except Exception as error:
                row['error'] = repr(error)[:300]
            rows.append(row)
            print(json.dumps(row), flush=True)
            if row.get('status') != 200 and ('large' in case['id'] or case['id'].startswith('probe')) and engine == 'pixstride_native':
                pids = (server.group / 'cgroup.procs').read_text().split()
                trace = out / f"{case['id']}.strace.txt"
                tracer = subprocess.Popen(['sudo', 'strace', '-f', '-ttt', '-s', '64', '-o', str(trace)]
                                          + [x for p in pids for x in ('-p', p)],
                                          stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                time.sleep(.7)
                try:
                    print('traced', R.request(server.port, R.signed_path(case))[0], flush=True)
                except Exception as error:
                    print('traced', repr(error)[:200], flush=True)
                time.sleep(.3)
                subprocess.run(['sudo', 'pkill', '-INT', 'strace'], check=False)
                tracer.wait(timeout=30)
                subprocess.run(['sudo', 'chmod', 'a+r', str(trace)], check=False)
                lines = trace.read_text(errors='replace').splitlines()
                marks = [i for i, l in enumerate(lines) if 'ENOMEM' in l or '+++ killed' in l or '--- SIG' in l or 'exit_group' in l]
                print(f'--- {case["id"]}: {len(lines)} traced lines, {len(marks)} marked')
                for i in marks[:12]:
                    print('\n'.join(lines[max(0, i - 6):i + 2]))
                    print('...')
                print(docker.run('logs', '--tail', '15', server.name), flush=True)
(out / 'rows.jsonl').write_text('\n'.join(json.dumps(row) for row in rows) + '\n')
bad = [row for row in rows if row.get('status') != 200 or row.get('invalid') or row.get('error')]
print(f'{len(rows)} requests, {len(bad)} not served or invalid')
subprocess.run('sudo dmesg | tail -n 30', shell=True, check=False)
