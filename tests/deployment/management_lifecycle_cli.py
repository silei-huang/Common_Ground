"""Management smoke tests; no network downloads or live project data."""
import json,os,subprocess,sys,tempfile,time,unittest
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
class ManagementCLI(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory(prefix='cg-management-cli-')
        self.addCleanup(self.temp.cleanup)
        self.env={**os.environ,'HOME':self.temp.name}
    def run_cli(self,name,*args,check=True):
        return subprocess.run(["/bin/sh",str(ROOT/name),*args],cwd=ROOT,env=self.env,text=True,capture_output=True,check=check,timeout=10)
    def test_versions(self):
        for name in ('cg','cg-server','cg-controller','cg-web'):
            self.assertIn('0.2.0',self.run_cli(name,'version').stdout)
    def test_web_configuration(self):
        self.run_cli('cg-web','configure','--port','19461','--controller-url','http://localhost:19462')
        report=json.loads(self.run_cli('cg-web','inspect','--json').stdout)
        self.assertEqual(report['configuration']['port'],19461)
        self.assertEqual(report['configuration']['controller_url'],'http://localhost:19462')
        self.assertFalse(json.loads(self.run_cli('cg-web','status','--json').stdout)['running'])
        bad=self.run_cli('cg-web','configure','--controller-url','http://user:secret@host',check=False)
        self.assertNotEqual(bad.returncode,0)
        self.assertEqual(json.loads(self.run_cli('cg-web','inspect','--json').stdout)['configuration']['port'],19461)
    def test_endpoint_transition(self):
        import fcntl, threading
        sys.path.insert(0,str(ROOT/'management'))
        from domain_process import endpoint, request, EndpointTransition
        directory=Path(self.temp.name)/('long-'*35)
        directory.mkdir()
        sock,lock=endpoint('web',directory)
        with os.fdopen(os.open(lock,os.O_CREAT|os.O_RDWR,0o600),'w') as fd:
            fcntl.flock(fd,fcntl.LOCK_EX)
            timer=threading.Timer(.2,lambda:fcntl.flock(fd,fcntl.LOCK_UN))
            timer.start()
            try:self.assertIsNone(request('web',directory,'status'))
            finally:timer.join()
            fcntl.flock(fd,fcntl.LOCK_EX)
            with self.assertRaises(EndpointTransition):request('web',directory,'status')
    def test_process_lifecycle(self):
        base=[sys.executable,str(ROOT/'management/domain_process.py'),'--data-dir',self.temp.name,'web']
        proc=subprocess.Popen(base+['start',sys.executable,'-c','import time;time.sleep(30)'],stdout=subprocess.DEVNULL,stderr=subprocess.PIPE,text=True)
        try:
            for _ in range(50):
                report=json.loads(subprocess.check_output(base+['status'],text=True))
                if report['running']:break
                if proc.poll() is not None:self.fail('process failed to start')
                time.sleep(.05)
            else:self.fail('process start timed out')
            subprocess.run(base+['stop'],check=True,timeout=5)
            self.assertEqual(proc.wait(timeout=15),0)
            self.assertFalse(json.loads(subprocess.check_output(base+['status'],text=True))['running'])
        finally:
            if proc.poll() is None:proc.terminate();proc.wait(timeout=10)
            proc.stderr.close()
if __name__=='__main__':unittest.main()
