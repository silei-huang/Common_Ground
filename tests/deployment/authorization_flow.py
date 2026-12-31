"""Real signed authorization through Gateway, Controller and Server; isolated PTY.
Public variants simulate tunnel provisioning/readiness only, not authorization.
Run with controller/.venv/bin/python -m unittest discover -s tests/deployment -p authorization_flow.py -v.
"""
import hashlib,json,os,pty,re,select,secrets,socket,subprocess,sys,tempfile,time,unittest,urllib.request
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
PYTHON=ROOT/'controller/.venv/bin/python'
sys.path.insert(0,str(ROOT/'controller'))
from main import registration_bytes,online_bytes
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding,PublicFormat

class Authorization(unittest.TestCase):
    def exercise(self,mode):
        simple=mode.endswith('simple');public=mode.startswith('public')
        with tempfile.TemporaryDirectory(prefix='cga-', dir='/tmp') as tmp:
            root=Path(tmp)/'s';ports=[]
            while len(ports)<6:
                with socket.socket() as s:
                    s.bind(('127.0.0.1',0));p=s.getsockname()[1]
                if p not in ports:ports.append(p)
            opts=sum(([k,str(v)] for k,v in zip(['--server-port','--server-gateway-port','--controller-port','--controller-gateway-port','--web-port','--management-gateway-port'],ports)),[])
            env={**os.environ,'CG_SETUP_PREPARED':'1','CG_STARTUP_TIMING_FILE':str(Path(tmp)/'timing.jsonl')}
            def cli(*args):return subprocess.check_output([str(ROOT/'cg'),*args,'--data-dir',str(root)],cwd=ROOT,env=env,text=True,timeout=60)
            cli('setup',*opts)
            cmd=[str(ROOT/'cg'),'start','--data-dir',str(root)]
            if public:
                fake=Path(tmp)/'cloudflared';fake.write_text("#!/usr/bin/env python3\nimport sys,time\nprint('https://port'+sys.argv[-1].rsplit(':',1)[-1]+'.trycloudflare.com',flush=True)\nprint('Registered tunnel connection',flush=True)\ntime.sleep(180)\n");fake.chmod(0o700)
                harness="import sys;sys.path.insert(0,'management');import public_start as p\nasync def dns(*a):pass\nasync def probe(*a):pass\np.resolve_public=dns;p.check_public=probe;sys.exit(p.entry())"
                cmd=[str(PYTHON),'-c',harness,'--data-dir',str(root),'--cloudflared',str(fake),'--tunnel-timeout','3']
            if simple:cmd.append('--simple')
            master,slave=pty.openpty();proc=subprocess.Popen(cmd,cwd=ROOT,env=env,stdin=slave,stdout=slave,stderr=slave);os.close(slave)
            buf=b''
            def expect(pattern,timeout=40):
                nonlocal buf
                end=time.monotonic()+timeout
                while time.monotonic()<end:
                    m=re.search(pattern,buf.decode(errors='replace'))
                    if m:
                        buf=buf.decode(errors='replace')[m.end():].encode();return m
                    if select.select([master],[],[],.1)[0]:
                        try:
                            chunk=os.read(master,65536)
                            if not chunk:break
                            buf+=chunk
                        except OSError:break
                    elif proc.poll() is not None:
                        break
                m=re.search(pattern,buf.decode(errors='replace'))
                if m:
                    buf=buf.decode(errors='replace')[m.end():].encode()
                    return m
                diagnostic=re.sub(r'(?i)[0-9a-f]{64,}', '[REDACTED]', buf.decode(errors='replace'))
                self.fail('terminal expected '+pattern+'; mode='+mode+'; exit='+str(proc.poll())+'; terminal tail='+diagnostic[-4000:])
            def send(s):os.write(master,(s+'\n').encode())
            def api(path,body=None):
                req=urllib.request.Request(f'http://127.0.0.1:{ports[3]}'+path,data=None if body is None else json.dumps(body).encode(),headers={'Content-Type':'application/json'})
                with urllib.request.urlopen(req,timeout=15) as r:return json.load(r)
            def begin(message,code=None):
                key=Ed25519PrivateKey.generate();a=key.public_key().public_bytes(Encoding.Raw,PublicFormat.Raw);ident=secrets.token_hex(16)
                b=api('/online/begin',{'request_id':ident,'server_id':sid,'a_public':list(a),'message':message})
                reg=registration_bytes(b['pair_id'],sid,a,bytes(b['b_public']));sig=key.sign(reg);digest=bytes(32) if code is None else hashlib.sha256(bytes.fromhex(code)).digest()
                proof=key.sign(online_bytes(ident,message,digest,reg,sig,bytes(b['b_signature'])))
                return ident,{'request_id':ident,'a_signature':list(sig),'proof':list(proof),'code':code}
            try:
                expect('游戏已启动' if simple else 'cg> ',timeout=120)
                sid=api('/online/servers')['servers'][0]['id']
                for approve in (True,False):
                    msg='regression-'+secrets.token_hex(4);ident,payload=begin(msg)
                    self.assertEqual(api('/online/complete',payload)['status'],'pending',mode)
                    if simple:expect(re.escape(msg));send('y' if approve else 'n')
                    else:send('pending-list');expect(re.escape(ident));expect('cg> ');send(('approve ' if approve else 'reject ')+ident)
                    expect('申请已批准' if approve else '申请已拒绝')
                    self.assertEqual(api('/online/complete',payload)['status'],'approved' if approve else 'rejected',mode)
                send('1' if simple else 'code-create 600 regression')
                code=expect(r'(?<![0-9a-f])([0-9a-f]{64})(?![0-9a-f])').group(1)
                _,payload=begin('code',code);self.assertEqual(api('/online/complete',payload)['status'],'approved',mode)
                _,payload=begin('reuse',code);self.assertEqual(api('/online/complete',payload)['status'],'rejected',mode)
                if not public and os.environ.get('CG_AUTH_BROWSER') == '1':
                    send('1' if simple else 'code-create 600 browser')
                    browser_code=expect(r'(?<![0-9a-f])([0-9a-f]{64})(?![0-9a-f])').group(1)
                    subprocess.run(['node','tests/authorization/recovery-browser.mjs',f'http://127.0.0.1:{ports[4]}'],input=browser_code,text=True,cwd=ROOT,env=env,check=True,timeout=120)

            finally:
                try:cli('stop')
                finally:
                    try:proc.wait(timeout=20)
                    except subprocess.TimeoutExpired:proc.terminate();proc.wait(timeout=20)
                    os.close(master)
                    timing=Path(tmp)/"timing.jsonl"
                    if timing.exists():print("Startup timing "+mode+"\n"+timing.read_text(),flush=True)
    def test_local_standard(self):self.exercise('local')
    def test_local_simple(self):self.exercise('local-simple')
    def test_public_standard(self):self.exercise('public')
    def test_public_simple(self):self.exercise('public-simple')
