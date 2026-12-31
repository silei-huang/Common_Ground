"""Isolated gateway and fake Controller for aggregate CORS preflight measurement."""
import asyncio,json,os,subprocess,sys,tempfile,types
from pathlib import Path
from aiohttp import web
ROOT=Path(__file__).resolve().parents[2];sys.path.insert(0,str(ROOT/'gateway'));import controller_gateway
async def main():
 with tempfile.TemporaryDirectory(prefix='cg-performance-cors-') as tmp:
  secret=Path(tmp)/'secret';secret.write_text('a'*64);secret.chmod(0o600);counts={'options':0,'get':0,'request_body_bytes':0,'response_body_bytes':0,'options_request_header_bytes':0,'get_request_header_bytes':0,'options_response_header_bytes':0,'get_response_header_bytes':0}
  async def upstream(request):return web.json_response({'joined':[True,True],'ready':[False,False],'generation':1})
  app=web.Application();app.router.add_get('/rooms/{room}',upstream);u=web.AppRunner(app);await u.setup();us=web.TCPSite(u,'127.0.0.1',0);await us.start();up=us._server.sockets[0].getsockname()[1]
  os.environ['CG_CONTROLLER_GATEWAY_SECRET_FILE']=str(secret);os.environ['CG_CONTROLLER_GATEWAY_UPSTREAM']=f'http://127.0.0.1:{up}'
  module=controller_gateway
  if os.environ.get('CG_M517_BASELINE')=='1':
   code=subprocess.check_output(['git','show','741fc8365e4364d18aecfe9a800fc7efe55a75da:gateway/controller_gateway.py'],cwd=ROOT);module=types.ModuleType('baseline');exec(compile(code,'baseline','exec'),module.__dict__)
  @web.middleware
  async def count(request,handler):
   if request.method=='OPTIONS':counts['options']+=1
   elif request.method=='GET':counts['get']+=1
   key='options' if request.method=='OPTIONS' else 'get';counts[key+'_request_header_bytes']+=len(f'{request.method} {request.raw_path} HTTP/{request.version.major}.{request.version.minor}\r\n'.encode())+sum(len(k)+len(v)+4 for k,v in request.raw_headers)+2
   response=await handler(request);counts['request_body_bytes']+=request.content_length or 0;counts['response_body_bytes']+=len(response.body or b'');return response
  gateway=module.make_app();gateway.middlewares.insert(0,count)
  async def prepared(request,response):
   key='options' if request.method=='OPTIONS' else 'get';counts[key+'_response_header_bytes']+=len(f'HTTP/1.1 {response.status} {response.reason}\r\n'.encode())+sum(len(k.encode())+len(v.encode())+4 for k,v in response.headers.items())+2
  gateway.on_response_prepare.append(prepared);g=web.AppRunner(gateway);await g.setup();gs=web.TCPSite(g,'127.0.0.1',0);await gs.start();gp=gs._server.sockets[0].getsockname()[1]
  origin=web.Application();origin.router.add_get('/',lambda request:web.Response(text='<!doctype html><title>measurement</title>',content_type='text/html'));origin.router.add_get('/result',lambda request:web.json_response(counts));o=web.AppRunner(origin);await o.setup();site=web.TCPSite(o,'127.0.0.1',0);await site.start();op=site._server.sockets[0].getsockname()[1]
  print(json.dumps({'origin':op,'gateway':gp}),flush=True)
  try:await asyncio.Event().wait()
  finally:await o.cleanup();await g.cleanup();await u.cleanup()
asyncio.run(main())
