import asyncio,hashlib,json,os,pty,select,signal,socket,subprocess,sys,tempfile,time,unittest
from pathlib import Path
from aiohttp import ClientSession
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
ROOT=Path(__file__).resolve().parent.parent.parent
sys.path.insert(0,str(ROOT/'controller'))
from main import application_bytes,controller_bytes,registration_bytes,online_bytes

def port():
 s=socket.socket();s.bind(('127.0.0.1',0));v=s.getsockname()[1];s.close();return v
class Joint(unittest.TestCase):
 def test_joint_terminal_exposes_live_server_management(self):
  with tempfile.TemporaryDirectory() as tmp:
   tmp=str(Path(tmp).resolve());root=Path(tmp)/'state';ports=[port() for _ in range(6)];env={**os.environ,'HOME':tmp,'CG_VERBOSE':'1'}
   options=['--server-port',str(ports[0]),'--server-gateway-port',str(ports[1]),'--controller-port',str(ports[2]),'--controller-gateway-port',str(ports[3]),'--web-port',str(ports[4]),'--management-gateway-port',str(ports[5])]
   subprocess.run([str(ROOT/'cg'),'setup','--data-dir',str(root),*options],cwd=ROOT,env=env,check=True,stdin=subprocess.DEVNULL,capture_output=True)
   master,slave=pty.openpty();process=subprocess.Popen([str(ROOT/'cg'),'start','--data-dir',str(root)],cwd=ROOT,env=env,stdin=slave,stdout=slave,stderr=slave);os.close(slave)
   try:
    output=b'';deadline=time.monotonic()+20
    while b'cg> ' not in output and time.monotonic()<deadline:
     ready,_,_=select.select([master],[],[],.2)
     if ready:output+=os.read(master,65536)
     if process.poll() is not None:self.fail(output.decode(errors='replace'))
    self.assertIn(b'code-list',output);self.assertIn(b'cg> ',output)
    for label in ('战斗网关'.encode(),'控制端网关'.encode(),'网页客户端'.encode()):
     self.assertIn(label,output);self.assertLess(output.index(label),output.index(b'cg> '))
    self.assertNotIn(b'Snapshot player=',output)
    output=b'';os.write(master,b'logs\n');deadline=time.monotonic()+5
    while b'cg> ' not in output and time.monotonic()<deadline:
     ready,_,_=select.select([master],[],[],.2)
     if ready:output+=os.read(master,65536)
    self.assertIn(b'Managed server listening',output)
    os.write(master,b'code-list\n');deadline=time.monotonic()+5
    while '授权码记录'.encode() not in output and time.monotonic()<deadline:
     ready,_,_=select.select([master],[],[],.2)
     if ready:output+=os.read(master,65536)
    self.assertIn('授权码记录'.encode(),output)
    info=json.loads((root/'server/server-info.json').read_text());secret=(root/'server/management.secret').read_text().strip();a=Ed25519PrivateKey.generate();b=Ed25519PrivateKey.generate()
    pub=lambda key:key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
    request='a'*32;pair='b'*32;message='terminal-test';base=registration_bytes(pair,info['server_id'],pub(a),pub(b));sa=a.sign(base);sb=b.sign(base)
    registration={'pair_id':pair,'server_id':info['server_id'],'version':1,'a_public':list(pub(a)),'b_public':list(pub(b)),'a_signature':list(sa),'b_signature':list(sb)}
    async def submit():
     async with ClientSession() as session:
      async with session.ws_connect(f'ws://127.0.0.1:{ports[0]}') as ws:
       await ws.send_json({'type':'gateway_auth','role':'management','secret':secret});await ws.send_json({'type':'online_submit','request_id':request,'registration':registration,'message':message,'proof':list(a.sign(online_bytes(request,message,bytes(32),base,sa,sb)))})
       return await ws.receive_json()
    self.assertEqual(asyncio.run(submit())['status'],'pending')
    output=b'';os.write(master,b'pending-list\n');deadline=time.monotonic()+5
    while b'terminal-test' not in output and time.monotonic()<deadline:
     ready,_,_=select.select([master],[],[],.2)
     if ready:output+=os.read(master,65536)
    self.assertIn(b'terminal-test',output);self.assertIn(request.encode(),output)
    output=b'';os.write(master,('approve '+request+'\n').encode());deadline=time.monotonic()+5
    while '申请已批准'.encode() not in output and time.monotonic()<deadline:
     ready,_,_=select.select([master],[],[],.2)
     if ready:output+=os.read(master,65536)
    self.assertIn('申请已批准'.encode(),output);self.assertEqual(asyncio.run(submit())['status'],'approved')
    deck={'cards':[{'kind':kind,'level':18} for kind in ['disarming','spell_copy','circling_birds','biting_cat','random_lightning','flying_broomstick','exploding_sand','speed_increasing_spell']],'companions':[{'kind':kind,'level':18} for kind in ['resource_painter','spell_copier','ball_striker']],'echo':None};loadouts=[deck,deck];now=int(time.time())
    app={'server_id':info['server_id'],'room_id':'reset-test-room','request_id':'reset-test-battle','player_slot':1,'pair_id':pair,'config_hash':list(hashlib.sha256(json.dumps(loadouts,separators=(',',':')).encode()).digest()),'nonce':list(os.urandom(32)),'issued_at':now,'expires_at':now+60}
    signature=a.sign(application_bytes(app));app['a_signature']=list(signature);app['b_signature']=list(b.sign(controller_bytes(app,signature)))
    async def admit():
     async with ClientSession() as session:
      async with session.ws_connect(f'ws://127.0.0.1:{ports[0]}') as ws:
       await ws.send_json({'type':'gateway_auth','role':'management','secret':secret});await ws.send_json({'type':'admit_room','loadouts':loadouts,'application':app});return await ws.receive_json()
    self.assertEqual(asyncio.run(admit())['type'],'battle_admitted')
    stopped=subprocess.run([str(ROOT/'cg'),'stop','--data-dir',str(root)],cwd=ROOT,env=env,stdin=subprocess.DEVNULL,capture_output=True,text=True,timeout=15);self.assertEqual(stopped.returncode,0,stopped.stderr);process.wait(timeout=10)
    reset=subprocess.run([str(ROOT/'cg'),'dev-reset','--data-dir',str(root),'--confirm','RESET'],cwd=ROOT,env=env,stdin=subprocess.DEVNULL,capture_output=True,text=True,timeout=15);self.assertEqual(reset.returncode,0,reset.stderr)
    subprocess.run([str(ROOT/'cg'),'setup','--data-dir',str(root),*options],cwd=ROOT,env=env,check=True,stdin=subprocess.DEVNULL,capture_output=True)
    self.assertNotEqual(json.loads((root/'server/server-info.json').read_text())['server_id'],info['server_id'])
    secret=(root/'server/management.secret').read_text().strip()
    process=subprocess.Popen([str(ROOT/'cg'),'start','--data-dir',str(root)],cwd=ROOT,env=env,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
    deadline=time.monotonic()+20;response=None
    while time.monotonic()<deadline:
     try:response=asyncio.run(submit());break
     except (OSError,asyncio.TimeoutError):time.sleep(.1)
    self.assertIsNotNone(response,'new server did not start')
    self.assertEqual(response['type'],'error','old signed registration must not be accepted by the new server')
    self.assertEqual(asyncio.run(admit())['type'],'admission_rejected','old signed battle authorization must not be accepted after reset')
    stopped=subprocess.run([str(ROOT/'cg'),'stop','--data-dir',str(root)],cwd=ROOT,env=env,stdin=subprocess.DEVNULL,capture_output=True,text=True,timeout=15);self.assertEqual(stopped.returncode,0,stopped.stderr);process.wait(timeout=10)
   finally:
    if process.poll() is None:process.terminate();process.wait(timeout=10)
    os.close(master)
 def test_setup_health_stop_and_independent_listener(self):
  with tempfile.TemporaryDirectory() as tmp:
   tmp=str(Path(tmp).resolve());root=Path(tmp)/'state';ports=[port() for _ in range(6)]
   args=['--server-port',str(ports[0]),'--server-gateway-port',str(ports[1]),'--controller-port',str(ports[2]),'--controller-gateway-port',str(ports[3]),'--web-port',str(ports[4]),'--management-gateway-port',str(ports[5])]
   env={**os.environ,'HOME':tmp}
   def command(action,extra=()):return subprocess.run([str(ROOT/'cg'),action,'--data-dir',str(root),*extra],cwd=ROOT,env=env,stdin=subprocess.DEVNULL,capture_output=True,text=True,timeout=15)
   result=command('setup',args);self.assertEqual(result.returncode,0,result.stderr)
   before=(root/'joint.json').read_bytes();self.assertEqual(command('setup',args).returncode,0);self.assertEqual((root/'joint.json').read_bytes(),before)
   (root/'joint.json').unlink();old_config=(root/'server/start.json').read_bytes()
   for action in ('setup','start'):
    result=command(action);self.assertNotEqual(result.returncode,0);self.assertIn('./cg dev-reset',result.stderr)
   self.assertEqual((root/'server/start.json').read_bytes(),old_config)
   from platform_support.secure_files import create_private_file
   create_private_file(root/'joint.json',before)
   process=subprocess.Popen([str(ROOT/'cg'),'start','--data-dir',str(root)],cwd=ROOT,env=env,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
   try:
    end=time.monotonic()+20;report={}
    while time.monotonic()<end:
     status=command('status')
     if status.returncode==0:
      report=json.loads(status.stdout)
      if len(report.get('components',{}))==6 and all(report['components'].values()):break
     self.assertIsNone(process.poll(),process.stderr.read().decode() if process.poll() is not None else '')
     time.sleep(.1)
    self.assertTrue(report.get('components') and all(report['components'].values()),report)
    self.assertTrue(report['components']['server_management_gateway']);self.assertEqual(report['ports']['server_management_gateway'],ports[5])
    self.assertNotEqual(command('dev-reset',['--confirm','RESET']).returncode,0);self.assertIsNone(process.poll())
    stopped=command('stop');self.assertEqual(stopped.returncode,0,stopped.stderr);process.wait(timeout=10)
    stopped_status=command('status');self.assertEqual(stopped_status.returncode,0,stopped_status.stderr)
    self.assertFalse(json.loads(stopped_status.stdout)['running'])
    unknown=root/'joint.sock';unknown.write_text('do not remove');refused=command('start');self.assertNotEqual(refused.returncode,0);self.assertEqual(unknown.read_text(),'do not remove');unknown.unlink()
    stale=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);stale.bind(str(root/'joint.sock'));stale.close()
    restarted=subprocess.Popen([str(ROOT/'cg'),'start','--data-dir',str(root)],cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
    try:
     deadline=time.monotonic()+20
     while time.monotonic()<deadline:
      check=command('status')
      state=json.loads(check.stdout) if check.returncode==0 else {}
      if len(state.get('components',{}))==6 and all(state['components'].values()):break
      self.assertIsNone(restarted.poll(),restarted.stdout.read() if restarted.poll() is not None else '');time.sleep(.1)
     else:self.fail('restart after stale socket did not become healthy')
     restarted.send_signal(signal.SIGINT);output,_=restarted.communicate(timeout=15);self.assertEqual(restarted.returncode,0);self.assertNotIn('Traceback',output);self.assertIn('联合服务已停止',output)
    finally:
     if restarted.poll() is None:restarted.terminate();restarted.wait(timeout=10)
   finally:
    if process.poll() is None:process.terminate();process.wait(timeout=10)
    process.stderr.close()
 def test_explicit_reset_refuses_unknown_data_and_creates_new_identity(self):
  with tempfile.TemporaryDirectory() as tmp:
   tmp=str(Path(tmp).resolve());root=Path(tmp)/'state';env={**os.environ,'HOME':tmp};args=['--data-dir',str(root)]
   def run(action,*extra):return subprocess.run([str(ROOT/'cg'),action,*args,*extra],cwd=ROOT,env=env,stdin=subprocess.DEVNULL,capture_output=True,text=True,timeout=15)
   self.assertEqual(run('setup').returncode,0)
   old=json.loads((root/'server/start.json').read_text())['server_id'];unrelated=Path(tmp)/'personal.txt';unrelated.write_text('keep')
   self.assertNotEqual(run('dev-reset').returncode,0);self.assertTrue(root.exists())
   unknown=root/'notes.txt';unknown.write_text('keep');self.assertNotEqual(run('dev-reset','--confirm','RESET').returncode,0);self.assertTrue(unknown.exists());unknown.unlink()
   sockpath=root/'server'/'admin.sock';lock=root/'server'/'admin.sock.lock';listener=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM)
   try:
    listener.bind(str(sockpath));listener.listen();self.assertNotEqual(run('dev-reset','--confirm','RESET').returncode,0)
    lock.touch(mode=0o600);self.assertNotEqual(run('dev-reset','--confirm','RESET').returncode,0);self.assertTrue(sockpath.exists())
   finally:listener.close();sockpath.unlink();lock.unlink(missing_ok=True)
   pending=root/'controller'/'online-pending';pending.mkdir(mode=0o700);(pending/('a'*32+'.json')).write_text('{}');(pending/('a'*32+'.json')).chmod(0o600)
   unknown=pending/'personal.json';unknown.write_text('keep');self.assertNotEqual(run('dev-reset','--confirm','RESET').returncode,0);self.assertTrue(unknown.exists());unknown.unlink()
   self.assertEqual(run('dev-reset','--confirm','RESET').returncode,0);self.assertFalse(root.exists());self.assertEqual(unrelated.read_text(),'keep')
   self.assertEqual(run('setup').returncode,0);self.assertNotEqual(old,json.loads((root/'server/start.json').read_text())['server_id'])
 def test_default_reset_lists_current_and_legacy_paths_before_confirmation(self):
  with tempfile.TemporaryDirectory() as tmp:
   home=Path(tmp).resolve();env={**os.environ,'HOME':str(home)};current=home/'.common-ground';legacy=home/'.common-ground-dev'
   subprocess.run([str(ROOT/'cg'),'setup'],cwd=ROOT,env=env,check=True,stdin=subprocess.DEVNULL,capture_output=True)
   legacy.mkdir(mode=0o700);(legacy/'server-ledger.json').write_text(json.dumps({'schema':1,'server_id':'synthetic','registrations':[],'nonces':[],'requests':[]}));(legacy/'server-ledger.json').chmod(0o600);outside=home/'unrelated.txt';outside.write_text('keep')
   preview=subprocess.run([str(ROOT/'cg'),'dev-reset'],cwd=ROOT,env=env,stdin=subprocess.DEVNULL,capture_output=True,text=True,timeout=15)
   self.assertNotEqual(preview.returncode,0);self.assertIn(str(current),preview.stdout);self.assertIn(str(legacy),preview.stdout);self.assertTrue(current.exists());self.assertTrue(legacy.exists())
   result=subprocess.run([str(ROOT/'cg'),'dev-reset','--confirm','RESET'],cwd=ROOT,env=env,stdin=subprocess.DEVNULL,capture_output=True,text=True,timeout=15)
   self.assertEqual(result.returncode,0,result.stderr);self.assertFalse(current.exists());self.assertFalse(legacy.exists());self.assertEqual(outside.read_text(),'keep')
   retired=list(home.glob('.common-ground-retired-*'));self.assertEqual(len(retired),1);self.assertTrue((retired[0]/'0-.common-ground'/'joint.json').is_file());self.assertTrue((retired[0]/'1-.common-ground-dev'/'server-ledger.json').is_file())
if __name__=='__main__':unittest.main()
