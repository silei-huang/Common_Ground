"""Web listener must not depend on reverse DNS to become ready."""
import json
from pathlib import Path
import sys
import threading
import unittest
from unittest.mock import patch
from urllib.request import urlopen

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'management'))
from web_server import BoundHTTPServer,Handler


class WebStartup(unittest.TestCase):
    def test_listener_serves_without_reverse_dns(self):
        with patch('socket.getfqdn',side_effect=AssertionError('unexpected reverse DNS')):
            with BoundHTTPServer(('127.0.0.1',0),Handler) as server:
                worker=threading.Thread(target=server.serve_forever,daemon=True);worker.start()
                try:
                    with urlopen(f'http://127.0.0.1:{server.server_port}/runtime-config.json',timeout=3) as response:
                        self.assertEqual(response.status,200)
                        self.assertIn('controller_url',json.load(response))
                finally:
                    server.shutdown();worker.join(timeout=3)
                self.assertFalse(worker.is_alive())


if __name__=='__main__':unittest.main()
