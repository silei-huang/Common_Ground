import asyncio,contextlib,io,json,os,pty,select,signal,socket,subprocess,sys,tempfile,threading,time,unittest
from pathlib import Path
from unittest.mock import patch
ROOT=Path(__file__).resolve().parent.parent.parent
sys.path.insert(0,str(ROOT/'management'))
import public_start as public

def port():
 s=socket.socket();s.bind(('127.0.0.1',0));p=s.getsockname()[1];s.close();return p

class Public(unittest.TestCase):
 def test_public_wait_default_is_180_seconds(self):
  self.assertEqual(public.wait_public.__defaults__,(180,2))
  help_text=subprocess.check_output([str(ROOT/'cg-public'),'--help'],cwd=ROOT,text=True)
  self.assertIn('默认 180',help_text)
 def test_real_management_prompt_is_gated_until_public_success(self):
  with tempfile.TemporaryDirectory() as tmp:
   root=Path(tmp)/'state';ports=[]
   while len(ports)<6:
    p=port()
    if p not in ports:ports.append(p)
   options=sum(([k,str(v)] for k,v in zip(['--server-port','--server-gateway-port','--controller-port','--controller-gateway-port','--web-port','--management-gateway-port'],ports)),[])
   public.cli('setup',root,*options);master,slave=pty.openpty();gate_read,gate_write=os.pipe()
   proc=subprocess.Popen([str(ROOT/'cg'),'start','--data-dir',str(root)],cwd=ROOT,stdin=slave,stdout=slave,stderr=slave,env={**os.environ,'CG_PUBLIC_READY_FD':str(gate_read)},pass_fds=(gate_read,))
   os.close(slave);os.close(gate_read);output=b''
   try:
    deadline=time.monotonic()+20
    while time.monotonic()<deadline:
     ready,_,_=select.select([master],[],[],.1)
     if ready:output+=os.read(master,65536)
     try:
      status=json.loads(public.cli('status',root))
      if len(status.get('components',{}))==6 and all(status['components'].values()):break
     except public.StartupError:pass
     if proc.poll() is not None:self.fail(output.decode(errors='replace'))
    else:self.fail('local startup timeout')
    self.assertNotIn(b'cg> ',output);self.assertNotIn('常用命令'.encode(),output)
    os.write(gate_write,b'1');os.close(gate_write);gate_write=None
    deadline=time.monotonic()+5
    while b'cg> ' not in output and time.monotonic()<deadline:
     ready,_,_=select.select([master],[],[],.1)
     if ready:output+=os.read(master,65536)
    self.assertIn(b'cg> ',output)
   finally:
    if gate_write is not None:os.close(gate_write)
    if proc.poll() is None:public.cli('stop',root);proc.wait(timeout=15)
    os.close(master)
 def test_dns_and_public_readiness_retry_without_new_tunnels(self):
  calls={'dns':0,'public':0};now=[0.]
  async def dns(*args):
   calls['dns']+=1
   if calls['dns']<3:raise socket.gaierror('not yet propagated')
  async def endpoint(*args):
   calls['public']+=1
   if calls['public']<3:raise OSError('temporarily unreachable')
  with patch.object(public,'resolve_public',dns),patch.object(public,'check_public',endpoint),patch.object(public.time,'monotonic',side_effect=lambda:now[0]),patch.object(public.time,'sleep',side_effect=lambda delay:now.__setitem__(0,now[0]+delay)):
   public.wait_public('https://c.example','wss://b.example/battle','https://w.example',lambda:None,60)
  self.assertEqual(calls,{'dns':3,'public':3});self.assertEqual(now[0],8)
 def test_public_deadline_and_permanent_error(self):
  now=[0.]
  async def dns(*args):raise socket.gaierror('no DNS')
  with patch.object(public,'resolve_public',dns),patch.object(public.time,'monotonic',side_effect=lambda:now[0]),patch.object(public.time,'sleep',side_effect=lambda delay:now.__setitem__(0,now[0]+delay)):
   with self.assertRaisesRegex(public.StartupError,'DNS 解析等待超时'):public.wait_public('https://c','wss://b/battle','https://w',lambda:None,60)
  self.assertEqual(now[0],60)
  async def bad(*args):raise public.PermanentPublicError('配置错误')
  with patch.object(public,'resolve_public',bad),patch.object(public.time,'sleep') as sleep:
   with self.assertRaisesRegex(public.PermanentPublicError,'配置错误'):public.wait_public('https://c','wss://b/battle','https://w',lambda:None)
   sleep.assert_not_called()
 def test_429_backoff_and_retry_after(self):
  self.assertEqual([public.retry_delay(i,['provisioning failed status 429']) for i in (1,2,3)],[5,10,20])
  self.assertEqual(public.retry_delay(1,['HTTP 429 Retry-After: 17']),17)
  self.assertEqual(public.retry_delay(1,['HTTP 429 Retry-After: 0']),0)
  self.assertEqual(public.retry_delay(2,['ordinary error']),2)
  with tempfile.TemporaryDirectory() as tmp:
   base=Path(tmp);script=base/'cloudflared';counter=base/'counter'
   script.write_text('''#!/usr/bin/env python3
import os,sys
p=os.environ['COUNTER'];n=int(open(p).read())+1 if os.path.exists(p) else 1;open(p,'w').write(str(n))
print('quick tunnel provisioning failed with status 429: Retry-After: 7',flush=True);sys.exit(1)
''');script.chmod(0o700);sleeps=[]
   with patch.dict(os.environ,{'COUNTER':str(counter)}),patch.object(public.time,'sleep',side_effect=lambda delay:sleeps.append(delay)):
    with self.assertRaises(public.StartupError):public.Tunnel(str(script),'rate',9605,base,2).start()
   self.assertEqual(sleeps,[7,7,7]);self.assertEqual(counter.read_text(),'4')
 def test_active_cleanup_suppresses_disconnect_warning(self):
  with tempfile.TemporaryDirectory() as tmp:
   script=Path(tmp)/'cloudflared';script.write_text('''#!/usr/bin/env python3
import signal,time
def stop(*args):print('connection terminated',flush=True);raise SystemExit(0)
signal.signal(signal.SIGTERM,stop)
print('https://example.trycloudflare.com',flush=True);print('Registered tunnel connection',flush=True)
time.sleep(120)
''');script.chmod(0o700);out=io.StringIO()
   with contextlib.redirect_stdout(out):
    t=public.Tunnel(str(script),'one',9605,Path(tmp),2);t.start();t.close()
   self.assertNotIn('等待 cloudflared 同地址恢复',out.getvalue())
 def test_configuration_failure_never_starts_service(self):
  tunnels=[];calls=[]
  class FakeTunnel:
   def __init__(self,*args):self.name=args[1];self.url=None;self.closed=False;self.stopped=threading.Event();tunnels.append(self)
   def start(self):self.url='https://'+self.name.lower()+'.trycloudflare.com';return self.url
   def close(self):self.closed=True
  def fake_cli(action,*args):
   calls.append(action)
   if action=='inspect':return json.dumps({'initialized':True,'running':False,'ports':{'server':9601,'controller':9604,'management_gateway':9603,'controller_gateway':9605,'battle_gateway':9602,'web':9606}})
   raise public.StartupError('simulated configuration failure')
  with tempfile.TemporaryDirectory() as tmp,patch.object(sys,'argv',['cg-public','--data-dir',tmp,'--cloudflared',sys.executable]),patch.object(public,'available',return_value=True),patch.object(public,'Tunnel',FakeTunnel),patch.object(public,'cli',side_effect=fake_cli),patch.object(public.subprocess,'Popen') as start:
   with self.assertRaisesRegex(public.StartupError,'configuration failure'):public.main()
   self.assertEqual(calls,['inspect','configure']);self.assertTrue(all(t.closed for t in tunnels));start.assert_not_called()
 def test_late_tunnel_failure_preserves_prior_attempts_and_cleans_all(self):
  with tempfile.TemporaryDirectory() as tmp:
   base=Path(tmp);root=base/'state';pids=base/'pids';script=base/'cloudflared';ports=[]
   while len(ports)<3:
    p=port()
    if p not in ports:ports.append(p)
   script.write_text('''#!/usr/bin/env python3
import os,sys,time
with open(os.environ['TEST_PIDS'],'a') as f:f.write(str(os.getpid())+' '+sys.argv[-1]+'\\n');f.flush()
if sys.argv[-1].endswith(os.environ['FAIL_PORT']):print('simulated failure',flush=True);sys.exit(1)
print('https://example.trycloudflare.com',flush=True);print('Registered tunnel connection',flush=True);time.sleep(120)
''');script.chmod(0o700)
   argv=['cg-public','--data-dir',str(root),'--cloudflared',str(script),'--controller-gateway-port',str(ports[0]),'--server-gateway-port',str(ports[1]),'--web-port',str(ports[2]),'--tunnel-timeout','2']
   with patch.dict(os.environ,{'TEST_PIDS':str(pids),'FAIL_PORT':str(ports[2])}),patch.object(sys,'argv',argv),patch.object(public.time,'sleep',return_value=None):
    with self.assertRaisesRegex(public.StartupError,'4 次'):public.main()
   entries=[line.split() for line in pids.read_text().splitlines()];self.assertEqual(len(entries),6)
   self.assertEqual(sum(x[1].endswith(str(ports[0])) for x in entries),1);self.assertEqual(sum(x[1].endswith(str(ports[1])) for x in entries),1);self.assertEqual(sum(x[1].endswith(str(ports[2])) for x in entries),4)
   self.assertFalse(root.exists())
   for pid,_ in entries:
    with self.assertRaises(ProcessLookupError):os.kill(int(pid),0)
 def test_interrupt_cleans_owned_tunnels_before_configuration(self):
  with tempfile.TemporaryDirectory() as tmp:
   base=Path(tmp);root=base/'state';pids=base/'pids';script=base/'cloudflared';ports=[]
   while len(ports)<3:
    p=port()
    if p not in ports:ports.append(p)
   script.write_text('''#!/usr/bin/env python3
import os,sys,time
with open(os.environ['TEST_PIDS'],'a') as f:f.write(str(os.getpid())+'\\n');f.flush()
if sys.argv[-1].endswith(os.environ['FIRST']) or sys.argv[-1].endswith(os.environ['SECOND']):
 print('https://example.trycloudflare.com',flush=True);print('Registered tunnel connection',flush=True)
time.sleep(120)
''');script.chmod(0o700)
   env={**os.environ,'TEST_PIDS':str(pids),'FIRST':str(ports[0]),'SECOND':str(ports[1])}
   proc=subprocess.Popen([str(ROOT/'cg-public'),'--data-dir',str(root),'--cloudflared',str(script),'--controller-gateway-port',str(ports[0]),'--server-gateway-port',str(ports[1]),'--web-port',str(ports[2])],cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
   try:
    deadline=time.monotonic()+10
    while time.monotonic()<deadline:
     if pids.exists() and len(pids.read_text().splitlines())==3:break
     if proc.poll() is not None:self.fail(proc.stderr.read())
     time.sleep(.05)
    else:self.fail('third simulated tunnel did not start')
    proc.send_signal(signal.SIGINT);out,err=proc.communicate(timeout=15);self.assertEqual(proc.returncode,130,err);self.assertFalse(root.exists())
    for pid in map(int,pids.read_text().splitlines()):
     with self.assertRaises(ProcessLookupError):os.kill(pid,0)
   finally:
    if proc.poll() is None:proc.kill();proc.wait()
 def test_tunnel_retries_and_process_cleanup(self):
  with tempfile.TemporaryDirectory() as tmp:
   base=Path(tmp);script=base/'cloudflared';counter=base/'counter'
   script.write_text('''#!/usr/bin/env python3
import os,sys,time
p=os.environ['COUNTER'];n=int(open(p).read())+1 if os.path.exists(p) else 1
open(p,'w').write(str(n))
print('failure' if n < int(os.environ['SUCCEED']) else 'https://example.trycloudflare.com',flush=True)
if n < int(os.environ['SUCCEED']):sys.exit(1)
print('Registered tunnel connection',flush=True)
time.sleep(120)
''');script.chmod(0o700)
   with patch.dict(os.environ,{'COUNTER':str(counter),'SUCCEED':'3'}),patch.object(public.time,'sleep',return_value=None):
    tunnel=public.Tunnel(str(script),'one',9605,base,2)
    try:self.assertEqual(tunnel.start(),'https://example.trycloudflare.com');self.assertEqual(counter.read_text(),'3');proc=tunnel.process
    finally:tunnel.close()
    self.assertIsNotNone(proc.poll());self.assertTrue((base/'one-1.log').exists());self.assertTrue((base/'one-3.log').exists())
   counter.unlink()
   with patch.dict(os.environ,{'COUNTER':str(counter),'SUCCEED':'9'}),patch.object(public.time,'sleep',return_value=None):
    tunnel=public.Tunnel(str(script),'two',9602,base,2)
    with self.assertRaisesRegex(public.StartupError,'4 次'):tunnel.start()
    self.assertEqual(counter.read_text(),'4');self.assertIsNone(tunnel.process)
   with patch.object(public.subprocess,'Popen',side_effect=OSError('exec failed')) as launch,patch.object(public.time,'sleep',return_value=None):
    tunnel=public.Tunnel(str(script),'exec',9602,base,2)
    with self.assertRaisesRegex(public.StartupError,'4 次'):tunnel.start()
    self.assertEqual(launch.call_count,4)
 def test_full_lifecycle_with_simulated_tunnels(self):
  with tempfile.TemporaryDirectory() as tmp:
   base=Path(tmp);root=base/'state';script=base/'cloudflared';ports=[]
   while len(ports)<6:
    p=port()
    if p not in ports:ports.append(p)
   script.write_text('''#!/usr/bin/env python3
import os,sys,time
port=sys.argv[-1].rsplit(':',1)[-1]
print('https://port'+port+os.environ.get('FAKE_GEN','')+'.trycloudflare.com',flush=True)
print('Registered tunnel connection',flush=True)
time.sleep(120)
''');script.chmod(0o700)
   opts=sum(([k,str(v)] for k,v in zip(['--server-port','--server-gateway-port','--controller-port','--controller-gateway-port','--web-port','--management-gateway-port'],ports)),[])
   async def public_probe(controller,battle,web):
    generation=os.environ.get('FAKE_GEN','');self.assertEqual(controller,f'https://port{ports[3]}{generation}.trycloudflare.com');self.assertEqual(battle,f'wss://port{ports[1]}{generation}.trycloudflare.com/battle');self.assertEqual(web,f'https://port{ports[4]}{generation}.trycloudflare.com')
    # Exercise actual local runtime and then let the owned joint process exit normally.
    from aiohttp import ClientSession
    async with ClientSession() as session:
     async with session.get(f'http://127.0.0.1:{ports[4]}/runtime-config.json') as r:self.assertEqual((await r.json())['controller_url'],controller)
    threading.Timer(.5,lambda:public.cli('stop',root)).start()
   async def dns(*args):pass
   argv=['cg-public','--data-dir',str(root),'--cloudflared',str(script),'--tunnel-timeout','3',*opts]
   with patch.object(sys,'argv',argv),patch.object(public,'resolve_public',dns),patch.object(public,'check_public',public_probe),contextlib.redirect_stdout(io.StringIO()) as out:public.main()
   self.assertIn('三个公网入口均已实际连通',out.getvalue());self.assertEqual(json.loads(public.cli('inspect',root))['running'],False)
   # No identities or authorization state are reset when a subsequent launch reconfigures the directory.
   protected=(root/'server/start.json').read_bytes();ledger=(root/'server/ledger.json').read_bytes()
   with patch.dict(os.environ,{'FAKE_GEN':'-second'}),patch.object(sys,'argv',argv),patch.object(public,'resolve_public',dns),patch.object(public,'check_public',public_probe),contextlib.redirect_stdout(io.StringIO()):public.main()
   config=json.loads((root/'joint.json').read_text());self.assertIn(f'port{ports[1]}-second',config['battle_url']);self.assertEqual((root/'server/start.json').read_bytes(),protected);self.assertEqual((root/'server/ledger.json').read_bytes(),ledger)
 def test_missing_executable_and_existing_service_refused(self):
  with tempfile.TemporaryDirectory() as tmp:
   with patch.object(sys,'argv',['cg-public','--data-dir',tmp,'--cloudflared','/nonexistent/cloudflared']):
    with self.assertRaisesRegex(public.StartupError,'cloudflared'):public.main()
   root=Path(tmp)/'state';ports=[]
   while len(ports)<6:
    p=port()
    if p not in ports:ports.append(p)
   options=sum(([k,str(v)] for k,v in zip(['--server-port','--server-gateway-port','--controller-port','--controller-gateway-port','--web-port','--management-gateway-port'],ports)),[])
   public.cli('setup',root,*options)
   running=subprocess.Popen([str(ROOT/'cg'),'start','--data-dir',str(root)],cwd=ROOT,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
   try:
    deadline=time.monotonic()+20
    while time.monotonic()<deadline:
     try:
      if json.loads(public.cli('inspect',root))['running']:break
     except public.StartupError:pass
     if running.poll() is not None:self.fail(running.stderr.read().decode())
     time.sleep(.1)
    else:self.fail('joint service did not start')
    with patch.object(sys,'argv',['cg-public','--data-dir',str(root),'--cloudflared',sys.executable]):
     with self.assertRaisesRegex(public.StartupError,'正在运行'):public.main()
    self.assertIsNone(running.poll())
   finally:
    public.cli('stop',root);running.wait(timeout=15);running.stderr.close()
 def test_public_probe_failure_stops_only_owned_processes(self):
  with tempfile.TemporaryDirectory() as tmp:
   base=Path(tmp);root=base/'state';pids=base/'pids';script=base/'cloudflared';ports=[]
   while len(ports)<6:
    p=port()
    if p not in ports:ports.append(p)
   script.write_text('''#!/usr/bin/env python3
import os,sys,time
with open(os.environ['TEST_PIDS'],'a') as f:f.write(str(os.getpid())+'\\n')
print('https://port'+sys.argv[-1].rsplit(':',1)[-1]+'.trycloudflare.com',flush=True)
print('Registered tunnel connection',flush=True)
time.sleep(120)
''');script.chmod(0o700)
   options=sum(([k,str(v)] for k,v in zip(['--server-port','--server-gateway-port','--controller-port','--controller-gateway-port','--web-port','--management-gateway-port'],ports)),[])
   argv=['cg-public','--data-dir',str(root),'--cloudflared',str(script),'--public-timeout','1',*options]
   async def fail(*args):raise OSError('test unreachable')
   async def dns(*args):pass
   unrelated=subprocess.Popen([sys.executable,'-c','import time;time.sleep(120)'])
   try:
    with patch.dict(os.environ,{'TEST_PIDS':str(pids)}),patch.object(sys,'argv',argv),patch.object(public,'resolve_public',dns),patch.object(public,'check_public',fail):
     with self.assertRaisesRegex(public.StartupError,'公网入口等待超时'):public.main()
    self.assertFalse(json.loads(public.cli('inspect',root))['running']);self.assertIsNone(unrelated.poll())
    for pid in map(int,pids.read_text().splitlines()):
     with self.assertRaises(ProcessLookupError):os.kill(pid,0)
   finally:unrelated.terminate();unrelated.wait(timeout=5)
class PublicChecks(unittest.IsolatedAsyncioTestCase):
 async def test_real_http_and_websocket_probe(self):
  from aiohttp import web
  app=web.Application()
  async def index(request):return web.Response(text='<main id="app"></main>')
  async def room(request):return web.Response(status=404)
  async def battle(request):
   ws=web.WebSocketResponse();await ws.prepare(request);await ws.close();return ws
  app.router.add_get('/',index);app.router.add_get('/rooms/{id}',room);app.router.add_get('/battle',battle)
  runner=web.AppRunner(app);await runner.setup();site=web.TCPSite(runner,'127.0.0.1',0);await site.start();p=site._server.sockets[0].getsockname()[1]
  try:
   await public.check_public(f'http://127.0.0.1:{p}',f'ws://127.0.0.1:{p}/battle',f'http://127.0.0.1:{p}')
   with self.assertRaises(Exception):await public.check_public(f'http://127.0.0.1:{p}',f'ws://127.0.0.1:{p}/missing',f'http://127.0.0.1:{p}')
  finally:await runner.cleanup()
if __name__=='__main__':unittest.main()
