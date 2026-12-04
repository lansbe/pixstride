"""Extract the independently compressed strips from the six signed TIFF inputs."""
import hashlib
import json
from pathlib import Path
import struct
import sys
import zlib
from PIL import Image

root, output = map(Path, sys.argv[1:])
manifest = json.loads((root / "manifest.json").read_text())
assert manifest["corpus_sha256"] == "75d93d0020be99f08139001976a6c24d033abdf77b816f303ed8b2eca2569bd9"
output.mkdir()
files = sorted(root.glob("v3-photo-tiff-*.tiff"))
assert len(files) == 6
for path in files:
    encoded = path.read_bytes()
    assert hashlib.sha256(encoded).hexdigest() == manifest["files"][path.name]["sha256"]
    with Image.open(path) as image, (output / (path.stem + ".bin")).open("wb") as out:
        offsets, sizes = image.tag_v2[273], image.tag_v2[279]
        assert len(offsets) == len(sizes)
        for offset, size in zip(offsets, sizes):
            strip = encoded[offset:offset + size]
            raw = zlib.decompress(strip)
            out.write(struct.pack("<II", size, len(raw)))
            out.write(strip)
    print(path.name, len(offsets))
