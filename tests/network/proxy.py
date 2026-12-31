"""Isolated TLS-terminating proxy smoke test; generated CA stays inside temp directory."""
import asyncio,os,socket,ssl,subprocess,tempfile,time,unittest,json,sys
from pathlib import Path
from aiohttp import ClientSession,ClientTimeout,WSServerHandshakeError
ROOT=Path(__file__).resolve().parent.parent.parent

def port():
 s=socket.socket();s.bind(('127.0.0.1',0));p=s.getsockname()[1];s.close();return p
class ProxyTest(unittest.TestCase):
 def test_tls_proxy_http_and_battle_upgrade(self):
  with tempfile.TemporaryDirectory() as tmp:
   root=Path(tmp)/'state';cert=Path(tmp)/'cert.pem';key=Path(tmp)/'key.pem';ports=[port() for _ in range(6)];env={**os.environ,'HOME':tmp,**({'USERPROFILE':tmp} if os.name=='nt' else {})};base=([sys.executable,str(ROOT/'management/windows_entry.py'),'cg'] if os.name=='nt' else [str(ROOT/'cg')])+['--data-dir',str(root)]
   subprocess.run(['openssl','req','-x509','-newkey','rsa:2048','-nodes','-keyout',str(key),'-out',str(cert),'-days','1','-subj','/CN=localhost','-addext','subjectAltName=DNS:localhost'],check=True,capture_output=True)
   options=['--server-port',str(ports[0]),'--server-gateway-port',str(ports[1]),'--controller-port',str(ports[2]),'--controller-gateway-port',str(ports[3]),'--web-port',str(ports[4]),'--management-gateway-port',str(ports[5])]
   subprocess.run([*base,'setup',*options],cwd=ROOT,env=env,capture_output=True,check=True)
   proc=subprocess.Popen([*base,'start'],cwd=ROOT,env=env,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
   try:
    end=time.monotonic()+20
    while time.monotonic()<end:
     r=subprocess.run([*base,'status'],cwd=ROOT,env=env,capture_output=True,text=True)
     if r.returncode==0 and len(json.loads(r.stdout).get('components',{}))==6 and all(json.loads(r.stdout)['components'].values()):break
     if proc.poll() is not None:self.fail(proc.stderr.read().decode())
     time.sleep(.1)
    else:self.fail('joint startup timeout')
    async def exercise():
     context=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER);context.load_cert_chain(cert,key)
     async def relay(reader,writer):
      upstream=None
      try:
       head=await asyncio.wait_for(reader.readuntil(b'\r\n\r\n'),3);path=head.split(b' ',2)[1]
       headers={}
       for line in head.split(b'\r\n')[1:]:
        if b':' in line:
         name,value=line.split(b':',1);headers[name.lower()]=value.strip()
       if headers.get(b'host')!=f'localhost:{proxy_port}'.encode() or (path==b'/battle' and headers.get(b'origin')!=f'https://localhost:{proxy_port}'.encode()):
        writer.write(b'HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n');await writer.drain();return
       if path==b'/management':writer.write(b'HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n');await writer.drain();return
       upstream_reader,upstream=await asyncio.open_connection('127.0.0.1',ports[1] if path==b'/battle' else ports[4]);upstream.write(head);await upstream.drain()
       async def pipe(src,dst):
        while data:=await src.read(65536):dst.write(data);await dst.drain()
       tasks=[asyncio.create_task(pipe(reader,upstream)),asyncio.create_task(pipe(upstream_reader,writer))];_,pending=await asyncio.wait(tasks,return_when=asyncio.FIRST_COMPLETED)
       for task in pending:task.cancel()
       await asyncio.gather(*tasks,return_exceptions=True)
      except (OSError,asyncio.TimeoutError,asyncio.IncompleteReadError):pass
      finally:
       if upstream:upstream.close()
       writer.close()
     listener=await asyncio.start_server(relay,'127.0.0.1',0,ssl=context);proxy_port=listener.sockets[0].getsockname()[1]
     trusted=ssl.create_default_context(cafile=str(cert))
     try:
      async with ClientSession(timeout=ClientTimeout(total=5)) as session:
       async with session.get(f'https://localhost:{proxy_port}/runtime-config.json',ssl=trusted) as response:
        self.assertEqual(response.status,200)
        configured=json.loads(r.stdout)['public_urls']['controller']
        self.assertEqual(configured,f'http://127.0.0.1:{ports[3]}')
        self.assertEqual((await response.json())['controller_url'],configured)
       async with session.get(f'https://localhost:{proxy_port}/management',ssl=trusted) as response:self.assertEqual(response.status,403)
       async with session.get(f'https://localhost:{proxy_port}/',ssl=trusted,headers={'Host':'untrusted.invalid'}) as response:self.assertEqual(response.status,403)
       async with session.ws_connect(f'wss://localhost:{proxy_port}/battle',ssl=trusted,origin=f'https://localhost:{proxy_port}') as ws:
        await ws.send_json({'type':'join_battle','battle_id':'not-a-battle','player_slot':1,'ticket':'bad'})
        msg=await ws.receive_json();self.assertEqual(msg['type'],'error')
       with self.assertRaises(WSServerHandshakeError):
        await session.ws_connect(f'wss://localhost:{proxy_port}/battle',ssl=trusted,origin='https://untrusted.invalid')
     finally:listener.close();await listener.wait_closed()
    asyncio.run(exercise())
   finally:
    subprocess.run([*base,'stop'],cwd=ROOT,env=env,capture_output=True,timeout=15)
    if proc.poll() is None:proc.terminate()
    proc.wait(timeout=15);proc.stderr.close()
if __name__=='__main__':unittest.main()
