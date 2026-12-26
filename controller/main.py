"""Room coordination; no battle state or real-time forwarding."""
import asyncio
import fcntl
import hashlib
import hmac
import json
import os
import re
import secrets
import stat
import struct
import time
from dataclasses import dataclass, field
from pathlib import Path
from aiohttp import ClientSession, ClientTimeout, web
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey, Ed25519PublicKey


SOFTWARE_VERSION = Path(__file__).with_name("VERSION").read_text().strip()

def secret_file(path,max_size=4096):
    info=os.lstat(path)
    if not stat.S_ISREG(info.st_mode) or info.st_mode & 0o077: raise ValueError('private file permissions')
    if info.st_size>max_size: raise ValueError('private file too large')
    data=Path(path).read_bytes()
    return data

def secret_text(path):
    data=secret_file(path).decode('ascii').strip()
    if len(data)!=64 or any(c not in '0123456789abcdefABCDEF' for c in data): raise ValueError('invalid secret')
    return data

def field_bytes(value):
    data=value.encode('utf8')
    if not 0<len(data)<=256: raise ValueError('identifier')
    return struct.pack('>I',len(data))+data

def application_bytes(x):
    if type(x['player_slot']) is not int or x['player_slot'] not in (1,2,3,4): raise ValueError('slot')
    digest=bytes(x['config_hash']);nonce=bytes(x['nonce'])
    if len(digest)!=32 or len(nonce)!=32 or not any(nonce): raise ValueError('digest or nonce')
    return b'CommonGround\0M5.4\0application\0v1\0'+field_bytes(x['server_id'])+field_bytes(x['room_id'])+field_bytes(x['request_id'])+bytes([x['player_slot']])+field_bytes(x['pair_id'])+digest+nonce+struct.pack('>QQ',x['issued_at'],x['expires_at'])

def controller_bytes(app,signature):
    return b'CommonGround\0M5.4\0controller-approval\0v1\0'+application_bytes(app)+signature

def revocation_bytes(x):
    nonce=bytes(x['nonce'])
    if len(nonce)!=32 or x['actor'] not in (1,2):raise ValueError('revocation')
    return b'CommonGround\0M5.4\0revocation\0v1\0'+field_bytes(x['server_id'])+field_bytes(x['pair_id'])+bytes([x['actor']])+nonce+struct.pack('>QQ',x['issued_at'],x['expires_at'])

def registration_bytes(pair,server,a,b):
    if len(a)!=32 or len(b)!=32 or a==b:raise ValueError('registration keys')
    return b'CommonGround\0M5.4\0registration\0v1\0'+field_bytes(pair)+field_bytes(server)+struct.pack('>I',1)+a+b

def online_bytes(request,message,code_hash,registration,a_signature,b_signature):
    if not isinstance(message,str) or len(message)>200 or any(not c.isprintable() for c in message) or len(code_hash)!=32 or len(a_signature)!=64 or len(b_signature)!=64:raise ValueError('online proof')
    text=message.encode('utf8')
    return b'CommonGround\0M5.13\0online\0v1\0'+field_bytes(request)+struct.pack('>I',len(text))+text+code_hash+registration+a_signature+b_signature

def loadout_bytes(value):
    if not isinstance(value,dict) or set(value)-{'cards','companions','echo'} or not {'cards','companions'}<=set(value) or value.get('echo') not in (None,'expensive_spell_caster','cheap_spell_caster','six_companion_carrier','resource_converter','teleporter','normal_attack_striker','healer','five_cost_animal_strengthener','big_animal_strengthener','three_colored','bond_strengthener','dark_caster_commander','card_order_strengthener'): raise ValueError('loadout')
    def cards(v):
        if not isinstance(v,list): raise ValueError('cards')
        out=[]
        for c in v:
            if not isinstance(c,dict) or set(c)!={'kind','level'} or not isinstance(c['kind'],str) or type(c['level']) is not int or c['level']<1 or c['level']>0xffffffff: raise ValueError('card')
            out.append({'kind':c['kind'],'level':c['level']})
        return out
    return json.dumps({'cards':cards(value['cards']),'companions':cards(value['companions']),'echo':value.get('echo')},ensure_ascii=False,separators=(',',':')).encode('utf8')

@dataclass
class Room:
    room_id:str
    request_id:str
    server_id:str
    definitions_hash:str
    tokens:list=field(default_factory=lambda:[secrets.token_hex(32),None])
    prepared:list=field(default_factory=lambda:[None,None])
    tickets:list=field(default_factory=lambda:[None,None])
    battle_id:str|None=None
    lock:asyncio.Lock=field(default_factory=asyncio.Lock)
    touched:float=field(default_factory=time.monotonic)
    created:float=field(default_factory=time.monotonic)
    modern:bool=False
    automatic:bool=False
    generation:int=0
    intents:list=field(default_factory=list)
    active_intent:dict|None=None
    allocated_intent:dict|None=None
    challenge:dict|None=None
    confirmations:list=field(default_factory=lambda:[False,False])
    processing:bool=False
    application_errors:list=field(default_factory=lambda:[None,None])
    mode:str='solo'
    duo_applications:list=field(default_factory=list)

    def __post_init__(self):
        if self.mode == 'duo':
            self.tokens=[self.tokens[0],None,None,None]
            self.prepared=[None]*4
            self.tickets=[None]*4
            self.confirmations=[False]*4
            self.application_errors=[None]*4
            self.duo_applications=[None]*4

class Controller:
    def __init__(self,config):
        self.gateway_secret=secret_text(config['controller_gateway_secret_file'])
        self.admin_secret=secret_text(config['controller_admin_secret_file'])
        if hmac.compare_digest(self.gateway_secret,self.admin_secret):raise ValueError('controller secrets must differ')
        self.state_path=Path(config['controller_state_file'])
        self.state_lock_fd=os.open(str(self.state_path)+'.lock',os.O_RDWR|os.O_CREAT|getattr(os,'O_NOFOLLOW',0),0o600)
        if os.fstat(self.state_lock_fd).st_mode&0o077:raise ValueError('unsafe controller lock permissions')
        fcntl.flock(self.state_lock_fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
        self.state=json.loads(secret_file(self.state_path,16*1024*1024))
        if set(self.state)!={'schema','disabled'} or self.state['schema']!=1 or not isinstance(self.state['disabled'],dict):raise ValueError('invalid controller state')
        self.state_failed=False
        self.policy_lock=asyncio.Lock()
        self.retry_seconds=config.get('revocation_retry_seconds',5)
        if type(self.retry_seconds) is not int or not 1<=self.retry_seconds<=60:raise ValueError('invalid retry interval')
        self.servers={key:dict(value) for key,value in config['servers'].items()};self.pairs={};self.rooms={}
        # Joint mode adapts only this machine's old management route in memory.
        local_id=os.environ.get('CG_LOCAL_SERVER_ID');old_port=os.environ.get('CG_LOCAL_BATTLE_GATEWAY_PORT');previous_port=os.environ.get('CG_LOCAL_PREVIOUS_MANAGEMENT_PORT');new_port=os.environ.get('CG_LOCAL_MANAGEMENT_PORT')
        local_battle=os.environ.get('CG_LOCAL_BATTLE_URL')
        if local_battle:
            from urllib.parse import urlsplit
            u=urlsplit(local_battle)
            try:port=u.port
            except ValueError:raise ValueError('invalid local battle URL')
            if local_id not in self.servers or u.scheme not in ('ws','wss') or not u.hostname or u.username or u.password or u.path!='/battle' or u.query or u.fragment or port==0:raise ValueError('invalid local battle URL')
            self.servers[local_id]['battle_url']=local_battle
        if local_id in self.servers and old_port and new_port:
            from urllib.parse import urlsplit
            url=urlsplit(self.servers[local_id]['management_url'])
            if url.scheme=='ws' and url.hostname in ('127.0.0.1','localhost','::1') and str(url.port) in (old_port,previous_port) and url.path=='/management':
                self.servers[local_id]['management_url']=f'ws://127.0.0.1:{int(new_port)}/management'

        self.room_timeout=config.get('room_timeout_seconds',300)
        self.signature_timeout=config.get('signature_timeout_seconds',20)
        if type(self.room_timeout) is not int or self.room_timeout<1 or type(self.signature_timeout) is not int or self.signature_timeout<1:raise ValueError('invalid room timeout')
        pairs=dict(config.get('pairs',{}))
        package_dir=config.get('pairs_directory')
        if package_dir:
            for path in sorted(Path(package_dir).iterdir()):
                if path.suffix!='.json':continue
                package=json.loads(secret_file(path,65536))
                if set(package)!={'schema','pair_id','server_id','a_public','b_private_hex'} or package['schema']!=1:raise ValueError(f'invalid authorization package: {path.name}')
                pair_id=package['pair_id']
                if not isinstance(pair_id,str) or not pair_id or pair_id in pairs:raise ValueError(f'duplicate or invalid pair: {path.name}')
                pairs[pair_id]={'a_public':package['a_public'],'b_private_hex':package['b_private_hex'],'server_id':package['server_id'],'enabled':True}
        used_keys=set()
        for pair_id,p in pairs.items():
            if not p.get('enabled',False): continue
            pub=Ed25519PublicKey.from_public_bytes(bytes.fromhex(p['a_public']))
            raw=bytes.fromhex(p['b_private_hex']) if 'b_private_hex' in p else secret_file(p['b_private_file'])
            key=Ed25519PrivateKey.from_private_bytes(raw) if len(raw)==32 else serialization.load_pem_private_key(raw,password=None)
            if not isinstance(key,Ed25519PrivateKey): raise ValueError('B is not Ed25519')
            a_bytes=pub.public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
            b_bytes=key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
            if a_bytes==b_bytes or a_bytes in used_keys or b_bytes in used_keys:raise ValueError('authorization keys must be distinct per pair')
            if p['server_id'] not in self.servers:raise ValueError('unknown pair server')
            used_keys.update((a_bytes,b_bytes))
            self.pairs[pair_id]=(pub,key,p['server_id'])
        for server in self.servers.values():server['access']=secret_text(server['management_access_file'])
        self.package_directory=Path(package_dir) if package_dir else None
        self.online_dir=self.state_path.parent/'online-pending'
        self.online_receipts=self.state_path.parent/'online-received'
        self.online_lock=asyncio.Lock()
        self.online_request_locks=[asyncio.Lock() for _ in range(64)]
        self.online_reconcile_cursor=0

    def online_pending(self,request_id):
        if not isinstance(request_id,str) or not re.fullmatch(r'[0-9a-f]{32}',request_id):raise ValueError('request id')
        path=self.online_dir/(request_id+'.json')
        return json.loads(secret_file(path,65536))

    def online_recovered(self,request_id):
        receipt=json.loads(secret_file(self.online_receipts/(request_id+'.json'),65536))
        if set(receipt)!={'schema','request_id','server_id','pair_id','a_public','message'} or receipt['schema']!=1 or receipt['request_id']!=request_id:raise ValueError('invalid receipt')
        pub,key,server=self.pairs[receipt['pair_id']]
        a=pub.public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw).hex()
        if server!=receipt['server_id'] or a!=receipt['a_public']:raise ValueError('receipt mismatch')
        private=key.private_bytes(serialization.Encoding.Raw,serialization.PrivateFormat.Raw,serialization.NoEncryption())
        return {**receipt,'b_private_hex':private.hex()}

    def record_online_receipt(self,pending):
        receipt={k:pending[k] for k in ('schema','request_id','server_id','pair_id','a_public','message')}
        self.online_receipts.mkdir(mode=0o700,exist_ok=True)
        info=os.lstat(self.online_receipts)
        if not stat.S_ISDIR(info.st_mode) or info.st_mode&0o077:raise ValueError('unsafe receipt directory')
        path=self.online_receipts/(pending['request_id']+'.json')
        if path.exists():
            if json.loads(secret_file(path,65536))!=receipt:raise ValueError('receipt conflict')
        else:self.write_online_file(path,receipt)

    def write_online_file(self,path,value):
        raw=json.dumps(value,separators=(',',':')).encode()
        descriptor=os.open(path,os.O_WRONLY|os.O_CREAT|os.O_EXCL|getattr(os,'O_NOFOLLOW',0),0o600)
        with os.fdopen(descriptor,'wb') as output:output.write(raw);output.flush();os.fsync(output.fileno())
        descriptor=os.open(path.parent,os.O_RDONLY)
        try:os.fsync(descriptor)
        finally:os.close(descriptor)

    def replace_online_file(self,path,value):
        temporary=self.online_dir/('.pending-'+secrets.token_hex(16)+'.tmp')
        try:
            self.write_online_file(temporary,value);os.replace(temporary,path)
            fd=os.open(self.online_dir,os.O_RDONLY)
            try:os.fsync(fd)
            finally:os.close(fd)
        finally:temporary.unlink(missing_ok=True)

    def prune_unsubmitted_online(self,now):
        # Only Controller-created, never-submitted drafts are eligible. Older
        # formats and anything that may have reached Server remain recoverable.
        for path in self.online_dir.glob('*.json'):
            if not re.fullmatch(r'[0-9a-f]{32}\.json',path.name):continue
            try:
                value=json.loads(secret_file(path,65536));created=value.get('created')
                if value.get('schema')==1 and value.get('request_id')==path.stem and value.get('submitted') is False and type(created) is int and 0<=created<=now-86400:path.unlink()
            except (OSError,ValueError,TypeError):continue

    async def install_online_pair(self,pending):
        server=pending['server_id'];pair=pending['pair_id'];a=bytes.fromhex(pending['a_public'])
        key=Ed25519PrivateKey.from_private_bytes(bytes.fromhex(pending['b_private_hex']))
        b=key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
        if self.package_directory is None:raise ValueError('online storage unavailable')
        async with self.online_lock:
            for other,(pub,other_key,_) in self.pairs.items():
                old_a=pub.public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
                old_b=other_key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
                if other!=pair and (a in (old_a,old_b) or b in (old_a,old_b)):raise ValueError('key reused')
            package={'schema':1,'pair_id':pair,'server_id':server,'a_public':a.hex(),'b_private_hex':pending['b_private_hex']}
            target=self.package_directory/(pair+'.json')
            if target.exists():
                if json.loads(secret_file(target,65536))!=package:raise ValueError('package conflict')
            else:self.write_online_file(target,package)
            self.pairs[pair]=(Ed25519PublicKey.from_public_bytes(a),key,server)

    async def online_servers(self,request):
        return web.json_response({'servers':[{'id':server,'name':server[:12]} for server in self.servers]})

    async def online_begin(self,request):
        data=await request.json()
        try:
            if set(data)!={'request_id','server_id','a_public','message'}:raise ValueError('fields')
            ident=data['request_id'];server=data['server_id'];message=data['message'];a=bytes(data['a_public'])
            if not isinstance(ident,str) or not re.fullmatch(r'[0-9a-f]{32}',ident) or server not in self.servers or len(a)!=32 or not isinstance(message,str) or len(message)>200 or any(not c.isprintable() for c in message):raise ValueError('request')
            Ed25519PublicKey.from_public_bytes(a)
            if self.package_directory is None:raise ValueError('online storage unavailable')
            async with self.online_lock:
                self.online_dir.mkdir(mode=0o700,exist_ok=True)
                info=os.lstat(self.online_dir)
                if not stat.S_ISDIR(info.st_mode) or info.st_mode&0o077:raise ValueError('unsafe pending directory')
                path=self.online_dir/(ident+'.json')
                if path.exists():
                    pending=self.online_pending(ident)
                    if pending['server_id']!=server or pending['a_public']!=a.hex() or pending['message']!=message:raise ValueError('request conflict')
                else:
                    self.prune_unsubmitted_online(int(time.time()))
                    if len(list(self.online_dir.glob('*.json')))>=256:raise ValueError('pending capacity')
                    key=Ed25519PrivateKey.generate();pair=secrets.token_hex(16)
                    private=key.private_bytes(serialization.Encoding.Raw,serialization.PrivateFormat.Raw,serialization.NoEncryption())
                    pending={'schema':1,'request_id':ident,'server_id':server,'pair_id':pair,'a_public':a.hex(),'b_private_hex':private.hex(),'message':message,'created':int(time.time()),'submitted':False}
                    self.write_online_file(path,pending)
                key=Ed25519PrivateKey.from_private_bytes(bytes.fromhex(pending['b_private_hex']))
                b=key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
                signature=key.sign(registration_bytes(pending['pair_id'],server,a,b))
            return web.json_response({'request_id':ident,'server_id':server,'server_url':self.servers[server]['battle_url'],'pair_id':pending['pair_id'],'a_public':list(a),'b_public':list(b),'b_signature':list(signature)})
        except (ValueError,KeyError,TypeError,OSError) as error:raise web.HTTPBadRequest(text='invalid online request') from error

    async def online_complete(self,request):
        data=await request.json()
        ident=data.get('request_id') if isinstance(data,dict) else None
        if not isinstance(ident,str) or not re.fullmatch(r'[0-9a-f]{32}',ident):raise web.HTTPBadRequest(text='invalid online authorization')
        async with self.online_request_locks[int(ident[:8],16)%len(self.online_request_locks)]:
            return await self._online_complete(data)

    async def _online_complete(self,data):
        try:
            if set(data) not in ({'request_id','a_signature','proof','code'},{'request_id','a_signature','proof','code','received_signature'}):raise ValueError('fields')
            ident=data['request_id']
            try:pending=self.online_pending(ident)
            except FileNotFoundError:
                try:pending=self.online_recovered(ident)
                except (FileNotFoundError,KeyError):return web.json_response({'status':'rejected'})
            if pending.get('schema')!=1 or pending.get('request_id')!=ident:raise ValueError('pending')
            server=pending['server_id'];pair=pending['pair_id'];a=bytes.fromhex(pending['a_public'])
            key=Ed25519PrivateKey.from_private_bytes(bytes.fromhex(pending['b_private_hex']));b=key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
            a_signature=bytes(data['a_signature']);proof=bytes(data['proof']);base=registration_bytes(pair,server,a,b);b_signature=key.sign(base)
            Ed25519PublicKey.from_public_bytes(a).verify(a_signature,base)
            raw_code=data['code']
            if raw_code is None:code=None;code_hash=bytes(32)
            elif isinstance(raw_code,str) and re.fullmatch(r'[0-9a-fA-F]{64}',raw_code):code=bytes.fromhex(raw_code);code_hash=hashlib.sha256(code).digest()
            else:raise ValueError('code')
            Ed25519PublicKey.from_public_bytes(a).verify(proof,online_bytes(ident,pending['message'],code_hash,base,a_signature,b_signature))
            if 'received_signature' in data:
                Ed25519PublicKey.from_public_bytes(a).verify(bytes(data['received_signature']),b'CommonGround\0M5.13\0received\0v1\0'+field_bytes(ident)+field_bytes(pair))
            registration={'pair_id':pair,'server_id':server,'version':1,'a_public':list(a),'b_public':list(b),'a_signature':list(a_signature),'b_signature':list(b_signature)}
            if 'submitted' in pending:
                async with self.online_lock:
                    current=self.online_pending(ident)
                    if current!=pending:raise ValueError('pending changed')
                    pending['submitted']=True;pending['last_attempt']=int(time.time());self.replace_online_file(self.online_dir/(ident+'.json'),pending)
            payload={'type':'redeem_code' if code is not None else 'online_submit','request_id':ident,'registration':registration,'message':pending['message'],'proof':list(proof)}
            if code is not None:payload['code']=list(code)
            result=await self.server_message(self.servers[server],payload)
            if not isinstance(result,dict):raise ValueError('server response')
            if result.get('type')=='code_redeemed':status='approved'
            elif result.get('type')=='online_status' and result.get('status') in ('pending','approved','rejected','expired'):status=result['status']
            else:status='rejected'
            if status=='approved':
                await self.install_online_pair(pending)
                if 'received_signature' in data:
                    self.record_online_receipt(pending)
                    (self.online_dir/(ident+'.json')).unlink(missing_ok=True)
            elif status=='rejected' and result.get('type') in ('code_rejected','online_status'):
                (self.online_dir/(ident+'.json')).unlink(missing_ok=True)
            return web.json_response({'status':status})
        except web.HTTPException:raise
        except Exception as error:raise web.HTTPBadRequest(text='invalid online authorization') from error

    async def online_status(self,request):
        data=await request.json()
        ident=data.get('request_id') if isinstance(data,dict) else None
        if not isinstance(ident,str) or not re.fullmatch(r'[0-9a-f]{32}',ident):raise web.HTTPBadRequest(text='invalid online authorization')
        async with self.online_request_locks[int(ident[:8],16)%len(self.online_request_locks)]:
            return await self._online_status(data)

    async def reconcile_old_online(self,now):
        if not self.online_dir.exists():return
        candidates=[]
        for path in self.online_dir.glob('*.json'):
            if not re.fullmatch(r'[0-9a-f]{32}\.json',path.name):continue
            try:
                value=self.online_pending(path.stem);last=value.get('last_attempt')
                if value.get('submitted') is True and type(last) is int and 0<=last<=now-86400:candidates.append((last,path.stem))
            except (OSError,ValueError,TypeError):continue
        candidates.sort()
        if not candidates:return
        start=self.online_reconcile_cursor%len(candidates)
        batch=(candidates[start:]+candidates[:start])[:4]
        self.online_reconcile_cursor=(start+len(batch))%len(candidates)
        for _,ident in batch:
            async with self.online_request_locks[int(ident[:8],16)%len(self.online_request_locks)]:
                try:
                    pending=self.online_pending(ident);last=pending.get('last_attempt')
                    if pending.get('submitted') is not True or type(last) is not int or not 0<=last<=now-86400:continue
                    result=await self.server_message(self.servers[pending['server_id']],{'type':'online_status','request_id':ident,'pair_id':pending['pair_id']})
                    if not isinstance(result,dict) or result.get('type')!='online_status':continue
                    if result.get('status')=='approved':
                        await self.install_online_pair(pending);self.record_online_receipt(pending)
                    elif result.get('status') not in ('rejected','expired'):continue
                    (self.online_dir/(ident+'.json')).unlink(missing_ok=True)
                except (web.HTTPException,OSError,ValueError,KeyError,TypeError):continue

    async def _online_status(self,data):
        try:
            if set(data)!={'request_id'}:raise ValueError('fields')
            try:pending=self.online_pending(data['request_id'])
            except FileNotFoundError:return web.json_response({'status':'rejected'})
            result=await self.server_message(self.servers[pending['server_id']],{'type':'online_status','request_id':data['request_id'],'pair_id':pending['pair_id']})
            if not isinstance(result,dict) or result.get('type')!='online_status' or result.get('status') not in ('pending','approved','rejected','expired'):raise ValueError('response')
            if result['status']=='approved':await self.install_online_pair(pending)
            elif result['status']=='rejected':(self.online_dir/(data['request_id']+'.json')).unlink(missing_ok=True)
            return web.json_response({'status':result['status']})
        except web.HTTPException:raise
        except Exception as error:raise web.HTTPBadRequest(text='invalid online authorization') from error

    def slot(self,request,room):
        auth=request.headers.get('Authorization','')
        if not auth.startswith('Bearer '): raise web.HTTPUnauthorized()
        token=auth[7:]
        for i,value in enumerate(room.tokens):
            if value and hmac.compare_digest(value,token):
                room.touched=time.monotonic()
                return i
        raise web.HTTPUnauthorized()
    def room(self,request):
        room=self.rooms.get(request.match_info['room'])
        if not room: raise web.HTTPNotFound()
        return room
    def validate(self,room,slot,loadout,app):
        try:
            if self.state_failed:raise ValueError('authorization state unavailable')
            required={'server_id','room_id','request_id','player_slot','pair_id','config_hash','nonce','issued_at','expires_at','a_signature'}
            if not isinstance(app,dict) or set(app)!=required: raise ValueError('application')
            if app['server_id']!=room.server_id or app['room_id']!=room.room_id or app['request_id']!=room.request_id or app['player_slot']!=slot+1: raise ValueError('binding')
            pub,key,server=self.pairs[app['pair_id']]
            if app['pair_id'] in self.state['disabled']:raise ValueError('pair revoked')
            if server!=room.server_id: raise ValueError('server')
            now=int(time.time())
            if type(app['issued_at']) is not int or type(app['expires_at']) is not int or app['issued_at']>now or now>=app['expires_at'] or app['expires_at']-app['issued_at']>120: raise ValueError('expiry')
            if bytes(app['config_hash'])!=hashlib.sha256(loadout_bytes(loadout)).digest(): raise ValueError('loadout hash')
            signature=bytes(app['a_signature'])
            if len(signature)!=64: raise ValueError('signature')
            pub.verify(signature,application_bytes(app))
            return key
        except Exception as e: raise web.HTTPBadRequest(text='invalid signed player configuration') from e

    def save_state(self):
        temp=self.state_path.parent/('.cg-controller-'+secrets.token_hex(12)+'.tmp')
        try:
            fd=os.open(temp,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
            with os.fdopen(fd,'wb') as out:out.write(json.dumps(self.state,separators=(',',':')).encode());out.flush();os.fsync(out.fileno())
            os.replace(temp,self.state_path)
            fd=os.open(self.state_path.parent,os.O_RDONLY)
            try:os.fsync(fd)
            finally:os.close(fd)
        except Exception:
            self.state_failed=True
            try:temp.unlink(missing_ok=True)
            finally:raise

    def make_b_revocation(self,pair):
        _,key,server=self.pairs[pair];now=int(time.time())
        record={'type':'revoke_pair','server_id':server,'pair_id':pair,'actor':2,'nonce':list(secrets.token_bytes(32)),'issued_at':now,'expires_at':now+120}
        record['signature']=list(key.sign(revocation_bytes(record)));return record

    async def sync_revocation(self,pair):
        async with self.policy_lock:
            item=self.state['disabled'].get(pair)
            if not item or item['confirmed']:return
            if int(time.time())>=item['record']['expires_at']:
                if item['record']['actor']!=2:return
                item['record']=self.make_b_revocation(pair);self.save_state()
            record=dict(item['record'])
        try:reply=await self.server_message(self.servers[record['server_id']],record)
        except web.HTTPException:return
        if reply.get('type')=='revocation_confirmed' and reply.get('pair_id')==pair and reply.get('server_id')==record['server_id']:
            async with self.policy_lock:
                current=self.state['disabled'].get(pair)
                if current and current['record']==record:current['confirmed']=True;self.save_state()

    async def admin_revoke(self,request):
        if self.state_failed:raise web.HTTPServiceUnavailable(text='authorization state unavailable')
        header=request.headers.get('Authorization','')
        if not hmac.compare_digest(header,'Bearer '+self.admin_secret):raise web.HTTPForbidden()
        pair=request.match_info['pair']
        if pair not in self.pairs:raise web.HTTPNotFound()
        async with self.policy_lock:
            current=self.state['disabled'].get(pair)
            if not current or (not current['confirmed'] and int(time.time())>=current['record']['expires_at']):
                self.state['disabled'][pair]={'record':self.make_b_revocation(pair),'confirmed':False}
                self.save_state()
        await self.sync_revocation(pair)
        return web.json_response({'disabled':True,'server_confirmed':self.state['disabled'][pair]['confirmed']})

    async def player_revoke(self,request):
        if self.state_failed:raise web.HTTPServiceUnavailable(text='authorization state unavailable')
        room=self.room(request);self.slot(request,room);record=await request.json()
        if record.get('server_id')!=room.server_id:raise web.HTTPBadRequest(text='invalid revocation')
        return await self.accept_player_revocation(record)

    async def global_revoke(self,request):
        if self.state_failed:raise web.HTTPServiceUnavailable(text='authorization state unavailable')
        return await self.accept_player_revocation(await request.json())

    async def accept_player_revocation(self,record):
        try:
            if set(record)!={'type','server_id','pair_id','actor','nonce','issued_at','expires_at','signature'} or record['type']!='revoke_pair' or type(record['actor']) is not int or record['actor']!=1:raise ValueError('record')
            pair=record['pair_id'];pub,_,server=self.pairs[pair];now=int(time.time())
            if server!=record['server_id'] or type(record['issued_at']) is not int or type(record['expires_at']) is not int or record['issued_at']>now or now>=record['expires_at'] or record['expires_at']-record['issued_at']>120:raise ValueError('expiry')
            pub.verify(bytes(record['signature']),revocation_bytes(record))
        except Exception as e:raise web.HTTPBadRequest(text='invalid revocation') from e
        async with self.policy_lock:
            current=self.state['disabled'].get(pair)
            if not current or not current['confirmed']:
                self.state['disabled'][pair]={'record':record,'confirmed':False};self.save_state()
        await self.sync_revocation(pair)
        return web.json_response({'disabled':True,'server_confirmed':self.state['disabled'][pair]['confirmed']})

    async def server_message(self,server,payload):
        try:
            async with ClientSession(timeout=ClientTimeout(total=10)) as session:
                async with session.ws_connect(server['management_url'],headers={'Authorization':'Bearer '+server['access']},max_msg_size=65536) as ws:
                    await ws.send_json(payload);reply=await ws.receive_json()
                    if payload.get('type')=='server_info' and (not isinstance(reply,dict) or reply.get('software_version')!=SOFTWARE_VERSION):
                        raise web.HTTPConflict(text='software version mismatch')
                    return reply
        except web.HTTPException:raise
        except Exception as e:raise web.HTTPBadGateway(text='server gateway unavailable') from e

    async def cancel_reservation(self,server_id,battle_id):
        try:
            reply=await self.server_message(self.servers[server_id],{'type':'cancel_waiting','battle_id':battle_id})
            return isinstance(reply,dict) and reply.get('type')=='cancel_result' and (reply.get('cancelled') is True or reply.get('absent') is True)
        except (web.HTTPException,KeyError):return False

    async def cancel_late_reservation(self,server_id,battle_id):
        # A late reply can arrive while the gateway is briefly unavailable.
        # Server waiting reservations also have their own independent timeout.
        deadline=time.monotonic()+60
        while time.monotonic()<deadline:
            if await self.cancel_reservation(server_id,battle_id):return
            await asyncio.sleep(1)

    def schedule_room(self,room):
        if room.mode=='duo' and room.modern:
            if self.rooms.get(room.room_id) is room and not room.processing and not room.battle_id and all(room.tokens) and all(room.prepared) and len({i['slot'] for i in room.intents})==4:
                room.processing=True
                asyncio.create_task(self.advance_duo(room,room.generation))
            return
        if self.rooms.get(room.room_id) is room and not room.processing and not room.battle_id and all(room.tokens) and all(room.prepared) and room.intents:
            room.processing=True
            asyncio.create_task(self.advance_room(room,room.generation))

    async def advance_duo(self,room,generation):
        async with room.lock:
            if room.generation!=generation or room.battle_id or not all(room.tokens) or not all(room.prepared):return
            intents={i['slot']:i for i in room.intents}
            if len(intents)!=4:
                room.processing=False;return
            unsigned=next((i for i in range(4) if room.duo_applications[i] is None),None)
            if unsigned is None:
                room.processing=False;return
            intent=intents[unsigned]
            hashes=[item[1] for item in room.prepared]
        try:
            info=await self.server_message(self.servers[intent['server_id']],{'type':'server_info'})
            if not isinstance(info,dict) or info.get('type')!='server_info':raise ValueError('server info')
            if any(h!=info.get('config_hash') for h in hashes):
                async with room.lock:
                    if room.generation==generation:
                        room.application_errors=["config_mismatch"]*4;room.processing=False
                return
            async with room.lock:
                if room.generation!=generation:return
                room.server_id=intent['server_id']
                room.active_intent=intent
                room.challenge={'server_id':intent['server_id'],'room_id':room.room_id,'request_id':room.request_id,'player_slot':unsigned+1,'pair_id':intent['pair_id'],'config_hash':list(hashlib.sha256(loadout_bytes(room.prepared[unsigned][0])).digest()),'generation':generation,'battle_url':self.servers[intent['server_id']]['battle_url']}
                room.challenge_deadline=time.monotonic()+self.signature_timeout
        except (web.HTTPException,KeyError,ValueError):
            async with room.lock:
                if room.generation==generation:
                    room.application_errors[unsigned]='server_unavailable';room.processing=False

    async def advance_room(self,room,generation):
        while True:
            async with room.lock:
                if room.generation!=generation or not all(room.tokens) or not all(room.prepared) or room.battle_id:
                    return
                if not room.intents:
                    room.processing=False;room.active_intent=None;return
                intent=room.intents.pop(0);room.active_intent=intent
                loadouts=[item[0] for item in room.prepared]
                hashes=[item[1] for item in room.prepared]
            try:
                info=await self.server_message(self.servers[intent['server_id']],{'type':'server_info'})
                if not isinstance(info,dict) or info.get('type')!='server_info':
                    async with room.lock:
                        if room.generation==generation:room.application_errors[intent['slot']]='server_unavailable'
                    continue
                if any(h!=info.get('config_hash') for h in hashes):
                    print('[admission] rejected: client_config_mismatch',flush=True)
                    async with room.lock:
                        if room.generation==generation:room.application_errors[intent['slot']]='config_mismatch'
                    continue
                digest=hashlib.sha256(b'['+b','.join(loadout_bytes(x) for x in loadouts)+b']').digest()
                async with room.lock:
                    if room.generation!=generation:return
                    room.request_id=secrets.token_hex(16)
                    room.challenge={'server_id':intent['server_id'],'room_id':room.room_id,'request_id':room.request_id,'player_slot':intent['slot']+1,'pair_id':intent['pair_id'],'config_hash':list(digest),'generation':generation,'battle_url':self.servers[intent['server_id']]['battle_url']}
                    room.challenge_deadline=time.monotonic()+self.signature_timeout
                return
            except (web.HTTPException,KeyError,ValueError):
                async with room.lock:
                    if room.generation==generation:room.application_errors[intent['slot']]='server_unavailable'
                continue

    async def intent(self,request):
        room=self.room(request);slot=self.slot(request,room);data=await request.json()
        async with room.lock:
            if self.rooms.get(room.room_id) is not room:raise web.HTTPNotFound()
            slot=self.slot(request,room)
            if not room.modern or room.battle_id:raise web.HTTPConflict(text='room unavailable')
            server=data.get('server_id');pair=data.get('pair_id')
            if server not in self.servers or not isinstance(pair,str) or not pair or len(pair)>256:raise web.HTTPBadRequest(text='invalid intent')
            candidate={'server_id':server,'pair_id':pair,'slot':slot}
            if room.mode=='duo':
                if any(i['slot']!=slot and i['server_id']!=server for i in room.intents):raise web.HTTPConflict(text='duo requires the same server')
                if any(i['slot']==slot and i!=candidate for i in room.intents):
                    if room.prepared[slot] or room.processing:raise web.HTTPConflict(text='cancel readiness before changing authorization')
                    room.intents=[i for i in room.intents if i['slot']!=slot]
                if candidate in room.intents:
                    room.application_errors[slot]=None;self.schedule_room(room)
                    return web.json_response({'queued':True})
            if room.automatic and (candidate==room.active_intent or candidate in room.intents):return web.json_response({'queued':True})
            if len(room.intents)>=32:raise web.HTTPTooManyRequests(text='intent queue full')
            room.application_errors[slot]=None
            room.intents.append(candidate)
        self.schedule_room(room)
        return web.json_response({'queued':True})

    async def sign_intent(self,request):
        room=self.room(request);slot=self.slot(request,room);app=await request.json()
        if room.mode=='duo':return await self.sign_duo(room,request,slot,app)
        async with room.lock:
            if self.rooms.get(room.room_id) is not room:raise web.HTTPNotFound()
            slot=self.slot(request,room)
            intent=room.active_intent;challenge=room.challenge;generation=room.generation
            if not room.modern or not intent or intent['slot']!=slot or not challenge or time.monotonic()>=room.challenge_deadline:raise web.HTTPConflict(text='no active challenge')
            try:
                if any(app.get(k)!=v for k,v in challenge.items() if k not in ('generation','battle_url')):raise ValueError('challenge mismatch')
                if set(app)!={'server_id','room_id','request_id','player_slot','pair_id','config_hash','nonce','issued_at','expires_at','a_signature'}:raise ValueError('fields')
                pub,key,server=self.pairs[app['pair_id']]
                if app['pair_id'] in self.state['disabled'] or server!=intent['server_id'] or self.state_failed:raise ValueError('disabled')
                now=int(time.time())
                if type(app['issued_at']) is not int or type(app['expires_at']) is not int or app['issued_at']>now or now>=app['expires_at'] or app['expires_at']-app['issued_at']>120:raise ValueError('expiry')
                signature=bytes(app['a_signature']);pub.verify(signature,application_bytes(app))
                application=dict(app);application['b_signature']=list(key.sign(controller_bytes(app,signature)))
                loadouts=[item[0] for item in room.prepared];room.challenge=None
            except Exception as e:
                room.application_errors[slot]='authorization_rejected'
                print('[admission] rejected: controller_application_invalid',flush=True)
                room.challenge=None;room.active_intent=None;room.processing=False;self.schedule_room(room)
                raise web.HTTPBadRequest(text='invalid signed room authorization') from e
        try:
            result=await self.server_message(self.servers[intent['server_id']],{'type':'admit_room','loadouts':loadouts,'application':application})
        except web.HTTPException:
            print('[admission] rejected: server_unreachable',flush=True);result={}
        if not isinstance(result,dict):result={}
        async with room.lock:
            if room.generation!=generation:
                if result.get('type')=='battle_admitted' and isinstance(result.get('battle_id'),str):asyncio.create_task(self.cancel_late_reservation(intent['server_id'],result['battle_id']))
                raise web.HTTPConflict(text='room membership changed')
            if result.get('type')!='battle_admitted' or not isinstance(result.get('battle_id'),str) or not isinstance(result.get('tickets'),list) or len(result['tickets'])!=2 or any(not isinstance(t,str) for t in result['tickets']):
                if result.get('type')=='battle_admitted' and isinstance(result.get('battle_id'),str):asyncio.create_task(self.cancel_late_reservation(intent['server_id'],result['battle_id']))
                reason=result.get('reason')
                safe_reasons={'not_approved','unknown_pair','package_not_enabled','server_mismatch','pair_mismatch','invalid_time','invalid_nonce','invalid_application_signature','nonce_replay','config_mismatch','request_conflict','clock_rollback','ledger_unavailable','capacity_full','deck_requires_eight_cards','too_many_companions','unsupported_echo','duplicate_card','unknown_card','invalid_category','unsupported_level'}
                if isinstance(reason,str) and reason in safe_reasons:print(f'[admission] request={room.request_id[:8]} rejected: {reason}',flush=True)
                if isinstance(reason,str) and reason in {'deck_requires_eight_cards','too_many_companions','unsupported_echo','duplicate_card','unknown_card','invalid_category','unsupported_level'}:room.application_errors[slot]='loadout_invalid'
                elif isinstance(reason,str) and reason in {'not_approved','unknown_pair','package_not_enabled','pair_mismatch','invalid_application_signature'}:room.application_errors[slot]='authorization_rejected'
                else:room.application_errors[slot]='server_unavailable'
                room.active_intent=None;room.processing=False;self.schedule_room(room)
                raise web.HTTPConflict(text='server rejected authorization')
            room.server_id=intent['server_id'];room.battle_id=result['battle_id'];room.tickets=result['tickets'];room.confirmations=[False,False];room.application_errors=[None,None];room.processing=False;room.allocated_intent=intent;room.active_intent=None
            return web.json_response({'allocated':True})

    async def sign_duo(self,room,request,slot,app):
        async with room.lock:
            if self.rooms.get(room.room_id) is not room:raise web.HTTPNotFound()
            slot=self.slot(request,room);intent=room.active_intent;challenge=room.challenge;generation=room.generation
            if not room.modern or not intent or intent['slot']!=slot or not challenge or time.monotonic()>=room.challenge_deadline:raise web.HTTPConflict(text='no active challenge')
            try:
                if any(app.get(k)!=v for k,v in challenge.items() if k not in ('generation','battle_url')):raise ValueError('challenge mismatch')
                key=self.validate(room,slot,room.prepared[slot][0],app)
                signed=dict(app);signed['b_signature']=list(key.sign(controller_bytes(app,bytes(app['a_signature']))))
            except Exception as error:
                room.application_errors[slot]='authorization_rejected';room.challenge=None;room.active_intent=None;room.processing=False
                raise web.HTTPBadRequest(text='invalid signed player configuration') from error
            room.duo_applications[slot]=signed;room.challenge=None;room.active_intent=None
            if not all(room.duo_applications):
                room.processing=False;self.schedule_room(room)
                return web.json_response({'allocated':False})
            loadouts=[item[0] for item in room.prepared];applications=list(room.duo_applications);server_id=intent['server_id']
        try:result=await self.server_message(self.servers[server_id],{'type':'admit_duo','loadouts':loadouts,'applications':applications})
        except web.HTTPException:result={}
        async with room.lock:
            if room.generation!=generation:
                if isinstance(result,dict) and result.get('type')=='battle_admitted' and isinstance(result.get('battle_id'),str):asyncio.create_task(self.cancel_late_reservation(server_id,result['battle_id']))
                raise web.HTTPConflict(text='room membership changed')
            if not isinstance(result,dict) or result.get('type')!='battle_admitted' or not isinstance(result.get('battle_id'),str) or not isinstance(result.get('tickets'),list) or len(result['tickets'])!=4 or any(not isinstance(t,str) for t in result['tickets']):
                if isinstance(result,dict) and result.get('type')=='battle_admitted' and isinstance(result.get('battle_id'),str):asyncio.create_task(self.cancel_late_reservation(server_id,result['battle_id']))
                room.application_errors[slot]='authorization_rejected';room.processing=False;room.duo_applications=[None]*4;room.request_id=secrets.token_hex(16)
                raise web.HTTPConflict(text='server rejected authorization')
            room.server_id=server_id;room.battle_id=result['battle_id'];room.tickets=result['tickets'];room.confirmations=[False]*4;room.application_errors=[None]*4;room.processing=False
            return web.json_response({'allocated':True})

    async def confirm(self,request):
        room=self.room(request);slot=self.slot(request,room)
        async with room.lock:
            if not room.modern or not room.battle_id:raise web.HTTPConflict(text='battle not allocated')
            room.confirmations[slot]=True
            return web.json_response({'confirmed':True,'both_confirmed':all(room.confirmations)})

    async def reject(self,request):
        room=self.room(request);self.slot(request,room)
        async with room.lock:
            if not room.modern or not room.battle_id:raise web.HTTPConflict(text='battle not allocated')
            if not await self.cancel_reservation(room.server_id,room.battle_id):raise web.HTTPConflict(text='battle already started or reservation unavailable')
            room.generation+=1;room.request_id=secrets.token_hex(16);room.battle_id=None;room.server_id='';room.tickets=[None]*len(room.tokens)
            room.confirmations=[False]*len(room.tokens);room.duo_applications=[None]*len(room.tokens) if room.mode=='duo' else [];room.active_intent=None;room.allocated_intent=None;room.challenge=None;room.processing=False
            self.schedule_room(room)
            return web.json_response({'rejected':True})

    async def create(self,request):
        data=await request.json();server_id=data.get('server_id')
        mode=data.get('mode','solo')
        if mode not in ('solo','duo'):raise web.HTTPBadRequest(text='invalid room mode')
        if server_id is None:
            if 'automatic' in data and type(data['automatic']) is not bool:raise web.HTTPBadRequest(text='invalid room mode')
            if len(self.rooms)>=1024:raise web.HTTPServiceUnavailable(text='room capacity')
            room=Room(secrets.token_hex(16),secrets.token_hex(16),'','',modern=True,automatic=data.get('automatic',False),mode=mode)
            self.rooms[room.room_id]=room
            return web.json_response({'room_id':room.room_id,'request_id':room.request_id,'player_slot':1,'token':room.tokens[0],**({'mode':'duo'} if room.mode=='duo' else {})})
        if server_id not in self.servers: raise web.HTTPBadRequest(text='unknown server')
        if len(self.rooms)>=1024: raise web.HTTPServiceUnavailable(text='room capacity')
        info=await self.server_message(self.servers[server_id],{'type':'server_info'})
        if info.get('type')!='server_info' or not isinstance(info.get('config_hash'),str):raise web.HTTPBadGateway(text='invalid server configuration')
        room=Room(secrets.token_hex(16),secrets.token_hex(16),server_id,info['config_hash'],mode=mode);self.rooms[room.room_id]=room
        return web.json_response({'room_id':room.room_id,'request_id':room.request_id,'player_slot':1,'token':room.tokens[0],'server_id':room.server_id,'definitions_hash':room.definitions_hash})
    async def seats(self,request):
        room=self.room(request)
        async with room.lock:
            if self.rooms.get(room.room_id) is not room:raise web.HTTPNotFound()
            return web.json_response({'mode':room.mode,'occupied':[bool(token) for token in room.tokens],'available':not bool(room.battle_id)})
    async def join(self,request):
        room=self.room(request)
        try:data=await request.json()
        except (ValueError,TypeError):
            if getattr(request,'content_length',None) not in (None,0):raise web.HTTPBadRequest(text='invalid join request')
            data={}
        if not isinstance(data,dict) or set(data)-{'player_slot'}:raise web.HTTPBadRequest(text='invalid join request')
        requested=data.get('player_slot')
        if requested is not None and (type(requested) is not int or requested<2 or requested>len(room.tokens)):raise web.HTTPBadRequest(text='invalid player slot')
        async with room.lock:
            if self.rooms.get(room.room_id) is not room:raise web.HTTPNotFound()
            if room.modern:
                if room.battle_id or all(room.tokens):raise web.HTTPConflict(text='room unavailable')
                slot=requested-1 if requested is not None else room.tokens.index(None)
                if room.tokens[slot] is not None:raise web.HTTPConflict(text='player slot occupied')
                room.tokens[slot]=secrets.token_hex(32);room.touched=time.monotonic()
                return web.json_response({'room_id':room.room_id,'request_id':room.request_id,'player_slot':slot+1,'token':room.tokens[slot],**({'mode':'duo'} if room.mode=='duo' else {})})
            if room.battle_id or all(room.tokens): raise web.HTTPConflict(text='room unavailable')
            slot=requested-1 if requested is not None else room.tokens.index(None)
            if room.tokens[slot] is not None:raise web.HTTPConflict(text='player slot occupied')
            room.tokens[slot]=secrets.token_hex(32)
            room.touched=time.monotonic()
            return web.json_response({'room_id':room.room_id,'request_id':room.request_id,'player_slot':slot+1,'token':room.tokens[slot],'server_id':room.server_id,'definitions_hash':room.definitions_hash})
    async def status(self,request):
        room=self.room(request);slot=self.slot(request,room)
        if room.modern:
            async with room.lock:
                challenge=room.challenge if room.active_intent and room.active_intent['slot']==slot else None
                return web.json_response({'room_id':room.room_id,'request_id':room.request_id,'generation':room.generation,'joined':[bool(x) for x in room.tokens],'ready':[bool(x) for x in room.prepared],'battle_allocated':bool(room.battle_id),'confirmed':room.confirmations,'challenge':challenge,'queue_length':len(room.intents),'processing':room.processing,'application_error':room.application_errors[slot],**({'mode':'duo'} if room.mode=='duo' else {})})
        return web.json_response({'room_id':room.room_id,'request_id':room.request_id,'server_id':room.server_id,'joined':[bool(x) for x in room.tokens],'ready':[bool(x) for x in room.prepared],'battle_allocated':room.battle_id is not None})
    async def prepare(self,request):
        room=self.room(request);slot=self.slot(request,room);data=await request.json()
        if data.get('software_version')!=SOFTWARE_VERSION:raise web.HTTPConflict(text='software version mismatch')
        if room.modern:
            async with room.lock:
                if self.rooms.get(room.room_id) is not room:raise web.HTTPNotFound()
                slot=self.slot(request,room)
                if room.battle_id or room.processing:raise web.HTTPConflict(text='selection in progress')
                try:loadout_bytes(data['loadout']);definitions=data['definitions_hash'];assert isinstance(definitions,str)
                except Exception as e:raise web.HTTPBadRequest(text='invalid loadout') from e
                room.prepared[slot]=(data['loadout'],definitions)
            self.schedule_room(room)
            return web.json_response({'ready':True})
        async with room.lock:
            if self.rooms.get(room.room_id) is not room:raise web.HTTPNotFound()
            slot=self.slot(request,room)
            if room.battle_id: raise web.HTTPConflict(text='already allocated')
            if not all(room.tokens): raise web.HTTPConflict(text='both players must join')
            if data.get('definitions_hash')!=room.definitions_hash: raise web.HTTPConflict(text='client and server configurations differ')
            loadout,app=data.get('loadout'),data.get('application');self.validate(room,slot,loadout,app)
            room.prepared[slot]=(loadout,app)
        return web.json_response({'ready':True})
    async def activate(self,request):
        room=self.room(request);self.slot(request,room)
        if room.modern:raise web.HTTPConflict(text='submit a server intent')
        async with room.lock:
            if room.battle_id:return web.json_response({'allocated':True})
            if not all(room.prepared):raise web.HTTPConflict(text='both players must prepare')
            info=await self.server_message(self.servers[room.server_id],{'type':'server_info'})
            if info.get('type')!='server_info' or info.get('config_hash')!=room.definitions_hash:raise web.HTTPConflict(text='server configuration changed')
            applications=[];loadouts=[]
            async with self.policy_lock:
                for i,(loadout,app) in enumerate(room.prepared):
                    key=self.validate(room,i,loadout,app);application=dict(app);application['b_signature']=list(key.sign(controller_bytes(app,bytes(app['a_signature']))));applications.append(application);loadouts.append(loadout)
            server=self.servers[room.server_id]
            message=await self.server_message(server,{'type':'admit_duo' if room.mode=='duo' else 'admit_battle','loadouts':loadouts,'applications':applications})
            if message.get('type')!='battle_admitted':raise web.HTTPConflict(text='server rejected: '+str(message.get('reason','unknown')))
            tickets=message.get('tickets')
            if not isinstance(tickets,list) or len(tickets)!=len(room.tokens) or any(not isinstance(t,str) for t in tickets):raise web.HTTPBadGateway(text='invalid server response')
            room.battle_id=message['battle_id'];room.tickets=tickets
            return web.json_response({'allocated':True})
    async def unprepare(self,request):
        room=self.room(request);slot=self.slot(request,room)
        async with room.lock:
            if self.rooms.get(room.room_id) is not room:raise web.HTTPNotFound()
            slot=self.slot(request,room)
            if room.modern and room.automatic:
                if not room.prepared[slot]:return web.json_response({'ready':False})
                if room.battle_id and not await self.cancel_reservation(room.server_id,room.battle_id):raise web.HTTPConflict(text='battle already started or reservation unavailable')
                selected=room.allocated_intent or room.active_intent
                if room.mode=='duo':room.intents=[i for i in room.intents if i['slot']!=slot]
                elif selected and selected not in room.intents:room.intents.insert(0,selected)
                room.generation+=1;room.request_id=secrets.token_hex(16)
                room.prepared[slot]=None;room.battle_id=None;room.tickets=[None]*len(room.tokens);room.server_id=''
                if room.mode=='duo':room.duo_applications=[None]*4
                room.allocated_intent=None;room.active_intent=None;room.challenge=None;room.processing=False;room.confirmations=[False]*len(room.tokens)
                return web.json_response({'ready':False})
            if room.modern and (room.processing or room.battle_id):raise web.HTTPConflict(text='selection in progress')
            if room.battle_id:raise web.HTTPConflict(text='already allocated')
            room.prepared[slot]=None
            return web.json_response({'ready':False})
    async def entry(self,request):
        room=self.room(request)
        async with room.lock:
            if self.rooms.get(room.room_id) is not room:raise web.HTTPNotFound()
            slot=self.slot(request,room)
            if not room.battle_id:raise web.HTTPConflict(text='battle not allocated')
            if room.modern and not room.automatic and not all(room.confirmations):raise web.HTTPConflict(text='both players must confirm')
            return web.json_response({'battle_id':room.battle_id,'player_slot':slot+1,'ticket':room.tickets[slot],'battle_url':self.servers[room.server_id]['battle_url']})
    async def leave(self,request):
        room=self.room(request);slot=self.slot(request,room)
        async with room.lock:
            if self.rooms.get(room.room_id) is not room:raise web.HTTPNotFound()
            slot=self.slot(request,room)
            if room.modern:
                old_id,old_server=room.battle_id,room.server_id
                if old_id and not await self.cancel_reservation(old_server,old_id):
                    raise web.HTTPConflict(text='battle already started or reservation unavailable')
                room.generation+=1;room.request_id=secrets.token_hex(16);room.tokens[slot]=None
                room.prepared=[None]*len(room.tokens);room.intents=[];room.duo_applications=[None]*len(room.tokens) if room.mode=='duo' else [];room.active_intent=None;room.allocated_intent=None;room.challenge=None;room.application_errors=[None]*len(room.tokens)
                room.confirmations=[False]*len(room.tokens);room.processing=False;room.battle_id=None;room.tickets=[None]*len(room.tokens);room.server_id=''
                if not any(room.tokens):self.rooms.pop(room.room_id,None)
                return web.json_response({'left':True})
            if room.battle_id: raise web.HTTPConflict(text='battle already allocated')
            if slot==0:self.rooms.pop(room.room_id,None)
            else:
                room.tokens[slot]=None;room.prepared=[None]*len(room.tokens);room.request_id=secrets.token_hex(16)
            return web.json_response({'left':True})
    async def reap(self):
        while True:
            await asyncio.sleep(self.retry_seconds)
            now=time.monotonic()
            for ident,room in list(self.rooms.items()):
                if room.modern and room.battle_id and not room.lock.locked():
                    async with room.lock:
                        try:state=await self.server_message(self.servers[room.server_id],{'type':'battle_status','battle_id':room.battle_id})
                        except (web.HTTPException,KeyError):state={}
                        if isinstance(state,dict) and state.get('type')=='battle_not_found':
                            room.generation+=1;room.request_id=secrets.token_hex(16);room.battle_id=None;room.tickets=[None]*len(room.tokens)
                            if room.allocated_intent:room.application_errors[room.allocated_intent['slot']]='server_unavailable'
                            if room.mode=='duo':
                                room.prepared=[None]*len(room.tokens);room.intents=[];room.application_errors=[None]*len(room.tokens)
                            room.allocated_intent=None
                            room.confirmations=[False]*len(room.tokens);room.duo_applications=[None]*len(room.tokens) if room.mode=='duo' else [];room.server_id='';room.processing=False;self.schedule_room(room)
                if room.modern and room.challenge and now>=room.challenge_deadline and not room.lock.locked():
                    async with room.lock:
                        if room.challenge and now>=room.challenge_deadline:
                            if room.active_intent:room.application_errors[room.active_intent['slot']]='signature_timeout'
                            print('[admission] rejected: signature_timeout',flush=True)
                            if room.mode=='duo':
                                room.intents=[i for i in room.intents if i!=room.active_intent]
                                room.duo_applications=[None]*4;room.request_id=secrets.token_hex(16)
                            room.challenge=None;room.active_intent=None;room.processing=False;self.schedule_room(room)
                if now-(room.created if room.modern else room.touched)>self.room_timeout and not room.lock.locked():
                    async with room.lock:
                        if self.rooms.get(ident) is not room or now-(room.created if room.modern else room.touched)<=self.room_timeout:continue
                        if room.modern and room.battle_id:
                            if not await self.cancel_reservation(room.server_id,room.battle_id):continue
                        room.generation+=1;self.rooms.pop(ident,None)
            for pair,item in list(self.state['disabled'].items()):
                if not item['confirmed']:
                    try:await self.sync_revocation(pair)
                    except Exception:pass

@web.middleware
async def gateway_auth(request,handler):
    secret=request.app['controller'].gateway_secret
    if not hmac.compare_digest(request.headers.get('X-CG-Gateway',''),secret):raise web.HTTPForbidden()
    return await handler(request)

def make_app(config):
    controller=Controller(config);app=web.Application(middlewares=[gateway_auth],client_max_size=65536);app['controller']=controller
    app.router.add_get('/online/servers',controller.online_servers);app.router.add_post('/online/begin',controller.online_begin);app.router.add_post('/online/complete',controller.online_complete);app.router.add_post('/online/status',controller.online_status)
    app.router.add_post('/rooms',controller.create);app.router.add_post('/rooms/{room}/join',controller.join);app.router.add_get('/rooms/{room}/seats',controller.seats);app.router.add_get('/rooms/{room}',controller.status);app.router.add_post('/rooms/{room}/prepare',controller.prepare);app.router.add_post('/rooms/{room}/unprepare',controller.unprepare);app.router.add_post('/rooms/{room}/activate',controller.activate);app.router.add_post('/rooms/{room}/intent',controller.intent);app.router.add_post('/rooms/{room}/sign',controller.sign_intent);app.router.add_post('/rooms/{room}/confirm',controller.confirm);app.router.add_post('/rooms/{room}/reject',controller.reject);app.router.add_post('/rooms/{room}/leave',controller.leave);app.router.add_post('/rooms/{room}/revoke',controller.player_revoke);app.router.add_post('/authorization/revoke',controller.global_revoke);app.router.add_get('/rooms/{room}/entry',controller.entry);app.router.add_post('/admin/pairs/{pair}/revoke',controller.admin_revoke)
    async def lifecycle(app):
        async def reconcile_loop():
            while True:
                await asyncio.sleep(60);await controller.reconcile_old_online(int(time.time()))
        tasks=[asyncio.create_task(controller.reap()),asyncio.create_task(reconcile_loop())];yield
        for task in tasks:task.cancel()
        for task in tasks:
            try:await task
            except asyncio.CancelledError:pass
        os.close(controller.state_lock_fd)
    app.cleanup_ctx.append(lifecycle)
    return app

if __name__=='__main__':
    config=json.loads(secret_file(os.environ['CG_CONTROLLER_CONFIG'],1024*1024))
    web.run_app(make_app(config),host=os.environ.get('CG_CONTROLLER_BIND_HOST','127.0.0.1'),port=int(os.environ.get('CG_CONTROLLER_BIND_PORT','9604')),access_log=None)
