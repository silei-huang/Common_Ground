import json, os, signal, socket, subprocess, tempfile, time, unittest
from pathlib import Path
ROOT=Path(__file__).resolve().parent.parent.parent;PY=ROOT/'controller/.venv/bin/python';SERVER=ROOT/'server/target/debug/common-ground-server'
def port():
 with socket.socket() as s:s.bind(('127.0.0.1',0));return s.getsockname()[1]
def openport(p):
 try:
  while True:
   with socket.socket() as s:
    s.settimeout(.1);s.bind(('127.0.0.1',0))
    if s.getsockname()[1]==p:continue
    s.connect(('127.0.0.1',p));return True
 except OSError:return False
class Supervisor(unittest.TestCase):
 def test_independent_domains_and_signal_cleanup(self):
  with tempfile.TemporaryDirectory() as td:
   d=Path(td);ports=[]
   while len(ports)<5:
    candidate=port()
    if candidate not in ports:ports.append(candidate)
   p1,p2,p3,p4,p5=ports
   def secret(name,c):
    p=d/name;p.write_text(c*64);p.chmod(0o600);return str(p)
   manage=secret('manage','a');battle=secret('battle','b');access=secret('access','c');gate=secret('gateway','d');admin=secret('admin','e')
   ledger=d/'ledger';subprocess.run([SERVER,'auth-init','S1',ledger],cwd=ROOT,check=True,capture_output=True)
   state=d/'state';state.write_text('{"schema":1,"disabled":{}}');state.chmod(0o600)
   config=d/'controller.json';config.write_text(json.dumps({'controller_gateway_secret_file':gate,'controller_admin_secret_file':admin,'controller_state_file':str(state),'servers':{'S1':{'management_url':f'ws://127.0.0.1:{p5}/management','management_access_file':access,'battle_url':f'ws://127.0.0.1:{p2}/battle'}},'pairs':{}}));config.chmod(0o600)
   sc=d/'server-start.json';sc.write_text(json.dumps({'server_id':'S1','ledger':str(ledger),'admin_socket':str(d/'admin.sock'),'management_secret':manage,'battle_secret':battle,'gateway_access_secret':access,'server_port':p1,'gateway_port':p2,'management_gateway_port':p5}))
   cc=d/'controller-start.json';cc.write_text(json.dumps({'controller_config':str(config),'gateway_secret':gate,'controller_port':p3,'gateway_port':p4}))
   sc.chmod(0o600);cc.chmod(0o600)
   processes=[]
   try:
    s=subprocess.Popen([PY,ROOT/'management/start_server.py',sc],cwd=ROOT,stdout=subprocess.PIPE,stderr=subprocess.STDOUT);processes.append(s)
    for _ in range(100):
     if openport(p1) and openport(p2) and openport(p5):break
     if s.poll() is not None:self.fail(s.stdout.read().decode())
     time.sleep(.05)
    self.assertTrue(openport(p1) and openport(p2) and openport(p5));self.assertFalse(openport(p3) or openport(p4))
    c=subprocess.Popen([PY,ROOT/'management/start_controller.py',cc],cwd=ROOT,stdout=subprocess.PIPE,stderr=subprocess.STDOUT);processes.append(c)
    for _ in range(100):
     if openport(p3) and openport(p4):break
     if c.poll() is not None:self.fail(c.stdout.read().decode())
     time.sleep(.05)
    self.assertTrue(openport(p3) and openport(p4))
    c.send_signal(signal.SIGTERM);self.assertEqual(c.wait(timeout=7),0);self.assertTrue(openport(p1) and openport(p2))
    s.send_signal(signal.SIGTERM);self.assertEqual(s.wait(timeout=7),0)
    for _ in range(50):
     if not any(openport(p) for p in (p1,p2,p3,p4,p5)):break
     time.sleep(.05)
    self.assertFalse(any(openport(p) for p in (p1,p2,p3,p4,p5)))
   finally:
    for proc in processes:
     if proc.poll() is None:proc.kill();proc.wait()
     proc.stdout.close()
if __name__=='__main__':unittest.main()
