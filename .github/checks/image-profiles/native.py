from pathlib import Path as P
import hashlib,json,os,shutil,signal,statistics,subprocess as sp,sys,time
p=P(__file__).resolve().parent;w=p.parents[2];sys.path.insert(0,str(w/'scripts'))
from benchmark_v3_catalog import verify_catalog
from benchmark_runtime import Docker,Server,request,signed_path
from benchmark_v2_collect import validate_response
out,fixtures,pins=map(P,sys.argv[1:]);ident=json.load(pins.open());assert ident['pixstride']['candidate']['revision']=='a54f56615cf79f6637225b608fdde6619bcc5e00'
manifest=json.load((fixtures/'manifest.json').open());rows={r['id']:r for r in verify_catalog()};cpus=sorted(os.sched_getaffinity(0));assert len(cpus)>=3;os.sched_setaffinity(0,set(cpus[2:]));docker=Docker()
px=ident['pixstride']['images']['amd64'];ref=docker.image(ident['imgproxy']['image'])['image_id'];assert docker.inspect(px)['Id']==px
perf=sp.check_output(['sh','-c','for p in /usr/lib/linux-tools/*/perf /usr/lib/linux-tools-*/perf; do if test -x "$p"; then echo "$p"; exit 0; fi; done; command -v perf'],text=True).strip()
(out/'host.txt').write_text(sp.check_output(['lscpu'],text=True)+sp.check_output([perf,'version'],text=True));(out/'identities.json').write_text(json.dumps({'pins':ident,'reference_image':ref,'server_cores':cpus[:2]}))
ids=json.load((p/'selection.json').open())
with (out/'http.jsonl').open('w',buffering=1) as log:
 for g,(kind,select) in enumerate(ids.items()):
  for name,image in [('pixstride_native',px),('imgproxy',ref)]:
   with Server(docker,name,image,fixtures,cpus[:2],'r41perf',g,1024**3) as srv:
    root=docker.inspect(srv.name)['State']['Pid'];group=str(srv.group.relative_to('/sys/fs/cgroup'));dat=out/(kind+'-'+name+'.data');prefix=kind+'-'+name
    def sample():return {k:int(v) for k,v in (x.split() for x in (srv.group/'cpu.stat').read_text().splitlines())}
    for i in select:
     r=rows[i];key=manifest['files'][r['source']];assert hashlib.sha256((fixtures/r['source']).read_bytes()).hexdigest()==(key['sha256'] if isinstance(key,dict) else key);status,h,b,_=request(srv.port,signed_path(r));validate_response(r,status,h,b)
    with (out/(prefix+'-perf-log.txt')).open('w') as slog:
     proc=sp.Popen([perf,'record','-q','-e','cpu-clock','-F','777','-a','-C',','.join(map(str,cpus[:2])),'-G',group,'-o',str(dat)],stderr=slog)
     try:
      time.sleep(.2)
      for i in select:
       url=signed_path(rows[i]);base=sample();dur=[];end=time.monotonic()+2.0
       while time.monotonic()<end or len(dur)<10:
        rc,h,b,ns=request(srv.port,url);assert rc==200;dur.append(ns)
       now=sample();log.write(json.dumps({'id':i,'kind':kind,'engine':name,'requests':len(dur),'p50_ns':statistics.median(dur),'cpu_us':{k:(now[k]-base[k])/len(dur) for k in ('user_usec','system_usec','usage_usec')}})+'\n')
     finally:
      if proc.poll() is None:proc.send_signal(signal.SIGINT)
      proc.wait(timeout=25)
    if dat.is_file() and dat.stat().st_size>0:
     for order in ['dso','dso,symbol']:
      with (out/(prefix+'-'+order.replace(',','-')+'.txt')).open('w') as dest:sp.run([perf,'report','--stdio','-i',str(dat),'--sort',order,'--percent-limit','.10','--symfs',f'/proc/{root}/root'],stdout=dest,stderr=sp.STDOUT,check=True)
     dat.unlink()
