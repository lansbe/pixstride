from pathlib import Path
import hashlib,json,struct,sys
from PIL import Image
root, out = map(Path,sys.argv[1:])
manifest=json.loads((root/'manifest.json').read_text())
out.mkdir(exist_ok=True)
files=sorted(root.glob('v3-photo-tiff-*.tiff'))
assert len(files)==6
for src in files:
    raw=src.read_bytes()
    entry=manifest['files'][src.name]
    assert hashlib.sha256(raw).hexdigest()==entry['sha256']
    with Image.open(src) as image, (out/(src.stem+'.bin')).open('wb') as stream:
        tags=image.tag_v2
        assert tags[259] in (8,32946) and tuple(tags[258])==(8,8,8) and tags[277]==3
        starts,sizes,rows=tags[273],tags[279],tags[278]
        assert len(starts)==len(sizes)==(image.height+rows-1)//rows
        for i,(start,size) in enumerate(zip(starts,sizes)):
            payload=raw[start:start+size]
            assert len(payload)==size
            stream.write(struct.pack('<II',size,min(rows,image.height-i*rows)*image.width*3))
            stream.write(payload)
