"""Actual joint services, changed deployment address, online approval and two battle sessions."""
import asyncio,hashlib,json,os,socket,subprocess,sys,tempfile,time,unittest
from pathlib import Path
from aiohttp import ClientSession
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
ROOT=Path(__file__).resolve().parent.parent.parent
sys.path.insert(0,str(ROOT/'controller'))
from main import application_bytes,online_bytes,registration_bytes

def port():
 s=socket.socket();s.bind(('127.0.0.1',0));v=s.getsockname()[1];s.close();return v
class Flow(unittest.IsolatedAsyncioTestCase):
 async def test_changed_address_new_authorization_and_two_battles(self):
  with tempfile.TemporaryDirectory() as tmp:
   root=Path(tmp)/'data';ports=[]
   while len(ports)<6:
    p=port()
    if p not in ports:ports.append(p)
   cfg=json.loads((ROOT/'server/config/battle.json').read_text());
   for group in ('arena','wizard','resources','rules','echoes'): cfg.update(cfg.pop(group,{}))
   cfg.update(player_max_health=1,player_attack_range=1,sudden_death_start=0,sudden_death_first=5,sudden_death_interval=1,sudden_death_initial_ratio=1,sudden_death_ratio_step=0)
   cfgpath=Path(tmp)/'battle.json';cfgpath.write_text(json.dumps(cfg));digest=hashlib.sha256(cfgpath.read_bytes()).hexdigest();env={**os.environ,'CG_BATTLE_CONFIG':str(cfgpath)}
   def cli(action,*args):return subprocess.run([str(ROOT/'cg'),action,'--data-dir',str(root),*args],cwd=ROOT,env=env,text=True,capture_output=True,timeout=20)
   opts=sum(([k,str(v)] for k,v in zip(['--server-port','--server-gateway-port','--controller-port','--controller-gateway-port','--web-port','--management-gateway-port'],ports)),[])
   self.assertEqual(cli('setup',*opts).returncode,0)
   sid=json.loads((root/'server/start.json').read_text())['server_id'];old_a=Ed25519PrivateKey.generate();old_b=Ed25519PrivateKey.generate()
   raw=lambda k:k.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
   old_reg=registration_bytes('old-test-pair',sid,raw(old_a),raw(old_b));registration={'pair_id':'old-test-pair','server_id':sid,'version':1,'a_public':list(raw(old_a)),'b_public':list(raw(old_b)),'a_signature':list(old_a.sign(old_reg)),'b_signature':list(old_b.sign(old_reg))}
   regfile=Path(tmp)/'old-reg.json';regfile.write_text(json.dumps(registration));subprocess.run([str(ROOT/'server/target/debug/common-ground-server'),'auth-approve',sid,str(root/'server/ledger.json'),str(regfile)],check=True,stdout=subprocess.DEVNULL)
   installed=root/'server/packages/old.json';installed.write_text(json.dumps(registration));installed.chmod(0o600)
   old_ledger=(root/'server/ledger.json').read_bytes()
   battle=f'ws://localhost:{ports[1]}/battle';controller=f'http://localhost:{ports[3]}'
   updated=cli('configure','--controller-url',controller,'--battle-url',battle);self.assertEqual(updated.returncode,0,updated.stderr)
   self.assertEqual((root/'server/ledger.json').read_bytes(),old_ledger)
   proc=subprocess.Popen([str(ROOT/'cg'),'start','--data-dir',str(root)],cwd=ROOT,env=env,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
   async def admin(body):
    reader,writer=await asyncio.open_unix_connection(str(root/'server/admin.sock'));writer.write(json.dumps(body).encode());await writer.drain();writer.write_eof();result=json.loads(await reader.read());writer.close();await writer.wait_closed();return result
   try:
    for _ in range(150):
     status=cli('status')
     if status.returncode==0 and all(json.loads(status.stdout)['components'].values()):break
     if proc.poll() is not None:self.fail(proc.stderr.read().decode())
     await asyncio.sleep(.1)
    else:self.fail('joint startup timeout')
    old_list=(await admin({'type':'authorization_list'}))['authorizations'];self.assertTrue(any(item['pair_id']=='old-test-pair' and not item['revoked'] for item in old_list))
    sid=json.loads((root/'server/start.json').read_text())['server_id'];key=Ed25519PrivateKey.generate();a=key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw);ident=os.urandom(16).hex();base=f'http://127.0.0.1:{ports[3]}'
    async with ClientSession() as session:
     async def api(path,body=None,token=None):
      async with session.request('POST' if body is not None else 'GET',base+path,json=body,headers={'Authorization':'Bearer '+token} if token else {}) as response:
       text=await response.text();self.assertEqual(response.status,200,text);return json.loads(text)
     begin=await api('/online/begin',{'request_id':ident,'server_id':sid,'a_public':list(a),'message':'Local test request'});self.assertEqual(begin['server_url'],battle)
     b=bytes(begin['b_public']);reg=registration_bytes(begin['pair_id'],sid,a,b);sa=key.sign(reg);sb=bytes(begin['b_signature']);proof=key.sign(online_bytes(ident,'Local test request',bytes(32),reg,sa,sb));payload={'request_id':ident,'a_signature':list(sa),'proof':list(proof),'code':None}
     self.assertEqual((await api('/online/complete',payload))['status'],'pending');self.assertEqual((await admin({'type':'pending_approve','id':ident}))['type'],'pending_approved');self.assertEqual((await api('/online/complete',payload))['status'],'approved')
     loadout={'cards':[{'kind':k,'level':18} for k in ['disarming','spell_copy','circling_birds','biting_cat','random_lightning','flying_broomstick','exploding_sand','speed_increasing_spell']],'companions':[{'kind':k,'level':18} for k in ['resource_painter','spell_copier','ball_striker']],'echo':None}
     async def match(number):
      host=await api('/rooms',{});room=host['room_id'];guest=await api(f'/rooms/{room}/join',{});route=lambda suffix:f'/rooms/{room}/{suffix}'
      for player in (host,guest):await api(route('prepare'),{'loadout':loadout,'software_version':'0.1.0','definitions_hash':digest},player['token'])
      await api(route('intent'),{'server_id':sid,'pair_id':begin['pair_id']},host['token'])
      for _ in range(100):
       status=await api('/rooms/'+room,token=host['token']);challenge=status.get('challenge')
       if challenge:break
       await asyncio.sleep(.05)
      else:self.fail('challenge timeout')
      now=int(time.time());app={k:challenge[k] for k in ('server_id','room_id','request_id','player_slot','pair_id','config_hash')};app.update(nonce=list(os.urandom(32)),issued_at=now,expires_at=now+60);app['a_signature']=list(key.sign(application_bytes(app)))
      await api(route('sign'),app,host['token'])
      for player in (host,guest):await api(route('confirm'),{},player['token'])
      entries=[await api(route('entry'),token=p['token']) for p in (host,guest)];self.assertEqual(entries[0]['battle_url'],battle);self.assertNotEqual(entries[0]['ticket'],entries[1]['ticket'])
      sockets=[];resume=[]
      async def open_entry(entry,kind='join_battle',ticket=None):
       ws=await session.ws_connect(entry['battle_url']);await ws.send_json({'type':kind,'version':1,'battle_id':entry['battle_id'],'player_slot':entry['player_slot'],'ticket':ticket or entry['ticket']})
       for _ in range(20):
        msg=await asyncio.wait_for(ws.receive_json(),5)
        if msg.get('type')=='welcome':return ws,msg['resume_token']
       self.fail('welcome missing')
      for entry in entries:
       ws,token=await open_entry(entry);sockets.append(ws);resume.append(token)
      await sockets[0].close();await asyncio.sleep(.2);sockets[0],next_token=await open_entry(entries[0],'resume_battle',resume[0]);self.assertNotEqual(next_token,resume[0])
      for ws in sockets:await ws.send_json({'type':'move','x':70,'y':60})
      results=[]
      async def wait_result(ws):
       for _ in range(1000):
        msg=await asyncio.wait_for(ws.receive_json(),10)
        if msg.get('type')=='snapshot':
         await ws.send_json({'type':'ack','seq':msg['seq'],'token':msg['ack_token']})
         if msg.get('result') is not None:return msg['result']
       self.fail('result timeout')
      results=await asyncio.gather(*(wait_result(ws) for ws in sockets));self.assertEqual(results[0],results[1])
      for ws in sockets:
       await ws.send_json({'type':'leave_battle','version':1});await ws.close()
      return entries[0]['battle_id']
     first=await match(1);second=await match(2);self.assertNotEqual(first,second)
   finally:
    cli('stop');proc.wait(timeout=15);proc.stderr.close()
if __name__=='__main__':unittest.main()
