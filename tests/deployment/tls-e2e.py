"""Exercise real two-Battle admission over WSS with a temporary explicitly trusted CA."""
import json,os,subprocess,tempfile
from pathlib import Path
root=Path(__file__).resolve().parent.parent.parent
with tempfile.TemporaryDirectory() as tmp:
 cert=Path(tmp)/'cert.pem';key=Path(tmp)/'key.pem'
 subprocess.run(['openssl','req','-x509','-newkey','rsa:2048','-nodes','-keyout',str(key),'-out',str(cert),'-days','1','-subj','/CN=localhost','-addext','subjectAltName=DNS:localhost'],check=True,capture_output=True)
 configuration=json.loads((root/'server/config/battle.json').read_text());configuration['battle_seed']=42
 battle_config=Path(tmp)/'battle.json';battle_config.write_text(json.dumps(configuration))
 env={**os.environ,'CG_BATTLE_CONFIG':str(battle_config),'NODE_EXTRA_CA_CERTS':str(cert),'CG_M518_TLS_CERT':str(cert),'CG_M518_TLS_KEY':str(key),'CG_TEST_PYTHON':os.environ.get('CG_TEST_PYTHON',str(root/'controller/.venv/bin/python'))}
 subprocess.run(['node','--experimental-strip-types','tests/managed/end-to-end.mjs'],cwd=root,env=env,check=True)
