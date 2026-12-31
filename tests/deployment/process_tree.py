"""A managed supervisor stops its child on explicit stop and parent loss."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'management'))
from domain_process import EndpointTransition, request, stop_component


class ProcessTree(unittest.TestCase):
    def exercise(self, abnormal):
        with tempfile.TemporaryDirectory(prefix='cg-tree-') as temporary:
            root=Path(temporary)
            if os.name=='nt':
                sys.path.insert(0,str(ROOT/'tests/deployment'))
                from windows_secure_files import private_acl
                private_acl(root)
            ready=root/'ready';stopped=root/'stopped'
            child_code='''
import os,signal,subprocess,sys,threading
from pathlib import Path
from management.process_control import watch_stop
event=threading.Event()
signal.signal(signal.SIGTERM,lambda *_:event.set())
watch_stop(event.set,os.environ)
child=subprocess.Popen([sys.executable,'-c','import time;time.sleep(60)'])
Path(sys.argv[1]).write_text('ready')
if not event.wait(20):sys.exit(7)
child.terminate();child.wait(timeout=5)
Path(sys.argv[2]).write_text('stopped')
'''
            code=('import sys;from pathlib import Path;from domain_process import serve;'
                  'serve("server",Path(sys.argv[1]),[sys.executable,"-c",sys.argv[2],sys.argv[3],sys.argv[4]])')
            proc=subprocess.Popen([sys.executable,'-c',code,str(root),child_code,str(ready),str(stopped)],
                cwd=ROOT/'management',stdout=subprocess.DEVNULL,stderr=subprocess.PIPE,text=True)
            try:
                deadline=time.monotonic()+12
                while time.monotonic()<deadline:
                    if proc.poll() is not None:self.fail('manager failed: '+proc.stderr.read())
                    try:
                        if ready.exists() and request('server',root,'status'):break
                    except EndpointTransition:pass
                    time.sleep(.05)
                else:self.fail('managed process did not become ready')
                if abnormal:
                    proc.kill();proc.wait(timeout=5)
                else:
                    self.assertEqual(stop_component('server',root),'组件已停止')
                    self.assertEqual(proc.wait(timeout=10),0)
                deadline=time.monotonic()+8
                while not stopped.exists() and time.monotonic()<deadline:time.sleep(.05)
                self.assertTrue(stopped.exists(),'supervisor did not wait for child shutdown')
            finally:
                if proc.poll() is None:proc.kill();proc.wait(timeout=5)
                proc.stderr.close()

    def test_explicit_stop_reaps_child(self):self.exercise(False)
    def test_manager_exit_stops_and_reaps_child(self):self.exercise(True)


if __name__=='__main__':unittest.main()
