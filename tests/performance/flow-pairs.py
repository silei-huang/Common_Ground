"""Run three alternating normal-flow pairs with isolated M5.16 Gateway/Web implementations."""
import json,os,shutil,statistics,subprocess,tempfile
from pathlib import Path
Path('artifacts/network-performance').mkdir(parents=True, exist_ok=True)
root=Path(__file__).resolve().parents[2];output=root/'artifacts/network-performance';results=[]
with tempfile.TemporaryDirectory(prefix='cg-performance-flow-baseline-') as tmp:
 d=Path(tmp)
 for name in ('management','gateway'):shutil.copytree(root/name,d/name,ignore=shutil.ignore_patterns('__pycache__'))
 for name in ('cg-server','cg-controller','cg-web'):shutil.copy2(root/name,d/name)
 for name in ('controller','client','server','tests'):(d/name).symlink_to(root/name,target_is_directory=True)
 for name in ('gateway/controller_gateway.py','management/web_server.py'):(d/name).write_bytes(subprocess.check_output(['git','show','741fc8365e4364d18aecfe9a800fc7efe55a75da:'+name],cwd=root))
 for i in range(1,4):
  for label,cwd in [('before',d),('after',root)]:
   dest=output/f'flow-{label}-{i}.json';env={**os.environ,'CG_M517_FLOW_OUTPUT':str(dest)}
   result=subprocess.run(['node',str(root/'tests/performance/flow.mjs')],cwd=cwd,env=env,capture_output=True,text=True,timeout=120)
   if result.returncode:
    print(f'FAIL round {i} {label}: {result.stderr[-1200:]}',flush=True);raise SystemExit(result.returncode)
   data=json.loads(dest.read_text());totals={}
   for key,v in data['stats'].items():
    phase=key.split(' | ')[0];entry=totals.setdefault(phase,{'messages':0,'http_header_bytes':0,'http_body_bytes':0,'ws_payload_bytes':0,'ws_raw_json_bytes':0});entry['messages']+=v['count'];entry['http_header_bytes']+=v['request_header_bytes']+v['response_header_bytes'];entry['http_body_bytes']+=v['request_body_bytes']+v['response_body_bytes'];entry['ws_payload_bytes']+=v['ws_payload_bytes'];entry['ws_raw_json_bytes']+=v['ws_raw_json_bytes']
   results.append({'round':i,'mode':label,'phases':totals});print('PASS',i,label,flush=True)
(output/'flow-pairs.json').write_text(json.dumps({'scope':'three alternating isolated normal-flow pairs, same current client/server build and temporary config; old/new Gateway and Web; per-phase application payload; excludes TCP/TLS/WS framing', 'runs':results},indent=2)+'\n')
