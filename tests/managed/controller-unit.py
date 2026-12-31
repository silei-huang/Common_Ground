import asyncio, hashlib, importlib.util, json, os, sys, tempfile, time, unittest
from pathlib import Path
from types import SimpleNamespace
ROOT=Path(__file__).resolve().parent.parent.parent
sys.path.insert(0,str(ROOT/'controller'))
import main
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey, Ed25519PublicKey
from cryptography.hazmat.primitives import serialization

class Request:
    def __init__(self,room,token,body=None):self.match_info={'room':room};self.headers={'Authorization':'Bearer '+token};self.body=body or {}
    async def json(self):return self.body

class EchoLoadout(unittest.TestCase):
    def test_bond_strengthener_is_preserved_in_signed_loadout(self):
        encoded=main.loadout_bytes({'cards':[],'companions':[],'echo':'bond_strengthener'})
        self.assertEqual(json.loads(encoded)['echo'],'bond_strengthener')
    def test_card_order_strengthener_is_preserved_in_signed_loadout(self):
        encoded=main.loadout_bytes({'cards':[],'companions':[],'echo':'card_order_strengthener'})
        self.assertEqual(json.loads(encoded)['echo'],'card_order_strengthener')

class Rooms(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        self.tmp=tempfile.TemporaryDirectory();self.path=Path(self.tmp.name)
        if os.name=='nt':
            sys.path.insert(0,str(ROOT/'tests/deployment'))
            from windows_secure_files import private_acl
            private_acl(self.path)
        else:private_acl=None
        def private(n,data):
            p=self.path/n;p.write_bytes(data);p.chmod(0o600)
            if private_acl:private_acl(p)
            return str(p)
        self.key=Ed25519PrivateKey.generate();b=Ed25519PrivateKey.generate()
        pub=self.key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw).hex()
        priv=b.private_bytes(serialization.Encoding.Raw,serialization.PrivateFormat.Raw,serialization.NoEncryption())
        cfg={'controller_gateway_secret_file':private('gateway',b'a'*64),'controller_admin_secret_file':private('admin',b'b'*64),'controller_state_file':private('state',b'{"schema":1,"disabled":{}}'),'servers':{'S1':{'management_access_file':private('access',b'c'*64),'battle_url':'ws://example/battle'}},'pairs':{'pair':{'a_public':pub,'b_private_file':private('b',priv),'server_id':'S1','enabled':True}}}
        self.ctrl=main.Controller(cfg);self.room=main.Room('room','request','','',modern=True);self.ctrl.rooms['room']=self.room
        self.deck={'cards':[],'companions':[],'echo':None};self.calls=[]
        async def server(_,payload):
            self.calls.append(payload)
            if payload['type']=='server_info':return {'type':'server_info','config_hash':'hash'}
            if payload['type']=='cancel_waiting':return {'type':'cancel_result','cancelled':True}
            return {'type':'battle_admitted','battle_id':'battle','tickets':['1','2']}
        self.ctrl.server_message=server
    async def asyncTearDown(self):
        self.ctrl._close_state_lock();self.tmp.cleanup()
    async def test_public_seat_preview_and_atomic_concurrent_join(self):
        solo=main.Room('solo','request','','',modern=True,automatic=True);self.ctrl.rooms['solo']=solo
        view=json.loads((await self.ctrl.seats(Request('solo',''))).body)
        self.assertEqual(view,{'mode':'solo','occupied':[True,False],'available':True})
        with self.assertRaises(main.web.HTTPBadRequest):await self.ctrl.join(Request('solo','',{'player_slot':3}))
        joined=json.loads((await self.ctrl.join(Request('solo',''))).body)
        self.assertEqual(joined['player_slot'],2)
        duo=main.Room('duo-preview','request','','',modern=True,automatic=True,mode='duo');self.ctrl.rooms[duo.room_id]=duo
        results=await asyncio.gather(*(self.ctrl.join(Request(duo.room_id,'',{'player_slot':3})) for _ in range(2)),return_exceptions=True)
        self.assertEqual(sum(isinstance(result,main.web.HTTPConflict) for result in results),1)
        view=json.loads((await self.ctrl.seats(Request(duo.room_id,''))).body)
        self.assertEqual(view['occupied'],[True,False,True,False])
        automatic=json.loads((await self.ctrl.join(Request(duo.room_id,''))).body)
        self.assertEqual(automatic['player_slot'],2)
    async def test_duo_room_four_signed_loadouts_and_scoped_tickets(self):
        r=main.Room('duo','request','S1','hash',mode='duo');self.ctrl.rooms['duo']=r
        for slot in range(1,4):
            joined=json.loads((await self.ctrl.join(Request('duo',''))).body)
            self.assertEqual(joined['player_slot'],slot+1)
        async def server(_,payload):
            self.calls.append(payload)
            if payload['type']=='server_info':return {'type':'server_info','config_hash':'hash'}
            self.assertEqual(payload['type'],'admit_duo')
            self.assertEqual([a['player_slot'] for a in payload['applications']],[1,2,3,4])
            self.assertEqual(len({a['pair_id'] for a in payload['applications']}),4)
            for app in payload['applications']:
                self.ctrl.pairs[app['pair_id']][1].public_key().verify(bytes(app['b_signature']),main.controller_bytes(app,bytes(app['a_signature'])))
            return {'type':'battle_admitted','battle_id':'duo-battle','tickets':['t1','t2','t3','t4']}
        self.ctrl.server_message=server
        for slot in range(4):
            a=Ed25519PrivateKey.generate();b=Ed25519PrivateKey.generate();pair=f'duo-{slot}'
            self.ctrl.pairs[pair]=(a.public_key(),b,'S1')
            now=int(time.time());app={'server_id':'S1','room_id':'duo','request_id':'request','player_slot':slot+1,'pair_id':pair,'config_hash':list(hashlib.sha256(main.loadout_bytes(self.deck)).digest()),'nonce':list(os.urandom(32)),'issued_at':now,'expires_at':now+60}
            app['a_signature']=list(a.sign(main.application_bytes(app)))
            await self.ctrl.prepare(Request('duo',r.tokens[slot],{'software_version':'0.2.0','definitions_hash':'hash','loadout':self.deck,'application':app}))
        await self.ctrl.activate(Request('duo',r.tokens[0]))
        for slot in range(4):
            entry=json.loads((await self.ctrl.entry(Request('duo',r.tokens[slot]))).body)
            self.assertEqual((entry['player_slot'],entry['ticket']),(slot+1,f't{slot+1}'))
    async def test_duo_room_creation_departure_and_refill(self):
        created=json.loads((await self.ctrl.create(Request('', '', {'server_id':'S1','mode':'duo'}))).body)
        room=self.ctrl.rooms[created['room_id']]
        self.assertEqual((room.mode,len(room.tokens)),('duo',4))
        joined=[]
        for expected in (2,3,4):
            result=json.loads((await self.ctrl.join(Request(room.room_id,''))).body)
            self.assertEqual(result['player_slot'],expected);joined.append(result['token'])
        with self.assertRaises(main.web.HTTPConflict):await self.ctrl.join(Request(room.room_id,''))
        old_request=room.request_id
        await self.ctrl.leave(Request(room.room_id,joined[1]))
        self.assertNotEqual(room.request_id,old_request)
        self.assertEqual(room.prepared,[None]*4)
        with self.assertRaises(main.web.HTTPUnauthorized):await self.ctrl.status(Request(room.room_id,joined[1]))
        replacement=json.loads((await self.ctrl.join(Request(room.room_id,''))).body)
        self.assertEqual(replacement['player_slot'],3)
        with self.assertRaises(main.web.HTTPConflict):await self.ctrl.activate(Request(room.room_id,created['token']))
        modern=json.loads((await self.ctrl.create(Request('', '', {'mode':'duo','automatic':True}))).body)
        self.assertEqual(len(self.ctrl.rooms[modern['room_id']].tokens),4)

    async def test_duo_join_explicit_slot_and_occupied_slot_rejection(self):
        r=main.Room('choose','request','','',modern=True,automatic=True,mode='duo');self.ctrl.rooms['choose']=r
        chosen=json.loads((await self.ctrl.join(Request('choose','',{'player_slot':3}))).body)
        self.assertEqual(chosen['player_slot'],3)
        with self.assertRaises(main.web.HTTPConflict):await self.ctrl.join(Request('choose','',{'player_slot':3}))
        for bad in [1,5,True,'2']:
            with self.assertRaises(main.web.HTTPBadRequest):await self.ctrl.join(Request('choose','',{'player_slot':bad}))
        automatic=json.loads((await self.ctrl.join(Request('choose',''))).body)
        self.assertEqual(automatic['player_slot'],2)

    async def test_duo_finished_battle_resets_readiness_but_keeps_members(self):
        r=main.Room('duo-finished','request','S1','',modern=True,automatic=True,mode='duo');self.ctrl.rooms[r.room_id]=r
        r.tokens[1:] = ['slot2','slot3','slot4'];r.prepared=[(self.deck,'hash')]*4;r.battle_id='old-battle';r.tickets=['a','b','c','d'];r.intents=[{'server_id':'S1','pair_id':f'p{i}','slot':i} for i in range(4)]
        old_tokens=list(r.tokens)
        async def missing(_,payload):return {'type':'battle_not_found'}
        self.ctrl.server_message=missing;self.ctrl.retry_seconds=.01;task=asyncio.create_task(self.ctrl.reap())
        try:
            for _ in range(100):
                if r.battle_id is None:break
                await asyncio.sleep(.01)
        finally:
            task.cancel()
            try:await task
            except asyncio.CancelledError:pass
        self.assertIsNone(r.battle_id);self.assertEqual(r.tokens,old_tokens);self.assertEqual(r.prepared,[None]*4);self.assertEqual(r.intents,[]);self.assertEqual(r.tickets,[None]*4)

    async def test_automatic_duo_collects_four_independent_signatures(self):
        created=json.loads((await self.ctrl.create(Request('', '', {'mode':'duo','automatic':True}))).body)
        r=self.ctrl.rooms[created['room_id']]
        for _ in range(3):await self.ctrl.join(Request(r.room_id,''))
        keys=[]
        for slot in range(4):
            a=Ed25519PrivateKey.generate();b=Ed25519PrivateKey.generate();pair=f'autoduo-{slot}'
            self.ctrl.pairs[pair]=(a.public_key(),b,'S1');keys.append(a)
            await self.ctrl.intent(Request(r.room_id,r.tokens[slot],{'server_id':'S1','pair_id':pair}))
            await self.ctrl.prepare(Request(r.room_id,r.tokens[slot],{'software_version':'0.2.0','definitions_hash':'hash','loadout':self.deck}))
        async def server(_,payload):
            if payload['type']=='server_info':return {'type':'server_info','config_hash':'hash'}
            self.assertEqual(payload['type'],'admit_duo')
            self.assertEqual(len(payload['applications']),4)
            return {'type':'battle_admitted','battle_id':'auto-duo','tickets':['a','b','c','d']}
        self.ctrl.server_message=server
        for slot in range(4):
            for _ in range(100):
                if r.challenge:break
                await asyncio.sleep(.005)
            self.assertIsNotNone(r.challenge)
            c=r.challenge;self.assertEqual(c['player_slot'],slot+1)
            app={k:v for k,v in c.items() if k not in ('generation','battle_url')}
            now=int(time.time());app.update(nonce=list(os.urandom(32)),issued_at=now,expires_at=now+60)
            app['a_signature']=list(keys[slot].sign(main.application_bytes(app)))
            await self.ctrl.sign_intent(Request(r.room_id,r.tokens[slot],app))
        self.assertEqual(r.battle_id,'auto-duo')
        for slot in range(4):
            entry=json.loads((await self.ctrl.entry(Request(r.room_id,r.tokens[slot]))).body)
            self.assertEqual(entry['ticket'],'abcd'[slot])

    async def test_duo_signature_invalidated_when_member_unprepares(self):
        r=main.Room('duo','old-request','','',modern=True,automatic=True,mode='duo');self.ctrl.rooms['duo']=r
        for i in range(1,4):r.tokens[i]=f'token-{i}'
        r.prepared=[(self.deck,'hash')]*4
        r.intents=[{'server_id':'S1','pair_id':f'pair-{i}','slot':i} for i in range(4)]
        r.duo_applications=[{'old':'signature'},None,None,None]
        r.active_intent=r.intents[1];r.challenge={'player_slot':2};r.processing=True
        await self.ctrl.unprepare(Request('duo',r.tokens[2]))
        self.assertNotEqual(r.request_id,'old-request')
        self.assertEqual(r.duo_applications,[None]*4)
        self.assertIsNone(r.challenge);self.assertIsNone(r.prepared[2])
        with self.assertRaises(main.web.HTTPConflict):await self.ctrl.sign_intent(Request('duo',r.tokens[1],{}))
        self.assertNotIn(2,[i['slot'] for i in r.intents])
        await self.ctrl.intent(Request('duo',r.tokens[2],{'server_id':'S1','pair_id':'replacement'}))
        await self.ctrl.intent(Request('duo',r.tokens[2],{'server_id':'S1','pair_id':'replacement2'}))
        await self.ctrl.intent(Request('duo',r.tokens[2],{'server_id':'S1','pair_id':'pair-0'}))
        self.assertEqual(next(i['pair_id'] for i in r.intents if i['slot']==2),'pair-0')
        self.ctrl.servers['S2']={}
        with self.assertRaises(main.web.HTTPConflict):await self.ctrl.intent(Request('duo',r.tokens[2],{'server_id':'S2','pair_id':'other'}))
        self.assertEqual(next(i['pair_id'] for i in r.intents if i['slot']==2),'pair-0')
    async def test_mismatched_config_still_rejected_before_challenge(self):
        r=self.room;r.automatic=True;r.tokens[1]='second';r.prepared=[(self.deck,'hash'),(self.deck,'wrong')]
        r.intents=[{'server_id':'S1','pair_id':'pair','slot':0}]
        await self.ctrl.advance_room(r,r.generation)
        self.assertEqual(r.application_errors[0],'config_mismatch');self.assertIsNone(r.challenge)
        self.assertFalse(any(call['type']=='battle_admitted' for call in self.calls))
        r.prepared=[(self.deck,'hash'),(self.deck,'hash')];r.intents=[{'server_id':'S1','pair_id':'pair','slot':0}]
        await self.ctrl.advance_room(r,r.generation);self.assertIsNotNone(r.challenge)
    async def test_automatic_room_entry_does_not_require_confirmation(self):
        r=self.room;r.tokens[1]='second';r.battle_id='battle';r.server_id='S1';r.tickets=['one','two']
        with self.assertRaises(main.web.HTTPConflict):await self.ctrl.entry(Request('room',r.tokens[0]))
        r.automatic=True
        first=json.loads((await self.ctrl.entry(Request('room',r.tokens[0]))).body)
        second=json.loads((await self.ctrl.entry(Request('room',r.tokens[1]))).body)
        self.assertEqual((first['ticket'],first['player_slot']),('one',1))
        self.assertEqual((second['ticket'],second['player_slot']),('two',2))
        with self.assertRaises(main.web.HTTPUnauthorized):await self.ctrl.entry(Request('room','invalid'))
    async def test_prepare_rejects_wrong_or_missing_software_version(self):
        r=self.room
        for extra in ({}, {'software_version':'9.9.9'}, {'software_version':'0.2.0+g123'}):
            with self.assertRaises(main.web.HTTPConflict):
                await self.ctrl.prepare(Request(r.room_id,r.tokens[0],{'loadout':self.deck,'definitions_hash':'hash',**extra}))
        self.assertIsNone(r.prepared[0])

    async def test_former_member_cannot_prepare_after_waiting_for_room_lock(self):
        r=self.room;old=r.tokens[0]
        await r.lock.acquire()
        task=asyncio.create_task(self.ctrl.prepare(Request('room',old,{'loadout':self.deck,'software_version':'0.2.0','definitions_hash':'hash'})))
        await asyncio.sleep(.01);r.tokens[0]='replacement';r.lock.release()
        with self.assertRaises(main.web.HTTPUnauthorized):await task
        self.assertIsNone(r.prepared[0])
    async def test_automatic_intent_is_idempotent_without_reordering(self):
        r=self.room;r.automatic=True
        body={'server_id':'S1','pair_id':'pair'}
        await self.ctrl.intent(Request('room',r.tokens[0],body));await self.ctrl.intent(Request('room',r.tokens[0],body))
        await self.ctrl.intent(Request('room',r.tokens[0],{'server_id':'S1','pair_id':'other'}))
        await self.ctrl.intent(Request('room',r.tokens[0],body))
        self.assertEqual([item['pair_id'] for item in r.intents],['pair','other'])
        r.active_intent=r.intents.pop(0)
        await self.ctrl.intent(Request('room',r.tokens[0],body))
        self.assertEqual([item['pair_id'] for item in r.intents],['other'])
    async def test_automatic_unprepare_cancels_reservation_and_retains_selection(self):
        r=self.room;r.automatic=True;r.tokens[1]='second';r.prepared=[(self.deck,'hash'),(self.deck,'hash')]
        r.server_id='S1';r.battle_id='battle';r.tickets=['one','two'];r.allocated_intent={'server_id':'S1','pair_id':'pair','slot':0}
        result=json.loads((await self.ctrl.unprepare(Request('room',r.tokens[0]))).body)
        self.assertFalse(result['ready']);self.assertIsNone(r.battle_id);self.assertEqual(r.tickets,[None,None]);self.assertEqual(r.generation,1)
        self.assertEqual(r.intents,[{'server_id':'S1','pair_id':'pair','slot':0}]);self.assertIsNotNone(r.prepared[1])
        self.assertTrue(any(item['type']=='cancel_waiting' for item in self.calls))
        with self.assertRaises(main.web.HTTPConflict):await self.ctrl.entry(Request('room',r.tokens[1]))
    async def test_automatic_unprepare_cannot_cancel_started_battle(self):
        r=self.room;r.automatic=True;r.tokens[1]='second';r.prepared=[(self.deck,'hash'),(self.deck,'hash')];r.server_id='S1';r.battle_id='battle';r.tickets=['one','two']
        async def started(_,payload):return {'type':'cancel_result','cancelled':False}
        self.ctrl.server_message=started
        with self.assertRaises(main.web.HTTPConflict):await self.ctrl.unprepare(Request('room',r.tokens[0]))
        self.assertEqual(r.battle_id,'battle');self.assertIsNotNone(r.prepared[0]);self.assertEqual(r.tickets,['one','two'])
    async def test_expired_reservation_clears_allocated_intent(self):
        r=self.room;r.automatic=True;r.tokens[1]='second';r.prepared=[(self.deck,'hash'),(self.deck,'hash')];r.server_id='S1';r.battle_id='battle';r.tickets=['one','two'];r.allocated_intent={'server_id':'S1','pair_id':'pair','slot':0}
        async def missing(_,payload):return {'type':'battle_not_found'}
        self.ctrl.server_message=missing;self.ctrl.retry_seconds=.01
        task=asyncio.create_task(self.ctrl.reap())
        try:
            for _ in range(100):
                if r.battle_id is None:break
                await asyncio.sleep(.01)
        finally:
            task.cancel()
            try:await task
            except asyncio.CancelledError:pass
        self.assertIsNone(r.battle_id);self.assertIsNone(r.allocated_intent);self.assertEqual(r.tickets,[None,None]);self.assertEqual(r.application_errors[0],'server_unavailable')
    async def test_entry_waits_for_reservation_cancellation(self):
        r=self.room;r.automatic=True;r.tokens[1]='second';r.prepared=[(self.deck,'hash'),(self.deck,'hash')];r.server_id='S1';r.battle_id='battle';r.tickets=['one','two']
        entered=asyncio.Event();resume=asyncio.Event()
        async def slow(_,payload):
            entered.set();await resume.wait();return {'type':'cancel_result','cancelled':True}
        self.ctrl.server_message=slow
        cancel=asyncio.create_task(self.ctrl.unprepare(Request('room',r.tokens[0])));await entered.wait()
        entry=asyncio.create_task(self.ctrl.entry(Request('room','second')));await asyncio.sleep(.01)
        self.assertFalse(entry.done());resume.set();await cancel
        with self.assertRaises(main.web.HTTPConflict):await entry
    async def test_automatic_unprepare_during_admission_cancels_late_result(self):
        r=self.room;r.automatic=True;r.tokens[1]='second';r.prepared=[(self.deck,'hash'),(self.deck,'hash')]
        await self.ctrl.intent(Request('room',r.tokens[0],{'server_id':'S1','pair_id':'pair'}));await self.pause();c=r.challenge
        now=int(time.time());app={k:v for k,v in c.items() if k not in ('generation','battle_url')};app.update(nonce=[3]*32,issued_at=now,expires_at=now+60);app['a_signature']=list(self.key.sign(main.application_bytes(app)))
        entered=asyncio.Event();resume=asyncio.Event();original=self.ctrl.server_message
        async def slow(server,payload):
            if payload['type']=='admit_room':entered.set();await resume.wait()
            return await original(server,payload)
        self.ctrl.server_message=slow
        task=asyncio.create_task(self.ctrl.sign_intent(Request('room',r.tokens[0],app)));await entered.wait()
        await self.ctrl.unprepare(Request('room','second'));resume.set()
        with self.assertRaises(main.web.HTTPConflict):await task
        await asyncio.sleep(.05)
        self.assertIsNone(r.battle_id);self.assertIsNone(r.prepared[1]);self.assertEqual(r.generation,1)
        self.assertTrue(any(item['type']=='cancel_waiting' for item in self.calls));self.assertEqual(len(r.intents),1)
    async def test_online_request_signed_and_idempotent(self):
        self.ctrl.package_directory=self.path/'pairs';main.ensure_private_directory(self.ctrl.package_directory)
        key=Ed25519PrivateKey.generate();public=key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
        body={'request_id':'ab'*16,'server_id':'S1','a_public':list(public),'message':'申请'}
        first=json.loads((await self.ctrl.online_begin(Request('', '', body))).body)
        self.assertEqual(first,json.loads((await self.ctrl.online_begin(Request('', '', body))).body))
        base=main.registration_bytes(first['pair_id'],'S1',public,bytes(first['b_public']))
        Ed25519PublicKey.from_public_bytes(bytes(first['b_public'])).verify(bytes(first['b_signature']),base)
        sig=key.sign(base);proof=key.sign(main.online_bytes(body['request_id'],body['message'],bytes(32),base,sig,bytes(first['b_signature'])))
        async def send(_,payload):
            self.calls.append(payload);return {'type':'online_status','status':'pending'}
        self.ctrl.server_message=send
        complete={'request_id':body['request_id'],'a_signature':list(sig),'proof':list(proof),'code':None}
        self.assertEqual(json.loads((await self.ctrl.online_complete(Request('', '', complete))).body)['status'],'pending')
        self.assertEqual(json.loads((await self.ctrl.online_complete(Request('', '', complete))).body)['status'],'pending')
        self.assertEqual(len(list(self.ctrl.package_directory.iterdir())),0)
        self.assertEqual(self.calls[0]['type'],'online_submit')
        self.assertNotIn('b_private_hex',json.dumps(self.calls))
        bad=dict(complete,proof=[0]*64)
        with self.assertRaises(main.web.HTTPBadRequest):await self.ctrl.online_complete(Request('', '', bad))
        async def rejected(_,payload):return {'type':'online_status','status':'rejected'}
        self.ctrl.server_message=rejected
        self.assertEqual(json.loads((await self.ctrl.online_complete(Request('', '', complete))).body)['status'],'rejected')
        self.assertNotIn(first['pair_id'],self.ctrl.pairs)
        self.assertEqual(len(list(self.ctrl.package_directory.iterdir())),0)
        self.assertFalse((self.ctrl.online_dir/(body['request_id']+'.json')).exists())
        self.assertEqual(json.loads((await self.ctrl.online_complete(Request('', '', complete))).body)['status'],'rejected')
        await self.ctrl.online_begin(Request('', '', body))
        async def approved(_,payload):return {'type':'online_status','status':'approved'}
        self.ctrl.server_message=approved
        self.assertEqual(json.loads((await self.ctrl.online_status(Request('', '', {'request_id':body['request_id']}))).body)['status'],'approved')
        self.assertEqual(len(list(self.ctrl.package_directory.iterdir())),1)
        await self.ctrl.online_status(Request('', '', {'request_id':body['request_id']}))
        self.assertEqual(len(list(self.ctrl.package_directory.iterdir())),1)
    async def test_prune_only_old_never_submitted_drafts(self):
        main.ensure_private_directory(self.ctrl.online_dir);now=int(time.time())
        def write(ident,submitted,created):
            value={'schema':1,'request_id':ident,'created':created}
            if submitted is not None:value['submitted']=submitted
            self.ctrl.write_online_file(self.ctrl.online_dir/(ident+'.json'),value)
        write('a'*32,False,now-86401);write('b'*32,True,now-86401);write('c'*32,None,now-86401);write('d'*32,False,now)
        self.ctrl.prune_unsubmitted_online(now)
        self.assertFalse((self.ctrl.online_dir/('a'*32+'.json')).exists())
        for ident in ('b','c','d'):self.assertTrue((self.ctrl.online_dir/(ident*32+'.json')).exists())
    async def test_reconcile_old_submitted_requests_respects_server_status(self):
        self.ctrl.package_directory=self.path/'pairs';main.ensure_private_directory(self.ctrl.package_directory);now=int(time.time());items={}
        for digit in ('a','b','c'):
            key=Ed25519PrivateKey.generate();public=key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
            body={'request_id':digit*32,'server_id':'S1','a_public':list(public),'message':''}
            items[digit]=json.loads((await self.ctrl.online_begin(Request('','',body))).body)
            pending=self.ctrl.online_pending(body['request_id']);pending.update(submitted=True,last_attempt=now-86401);self.ctrl.replace_online_file(self.ctrl.online_dir/(body['request_id']+'.json'),pending)
        async def lookup(_,payload):
            if payload['request_id'].startswith('a'):return {'type':'online_status','status':'approved'}
            if payload['request_id'].startswith('b'):return {'type':'online_status','status':'expired'}
            raise main.web.HTTPBadGateway()
        self.ctrl.server_message=lookup;await self.ctrl.reconcile_old_online(now)
        self.assertFalse((self.ctrl.online_dir/('a'*32+'.json')).exists());self.assertTrue((self.ctrl.online_receipts/('a'*32+'.json')).exists())
        self.assertIn(items['a']['pair_id'],self.ctrl.pairs)
        self.assertFalse((self.ctrl.online_dir/('b'*32+'.json')).exists());self.assertNotIn(items['b']['pair_id'],self.ctrl.pairs)
        self.assertTrue((self.ctrl.online_dir/('c'*32+'.json')).exists())
    async def test_offline_requests_do_not_starve_other_reconciliation(self):
        self.ctrl.package_directory=self.path/'pairs';main.ensure_private_directory(self.ctrl.package_directory);now=int(time.time())
        for digit in ('a','b','c','d','e'):
            key=Ed25519PrivateKey.generate();public=key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
            body={'request_id':digit*32,'server_id':'S1','a_public':list(public),'message':''};await self.ctrl.online_begin(Request('','',body))
            pending=self.ctrl.online_pending(body['request_id']);pending.update(submitted=True,last_attempt=now-86401);self.ctrl.replace_online_file(self.ctrl.online_dir/(body['request_id']+'.json'),pending)
        async def lookup(_,payload):
            if payload['request_id'].startswith('e'):return {'type':'online_status','status':'expired'}
            raise main.web.HTTPBadGateway()
        self.ctrl.server_message=lookup;await self.ctrl.reconcile_old_online(now);self.assertTrue((self.ctrl.online_dir/('e'*32+'.json')).exists())
        await self.ctrl.reconcile_old_online(now);self.assertFalse((self.ctrl.online_dir/('e'*32+'.json')).exists())
    async def pause(self):
        for _ in range(100):
            if self.room.challenge:return
            await asyncio.sleep(.01)
        self.fail('challenge timeout')
    async def test_queue_fifo_expiry_and_no_request_before_full(self):
        r=self.room;await self.ctrl.intent(Request('room',r.tokens[0],{'server_id':'S1','pair_id':'pair'}));self.assertEqual(self.calls,[])
        r.prepared[0]=(self.deck,'hash');r.tokens[1]='second';r.prepared[1]=(self.deck,'hash');self.ctrl.schedule_room(r);await self.pause()
        self.assertEqual([x['type'] for x in self.calls],['server_info'])
        old=r.challenge;r.challenge_deadline=time.monotonic()-1
        with self.assertRaises(main.web.HTTPConflict):await self.ctrl.sign_intent(Request('room',r.tokens[0],{}))
        await self.ctrl.intent(Request('room',r.tokens[0],{'server_id':'S1','pair_id':'pair'}))
        self.ctrl.retry_seconds=1
        reaper=asyncio.create_task(self.ctrl.reap())
        try:
            for _ in range(200):
                if r.challenge and r.challenge['request_id']!=old['request_id']:break
                await asyncio.sleep(.01)
        finally:
            reaper.cancel()
            try:await reaper
            except asyncio.CancelledError:pass
        self.assertIsNotNone(r.challenge)
        self.assertNotEqual(old['request_id'],r.challenge['request_id'])
    async def test_late_result_after_member_leave_is_cancelled(self):
        r=self.room;r.tokens[1]='second';r.prepared=[(self.deck,'hash'),(self.deck,'hash')]
        await self.ctrl.intent(Request('room',r.tokens[0],{'server_id':'S1','pair_id':'pair'}));await self.pause();c=r.challenge
        now=int(time.time());app={k:v for k,v in c.items() if k not in ('generation','battle_url')};app.update(nonce=[1]*32,issued_at=now,expires_at=now+60);app['a_signature']=list(self.key.sign(main.application_bytes(app)))
        entered=asyncio.Event();resume=asyncio.Event();original=self.ctrl.server_message
        async def slow(server,payload):
            if payload['type']=='admit_room':entered.set();await resume.wait()
            return await original(server,payload)
        self.ctrl.server_message=slow
        task=asyncio.create_task(self.ctrl.sign_intent(Request('room',r.tokens[0],app)));await entered.wait()
        await self.ctrl.leave(Request('room','second'));resume.set()
        with self.assertRaises(main.web.HTTPConflict):await task
        await asyncio.sleep(.05)
        self.assertIsNone(r.battle_id);self.assertTrue(any(x['type']=='cancel_waiting' for x in self.calls));self.assertEqual(r.generation,1)
    async def test_total_timeout_is_not_extended_by_status_polling(self):
        r=self.room;self.ctrl.room_timeout=1;self.ctrl.retry_seconds=1
        r.created=time.monotonic()-2;r.touched=time.monotonic()
        reaper=asyncio.create_task(self.ctrl.reap())
        try:
            for _ in range(200):
                if 'room' not in self.ctrl.rooms:break
                await asyncio.sleep(.01)
        finally:
            reaper.cancel()
            try:await reaper
            except asyncio.CancelledError:pass
        self.assertNotIn('room',self.ctrl.rooms)
    async def test_first_member_leaves_second_remains_and_slot_reused(self):
        r=self.room;r.tokens[1]='second';first=r.tokens[0]
        r.server_id='S1';r.battle_id='battle';r.tickets=['one','two']
        await self.ctrl.leave(Request('room',first))
        self.assertIs(self.ctrl.rooms['room'],r);self.assertEqual(r.tokens,[None,'second'])
        self.assertTrue(any(x['type']=='cancel_waiting' for x in self.calls));self.assertEqual(r.tickets,[None,None])
        response=await self.ctrl.join(Request('room',''))
        data=json.loads(response.body);self.assertEqual(data['player_slot'],1)
        self.assertEqual(r.tokens[1],'second');self.assertNotEqual(r.tokens[0],first)
    async def test_rejection_releases_reservation_and_invalidates_tickets(self):
        r=self.room;r.tokens[1]='second';r.server_id='S1';r.battle_id='battle';r.tickets=['one','two'];r.confirmations=[True,False]
        await self.ctrl.reject(Request('room','second'))
        self.assertIsNone(r.battle_id);self.assertEqual(r.tickets,[None,None]);self.assertEqual(r.confirmations,[False,False])
        self.assertTrue(any(x['type']=='cancel_waiting' for x in self.calls))
    async def test_capacity_rejection_advances_fifo_to_next_candidate(self):
        r=self.room;r.tokens[1]='second';r.prepared=[(self.deck,'hash'),(self.deck,'hash')]
        original=self.ctrl.server_message
        async def capacity(server,payload):
            if payload['type']=='admit_room':return {'type':'admission_rejected','reason':'capacity_full'}
            return await original(server,payload)
        self.ctrl.server_message=capacity
        for _ in range(2):await self.ctrl.intent(Request('room',r.tokens[0],{'server_id':'S1','pair_id':'pair'}))
        await self.pause();challenge=r.challenge;now=int(time.time())
        app={k:v for k,v in challenge.items() if k not in ('generation','battle_url')};app.update(nonce=[2]*32,issued_at=now,expires_at=now+60);app['a_signature']=list(self.key.sign(main.application_bytes(app)))
        with self.assertRaises(main.web.HTTPConflict):await self.ctrl.sign_intent(Request('room',r.tokens[0],app))
        for _ in range(100):
            if r.challenge and r.challenge['request_id']!=challenge['request_id']:break
            await asyncio.sleep(.01)
        self.assertIsNotNone(r.challenge);self.assertNotEqual(r.challenge['request_id'],challenge['request_id'])
    async def test_rejected_authorization_is_visible_and_room_can_retry(self):
        r=self.room;r.tokens[1]='second';r.prepared=[(self.deck,'hash'),(self.deck,'hash')]
        original=self.ctrl.server_message
        async def reject(server,payload):
            if payload['type']=='admit_room':return {'type':'admission_rejected','reason':'not_approved'}
            return await original(server,payload)
        self.ctrl.server_message=reject
        await self.ctrl.intent(Request('room',r.tokens[0],{'server_id':'S1','pair_id':'pair'}));await self.pause()
        c=r.challenge;now=int(time.time());app={k:v for k,v in c.items() if k not in ('generation','battle_url')}
        app.update(nonce=[7]*32,issued_at=now,expires_at=now+60);app['a_signature']=list(self.key.sign(main.application_bytes(app)))
        with self.assertRaises(main.web.HTTPConflict):await self.ctrl.sign_intent(Request('room',r.tokens[0],app))
        await asyncio.sleep(.05)
        status=json.loads((await self.ctrl.status(Request('room',r.tokens[0]))).body)
        self.assertEqual(status['application_error'],'authorization_rejected')
        self.assertFalse(status['processing']);self.assertIsNone(r.battle_id)
        self.ctrl.server_message=original
        await self.ctrl.intent(Request('room',r.tokens[0],{'server_id':'S1','pair_id':'pair'}));await self.pause()
        status=json.loads((await self.ctrl.status(Request('room',r.tokens[0]))).body)
        self.assertIsNone(status['application_error']);self.assertIsNotNone(r.challenge)
    async def test_expired_server_reservation_resets_room(self):
        r=self.room;r.tokens[1]='second';r.server_id='S1';r.battle_id='expired';r.tickets=['one','two'];r.confirmations=[True,False]
        async def absent(_server,payload):
            self.assertEqual(payload['type'],'battle_status');return {'type':'battle_not_found'}
        self.ctrl.server_message=absent;self.ctrl.retry_seconds=1
        reaper=asyncio.create_task(self.ctrl.reap())
        try:
            for _ in range(200):
                if r.battle_id is None:break
                await asyncio.sleep(.01)
        finally:
            reaper.cancel()
            try:await reaper
            except asyncio.CancelledError:pass
        self.assertIsNone(r.battle_id);self.assertEqual(r.tickets,[None,None]);self.assertEqual(r.confirmations,[False,False])
    async def test_second_member_can_submit_authorization(self):
        r=self.room;r.tokens[1]='second';r.prepared=[(self.deck,'hash'),(self.deck,'hash')]
        await self.ctrl.intent(Request('room','second',{'server_id':'S1','pair_id':'pair'}));await self.pause()
        self.assertEqual(r.challenge['player_slot'],2)
    async def test_malformed_server_info_does_not_wedge_queue(self):
        r=self.room;r.tokens[1]='second';r.prepared=[(self.deck,'hash'),(self.deck,'hash')]
        async def malformed(_server,_payload):return []
        self.ctrl.server_message=malformed
        await self.ctrl.intent(Request('room',r.tokens[0],{'server_id':'S1','pair_id':'pair'}))
        for _ in range(100):
            if not r.processing:break
            await asyncio.sleep(.01)
        self.assertFalse(r.processing);self.assertIsNone(r.challenge)
    async def test_client_config_mismatch_is_distinct_and_retryable(self):
        r=self.room;r.tokens[1]='second';r.prepared=[(self.deck,'stale'),(self.deck,'hash')]
        await self.ctrl.intent(Request('room',r.tokens[0],{'server_id':'S1','pair_id':'pair'}))
        for _ in range(100):
            if not r.processing:break
            await asyncio.sleep(.01)
        status=json.loads((await self.ctrl.status(Request('room',r.tokens[0]))).body)
        self.assertEqual(status['application_error'],'config_mismatch');self.assertIsNone(r.battle_id)
    async def test_server_errors_remain_safe_and_retryable(self):
        for reason,expected in [('invalid_time','server_unavailable'),('nonce_replay','server_unavailable'),('capacity_full','server_unavailable'),('unknown_pair','authorization_rejected'),('unsupported_level','loadout_invalid')]:
            r=main.Room('room','request','','',modern=True);self.room=r;self.ctrl.rooms['room']=r;r.tokens[1]='second';r.prepared=[(self.deck,'hash'),(self.deck,'hash')]
            async def server(_server,payload):
                if payload['type']=='server_info':return {'type':'server_info','config_hash':'hash'}
                return {'type':'admission_rejected','reason':reason}
            self.ctrl.server_message=server
            await self.ctrl.intent(Request('room',r.tokens[0],{'server_id':'S1','pair_id':'pair'}));await self.pause();c=r.challenge
            now=int(time.time());app={k:v for k,v in c.items() if k not in ('generation','battle_url')};app.update(nonce=[9]*32,issued_at=now,expires_at=now+60);app['a_signature']=list(self.key.sign(main.application_bytes(app)))
            with self.assertRaises(main.web.HTTPConflict):await self.ctrl.sign_intent(Request('room',r.tokens[0],app))
            await asyncio.sleep(.02);status=json.loads((await self.ctrl.status(Request('room',r.tokens[0]))).body)
            self.assertEqual(status['application_error'],expected);self.assertFalse(status['processing']);self.assertNotIn(reason,json.dumps(status))

if __name__=='__main__':unittest.main()
