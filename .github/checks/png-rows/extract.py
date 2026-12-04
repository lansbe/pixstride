from pathlib import Path
import struct,zlib,sys
root=Path(sys.argv[1]);out=Path(sys.argv[2]);out.mkdir(exist_ok=True)
for f in sorted(root.rglob('*.png')):
 b=f.read_bytes();w,h,depth,col,_,_,interlace=struct.unpack('>IIBBBBB',b[16:29])
 if depth!=8 or col not in (2,6) or interlace or not f.name.startswith(('v3-diagram-rgb-','v3-gradient-alpha-')):continue
 i=8;parts=[]
 while i<len(b):
  n=int.from_bytes(b[i:i+4],'big')
  if b[i+4:i+8]==b'IDAT':parts.append(b[i+8:i+8+n])
  i+=n+12
 data=zlib.decompress(b''.join(parts));n={2:3,6:4}[col];assert len(data)==(w*n+1)*h;(out/(f.stem+'.rows')).write_bytes(struct.pack('<IB',w,n)+data)
assert len(list(out.glob('*.rows')))==12
