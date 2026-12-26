import json, os, shutil, subprocess, tempfile, time, unittest
from pathlib import Path
ROOT=Path(__file__).resolve().parent.parent.parent
PY=ROOT/'controller/.venv/bin/python';W=ROOT/'controller/authorization_wizard.py';SERVER=ROOT/'server/target/debug/common-ground-server'
class Packages(unittest.TestCase):
 def test_offline_three_party_workflow_and_revocation(self):
  with tempfile.TemporaryDirectory() as d:
   d=Path(d);packages=d/'server-packages';packages.mkdir()
   def run(*args,ok=True):
    p=subprocess.run([str(x) for x in args],cwd=ROOT,capture_output=True,text=True)
    self.assertEqual(p.returncode==0,ok,p.stdout+p.stderr);return p
   def wizard(*args,ok=True):return run(PY,W,*args,ok=ok)
   wizard('server-info','S1','ws://localhost:9602/battle',d/'info')
   wizard('a-request',d/'info',d/'a-draft',d/'request')
   wizard('b-approve',d/'request',d/'b-package',d/'response')
   wizard('a-sign',d/'a-draft',d/'response',d/'a-package',d/'registration')
   a=json.loads((d/'a-package').read_text());b=json.loads((d/'b-package').read_text());reg=json.loads((d/'registration').read_text())
   self.assertIn('private_pkcs8',a);self.assertNotIn('b_private_hex',a);self.assertIn('b_private_hex',b);self.assertNotIn('private_pkcs8',b)
   self.assertNotIn('private_pkcs8',reg);self.assertEqual(a['pair_id'],b['pair_id']);self.assertEqual(reg['pair_id'],a['pair_id'])
   run(SERVER,'auth-init','S1',d/'ledger')
   wizard('server-install','S1',d/'ledger',d/'registration',packages)
   self.assertIn('revoked=False',wizard('server-list',d/'ledger').stdout)
   self.assertTrue((packages/(a['pair_id']+'.json')).exists())
   wizard('server-install','S1',d/'ledger',d/'registration',packages,ok=False)
   run(SERVER,'auth-revoke','S1',d/'ledger',a['pair_id'])
   self.assertIn('revoked=True',wizard('server-list',d/'ledger').stdout)
   self.assertTrue(json.loads((d/'ledger').read_text())['registrations'][0]['revoked'])
   run(SERVER,'auth-approve','S1',d/'ledger',d/'registration',ok=False)
   self.assertTrue(json.loads((d/'ledger').read_text())['registrations'][0]['revoked'])
   # Restart with the old registration present: startup must not clear the tombstone.
   for name,value in [('manage','a'),('battle','b')]:
    (d/name).write_text(value*64);(d/name).chmod(0o600)
   env={**os.environ,'CG_SERVER_MODE':'managed','CG_MANAGED_SERVER_ID':'S1','CG_MANAGED_AUTH_LEDGER':str(d/'ledger'),'CG_MANAGED_ADMIN_SOCKET':str(d/'admin.sock'),'CG_MANAGED_MANAGEMENT_SECRET_FILE':str(d/'manage'),'CG_MANAGED_BATTLE_SECRET_FILE':str(d/'battle'),'CG_MANAGED_BIND':'127.0.0.1:0','CG_AUTH_PACKAGE_DIR':str(packages)}
   process=subprocess.Popen([SERVER],cwd=ROOT,env=env,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
   try:
    time.sleep(.3);self.assertIsNone(process.poll(),process.stderr.read().decode() if process.poll() is not None else '')
   finally:process.terminate();process.wait(timeout=5);process.stderr.close()
   self.assertTrue(json.loads((d/'ledger').read_text())['registrations'][0]['revoked'])
   duplicate=packages/'duplicate.json';shutil.copy(packages/(a['pair_id']+'.json'),duplicate)
   for malformed in (False,True):
    if malformed:duplicate.write_text('{bad')
    proc=subprocess.run([SERVER],cwd=ROOT,env=env,capture_output=True,timeout=5)
    self.assertNotEqual(proc.returncode,0)
   duplicate.unlink()
   # Each B package is loaded at startup; duplicate and damaged packages fail closed.
   bp=d/'b-packages';bp.mkdir();shutil.copy(d/'b-package',bp/'one.json')
   for name,value in [('gateway','c'),('admin','d'),('access','e')]:
    (d/name).write_text(value*64);(d/name).chmod(0o600)
   state=d/'controller-state';state.write_text('{"schema":1,"disabled":{}}');state.chmod(0o600)
   config=d/'controller.json';config.write_text(json.dumps({'controller_gateway_secret_file':str(d/'gateway'),'controller_admin_secret_file':str(d/'admin'),'controller_state_file':str(state),'servers':{'S1':{'management_access_file':str(d/'access')}},'pairs_directory':str(bp)}));config.chmod(0o600)
   def controller_running(expected):
    env={**os.environ,'CG_CONTROLLER_CONFIG':str(config),'CG_CONTROLLER_BIND_PORT':'0'}
    proc=subprocess.Popen([PY,ROOT/'controller/main.py'],cwd=ROOT,env=env,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
    try:
     if expected:
      time.sleep(.5);self.assertIsNone(proc.poll())
     else:
      proc.wait(timeout=5);self.assertNotEqual(proc.returncode,0)
    finally:
     if proc.poll() is None:proc.terminate()
     proc.wait(timeout=5);proc.stderr.close()
   controller_running(True)
   shutil.copy(bp/'one.json',bp/'duplicate.json');controller_running(False)
   reused=json.loads((bp/'one.json').read_text());reused['pair_id']='another';(bp/'duplicate.json').write_text(json.dumps(reused));(bp/'duplicate.json').chmod(0o600);controller_running(False)
   (bp/'duplicate.json').write_text('{bad');(bp/'duplicate.json').chmod(0o600);controller_running(False)
   bad=json.loads((d/'response').read_text());bad['b_public']='00'*32;(d/'bad').write_text(json.dumps(bad))
   wizard('a-sign',d/'a-draft',d/'bad',d/'forged-a',d/'forged-reg',ok=False)
if __name__=='__main__':unittest.main()
