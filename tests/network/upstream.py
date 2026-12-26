import sys,unittest
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parent.parent.parent/'management'))
from supervisor import gateway_upstream
class Upstream(unittest.TestCase):
 def test_bind_and_upstream_are_separate(self):
  self.assertEqual(gateway_upstream('server',{'bind_host':'0.0.0.0','server_port':9601},{}),('127.0.0.1','9601'))
  self.assertEqual(gateway_upstream('server',{'bind_host':'::'},{}),('::1','9001'))
  self.assertEqual(gateway_upstream('controller',{'gateway_upstream':'https://internal.example:9443'},{}),'https://internal.example:9443')
  self.assertEqual(gateway_upstream('server',{'gateway_upstream_host':'internal.example','gateway_upstream_port':9443},{'CG_GATEWAY_SERVER_TLS':'1'}),('internal.example','9443'))
 def test_remote_plaintext_and_credentials_are_rejected(self):
  with self.assertRaises(ValueError):gateway_upstream('server',{'gateway_upstream_host':'internal.example'}, {})
  with self.assertRaises(ValueError):gateway_upstream('controller',{'gateway_upstream':'http://internal.example:9604'}, {})
  with self.assertRaises(ValueError):gateway_upstream('controller',{'gateway_upstream':'https://user:secret@internal.example'}, {})
if __name__=='__main__':unittest.main()
