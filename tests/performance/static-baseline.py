"""Measure the unchanged build with the M5.16 Web server in an isolated root."""
import os,shutil,subprocess,tempfile
from pathlib import Path
Path('artifacts/network-performance').mkdir(parents=True, exist_ok=True)
root=Path(__file__).resolve().parents[2];out=Path(os.environ.get('CG_STATIC_BASELINE_OUTPUT',root/'artifacts/network-performance/static-before.json'))
with tempfile.TemporaryDirectory(prefix='cg-performance-web-baseline-') as tmp:
 d=Path(tmp);(d/'management').mkdir();(d/'client').symlink_to(root/'client',target_is_directory=True);shutil.copy2(root/'cg-web',d/'cg-web')
 (d/'management/web_server.py').write_bytes(subprocess.check_output(['git','show','741fc8365e4364d18aecfe9a800fc7efe55a75da:management/web_server.py'],cwd=root))
 result=subprocess.run(['node',str(root/'tests/performance/static.mjs')],cwd=d,env={**os.environ,'CG_STATIC_OUTPUT':str(out)})
 raise SystemExit(result.returncode)
