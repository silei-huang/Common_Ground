"""Collect sizes and CPU aggregates, discard raw snapshots and ACK tokens."""
import json,os,subprocess,tempfile
from pathlib import Path
Path('artifacts/network-performance').mkdir(parents=True, exist_ok=True)
root=Path(__file__).resolve().parents[2];output=root/'artifacts/network-performance';output.mkdir(exist_ok=True)
with tempfile.TemporaryDirectory(prefix='cg-performance-capture-') as tmp:
 env={**os.environ,'CG_AUDIT_OUTPUT':tmp}
 subprocess.run(['node','docs/network-packet-audit-samples/capture.mjs'],cwd=root,env=env,capture_output=True,text=True,timeout=100,check=True)
 manifest=json.loads((Path(tmp)/'manifest.json').read_text());(output/'scenario-sizes.json').write_text(json.dumps(manifest,ensure_ascii=False,indent=2)+'\n')
 result=subprocess.run(['cargo','run','--release','--quiet','--manifest-path','server/Cargo.toml','--example','card_wire_bench','--',str(Path(tmp)/'idle-player1.json')],cwd=root,capture_output=True,text=True,timeout=120,check=True)
 (output/'rust-encode.txt').write_text(result.stdout.replace(tmp,'<isolated-temp>'));print('Saved aggregate sizes and CPU timing; raw snapshots discarded.')
