import errno,json,os,signal,socket,subprocess,tempfile,time,unittest,sys,threading
from pathlib import Path
ROOT=Path(__file__).resolve().parent.parent.parent
sys.path.insert(0,str(ROOT))
sys.path.insert(0,str(ROOT/'management'))
from management.joint import request,verified_stopped,probe_server_gateways

def port():
 s=socket.socket();s.bind(('127.0.0.1',0));v=s.getsockname()[1];s.close();return v
class Lifecycle(unittest.TestCase):
 def test_stop_errors_are_not_treated_as_absence(self):
  with tempfile.TemporaryDirectory() as tmp:
   root=Path(tmp);self.assertFalse(verified_stopped(root,OSError(errno.EACCES,'denied')))
   endpoint=root/'joint.sock';listener=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);listener.bind(str(endpoint));listener.listen(1)
   def reject():
    connection,_=listener.accept()
    with connection:connection.recv(32);connection.sendall(b'NO')
   worker=threading.Thread(target=reject);worker.start()
   with self.assertRaisesRegex(ValueError,'未确认停止请求'):request(root,'stop')
   worker.join(timeout=2);listener.close()
 def test_stop_interrupt_and_safe_endpoints(self):
  with tempfile.TemporaryDirectory() as tmp:
   root=Path(tmp)/'state';env={**os.environ,'HOME':tmp};ports=[]
   while len(ports)<6:
    value=port()
    if value not in ports:ports.append(value)
   def cmd(action,*args):return subprocess.run([str(ROOT/'cg'),action,'--data-dir',str(root),*args],cwd=ROOT,env=env,text=True,capture_output=True,timeout=20)
   opts=sum(([a,str(v)] for a,v in zip(['--server-port','--server-gateway-port','--controller-port','--controller-gateway-port','--web-port','--management-gateway-port'],ports)),[])
   absent=cmd('stop');self.assertEqual(absent.returncode,0,absent.stderr);self.assertIn('联合服务未运行，无需停止',absent.stdout)
   setup=cmd('setup',*opts);self.assertEqual(setup.returncode,0,setup.stderr)
   def start():
    p=subprocess.Popen([str(ROOT/'cg'),'start','--data-dir',str(root)],cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    for _ in range(150):
     if p.poll() is not None:self.fail(p.stderr.read().decode())
     q=cmd('status')
     if q.returncode==0 and len(json.loads(q.stdout).get('components',{}))==6 and all(json.loads(q.stdout)['components'].values()):return p
     time.sleep(.1)
    p.terminate();self.fail('startup timeout')
   p=start()
   try:
    self.assertNotEqual(cmd('start').returncode,0);self.assertTrue((root/'joint.endpoint').is_file());report=json.loads(cmd('status').stdout);self.assertEqual(report['ports']['server_management_gateway'],ports[5]);self.assertTrue(report['components']['server_management_gateway'])
    p.send_signal(signal.SIGINT);output,error=p.communicate(timeout=15);self.assertEqual(p.returncode,0);self.assertNotIn(b'Traceback',error);self.assertIn('管理网关'.encode(),output);self.assertIn(str(ports[5]).encode(),output)
    p=start();self.assertEqual(cmd('stop').returncode,0);p.communicate(timeout=15);self.assertEqual(p.returncode,0);again=cmd('stop');self.assertEqual(again.returncode,0,again.stderr);self.assertIn('联合服务未运行，无需停止',again.stdout)
    p=start();self.assertEqual(cmd('stop').returncode,0);p.communicate(timeout=15)
    admin=root/'server'/'admin.sock';admin_lock=root/'server'/'admin.sock.lock';admin.unlink(missing_ok=True);admin_lock.unlink(missing_ok=True)
    stale_admin=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);stale_admin.bind(str(admin));stale_admin.close();refused=cmd('start');self.assertNotEqual(refused.returncode,0);self.assertTrue(admin.exists());admin.unlink()
    unknown=root/'joint.sock';unknown.write_text('keep');self.assertNotEqual(cmd('stop').returncode,0);self.assertNotEqual(cmd('start').returncode,0);self.assertEqual(unknown.read_text(),'keep');unknown.unlink()
    lock=root/'joint.sock.lock';lock.unlink();stale=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);stale.bind(str(unknown));stale.close();self.assertNotEqual(cmd('start').returncode,0);self.assertTrue(unknown.exists())
   finally:
    if p.poll() is None:p.terminate();p.wait(timeout=15)
class GatewayReadiness(unittest.IsolatedAsyncioTestCase):
 async def test_independent_authenticated_listeners(self):
  from aiohttp import web
  async def battle(request):
   ws=web.WebSocketResponse();await ws.prepare(request);await ws.close();return ws
  async def management(request):
   if request.headers.get('Authorization')!='Bearer test-secret':return web.Response(status=401)
   ws=web.WebSocketResponse();await ws.prepare(request);await ws.receive_json();await ws.send_json({'type':'server_info'});await ws.close();return ws
  async def listen(path,handler):
   app=web.Application();app.router.add_get(path,handler);runner=web.AppRunner(app);await runner.setup();site=web.TCPSite(runner,'127.0.0.1',0);await site.start();return runner,site,site._server.sockets[0].getsockname()[1]
  public,public_site,public_port=await listen('/battle',battle)
  admin,admin_site,admin_port=await listen('/management',management)
  try:
   result=await probe_server_gateways('127.0.0.1',public_port,admin_port,'test-secret');self.assertTrue(result['server_gateway']);self.assertTrue(result['server_management_gateway'])
   result=await probe_server_gateways('127.0.0.1',public_port,admin_port,'wrong');self.assertTrue(result['server_gateway']);self.assertFalse(result['server_management_gateway'])
   await admin_site.stop();result=await probe_server_gateways('127.0.0.1',public_port,admin_port,'test-secret');self.assertTrue(result['server_gateway']);self.assertFalse(result['server_management_gateway'])
   await public_site.stop();result=await probe_server_gateways('127.0.0.1',public_port,admin_port,None);self.assertFalse(result['server_gateway']);self.assertFalse(result['server_management_gateway'])
  finally:await admin.cleanup();await public.cleanup()
if __name__=='__main__':unittest.main()
