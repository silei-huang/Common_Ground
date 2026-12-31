"""Real Windows source CLI setup, joint and independent start/stop."""
import asyncio
import hashlib
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time
import unittest

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'tests/deployment'))
if os.name=='nt':from windows_secure_files import private_acl
from aiohttp import ClientSession
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
sys.path.insert(0,str(ROOT/'controller'))
sys.path.insert(0,str(ROOT/'management'))
from main import application_bytes,controller_bytes,online_bytes,registration_bytes
from admin_endpoint import admin_request
from platform_support.secure_files import read_private_file, write_private_file


def ports(count):
    sockets=[]
    try:
        for _ in range(count):
            item=socket.socket();item.bind(('127.0.0.1',0));sockets.append(item)
        return [item.getsockname()[1] for item in sockets]
    finally:
        for item in sockets:item.close()


async def verify_battle(data, server_port, gateway_port, controller_gateway_port, a, b, pair, root=ROOT):
    server=json.loads(read_private_file(data/'server/start.json',65536))
    secret=read_private_file(data/'server/management.secret',4096).decode('ascii').strip()
    pub=lambda key:key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
    request=os.urandom(16).hex();message='windows-native-fixture'
    registration=registration_bytes(pair,server['server_id'],pub(a),pub(b))
    sa=a.sign(registration);sb=b.sign(registration)
    record={'pair_id':pair,'server_id':server['server_id'],'version':1,'a_public':list(pub(a)),
            'b_public':list(pub(b)),'a_signature':list(sa),'b_signature':list(sb)}
    async with ClientSession() as session:
        async def manage(payload):
            async with session.ws_connect(f'ws://127.0.0.1:{server_port}') as ws:
                await ws.send_json({'type':'gateway_auth','role':'management','secret':secret})
                await ws.send_json(payload)
                return await asyncio.wait_for(ws.receive_json(),5)
        online={'type':'online_submit','request_id':request,'registration':record,'message':message,
                'proof':list(a.sign(online_bytes(request,message,bytes(32),registration,sa,sb)))}
        assert (await manage(online)).get('status')=='pending'
        assert admin_request(data/'server/admin.sock',{'type':'pending_approve','id':request}).get('type')=='pending_approved'
        assert (await manage(online)).get('status')=='approved'
        deck={'cards':[{'kind':kind,'level':18} for kind in ('disarming','spell_copy','circling_birds','biting_cat','random_lightning','flying_broomstick','exploding_sand','speed_increasing_spell')],
              'companions':[{'kind':kind,'level':18} for kind in ('resource_painter','spell_copier','ball_striker')],'echo':None}
        async def api(path,token=None,body=None):
            headers={'Authorization':'Bearer '+token} if token else {}
            async with session.request('POST' if body is not None else 'GET',f'http://127.0.0.1:{controller_gateway_port}{path}',headers=headers,json=body) as response:
                result=await response.json(content_type=None)
                assert response.status==200,(path,response.status,result)
                return result
        owner=await api('/rooms',body={'automatic':True});room='/rooms/'+owner['room_id']
        guest=await api(room+'/join',body={})
        definitions=hashlib.sha256((root/'server/config/battle.json').read_bytes()).hexdigest()
        for player in (owner,guest):
            await api(room+'/prepare',player['token'],{'loadout':deck,'software_version':'0.2.0','definitions_hash':definitions})
        await api(room+'/intent',owner['token'],{'server_id':server['server_id'],'pair_id':pair})
        for _ in range(100):
            status=await api(room,owner['token'])
            if status.get('challenge'):break
            await asyncio.sleep(.05)
        else:raise AssertionError('room challenge not available')
        challenge=status['challenge'];now=int(time.time())
        app={k:challenge[k] for k in ('server_id','room_id','request_id','player_slot','pair_id','config_hash')}
        app.update(nonce=list(os.urandom(32)),issued_at=now,expires_at=now+60)
        app['a_signature']=list(a.sign(application_bytes(app)))
        await api(room+'/sign',owner['token'],app)
        entries=[]
        for player in (owner,guest):
            entries.append(await api(room+'/entry',player['token']))
        assert entries[0]['battle_id']==entries[1]['battle_id']
        async with session.ws_connect(f'ws://127.0.0.1:{gateway_port}/battle') as first, \
                   session.ws_connect(f'ws://127.0.0.1:{gateway_port}/battle') as second:
            for slot,ws in enumerate((first,second),1):
                await ws.send_json({'type':'join_battle','battle_id':entries[slot-1]['battle_id'],
                                    'player_slot':slot,'ticket':entries[slot-1]['ticket']})
            async def snapshots(ws):
                ticks=[]
                while len(ticks)<2:
                    packet=await asyncio.wait_for(ws.receive_json(),8)
                    if packet.get('type')=='snapshot':
                        ticks.append(packet['tick'])
                        await ws.send_json({'type':'ack','seq':packet['seq'],'token':packet['ack_token']})
                return ticks
            first_ticks,second_ticks=await asyncio.gather(snapshots(first),snapshots(second))
            assert first_ticks[1]>first_ticks[0] and second_ticks[1]>second_ticks[0]


class DeploymentContract:
    deployment_root = ROOT
    distribution = False

    def exercise_deployment(self):
        root = self.deployment_root
        with tempfile.TemporaryDirectory(prefix='cg-native-') as temporary:
            base=Path(temporary).resolve(strict=True)
            if os.name=='nt':private_acl(base)
            else:base.chmod(0o700)
            home=base/'user home';home.mkdir()
            if os.name=='nt':private_acl(home)
            else:home.chmod(0o700)
            data=base/'data 目录';p=ports(6)
            env={**os.environ,'USERPROFILE':str(home),'HOME':str(home),
                 'CG_SETUP_PREPARED':'1','PYTHONIOENCODING':'utf-8','CG_DEPLOYMENT_DIAGNOSTICS':'1'}
            if self.distribution:
                for key in tuple(env):
                    if key.startswith(('PYTHON','CG_')):
                        env.pop(key,None)
                env['PYTHONIOENCODING']='utf-8'
                env['CG_DEPLOYMENT_DIAGNOSTICS']='1'
                env['PATH']=str(Path(os.environ['SystemRoot'])/'System32') if os.name=='nt' else '/usr/bin:/bin:/usr/sbin:/sbin'
            def command(name,*args):
                if os.name=='nt':
                    # CMD /S /C removes the outer quote pair before
                    # interpreting the quoted batch path and arguments.
                    values=[str(root/(name+'.cmd')),*map(str,args)]
                    if any(any(c in value for c in '"%\r\n') for value in values):
                        raise ValueError('Unsupported CMD test fixture argument')
                    payload=' '.join('"'+value+'"' for value in values)
                    shell=os.environ.get('COMSPEC','cmd.exe')
                    return subprocess.list2cmdline([shell])+' /d /v:off /s /c "'+payload+'"'
                return [str(root/name),*map(str,args)]
            slow_distribution=self.distribution and os.name=='nt'
            def budget(seconds):
                return seconds*4 if slow_distribution else seconds

            def execute(name,*args,timeout):
                proc=subprocess.Popen(
                    command(name,*args),cwd=root,env=env,
                    stdout=subprocess.PIPE,stderr=subprocess.PIPE,
                    start_new_session=os.name!='nt',
                    text=True,encoding='utf-8',errors='replace')
                try:
                    stdout,stderr=proc.communicate(timeout=budget(timeout))
                except subprocess.TimeoutExpired:
                    if os.name=='nt':
                        subprocess.run(
                            ['taskkill','/PID',str(proc.pid),'/T','/F'],
                            capture_output=True,timeout=30)
                    else:
                        import signal
                        try:os.killpg(proc.pid,signal.SIGKILL)
                        except ProcessLookupError:pass
                    proc.communicate(timeout=30)
                    raise
                return subprocess.CompletedProcess(
                    proc.args,proc.returncode,stdout,stderr)

            def run(name,*args,timeout=40):
                print(f'Deployment step: {name} {args[0]}',flush=True)
                result=execute(name,*args,timeout=timeout)
                self.assertEqual(result.returncode,0,f'{name}: {result.stderr}\n{result.stdout}')
                return result.stdout
            def spawn(name,*args):
                return subprocess.Popen(command(name,*args),cwd=root,env=env,
                    stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,
                    start_new_session=os.name!='nt',
                    text=True,encoding='utf-8',errors='replace')
            def cleanup(proc):
                if proc.poll() is None:
                    if os.name=='nt':
                        subprocess.run(['taskkill','/PID',str(proc.pid),'/T','/F'],
                                       capture_output=True,timeout=15)
                    else:
                        import signal
                        os.killpg(proc.pid,signal.SIGKILL)
                    proc.wait(timeout=15)
                proc.stdout.close()
            def wait_status(name,args,predicate,proc):
                deadline=time.monotonic()+budget(60);last=''
                while time.monotonic()<deadline:
                    if proc.poll() is not None:self.fail(f'{name} exited: {proc.stdout.read()}')
                    status_args=[*args] if name=='cg' else [*args,'--json']
                    result=execute(name,'status',*status_args,timeout=40 if slow_distribution else 20)
                    last=result.stderr or result.stdout
                    if result.returncode==0:
                        try:
                            value=json.loads(result.stdout)
                            if predicate(value):return
                        except (ValueError,KeyError,TypeError):pass
                    time.sleep(.2)
                self.fail(f'{name} did not become ready: {last}')
            if self.distribution:
                run('cg','version')
            run('cg','setup','--data-dir',data,'--server-port',p[0],
                '--server-gateway-port',p[1],'--management-gateway-port',p[2],
                '--controller-port',p[3],'--controller-gateway-port',p[4],'--web-port',p[5],timeout=90)
            a=Ed25519PrivateKey.generate();b=Ed25519PrivateKey.generate();pair=os.urandom(16).hex()
            server=json.loads(read_private_file(data/'server/start.json',65536))
            package={'schema':1,'pair_id':pair,'server_id':server['server_id'],
                     'a_public':a.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw).hex(),
                     'b_private_hex':b.private_bytes(serialization.Encoding.Raw,serialization.PrivateFormat.Raw,serialization.NoEncryption()).hex()}
            write_private_file(data/'controller/packages'/(pair+'.json'),json.dumps(package).encode())
            joint=spawn('cg','start','--data-dir',data)
            try:
                wait_status('cg',['--data-dir',data],lambda x:x.get('supervisor')=='running' and all(x['components'].values()),joint)
                asyncio.run(verify_battle(data,p[0],p[1],p[4],a,b,pair,root=root))
                run('cg','stop','--data-dir',data,timeout=60)
                self.assertEqual(joint.wait(timeout=budget(30)),0)
                joint_log=joint.stdout.read()
                self.assertNotIn('组件停止请求失败',joint_log)
                self.assertNotIn('未在正常停止期限内退出',joint_log)
            finally:cleanup(joint)
            self.assertEqual(json.loads(run('cg','status','--data-dir',data))['supervisor'],'stopped')
            from domain_process import endpoint, request
            for name,directory in [('server',data/'server'),('controller',data/'controller'),('web',home/'.common-ground/web')]:
                self.assertIsNone(request(name,directory,'status'),f'{name} still running after joint stop')
                self.assertFalse(endpoint(name,directory)[0].exists(),f'{name} endpoint left behind')
            self.assertFalse((data/'server/admin.sock').exists(),'Rust admin endpoint left behind')
            for port in p:
                with socket.socket() as probe:
                    probe.settimeout(.3)
                    self.assertNotEqual(probe.connect_ex(('127.0.0.1',port)),0,f'port {port} still listening')
            server=spawn('cg-server','start','--data-dir',data/'server')
            controller=None
            try:
                wait_status('cg-server',['--data-dir',data/'server'],lambda x:x.get('running') is True,server)
                controller=spawn('cg-controller','start','--data-dir',data/'controller')
                wait_status('cg-controller',['--data-dir',data/'controller'],lambda x:x.get('running') is True,controller)
                run('cg-controller','stop','--data-dir',data/'controller',timeout=40)
                self.assertEqual(controller.wait(timeout=budget(20)),0)
                run('cg-server','stop','--data-dir',data/'server',timeout=40)
                self.assertEqual(server.wait(timeout=budget(20)),0)
            finally:
                if controller is not None:cleanup(controller)
                cleanup(server)
            run('cg','dev-reset','--data-dir',data,'--confirm','RESET',timeout=60)
            self.assertFalse(data.exists())
            retired=list(base.glob('.common-ground-retired-*'))
            self.assertEqual(len(retired),1)
            self.assertTrue((retired[0]/('0-'+data.name)/'server/ledger.json').is_file())


@unittest.skipUnless(os.name=='nt','Windows runner required')
class WindowsNative(DeploymentContract,unittest.TestCase):
    def test_joint_and_independent_source_deployment(self):
        self.exercise_deployment()


if __name__=='__main__':unittest.main()
