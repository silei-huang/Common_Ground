import asyncio,hashlib,json,os,pty,select,signal,socket,subprocess,sys,tempfile,time,unittest
from pathlib import Path
from aiohttp import ClientSession
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
ROOT=Path(__file__).resolve().parent.parent.parent
sys.path.insert(0,str(ROOT/'controller'))
from main import application_bytes,controller_bytes,registration_bytes,online_bytes

def port():
 s=socket.socket();s.bind(('127.0.0.1',0));v=s.getsockname()[1];s.close();return v
class Joint(unittest.TestCase):
 def test_joint_terminal_exposes_live_server_management(self):
  with tempfile.TemporaryDirectory() as tmp:
   root=Path(tmp)/'state';ports=[]
   while len(ports)<6:
    candidate=port()
    if candidate not in ports:ports.append(candidate)
   env={**os.environ,'HOME':tmp,'CG_VERBOSE':'1'}
   options=['--server-port',str(ports[0]),'--server-gateway-port',str(ports[1]),'--controller-port',str(ports[2]),'--controller-gateway-port',str(ports[3]),'--web-port',str(ports[4]),'--management-gateway-port',str(ports[5])]
   subprocess.run([str(ROOT/'cg'),'setup','--data-dir',str(root),*options],cwd=ROOT,env=env,check=True,capture_output=True)
   master,slave=pty.openpty();process=subprocess.Popen([str(ROOT/'cg'),'start','--data-dir',str(root)],cwd=ROOT,env=env,stdin=slave,stdout=slave,stderr=slave);os.close(slave)
   try:
    output=b'';deadline=time.monotonic()+20
    while b'cg> ' not in output and time.monotonic()<deadline:
     ready,_,_=select.select([master],[],[],.2)
     if ready:output+=os.read(master,65536)
     if process.poll() is not None:self.fail(output.decode(errors='replace'))
    self.assertIn(b'code-list',output);self.assertIn(b'cg> ',output)
    for label in ('战斗网关'.encode(),'控制端网关'.encode(),'网页客户端'.encode()):
     self.assertIn(label,output);self.assertLess(output.index(label),output.index(b'cg> '))
    self.assertNotIn(b'Snapshot player=',output)
    output=b'';os.write(master,b'logs\n');deadline=time.monotonic()+5
    while b'cg> ' not in output and time.monotonic()<deadline:
     ready,_,_=select.select([master],[],[],.2)
     if ready:output+=os.read(master,65536)
    self.assertIn(b'Managed server listening',output)
    os.write(master,b'code-list\n');deadline=time.monotonic()+5
    while '授权码记录'.encode() not in output and time.monotonic()<deadline:
     ready,_,_=select.select([master],[],[],.2)
     if ready:output+=os.read(master,65536)
    self.assertIn('授权码记录'.encode(),output)
    info=json.loads((root/'server/server-info.json').read_text());secret=(root/'server/management.secret').read_text().strip();a=Ed25519PrivateKey.generate();b=Ed25519PrivateKey.generate()
    pub=lambda key:key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
    request='a'*32;pair='b'*32;message='terminal-test';base=registration_bytes(pair,info['server_id'],pub(a),pub(b));sa=a.sign(base);sb=b.sign(base)
    registration={'pair_id':pair,'server_id':info['server_id'],'version':1,'a_public':list(pub(a)),'b_public':list(pub(b)),'a_signature':list(sa),'b_signature':list(sb)}
    async def submit():
     async with ClientSession() as session:
      async with session.ws_connect(f'ws://127.0.0.1:{ports[0]}') as ws:
       await ws.send_json({'type':'gateway_auth','role':'management','secret':secret});await ws.send_json({'type':'online_submit','request_id':request,'registration':registration,'message':message,'proof':list(a.sign(online_bytes(request,message,bytes(32),base,sa,sb)))})
       return await ws.receive_json()
    self.assertEqual(asyncio.run(submit())['status'],'pending')
    output=b'';os.write(master,b'pending-list\n');deadline=time.monotonic()+5
    while b'terminal-test' not in output and time.monotonic()<deadline:
     ready,_,_=select.select([master],[],[],.2)
     if ready:output+=os.read(master,65536)
    self.assertIn(b'terminal-test',output);self.assertIn(request.encode(),output)
    output=b'';os.write(master,b'approve 1\n');deadline=time.monotonic()+5
    while '申请已批准'.encode() not in output and time.monotonic()<deadline:
     ready,_,_=select.select([master],[],[],.2)
     if ready:output+=os.read(master,65536)
    self.assertIn('申请已批准'.encode(),output);self.assertEqual(asyncio.run(submit())['status'],'approved')
    def command(text):
     os.write(master,(text+'\n').encode());data=b'';deadline=time.monotonic()+5
     while b'cg> ' not in data and time.monotonic()<deadline:
      ready,_,_=select.select([master],[],[],.2)
      if ready:data+=os.read(master,65536)
     return data.decode(errors='replace')
    self.assertNotIn(request,command('pending-list'))
    history=command('request-history');self.assertIn(request,history);self.assertIn('已批准',history)
    self.assertIn('请先查看',command('approve 1'))
    for digit in ('c','d'):
     request=digit*32;pair=('e' if digit=='c' else 'f')*32;message='request-'+digit
     base=registration_bytes(pair,info['server_id'],pub(a),pub(b));sa=a.sign(base);sb=b.sign(base)
     registration={'pair_id':pair,'server_id':info['server_id'],'version':1,'a_public':list(pub(a)),'b_public':list(pub(b)),'a_signature':list(sa),'b_signature':list(sb)}
     self.assertEqual(asyncio.run(submit())['status'],'pending')
    listing=command('pending-list');self.assertIn('c'*32,listing);self.assertIn('d'*32,listing)
    with socket.socket(socket.AF_UNIX,socket.SOCK_STREAM) as admin:
     admin.connect(str(root/'server/admin.sock'));admin.sendall(json.dumps({'type':'pending_reject','id':'c'*32}).encode());admin.shutdown(socket.SHUT_WR);self.assertEqual(json.loads(admin.recv(4096))['type'],'pending_rejected')
    self.assertIn('列表已变化',command('approve 1'))
    listing=command('pending-list');self.assertNotIn('c'*32,listing);self.assertIn('d'*32,listing)
    self.assertIn('申请已拒绝',command('reject 1'))
    listing=command('pending-list');self.assertNotIn('d'*32,listing)
    history=command('request-history');self.assertIn('c'*32,history);self.assertIn('d'*32,history);self.assertIn('已拒绝',history)
    self.assertIn('请先查看',command('code-cancel 1'))
    self.assertIn('授权码已创建',command('code-create 120 test'))
    self.assertIn('授权码记录',command('code-list'))
    self.assertIn('授权码已取消',command('code-cancel 1'))
    self.assertIn('授权记录',command('auth-list'))
    self.assertIn('授权已撤销',command('revoke 1'))
    stopped=subprocess.run([str(ROOT/'cg'),'stop','--data-dir',str(root)],cwd=ROOT,env=env,capture_output=True,text=True,timeout=15);self.assertEqual(stopped.returncode,0,stopped.stderr);process.wait(timeout=10)
   finally:
    if process.poll() is None:process.terminate();process.wait(timeout=10)
    os.close(master)
if __name__=='__main__':unittest.main()
