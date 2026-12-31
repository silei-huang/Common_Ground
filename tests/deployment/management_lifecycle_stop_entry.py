import os,sys,tempfile,subprocess,time,unittest,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'management'))
from domain_process import endpoint
class EntryStop(unittest.TestCase):
    def test_real_dispatch(self):
        with tempfile.TemporaryDirectory(prefix='cg-') as base:
            home=str(Path(base)/('long-deployment-'*10))
            Path(home).mkdir()
            env={**os.environ,'HOME':home}; children=[]
            try:
                for kind in ('server','controller'):
                    child='import os,threading;from management.process_control import watch_stop;e=threading.Event();watch_stop(e.set,os.environ);e.wait(60)'
                    code='import sys;from pathlib import Path;from domain_process import serve;serve(sys.argv[1],Path(sys.argv[2]),[sys.executable,"-c",sys.argv[3]])'
                    d=Path(home)/'.common-ground'/kind
                    proc=subprocess.Popen([sys.executable,'-c',code,kind,str(d),child],cwd=ROOT/'management',env=env);children.append(proc)
                    for _ in range(100):
                        if endpoint(kind,d)[0].exists():break
                        time.sleep(.05)
                    else:self.fail('socket missing')
                for index,kind in enumerate(('controller','server')):
                    cmd=[sys.executable,str(ROOT/'management/cg_cli.py'),kind,'stop']
                    result=subprocess.run(cmd,env=env,capture_output=True,text=True,timeout=25)
                    self.assertEqual(result.returncode,0,result.stderr)
                    self.assertIn('组件已停止',result.stdout)
                    children[1-index].wait(timeout=5)
                    if index==0:self.assertIsNone(children[0].poll())
                    self.assertIn('无需停止',subprocess.check_output(cmd,env=env,text=True))
            finally:
                for p in children:
                    if p.poll() is None:p.terminate();p.wait(timeout=20)
    def test_endpoint_isolation(self):
        with tempfile.TemporaryDirectory() as base:
            a=Path(base)/('a'*150);b=Path(base)/('b'*150)
            sock,lock=endpoint('server',a)
            self.assertLessEqual(len(os.fsencode(sock)),103)
            self.assertEqual(lock.parent,a.resolve())
            self.assertEqual(sock,endpoint('server',a)[0])
            self.assertNotEqual(sock,endpoint('controller',a)[0])
            self.assertNotEqual(sock,endpoint('server',b)[0])
    def test_joint_stopped(self):
        with tempfile.TemporaryDirectory(prefix='cg-') as home:
            result=subprocess.check_output([sys.executable,str(ROOT/'management/joint.py'),'status','--data-dir',home],text=True)
            self.assertFalse(json.loads(result)['running'])
