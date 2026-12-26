import json,os,subprocess,sys,tempfile,unittest
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
class Configure(unittest.TestCase):
    def test_preserve_identity(self):
        with tempfile.TemporaryDirectory() as d:
            path=Path(d)/'start.json';original={'schema':1,'server_id':'unchanged','server_port':9601,'gateway_port':9602,'management_gateway_port':9603,'ledger':'unchanged'}
            path.write_text(json.dumps(original));path.chmod(0o600)
            cmd=[sys.executable,str(ROOT/'management/cg_cli.py'),'server','configure','--data-dir',d]
            subprocess.run(cmd+['--server-port','9701'],check=True,capture_output=True)
            expected={**original,'server_port':9701};self.assertEqual(json.loads(path.read_text()),expected)
            bad=subprocess.run(cmd+['--gateway-port','9701'],capture_output=True);self.assertNotEqual(bad.returncode,0);self.assertEqual(json.loads(path.read_text()),expected)
