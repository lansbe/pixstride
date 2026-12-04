from pathlib import Path
import hashlib, json, os, struct, subprocess
from statistics import median

root = Path('/corpus')
manifest = json.loads((root / 'manifest.json').read_text())['files']
library = {'distribution': '/usr/lib/x86_64-linux-gnu', 'clang': '/tmp/dav/clang', 'coefficients': '/tmp/dav/coefficients'}
sources = sorted(root.glob('v3-photo-avif-*.avif'))
assert len(sources) == 6
with open('/results/measurements.jsonl', 'w', buffering=1) as results:
    for index, source in enumerate(sources):
        data = source.read_bytes()
        assert hashlib.sha256(data).hexdigest() == manifest[source.name]['sha256']
        position = 0
        frames = []
        while position < len(data):
            size, tag = struct.unpack_from('>I4s', data, position)
            assert size >= 8 and position + size <= len(data)
            if tag == b'mdat':
                frames.append(data[position+8:position+size])
            position += size
        assert len(frames) == 1
        packet = Path(source.stem + '.obu')
        packet.write_bytes(frames[0])
        hashes, measurements = set(), {name: [] for name in library}
        for trial in range(6):
            for slot in range(3):
                kind = list(library)[(trial + slot + index) % 3]
                run = subprocess.run(['./measure', str(packet), '4'], check=True, capture_output=True,
                                     env={**os.environ, 'LD_LIBRARY_PATH': library[kind]})
                hashes.add(hashlib.sha256(run.stdout).hexdigest())
                measurements[kind].append(float(run.stderr))
        assert len(hashes) == 1
        record = dict(input=source.name, sha256=manifest[source.name]['sha256'], pixels_sha256=hashes.pop(),
                      cpu_seconds=measurements, medians={k:median(v) for k,v in measurements.items()})
        print(json.dumps(record), file=results)
        print(source.name, record['medians'], flush=True)
