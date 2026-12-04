import json,os,subprocess as sp,sys,hashlib
from pathlib import Path as P
p=P(__file__).resolve().parent
w=p.parents[2];sys.path.insert(0,str(w/'scripts'))
from benchmark_v3_catalog import verify_catalog
from benchmark_runtime import Docker,Server,request,signed_path
from benchmark_v2_collect import validate_response
import contextlib,statistics
result,fixtures,pins=map(P,sys.argv[1:]);d=Docker()
cpu=sorted(os.sched_getaffinity(0));assert len(cpu)>=3
os.sched_setaffinity(0,set(cpu[2:]));cat={r['id']:r for r in verify_catalog()};files=json.load((fixtures/'manifest.json').open())['files'];ids=json.load((p/'selection.json').open());hashes={}
ref=json.load(pins.open());prev=json.loads((pins.parent.parent/'previous-pins/candidate-pins.json').read_text())
assert ref['pixstride']['candidate']['revision']=='8c46b04a0113cd4e3f9bd89b18d602addcc03042' and prev['pixstride']['candidate']['revision']=='e12f3ce16c12a1c579fac6bfdcc96d76f1dc7a98'
pin_images=[j['pixstride']['images']['amd64'] for j in (prev,ref)];images=[sp.check_output(['docker','image','inspect','-f','{{.Id}}',im],text=True).strip() for im in pin_images];assert images[0]!=images[1]
(result/'identities.json').write_text(json.dumps(dict(images=images,previous=prev,current=ref,selection=ids,server_cores=cpu[:2])))
def clock(e):return int(dict(line.split() for line in (e.group/'cpu.stat').read_text().splitlines())['usage_usec'])
with (result/'signed.jsonl').open('w',buffering=1) as stream:
 for ix,(i,mode) in enumerate((i,mode) for i in ids for mode in ('pixstride_default','pixstride_native')):
  r=cat[i];name=r['source'];expected=files[name];expected=expected['sha256'] if isinstance(expected,dict) else expected
  assert hashlib.sha256((fixtures/name).read_bytes()).hexdigest()==expected
  path=signed_path(r);body_ids=[];samples=[[],[]];lat=[[],[]]
  with contextlib.ExitStack() as ex:
   services=[ex.enter_context(Server(d,mode,im,fixtures,cpu[:2],'r39signed'+str(ix),j,1024**3)) for j,im in enumerate(images)]
   for e in services:
    rc,h,b,_=request(e.port,path);out=validate_response(r,rc,h,b);body_ids.append(out['sha256']);assert request(e.port,path)[0]==200
   assert body_ids[0]==body_ids[1]
   for rep in range(8):
    for j in [(rep+ix)%2,1-(rep+ix)%2]:
     base=clock(services[j])
     for _ in range(4):
      rc,h,b,ns=request(services[j].port,path);assert rc==200 and hashlib.sha256(b).hexdigest()==body_ids[j];lat[j].append(ns)
     samples[j].append((clock(services[j])-base)/4)
   peak=[int((e.group/'memory.peak').read_text()) for e in services]
   print(json.dumps(dict(id=i,mode=mode,hashes=body_ids,cpu_us=samples,latency_ns=lat,peak=peak)),file=stream)
