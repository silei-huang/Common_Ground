"""Cross-language canonical encoding test; all values are non-secret fixtures."""
import json, subprocess, sys
from pathlib import Path
root=Path(__file__).resolve().parent.parent.parent
sys.path.insert(0,str(root/'controller'))
from main import application_bytes
v=json.loads(subprocess.check_output(['cargo','run','--quiet','--manifest-path','server/Cargo.toml','--example','auth_vector'],cwd=root,text=True,stderr=subprocess.DEVNULL))
for slot in (3,4):
 app={'server_id':'S1','room_id':'room','request_id':'request','player_slot':slot,'pair_id':'pair-1','config_hash':[7]*32,'nonce':[8]*32,'issued_at':100,'expires_at':160}
 assert application_bytes(app).hex()==v['duo_slots'][slot-3]
print('PASS Controller/Python and Rust duo slot signing bytes')
