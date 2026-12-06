#!/usr/bin/env python3
"""Run chosen V3 workloads over and over through the shared collector, with batch times."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import time
import uuid

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'scripts'))
import benchmark_v3 as V3  # noqa: E402
from benchmark import isolate_client  # noqa: E402
from benchmark_runtime import Docker  # noqa: E402
from benchmark_v2_collect import collect  # noqa: E402
from benchmark_v3_catalog import select_shard, verify_catalog  # noqa: E402
import benchmark_v4_host  # noqa: E402


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--fixtures', required=True)
    ap.add_argument('--out', required=True)
    ap.add_argument('--cases')
    ap.add_argument('--shards', help='whole shards in this order, e.g. 7,15,0,4; repeated until the time is up')
    ap.add_argument('--probe', required=True)
    ap.add_argument('--imgproxy', required=True)
    ap.add_argument('--seconds', type=float, required=True)
    a = ap.parse_args()
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    everything = verify_catalog()
    catalog = {c['id']: c for c in everything}
    if a.shards:
        ids = [c['id'] for shard in a.shards.split(',') for c in select_shard(everything, int(shard))]
    else:
        ids = Path(a.cases).read_text().split()
    settings = V3.protocol('measure')
    docker = Docker('docker')
    images = {'pixstride': {'reference': a.probe}, 'imgproxy': {'reference': a.imgproxy}}
    benchmark_v4_host.claim()
    available = sorted(os.sched_getaffinity(0))
    cpus = available[:2]
    owner = uuid.uuid4().hex[:12]
    log = open(out / 'cases.jsonl', 'w')
    end = time.monotonic() + a.seconds
    index = 0
    with isolate_client(cpus) as client:
        sampler = subprocess.Popen([sys.executable, str(Path(__file__).with_name('sampler.py')), str(out / 'samples.jsonl')])
        (out / 'host.json').write_text(json.dumps(dict(service=cpus, client=client, started=time.time())))
        try:
            while time.monotonic() < end:
                case = catalog[ids[index % len(ids)]]
                progress = {**case, 'status': 'running'}
                marks = []

                def flush():
                    active = progress.get('active')
                    marks.append([time.time(), active and [active['engine'], active['phase'], active['batch']]])
                started = time.time()
                collect(case, docker, images, a.fixtures, cpus, owner, index, settings, 'measure', progress, flush)
                engines = {e: dict(status=v['status'], batches=v['batches'], final=v.get('final_counters'))
                           for e, v in progress['engines'].items()}
                log.write(json.dumps(dict(id=case['id'], index=index, started=started, ended=time.time(),
                                          marks=marks, engines=engines), separators=(',', ':')) + '\n')
                log.flush()
                print(index, case['id'], round(time.time() - started, 1), flush=True)
                index += 1
        finally:
            (out / 'samples.jsonl.stop').write_text('')
            sampler.wait(timeout=10)


if __name__ == '__main__':
    main()
