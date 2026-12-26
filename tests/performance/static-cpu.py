"""Local process CPU cost of static asset gzip; no payload is stored."""
import gzip,json,time
from pathlib import Path
Path('artifacts/network-performance').mkdir(parents=True, exist_ok=True)
root=Path(__file__).resolve().parents[2];path=next((root/'client/dist/assets').glob('*.js'));raw=path.read_bytes();n=200;started=time.process_time()
for _ in range(n):compressed=gzip.compress(raw,compresslevel=5,mtime=0)
result={'scope':'Python gzip.compress process CPU; one local run; excludes I/O and cache lookup','iterations':n,'input_bytes':len(raw),'gzip_bytes':len(compressed),'mean_cpu_us':(time.process_time()-started)*1e6/n}
(root/'artifacts/network-performance/static-cpu.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
