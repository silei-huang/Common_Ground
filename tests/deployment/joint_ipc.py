"""Exercise the actual joint supervisor management endpoint with stub children."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'management'))
from domain_process import _record
from joint import request
from local_ipc import AuthenticationError, client_request


class JointIPC(unittest.TestCase):
    def test_real_joint_endpoint_authentication_and_stop(self):
        with tempfile.TemporaryDirectory(prefix='cg-joint-ipc-') as temporary:
            base=Path(temporary);data=base/'data';data.mkdir(mode=0o700)
            if os.name=='nt':
                sys.path.insert(0,str(ROOT/'tests/deployment'))
                from windows_secure_files import private_acl
                private_acl(base);private_acl(data)
            (data/'server').mkdir(mode=0o700);(data/'controller').mkdir(mode=0o700)
            if os.name=='nt':
                private_acl(data/'server');private_acl(data/'controller')
            (data/'joint.json').write_text(json.dumps({'web_port':19606,'controller_url':'http://localhost:19605','battle_url':'ws://localhost:19602/battle','web_url':'http://localhost:19606'}))
            (data/'server/start.json').write_text(json.dumps({'server_id':'fixture','server_port':19601,'gateway_port':19602,'management_gateway_port':19603}))
            (data/'controller/start.json').write_text(json.dumps({'controller_port':19604,'gateway_port':19605}))
            (data/'controller/controller.json').write_text(json.dumps({'servers':{'fixture':{'battle_url':'ws://localhost:19602/battle','management_access_file':str(base/'missing')}}}))
            for path in (data/'joint.json',data/'server/start.json',data/'controller/start.json',data/'controller/controller.json'):
                path.chmod(0o600)
                if os.name=='nt':private_acl(path)
            project=base/'project';(project/'client/dist').mkdir(parents=True)
            (project/'client/dist/index.html').write_text('<div id="app"></div>')
            code='''
import sys,subprocess
from pathlib import Path
from types import SimpleNamespace
sys.path.insert(0,sys.argv[1])
import joint,versioning
versioning.require_builds=lambda *args:None
joint.ROOT=Path(sys.argv[3])
original=subprocess.Popen
def spawn(*args,**kwargs):
    return original([sys.executable,'-u','-c','import time;time.sleep(8)'],**kwargs)
joint.subprocess.Popen=spawn
def health(coro):
    coro.close()
    return {name:True for name in ('server','server_gateway','server_management_gateway','controller','controller_gateway','web')}
joint.asyncio.run=health
args=SimpleNamespace(web_host=None,controller_url=None,server_gateway_host=None,management_gateway_port=None,controller_gateway_host=None,simple=False)
joint.run(Path(sys.argv[2]),args)
'''
            proc=subprocess.Popen([sys.executable,'-c',code,str(ROOT/'management'),str(data),str(project)],
                cwd=ROOT,stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.PIPE,
                text=True,encoding='utf-8',env={**os.environ,'PYTHONIOENCODING':'utf-8'})
            try:
                deadline=time.monotonic()+15
                last_error=None
                while time.monotonic()<deadline:
                    if proc.poll() is not None:self.fail('joint failed: '+proc.stderr.read())
                    if (data/'joint.endpoint').exists():
                        try:
                            result=json.loads(request(data,'status'))
                            if result.get('supervisor')=='running':break
                        except (OSError,ValueError) as error:last_error=f'{type(error).__name__}: {error}'
                    time.sleep(.1)
                else:self.fail(f'joint endpoint did not become ready; exists={(data/"joint.endpoint").exists()}; last_error={last_error}')
                port,instance,secret=_record(data/'joint.endpoint')
                with self.assertRaises(AuthenticationError):
                    client_request(port,instance,os.urandom(len(secret)),b'stop')
                self.assertEqual(json.loads(request(data,'status'))['supervisor'],'running')
                self.assertEqual(request(data,'stop'),'OK')
                self.assertEqual(proc.wait(timeout=15),0,proc.stderr.read())
                self.assertEqual(json.loads(request(data,'status'))['supervisor'],'stopped')
            finally:
                if proc.poll() is None:proc.terminate();proc.wait(timeout=10)
                proc.stdout.close();proc.stderr.close()


if __name__=='__main__':unittest.main()
