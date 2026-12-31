"""Exercise real child entry points with a non-UTF-8 redirected Windows console."""
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time
import unittest
import urllib.error
import urllib.request

ROOT=Path(__file__).resolve().parents[2]


@unittest.skipUnless(os.name=='nt','Windows redirected console encoding')
class WindowsConsoleStartup(unittest.TestCase):
    def test_web_and_cli_work_with_cp1252_output(self):
        with tempfile.TemporaryDirectory(prefix='cg-encoding-') as home:
            env={**os.environ,'HOME':home,'USERPROFILE':home,'PYTHONIOENCODING':'cp1252:strict','PYTHONUTF8':'0'}
            cli=subprocess.run([sys.executable,'-X','utf8=0',str(ROOT/'management/cg_cli.py'),
                                'server','stop','--data-dir',str(Path(home)/'server')],
                               cwd=ROOT,env=env,capture_output=True,timeout=20)
            self.assertEqual(cli.returncode,0,cli.stderr.decode('ascii','replace'))
            self.assertNotIn(b'UnicodeEncodeError',cli.stderr)
            with socket.socket() as probe:
                probe.bind(('127.0.0.1',0));port=probe.getsockname()[1]
            process=subprocess.Popen([sys.executable,'-X','utf8=0',str(ROOT/'management/web_server.py'),
                                      '--port',str(port)],cwd=ROOT,env=env,
                                     stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
            try:
                deadline=time.monotonic()+20
                while time.monotonic()<deadline:
                    if process.poll() is not None:
                        self.fail('Web exited: '+process.stderr.read().decode('ascii','replace'))
                    try:
                        with urllib.request.urlopen(f'http://127.0.0.1:{port}/runtime-config.json',timeout=1) as response:
                            self.assertEqual(response.status,200);break
                    except (OSError,urllib.error.URLError):time.sleep(.1)
                else:self.fail('Web did not become reachable')
                self.assertIsNone(process.poll())
            finally:
                process.terminate();process.communicate(timeout=10)


if __name__=='__main__':unittest.main()
