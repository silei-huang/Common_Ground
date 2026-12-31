import asyncio,json,os,socket,subprocess,tempfile,time,unittest,urllib.request,sys
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from pathlib import Path
from unittest.mock import patch
ROOT=Path(__file__).resolve().parent.parent.parent
sys.path.insert(0,str(ROOT/'management'))
from public_start import check_public
import joint

def port():
 s=socket.socket();s.bind(('127.0.0.1',0));p=s.getsockname()[1];s.close();return p
class Deployment(unittest.TestCase):
 def test_updates_are_atomic_effective_and_preserve_identity(self):
  with tempfile.TemporaryDirectory() as temp:
   root=Path(temp)/'data';ports=[]
   while len(ports)<6:
    p=port()
    if p not in ports:ports.append(p)
   options=sum(([k,str(v)] for k,v in zip(['--server-port','--server-gateway-port','--controller-port','--controller-gateway-port','--web-port','--management-gateway-port'],ports)),[])
   def cli(action,*args):return subprocess.run([str(ROOT/'cg'),action,'--data-dir',str(root),*args],cwd=ROOT,text=True,capture_output=True,timeout=20)
   r=cli('setup',*options);self.assertEqual(r.returncode,0,r.stderr)
   protected=['server/start.json','server/server-info.json','server/controller-link.private.json','server/ledger.json','server/management.secret','controller/controller.json','controller/state.json','controller/gateway.secret']
   before={p:(root/p).read_bytes() for p in protected}
   self.assertNotEqual(cli('setup','--controller-url','https://one.example','--battle-url','wss://one.example/battle').returncode,0)
   config=root/'joint.json';old=config.read_bytes()
   for c,b in [('https://one.example/path','wss://one.example/battle'),('https://one.example','wss://one.example/no'),('https://one.example','wss://user:pass@host/battle')]:
    self.assertNotEqual(cli('configure','--controller-url',c,'--battle-url',b).returncode,0);self.assertEqual(config.read_bytes(),old)
   for c,b in [('https://one.example','wss://battle-one.example/battle'),('https://two.example','wss://battle-two.example/battle')]:
    r=cli('configure','--controller-url',c,'--battle-url',b);self.assertEqual(r.returncode,0,r.stderr);self.assertIn('重新申请授权',r.stdout)
    self.assertEqual(json.loads(config.read_text())['battle_url'],b)
    for p in protected:self.assertEqual((root/p).read_bytes(),before[p],p)
   before_failure=config.read_bytes()
   with patch.object(joint.os,'replace',side_effect=OSError('simulated failure')):
    with self.assertRaises(OSError):joint.update_deployment(root,'https://three.example','wss://three.example/battle')
   self.assertEqual(config.read_bytes(),before_failure);self.assertFalse(list(root.glob('.joint-*')))
   process=subprocess.Popen([str(ROOT/'cg'),'start','--data-dir',str(root)],cwd=ROOT,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
   try:
    until=time.monotonic()+20
    while time.monotonic()<until:
     r=cli('status')
     if r.returncode==0:
      status=json.loads(r.stdout)
      if len(status.get('components',{}))==6 and all(status['components'].values()):break
     if process.poll() is not None:self.fail(process.stderr.read().decode())
     time.sleep(.1)
    else:self.fail('start timeout')
    self.assertEqual(status['public_urls'],{'controller':'https://two.example','battle':'wss://battle-two.example/battle','web':None})
    with urllib.request.urlopen(f'http://127.0.0.1:{ports[4]}/runtime-config.json') as response:self.assertEqual(json.load(response)['controller_url'],'https://two.example')
    asyncio.run(check_public(f'http://127.0.0.1:{ports[3]}',f'ws://127.0.0.1:{ports[1]}/battle',f'http://127.0.0.1:{ports[4]}'))
    server_id=json.loads((root/'server/start.json').read_text())['server_id'];key=Ed25519PrivateKey.generate();a=key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
    body=json.dumps({'request_id':os.urandom(16).hex(),'server_id':server_id,'a_public':list(a),'message':'deployment test'}).encode()
    request=urllib.request.Request(f'http://127.0.0.1:{ports[3]}/online/begin',data=body,headers={'Content-Type':'application/json'})
    with urllib.request.urlopen(request) as response:self.assertEqual(json.load(response)['server_url'],'wss://battle-two.example/battle')
    self.assertNotEqual(cli('configure','--controller-url','https://three.example','--battle-url','wss://three.example/battle').returncode,0)
    self.assertEqual(json.loads(config.read_text())['battle_url'],'wss://battle-two.example/battle')
   finally:
    cli('stop');process.wait(timeout=15);process.stderr.close()
   local=subprocess.Popen([str(ROOT/'cg'),'start','--local','--data-dir',str(root)],cwd=ROOT,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
   try:
    until=time.monotonic()+20
    while time.monotonic()<until:
     r=cli('status')
     if r.returncode==0:
      status=json.loads(r.stdout)
      if len(status.get('components',{}))==6 and all(status['components'].values()):break
     if local.poll() is not None:self.fail(local.stderr.read().decode())
     time.sleep(.1)
    else:self.fail('local start timeout')
    self.assertEqual(status['public_urls'],{'controller':f'http://127.0.0.1:{ports[3]}','battle':f'ws://127.0.0.1:{ports[1]}/battle','web':f'http://localhost:{ports[4]}'})
    self.assertNotEqual(cli('start','--local').returncode,0)
    for p in protected:self.assertEqual((root/p).read_bytes(),before[p],p)
   finally:
    cli('stop');local.wait(timeout=15);local.stderr.close()
   restarted=subprocess.Popen([str(ROOT/'cg'),'start','--local','--data-dir',str(root)],cwd=ROOT,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
   try:
    until=time.monotonic()+20
    while time.monotonic()<until:
     r=cli('status')
     if r.returncode==0 and len(json.loads(r.stdout).get('components',{}))==6 and all(json.loads(r.stdout)['components'].values()):break
     if restarted.poll() is not None:self.fail(restarted.stderr.read().decode())
     time.sleep(.1)
    else:self.fail('local restart timeout')
   finally:
    cli('stop');restarted.wait(timeout=15);restarted.stderr.close()
   self.assertEqual(cli('configure','--controller-url','https://again.example','--battle-url','wss://again.example/battle').returncode,0)
   self.assertEqual(json.loads(config.read_text())['battle_url'],'wss://again.example/battle')
if __name__=='__main__':unittest.main()
