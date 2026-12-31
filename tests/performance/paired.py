"""Three paired baseline/current local measurements; aggregates only."""
import json,os,statistics,subprocess,tempfile
from pathlib import Path
Path('artifacts/network-performance').mkdir(parents=True, exist_ok=True)
root=Path(__file__).resolve().parents[2];python=str(root/'controller/.venv/bin/python');pairs=[]
def execute(command,env):
 result=subprocess.run(command,cwd=root,env=env,capture_output=True,text=True,timeout=40,check=True);return json.loads(result.stdout)
with tempfile.TemporaryDirectory(prefix='cg-performance-pair-') as tmp:
 for i in range(3):
  env=os.environ.copy();before=execute([python,'tests/performance/gateway.py'],{**env,'CG_M517_BASELINE':'1'});after=execute([python,'tests/performance/gateway.py'],env)
  sb=execute([python,'tests/performance/static-baseline.py'],{**env,'CG_STATIC_BASELINE_OUTPUT':str(Path(tmp)/'before.json')});sa=execute(['node','tests/performance/static.mjs'],{**env,'CG_EXPECT_GZIP':'1','CG_STATIC_OUTPUT':str(Path(tmp)/'after.json')})
  pairs.append({'round':i+1,'gateway_before':before,'gateway_after':after,'static_before_bytes':sum(x['gzip_request_body_bytes'] for x in sb['results']),'static_after_bytes':sum(x['gzip_request_body_bytes'] for x in sa['results'])})
 result={'scope':'same local build and five static resources; gateway 100 sequential synthetic requests; paired alternating; no TCP/TLS headers','pairs':pairs,'gateway_wall_ms_median_before':statistics.median(x['gateway_before']['wall_ms'] for x in pairs),'gateway_wall_ms_median_after':statistics.median(x['gateway_after']['wall_ms'] for x in pairs),'static_bytes_median_before':statistics.median(x['static_before_bytes'] for x in pairs),'static_bytes_median_after':statistics.median(x['static_after_bytes'] for x in pairs)}
 (root/'artifacts/network-performance/paired.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
