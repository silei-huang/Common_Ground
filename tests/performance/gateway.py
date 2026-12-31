"""Loopback Controller Gateway polling benchmark; outputs aggregate measurements only."""
import asyncio,json,os,subprocess,sys,tempfile,time,types
from pathlib import Path
from aiohttp import ClientSession,web
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'gateway'))
import controller_gateway
if os.environ.get('CG_M517_BASELINE')=='1':
 code=subprocess.check_output(['git','show','741fc8365e4364d18aecfe9a800fc7efe55a75da:gateway/controller_gateway.py'],cwd=ROOT)
 controller_gateway=types.ModuleType('performance_baseline_gateway');exec(compile(code,'performance-baseline-gateway','exec'),controller_gateway.__dict__)

async def main():
 with tempfile.TemporaryDirectory(prefix='cg-performance-') as tmp:
  secret=Path(tmp)/'gateway.secret';secret.write_text('a'*64);secret.chmod(0o600)
  peers=set();count=0;received=0;responses=0
  async def status(request):
   nonlocal count,received,responses
   count+=1;peers.add(request.transport.get_extra_info('peername'));received+=len(await request.read())
   body=json.dumps({'joined':[True,True],'ready':[False,False],'generation':1,'processing':False,'battle_allocated':False,'queue_length':0},separators=(',',':')).encode();responses+=len(body)
   return web.Response(body=body,content_type='application/json')
  upstream=web.Application();upstream.router.add_get('/rooms/{room}',status);runner=web.AppRunner(upstream);await runner.setup();site=web.TCPSite(runner,'127.0.0.1',0);await site.start();up_port=site._server.sockets[0].getsockname()[1]
  os.environ['CG_CONTROLLER_GATEWAY_SECRET_FILE']=str(secret);os.environ['CG_CONTROLLER_GATEWAY_UPSTREAM']=f'http://127.0.0.1:{up_port}'
  gateway=web.AppRunner(controller_gateway.make_app());await gateway.setup();gs=web.TCPSite(gateway,'127.0.0.1',0);await gs.start();gw_port=gs._server.sockets[0].getsockname()[1]
  start=time.perf_counter()
  async with ClientSession() as client:
   for _ in range(100):
    async with client.get(f'http://127.0.0.1:{gw_port}/rooms/'+('a'*32)) as response:
     assert response.status==200;await response.read()
  seconds=time.perf_counter()-start
  print(json.dumps({'requests':count,'upstream_tcp_connections':len(peers),'upstream_request_body_bytes':received,'upstream_response_body_bytes':responses,'wall_ms':seconds*1000,'scope':'loopback HTTP body bytes; excludes headers, TCP, TLS'},indent=2))
  await gateway.cleanup();await runner.cleanup()
asyncio.run(main())
