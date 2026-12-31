"""Run browser flow in isolated project with baseline gateway; write only aggregate HTTP sizes."""
import os,shutil,subprocess,tempfile
from pathlib import Path
Path('artifacts/network-performance').mkdir(parents=True, exist_ok=True)
root=Path(__file__).resolve().parents[2];out=root/'artifacts/network-performance/browser-http-before.json'
with tempfile.TemporaryDirectory(prefix='cg-performance-baseline-') as tmp:
 d=Path(tmp)
 for name in ('management','gateway'):
  shutil.copytree(root/name,d/name,ignore=shutil.ignore_patterns('__pycache__'))
 for name in ('cg-server','cg-controller','cg-web'):
  shutil.copy2(root/name,d/name)
 for name in ('controller','client','server','tests'):
  (d/name).symlink_to(root/name,target_is_directory=True)
 source=subprocess.check_output(['git','show','741fc8365e4364d18aecfe9a800fc7efe55a75da:gateway/controller_gateway.py'],cwd=root)
 (d/'gateway/controller_gateway.py').write_bytes(source)
 env={**os.environ,'CG_M517_LEDGER':str(out),'CG_TEST_QUICK_END':'1'};env.pop('CG_TEST_WEB_PORT',None)
 result=subprocess.run(['node','--experimental-strip-types',str(root/'tests/authorization/code-server.mjs')],cwd=d,env=env)
 raise SystemExit(result.returncode)
