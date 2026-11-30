"""Inspect private memory of the pinned services during a few V3 requests."""
import argparse
from collections import Counter
import json
import os
from pathlib import Path
import re
import subprocess
import uuid

from benchmark_runtime import Docker, Server, request, signed_path
from benchmark_v2_collect import validate_response
from benchmark_v3 import load_versions
from benchmark_v3_fixtures import verify
from benchmark_v3_catalog import verify_catalog

CASES = ('v3-one-pixel', 'v3-s2-animated-gif-literal-crop-2', 'v3-exact-pixel-limit')
HEADER = re.compile(r'^[0-9a-f]+-[0-9a-f]+\s')


def private_mapping_totals(text):
    totals = {}
    label = '[anonymous]'
    for line in text.splitlines():
        if HEADER.match(line):
            fields = line.split(maxsplit=5)
            label = Path(fields[5]).name if len(fields) == 6 else '[anonymous]'
        elif line.startswith(('Anonymous:', 'Private_Dirty:', 'Private_Clean:', 'Pss:')):
            key, amount, unit = line.split()
            if unit != 'kB':
                raise ValueError('Unexpected smaps unit')
            totals.setdefault(label, Counter())[key.rstrip(':')] += int(amount)
    return dict(sorted(totals.items(), key=lambda pair: -pair[1]['Anonymous']))


def snapshot(group):
    procs = []
    for pid in (group/'cgroup.procs').read_text().split():
        proc = Path('/proc') / str(int(pid))
        try:
            comm = (proc/'comm').read_text().strip()
            data = subprocess.check_output(['sudo', '-n', 'cat', str(proc/'smaps')], text=True)
        except (FileNotFoundError, subprocess.CalledProcessError):
            if not proc.is_dir():
                continue
            raise
        procs.append(dict(comm=comm, mappings_kib=private_mapping_totals(data)))
    return dict(current_bytes=int((group/'memory.current').read_text()),
                peak_bytes=int((group/'memory.peak').read_text()),
                memory_stat=dict((k,int(v)) for k,v in
                                 (line.split() for line in (group/'memory.stat').read_text().splitlines())),
                processes=procs)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fixtures', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    args=parser.parse_args()
    pins=load_versions()
    if verify(args.fixtures)['corpus_sha256'] != pins['corpus_sha256']:
        raise ValueError('Unexpected fixture bytes')
    cases=[c for c in verify_catalog() if c['id'] in CASES]
    docker=Docker('docker')
    owner=uuid.uuid4().hex[:12]
    cpus=sorted(os.sched_getaffinity(0))[:2]
    result={}
    for index,case in enumerate(cases):
        result[case['id']]={}
        for engine,product in [('pixstride_default','pixstride'),('imgproxy','imgproxy')]:
            image=docker.image(pins[product]['image'])
            with Server(docker,engine,image['reference'],args.fixtures,cpus,owner,index) as server:
                observations={'ready':snapshot(server.group)}
                for n in range(1,6):
                    status,headers,body,_=request(server.port,signed_path(case))
                    validate_response(case,status,headers,body)
                    if n in (1,5):
                        observations[f'after_{n}']=snapshot(server.group)
                result[case['id']][engine]=observations
    args.output.write_text(json.dumps(result,sort_keys=True)+'\n')


if __name__=='__main__':
    main()
