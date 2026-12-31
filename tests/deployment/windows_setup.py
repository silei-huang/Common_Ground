"""Exercise source setup and inspection with real Windows protected storage."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

if os.name != 'nt':
    raise RuntimeError('Windows runner required')
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'tests/deployment'))
sys.path.insert(0,str(ROOT))
from windows_secure_files import private_acl
from platform_support.secure_files import read_private_file


class WindowsSetup(unittest.TestCase):
    def test_server_and_controller_setup_with_protected_files(self):
        with tempfile.TemporaryDirectory(prefix='cg-setup-') as temporary:
            base=Path(temporary);private_acl(base)
            server=base/'application'/'server';controller=base/'application'/'controller'
            command=[sys.executable,str(ROOT/'management/cg_cli.py')]
            env={**os.environ,'CG_SETUP_PREPARED':'1','PYTHONIOENCODING':'utf-8'}
            def run(*args):
                result=subprocess.run([*command,*map(str,args)],cwd=ROOT,env=env,
                    capture_output=True,text=True,encoding='utf-8',timeout=30)
                self.assertEqual(result.returncode,0,result.stderr)
                return result.stdout
            run('server','setup','--data-dir',server,'--yes',
                '--server-port','19611','--gateway-port','19612','--management-gateway-port','19613')
            run('controller','setup','--data-dir',controller,'--yes',
                '--server-link',server/'controller-link.private.json',
                '--controller-port','19614','--gateway-port','19615')
            for path in (server/'start.json',server/'ledger.json',server/'ledger.json.lock',
                         server/'management.secret',controller/'start.json',
                         controller/'controller.json',controller/'state.json'):
                read_private_file(path,16*1024*1024)
            for kind,directory in (('server',server),('controller',controller)):
                report=json.loads(run(kind,'inspect','--data-dir',directory,'--json'))
                self.assertEqual(report['configuration'],'ready')
                self.assertFalse([issue for issue in report['issues'] if any(
                    word in issue for word in ('缺失','损坏','不一致','无效','权限不安全'))],report['issues'])


if __name__=='__main__':unittest.main()
