import os,sys,tempfile,unittest
from pathlib import Path
ROOT=Path(__file__).resolve().parent.parent.parent
sys.path.insert(0,str(ROOT/'gateway'))
from aiohttp import web
from aiohttp.test_utils import TestClient,TestServer
import controller_gateway
from platform_support.secure_files import ensure_private_directory, create_private_file
class Cors(unittest.IsolatedAsyncioTestCase):
 async def test_cross_origin_only_exposes_allowed_routes(self):
  with tempfile.TemporaryDirectory() as tmp:
   private=Path(tmp)/'private';ensure_private_directory(private)
   secret=private/'secret';create_private_file(secret,b'a'*64)
   upstream=web.Application();upstream.router.add_post('/rooms',lambda r:web.json_response({'ok':True}));upstream.router.add_post('/online/begin',lambda r:web.json_response({'ok':True,'bearer':r.headers.get('Authorization')}))
   async with TestServer(upstream) as target:
    previous=dict(os.environ)
    try:
     os.environ['CG_CONTROLLER_GATEWAY_SECRET_FILE']=str(secret);os.environ['CG_CONTROLLER_GATEWAY_UPSTREAM']=str(target.make_url('/')).rstrip('/')
     async with TestClient(TestServer(controller_gateway.make_app())) as client:
      pre=await client.options('/rooms',headers={'Origin':'http://localhost:9606','Access-Control-Request-Method':'POST','Access-Control-Request-Headers':'content-type'});self.assertEqual(pre.status,204);self.assertEqual(pre.headers['Access-Control-Allow-Origin'],'*');self.assertEqual(pre.headers['Access-Control-Max-Age'],'600')
      res=await client.post('/rooms',json={},headers={'Origin':'http://localhost:9606'});self.assertEqual(res.status,200);self.assertEqual(res.headers['Access-Control-Allow-Origin'],'*')
      pre=await client.options('/online/begin',headers={'Origin':'http://localhost:9606','Access-Control-Request-Method':'POST'});self.assertEqual(pre.status,204)
      res=await client.post('/online/begin',json={},headers={'Origin':'http://localhost:9606'});self.assertEqual(res.status,200)
      res=await client.post('/online/begin',json={},headers={'Origin':'http://localhost:9606','Authorization':'Bearer stale-room'});self.assertIsNone((await res.json())['bearer'])
      self.assertEqual((await client.post('/online/admin',json={})).status,404)
      denied=await client.options('/admin/pairs/x/revoke',headers={'Origin':'http://localhost:9606','Access-Control-Request-Method':'POST'});self.assertEqual(denied.status,404)
    finally:os.environ.clear();os.environ.update(previous)
if __name__=='__main__':unittest.main()
