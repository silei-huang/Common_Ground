"""The supervisor stop channel reaches a real child and handles parent EOF."""
import os
from pathlib import Path
import subprocess
import sys
import unittest

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'management'))
from process_control import spawn_with_stop


class ProcessControl(unittest.TestCase):
    def run_child(self, send):
        code=('import os,sys,threading;sys.path.insert(0,sys.argv[1]);'
              'from process_control import watch_stop;event=threading.Event();'
              'watch_stop(event.set,os.environ);print("ready",flush=True);'
              'sys.exit(0 if event.wait(5) else 7)')
        child,write_fd=spawn_with_stop([sys.executable,'-c',code,str(ROOT/'management')],
            env=os.environ,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
        try:
            self.assertEqual(child.stdout.readline().strip(),'ready')
            if send:os.write(write_fd,b'1')
            os.close(write_fd);write_fd=None
            _,err=child.communicate(timeout=7)
            self.assertEqual(child.returncode,0,err)
        finally:
            if write_fd is not None:os.close(write_fd)
            if child.poll() is None:child.kill();child.wait()

    def test_explicit_stop(self):self.run_child(True)
    def test_parent_exit_eof_stops_supervisor(self):self.run_child(False)


if __name__=='__main__':unittest.main()
