"""Instrument isolated copies: record message types and byte counts, never payloads."""
import json,os,re,shutil,subprocess,tempfile
from pathlib import Path
Path('artifacts/network-performance').mkdir(parents=True, exist_ok=True)
root=Path(__file__).resolve().parents[2]
with tempfile.TemporaryDirectory(prefix='cg-performance-internal-') as tmp:
 d=Path(tmp);log=d/'counts.jsonl';flow=d/'flow.json'
 for name in ('management','gateway'):shutil.copytree(root/name,d/name,ignore=shutil.ignore_patterns('__pycache__'))
 (d/'controller').mkdir()
 for source in (root/'controller').glob('*.py'):shutil.copy2(source,d/'controller'/source.name)
 (d/'controller/.venv').symlink_to(root/'controller/.venv',target_is_directory=True)
 for name in ('cg-server','cg-controller','cg-web'):shutil.copy2(root/name,d/name)
 for name in ('client','server','tests'):(d/name).symlink_to(root/name,target_is_directory=True)
 controller=d/'controller/main.py';s=controller.read_text();old="                    await ws.send_json(payload);return await ws.receive_json()";new="""                    encoded=json.dumps(payload);await ws.send_str(encoded);raw=await ws.receive_str();result=json.loads(raw)
                    with open(os.environ['CG_M517_INTERNAL_LOG'],'a') as audit:audit.write(json.dumps({'link':'controller-server','type':payload.get('type','unknown'),'request_bytes':len(encoded.encode()),'response_bytes':len(raw.encode())})+'\\n')
                    return result""";assert old in s;s=s.replace(old,new);controller.write_text(s)
 gateway=d/'gateway/controller_gateway.py';s=gateway.read_text();s='import json\n'+s if not s.startswith('"""') else s.replace('import hmac','import json\nimport hmac',1);old='            data=await response.read()';new="""            data=await response.read()
            with open(os.environ['CG_M517_INTERNAL_LOG'],'a') as audit:audit.write(json.dumps({'link':'gateway-controller','type':request.method+' '+re.sub(r'/[0-9a-f]{32}(?=/|$)','/{room}',path),'request_bytes':len(body),'response_bytes':len(data)})+'\\n')""";assert old in s;s=s.replace(old,new);gateway.write_text(s)
 env={**os.environ,'CG_M517_INTERNAL_LOG':str(log),'CG_M517_FLOW_OUTPUT':str(flow)};result=subprocess.run(['node',str(root/'tests/performance/flow.mjs')],cwd=d,env=env,capture_output=True,text=True,timeout=120)
 if result.returncode:print(result.stderr[-1500:]);raise SystemExit(result.returncode)
 aggregate={}
 for line in log.read_text().splitlines():
  item=json.loads(line);key=item['link']+' | '+item['type'];row=aggregate.setdefault(key,{'count':0,'request_bytes':0,'response_bytes':0});row['count']+=1;row['request_bytes']+=item['request_bytes'];row['response_bytes']+=item['response_bytes']
 (root/'artifacts/network-performance/internal-flow.json').write_text(json.dumps({'scope':'isolated instrumented copies, application bodies only; Controller↔Server WS message payload excludes upgrade/auth frames, WS framing, TCP/TLS; Gateway↔Controller HTTP bodies exclude headers','messages':aggregate},indent=2)+'\n');print('PASS instrumented normal flow:',len(aggregate),'message types')
