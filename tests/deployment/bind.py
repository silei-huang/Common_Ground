import asyncio,http.client,json,os,socket,subprocess,sys,tempfile,time,unittest
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives import serialization
from pathlib import Path
ROOT=Path(__file__).resolve().parent.parent.parent
sys.path.insert(0,str(ROOT/'gateway'))
from server_gateway import management_peer_allowed,handle
sys.path.insert(0,str(ROOT/'controller'))
from main import registration_bytes,online_bytes

def port():
 s=socket.socket();s.bind(('127.0.0.1',0));n=s.getsockname()[1];s.close();return n
class BindTest(unittest.TestCase):
 def test_management_is_local_by_default(self):
  self.assertTrue(management_peer_allowed(('127.0.0.1',123),False))
  self.assertTrue(management_peer_allowed(('::1',123),False))
  self.assertTrue(management_peer_allowed(('::ffff:127.0.0.1',123),False))
  self.assertFalse(management_peer_allowed(('::ffff:192.0.2.1',123),False))
  self.assertFalse(management_peer_allowed(('192.0.2.1',123),False))
  self.assertFalse(management_peer_allowed(None,False))
  self.assertTrue(management_peer_allowed(('192.0.2.1',123),True))
 def test_public_setup_needs_explicit_battle_url(self):
  with tempfile.TemporaryDirectory() as tmp:
   root=Path(tmp)/'state';env={**os.environ,'HOME':tmp}
   for options in (['--web-host','0.0.0.0'],['--controller-url','https://controller.example.invalid']):
    result=subprocess.run([str(ROOT/'cg'),'setup','--data-dir',str(root),*options],cwd=ROOT,env=env,capture_output=True,text=True,timeout=15)
    self.assertNotEqual(result.returncode,0);self.assertIn('--battle-url',result.stderr);self.assertFalse(root.exists())
 def test_invalid_public_controller_url_rejected_before_setup(self):
  with tempfile.TemporaryDirectory() as tmp:
   root=Path(tmp)/'state';env={**os.environ,'HOME':tmp}
   result=subprocess.run([str(ROOT/'cg'),'setup','--data-dir',str(root),'--controller-url','https://user:secret@example.invalid'],cwd=ROOT,env=env,capture_output=True,text=True,timeout=15)
   self.assertNotEqual(result.returncode,0);self.assertFalse(root.exists())
 def test_independent_public_setup_needs_battle_url(self):
  with tempfile.TemporaryDirectory() as tmp:
   root=Path(tmp)/'server';env={**os.environ,'HOME':tmp}
   result=subprocess.run([str(ROOT/'cg-server'),'setup','--data-dir',str(root),'--yes','--gateway-host','0.0.0.0'],cwd=ROOT,env=env,capture_output=True,text=True,timeout=15)
   self.assertNotEqual(result.returncode,0);self.assertIn('--battle-url',result.stderr);self.assertFalse(root.exists())
 def test_remote_management_requires_explicit_secure_configuration(self):
  with tempfile.TemporaryDirectory() as tmp:
   root=Path(tmp)/'server';env={**os.environ,'HOME':tmp};base=[str(ROOT/'cg-server'),'setup','--data-dir',str(root),'--yes','--management-gateway-host','0.0.0.0']
   for options in ([],['--allow-remote-management'],['--allow-remote-management','--management-url','ws://remote.example/management']):
    result=subprocess.run([*base,*options],cwd=ROOT,env=env,capture_output=True,text=True,timeout=15);self.assertNotEqual(result.returncode,0);self.assertFalse(root.exists())
   result=subprocess.run([*base,'--allow-remote-management','--management-url','wss://remote.example/management'],cwd=ROOT,env=env,capture_output=True,text=True,timeout=15);self.assertEqual(result.returncode,0,result.stderr)
   cfg=json.loads((root/'start.json').read_text());self.assertTrue(cfg['allow_remote_management']);self.assertEqual(cfg['management_gateway_host'],'0.0.0.0')
 def test_independent_setup_defaults(self):
  with tempfile.TemporaryDirectory() as tmp:
   root=Path(tmp);env={**os.environ,'HOME':tmp}
   server_gateway_port=port();subprocess.run([str(ROOT/'cg-server'),'setup','--data-dir',str(root/'server'),'--yes','--gateway-port',str(server_gateway_port)],cwd=ROOT,env=env,capture_output=True,check=True)
   self.assertEqual(json.loads((root/'server/server-info.json').read_text())['server_url'],f'ws://localhost:{server_gateway_port}/battle')
   subprocess.run([str(ROOT/'cg-controller'),'setup','--data-dir',str(root/'controller'),'--yes','--server-link',str(root/'server/controller-link.private.json')],cwd=ROOT,env=env,capture_output=True,check=True)
   for kind in ('server','controller'):self.assertEqual(json.loads((root/kind/'start.json').read_text())['gateway_host'],'127.0.0.1')
 def test_independent_runtime_override_preserves_config(self):
  with tempfile.TemporaryDirectory() as tmp:
   root=Path(tmp)/'server';env={**os.environ,'HOME':tmp};sp,gp,mp=port(),port(),port()
   while len({sp,gp,mp})!=3:sp,gp,mp=port(),port(),port()
   subprocess.run([str(ROOT/'cg-server'),'setup','--data-dir',str(root),'--yes','--server-port',str(sp),'--gateway-port',str(gp),'--management-gateway-port',str(mp)],cwd=ROOT,env=env,capture_output=True,check=True)
   original=(root/'start.json').read_bytes();proc=subprocess.Popen([str(ROOT/'cg-server'),'start','--data-dir',str(root),'--gateway-host','::1'],cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
   try:
    deadline=time.monotonic()+15
    while time.monotonic()<deadline:
     if proc.poll() is not None:self.fail(proc.stdout.read())
     try:
      with socket.create_connection(('::1',gp),timeout=.2):break
     except OSError:time.sleep(.1)
    else:self.fail('independent gateway did not bind ::1')
    while time.monotonic()<deadline:
     try:
      with socket.create_connection(('127.0.0.1',mp),timeout=.2):break
     except OSError:time.sleep(.05)
    else:self.fail('independent management listener did not start')
    self.assertEqual((root/'start.json').read_bytes(),original)
   finally:
    if proc.poll() is None:proc.terminate()
    proc.wait(timeout=10);proc.stdout.close()
 def test_explicit_gateway_and_web_bind(self):
  with tempfile.TemporaryDirectory() as tmp:
   root=Path(tmp)/'state';ports=[port() for _ in range(6)];env={**os.environ,'HOME':tmp}
   base=[str(ROOT/'cg'),'--data-dir',str(root)]
   options=['--server-port',str(ports[0]),'--server-gateway-port',str(ports[1]),'--controller-port',str(ports[2]),'--controller-gateway-port',str(ports[3]),'--web-port',str(ports[4]),'--management-gateway-port',str(ports[5]),'--server-gateway-host','::1','--controller-gateway-host','::1','--web-host','::1','--battle-url','wss://battle.example.invalid/battle','--controller-url','https://controller.example.invalid']
   setup=subprocess.run([*base,'setup',*options],cwd=ROOT,env=env,capture_output=True,text=True,timeout=20);self.assertEqual(setup.returncode,0,setup.stderr)
   self.assertEqual(json.loads((root/'server/server-info.json').read_text())['server_url'],'wss://battle.example.invalid/battle')
   refused=subprocess.run([*base,'start','--battle-url','wss://other.example.invalid/battle'],cwd=ROOT,env=env,capture_output=True,text=True,timeout=10);self.assertNotEqual(refused.returncode,0);self.assertIn('configure',refused.stderr)
   self.assertEqual(json.loads((root/'server/server-info.json').read_text())['server_url'],'wss://battle.example.invalid/battle')
   self.assertEqual(json.loads((root/'server/controller-link.private.json').read_text())['management_url'],f'ws://127.0.0.1:{ports[5]}/management')
   server_path=root/'server/start.json';server_cfg=json.loads(server_path.read_text());server_cfg.update({'gateway_upstream_host':'127.0.0.1','gateway_upstream_port':ports[0]});server_path.write_text(json.dumps(server_cfg))
   controller_path=root/'controller/start.json';controller_cfg=json.loads(controller_path.read_text());controller_cfg['gateway_upstream']=f'http://127.0.0.1:{ports[2]}';controller_path.write_text(json.dumps(controller_cfg))
   # Reproduce an old local Controller link; joint mode must adapt in memory only.
   controller_config=root/'controller/controller.json';old_controller=json.loads(controller_config.read_text());server_record=next(iter(old_controller['servers'].values()));server_record['management_url']=f'ws://127.0.0.1:{ports[1]}/management';controller_config.write_text(json.dumps(old_controller));before_controller=controller_config.read_bytes()
   proc=subprocess.Popen([*base,'start'],cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
   try:
    deadline=time.monotonic()+20;status=None
    while time.monotonic()<deadline:
     check=subprocess.run([*base,'status'],cwd=ROOT,env=env,capture_output=True,text=True)
     if check.returncode==0:
      status=json.loads(check.stdout)
      if len(status.get('components',{}))==6 and all(status['components'].values()):break
     if proc.poll() is not None:self.fail(proc.stdout.read())
     time.sleep(.1)
    else:self.fail(str(status))
    # A tunnel's backend is loopback; even a valid management Bearer must fail on the public port.
    access=(root/'server/gateway-access.secret').read_text().strip();headers={'Connection':'Upgrade','Upgrade':'websocket','Sec-WebSocket-Version':'13','Sec-WebSocket-Key':'AAAAAAAAAAAAAAAAAAAAAA==','Authorization':'Bearer '+access}
    conn=http.client.HTTPConnection('::1',ports[1],timeout=2);conn.request('GET','/management',headers=headers);response=conn.getresponse();self.assertEqual(response.status,403);response.read();conn.close()
    async def inspect_routes():
     from aiohttp import ClientSession,WSServerHandshakeError
     async def tunnel(reader,writer):
      upstream_reader,upstream=await asyncio.open_connection('::1',ports[1])
      async def pipe(src,dst):
       while data:=await src.read(65536):dst.write(data);await dst.drain()
      tasks=[asyncio.create_task(pipe(reader,upstream)),asyncio.create_task(pipe(upstream_reader,writer))]
      _,pending=await asyncio.wait(tasks,return_when=asyncio.FIRST_COMPLETED)
      for task in pending:task.cancel()
      await asyncio.gather(*tasks,return_exceptions=True);upstream.close();writer.close()
     proxy=await asyncio.start_server(tunnel,'127.0.0.1',0);tunnel_port=proxy.sockets[0].getsockname()[1]
     async with ClientSession() as session:
      with self.assertRaises(WSServerHandshakeError):
       await session.ws_connect(f'ws://127.0.0.1:{tunnel_port}/management',headers={'Authorization':'Bearer '+access})
      async with session.ws_connect(f'ws://127.0.0.1:{tunnel_port}/battle') as ws:
       await ws.send_json({'type':'join_battle','battle_id':'invalid','player_slot':1,'ticket':'invalid'});self.assertEqual((await ws.receive_json())['type'],'error')
      async with session.ws_connect(f'ws://127.0.0.1:{ports[5]}/management',headers={'Authorization':'Bearer '+access}) as ws:
       await ws.send_json({'type':'server_info'});self.assertEqual((await ws.receive_json())['type'],'server_info')
      with self.assertRaises(WSServerHandshakeError):
       await session.ws_connect(f'ws://127.0.0.1:{ports[5]}/battle')
      async with session.ws_connect(f'ws://[::1]:{ports[1]}/battle') as ws:
       await ws.send_json({'type':'join_battle','battle_id':'invalid','player_slot':1,'ticket':'invalid'});self.assertEqual((await ws.receive_json())['type'],'error')
     proxy.close();await proxy.wait_closed()
    asyncio.run(inspect_routes())
    for n in (ports[0],ports[2]):
     with socket.create_connection(('127.0.0.1',n),timeout=1):pass
    # Check the machine's LAN interface without binding any test server to it.
    candidate=subprocess.run(['ipconfig','getifaddr','en0'],capture_output=True,text=True)
    lan=candidate.stdout.strip() if candidate.returncode==0 else ''
    if lan and not lan.startswith('127.'):
     for n in (ports[0],ports[2]):
      with self.assertRaises(OSError):socket.create_connection((lan,n),timeout=.5)
    for n in (ports[1],ports[3],ports[4]):
     with socket.create_connection(('::1',n),timeout=1):pass
    info=json.loads((root/'server/server-info.json').read_text());key=Ed25519PrivateKey.generate();public=key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw);request_id='f'*32
    conn=http.client.HTTPConnection('::1',ports[3],timeout=2);body={'request_id':request_id,'server_id':info['server_id'],'a_public':list(public),'message':'local-test'};conn.request('POST','/online/begin',json.dumps(body),{'Content-Type':'application/json'});response=conn.getresponse();self.assertEqual(response.status,200);begin=json.load(response);conn.close()
    registration=registration_bytes(begin['pair_id'],info['server_id'],public,bytes(begin['b_public']));a=key.sign(registration);b=bytes(begin['b_signature']);proof=key.sign(online_bytes(request_id,'local-test',bytes(32),registration,a,b));payload={'request_id':request_id,'a_signature':list(a),'proof':list(proof),'code':None}
    conn=http.client.HTTPConnection('::1',ports[3],timeout=5);conn.request('POST','/online/complete',json.dumps(payload),{'Content-Type':'application/json'});response=conn.getresponse();self.assertEqual(response.status,200);self.assertEqual(json.load(response)['status'],'pending');conn.close()
    conn=http.client.HTTPConnection('::1',ports[4],timeout=2);conn.request('GET','/runtime-config.json');response=conn.getresponse();self.assertEqual(json.load(response)['controller_url'],'https://controller.example.invalid');self.assertEqual(response.getheader('Cache-Control'),'no-store');conn.close()
    self.assertEqual(controller_config.read_bytes(),before_controller)
    stop=subprocess.run([*base,'stop'],cwd=ROOT,env=env,capture_output=True,text=True,timeout=15);self.assertEqual(stop.returncode,0,stop.stderr);proc.wait(timeout=15);proc.stdout.close()
    old_controller['servers'][next(iter(old_controller['servers']))]['management_url']=f'ws://127.0.0.1:{ports[5]}/management';controller_config.write_text(json.dumps(old_controller));configured_controller=controller_config.read_bytes();override_port=port()
    proc=subprocess.Popen([*base,'start','--management-gateway-port',str(override_port)],cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
    deadline=time.monotonic()+20
    while time.monotonic()<deadline:
     check=subprocess.run([*base,'status'],cwd=ROOT,env=env,capture_output=True,text=True)
     if check.returncode==0 and len(json.loads(check.stdout).get('components',{}))==6 and all(json.loads(check.stdout)['components'].values()):break
     if proc.poll() is not None:self.fail(proc.stdout.read())
     time.sleep(.1)
    else:self.fail('restart did not become healthy')
    conn=http.client.HTTPConnection('::1',ports[4],timeout=2);conn.request('GET','/runtime-config.json');response=conn.getresponse();self.assertEqual(json.load(response)['controller_url'],'https://controller.example.invalid');conn.close();self.assertEqual(controller_config.read_bytes(),configured_controller)
    conn=http.client.HTTPConnection('::1',ports[3],timeout=3);conn.request('POST','/online/status',json.dumps({'request_id':request_id}),{'Content-Type':'application/json'});response=conn.getresponse();self.assertEqual(response.status,200);self.assertEqual(json.load(response)['status'],'expired');conn.close()
    stop=subprocess.run([*base,'stop'],cwd=ROOT,env=env,capture_output=True,text=True,timeout=15);self.assertEqual(stop.returncode,0,stop.stderr);proc.wait(timeout=15)
   finally:
    if proc.poll() is None:proc.terminate();proc.wait(timeout=10)
    proc.stdout.close()
class GatewayTest(unittest.IsolatedAsyncioTestCase):
 async def test_remote_management_rejected_even_with_valid_bearer(self):
  reader=asyncio.StreamReader();reader.feed_data(b'GET /management HTTP/1.1\r\nHost: test\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: AAAAAAAAAAAAAAAAAAAAAA==\r\nAuthorization: Bearer secret\r\n\r\n');reader.feed_eof()
  class Writer:
   def __init__(self):self.data=b'';self.closed=False
   def get_extra_info(self,key):return ('192.0.2.2',1234) if key=='peername' else None
   def is_closing(self):return self.closed
   def write(self,data):self.data+=data
   async def drain(self):pass
   def close(self):self.closed=True
  writer=Writer();await handle(reader,writer,{'access':'secret','management_remote':False});self.assertTrue(writer.data.startswith(b'HTTP/1.1 403'))
if __name__=='__main__':unittest.main()
