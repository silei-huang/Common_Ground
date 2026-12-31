import os,sys,tempfile,unittest
from pathlib import Path
from aiohttp import web
from aiohttp.test_utils import TestClient,TestServer
ROOT=Path(__file__).resolve().parents[2];sys.path.insert(0,str(ROOT/'gateway'))
import controller_gateway
from platform_support.secure_files import ensure_private_directory, create_private_file

class GatewayTests(unittest.IsolatedAsyncioTestCase):
 async def asyncSetUp(self):
  self.tmp=tempfile.TemporaryDirectory();self.addCleanup(self.tmp.cleanup)
  private=Path(self.tmp.name)/'private';ensure_private_directory(private)
  secret=private/'gateway.secret';create_private_file(secret,b'a'*64);self.calls=[];self.close_upstream=False
  async def endpoint(request):
   self.calls.append((request.headers.get('Authorization'),request.headers.get('Cookie'),request.headers.get('X-CG-Gateway'),request.transport.get_extra_info('peername')))
   response=web.Response(text='{}',content_type='application/json');response.set_cookie('ignore','value')
   if self.close_upstream:response.force_close()
   return response
  app=web.Application();app.router.add_get('/rooms/{room}',endpoint);self.up=TestServer(app);await self.up.start_server()
  os.environ['CG_CONTROLLER_GATEWAY_SECRET_FILE']=str(secret);os.environ['CG_CONTROLLER_GATEWAY_UPSTREAM']=str(self.up.make_url('')).rstrip('/')
  self.gateway=TestClient(TestServer(controller_gateway.make_app()));await self.gateway.start_server()
 async def asyncTearDown(self):
  await self.gateway.close();await self.up.close();self.tmp.cleanup()
 async def test_reuse_without_cross_request_credentials_or_cookies(self):
  path='/rooms/'+('b'*32)
  for headers in ({'Authorization':'Bearer first'}, {'Authorization':'Bearer second'}, {}):
   response=await self.gateway.get(path,headers=headers);self.assertEqual(response.status,200);await response.read()
  self.assertEqual([x[0] for x in self.calls],['Bearer first','Bearer second',None]);self.assertTrue(all(x[1] is None for x in self.calls));self.assertTrue(all(x[2]=='a'*64 for x in self.calls));self.assertEqual(len({x[3] for x in self.calls}),1)
 async def test_rejects_non_whitelisted_route(self):
  response=await self.gateway.get('/admin/pairs/anything');self.assertEqual(response.status,404);self.assertFalse(self.calls)
 async def test_closed_upstream_connection_reopens_and_failure_is_reported(self):
  self.close_upstream=True;path='/rooms/'+('b'*32)
  for _ in range(2):
   response=await self.gateway.get(path);self.assertEqual(response.status,200);await response.read()
  self.assertEqual(len({x[3] for x in self.calls}),2)
  await self.up.close();response=await self.gateway.get(path);self.assertEqual(response.status,502)
if __name__=='__main__':unittest.main()
