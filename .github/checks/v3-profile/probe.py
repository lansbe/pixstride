from pathlib import Path
from hashlib import sha256
from statistics import median
import json, os, shutil, signal, subprocess as sp, sys, time

repo = Path.cwd()
sys.path.insert(0, str(repo/'scripts'))
from benchmark_runtime import Docker, Server, signed_path, request
from benchmark_v2_collect import validate_response
from benchmark_v3_catalog import verify_catalog

results, fixtures, pins_file, arch = Path(sys.argv[1]),Path(sys.argv[2]),Path(sys.argv[3]),sys.argv[4]
pins = json.loads(pins_file.read_text())
assert pins['pixstride']['candidate']['revision'] == '85ac6f04084e28a9a843e03787f56d018292d90f'
images = {'pixstride_native':pins['pixstride']['images'][arch], 'imgproxy':pins['imgproxy']['image']}
docker = Docker()
catalog = {r['id']: r for r in verify_catalog()}
manifest = json.loads((fixtures/'manifest.json').read_text())['files']
chosen = json.loads(Path(__file__).with_name('cases.json').read_text())[arch]
cpus = sorted(os.sched_getaffinity(0))
server_cpus = cpus[:2]
if len(cpus)>2:os.sched_setaffinity(0,{cpus[2]})
subprocess_cpu = ','.join(map(str,server_cpus))
perf = None
for tool in [shutil.which('perf'), *map(str,sorted(Path('/usr/lib/linux-tools').glob('*/perf')))]:
    if tool and sp.run([tool,'--version'],capture_output=True).returncode==0:
        perf=tool
        break
def stats(group):
    return {k:int(v) for name in ['cpu.stat','memory.stat'] for k,v in (line.split() for line in (group/name).read_text().splitlines()) if k in ['usage_usec','user_usec','system_usec','pgfault','pgmajfault']}
(results/'metadata.json').write_text(json.dumps(dict(arch=arch,inputs_run='47335085371',pins=pins,server_cpus=server_cpus,client_cpus=sorted(os.sched_getaffinity(0)),perf=perf,uname=list(os.uname())),indent=2))
docker.run('pull',images['imgproxy'])
for idx, row in enumerate(chosen):
    case = catalog[row['case_id']]
    assert sha256((fixtures/case['source']).read_bytes()).hexdigest()==manifest[case['source']]['sha256']
    engines = list(images) if idx % 2 else list(reversed(images))
    for engine in engines:
        with Server(docker,engine,images[engine],fixtures,server_cpus,'r36prof'+arch,idx,1024**3) as srv:
            path=signed_path(case)
            status,headers,body,_=request(srv.port,path)
            identity=validate_response(case,status,headers,body)
            assert request(srv.port,path)[0]==200
            name=f'{idx}-{engine}';data=results/(name+'.data')
            pid=docker.inspect(srv.name)['State']['Pid'];process=None
            with (results/(name+'-perf.log')).open('w') as log:
                if perf:
                    process=sp.Popen([perf,'record','-q','-e','cpu-clock','-F','399','-a','-C',subprocess_cpu,'-G',str(srv.group.relative_to('/sys/fs/cgroup')),'-o',str(data)],stderr=log,stdout=log)
                    time.sleep(.15)
                before=stats(srv.group);latencies=[];start=time.monotonic()
                try:
                    while len(latencies)<24 or time.monotonic()-start<3:
                        status,_,body,lat=request(srv.port,path)
                        assert status==200 and sha256(body).hexdigest()==identity['sha256']
                        latencies.append(lat)
                    after=stats(srv.group)
                finally:
                    if process:
                        if process.poll() is None:process.send_signal(signal.SIGINT)
                        process.wait(timeout=15)
                symbols=False
                if process and process.returncode in (0,-signal.SIGINT,130) and data.exists() and data.stat().st_size:
                    with (results/(name+'-symbols.txt')).open('w') as dst:
                        pr=sp.run([perf,'report','--stdio','--no-children','--percent-limit','0.5','--sort','dso,symbol','-i',str(data),'--symfs',f'/proc/{pid}/root'],stdout=dst,stderr=log)
                        symbols=pr.returncode==0
            data.unlink(missing_ok=True)
            obs=dict(engine=engine,case=case['id'],kind=row['kind'],body=identity,requests=len(latencies),latencies_ns=latencies,
                     counters={k:after[k]-before[k] for k in before},symbols=symbols,memory_peak=int((srv.group/'memory.peak').read_text()))
            with (results/'cases.jsonl').open('a') as dst:print(json.dumps(obs),file=dst)
            print(case['id'],engine,len(latencies),obs['counters'],symbols,flush=True)
