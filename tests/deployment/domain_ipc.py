"""Per-component supervisor uses the authenticated endpoint in production."""
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'management'))
from domain_process import remove_owned_endpoint, EndpointTransition, _record, endpoint, request, stop_component
from local_ipc import AuthenticationError, client_request
from platform_support.secure_files import close_private_lock, open_private_lock, publish_private_file


class DomainIPC(unittest.TestCase):
    def test_endpoint_cleanup_retries_only_sharing_violation(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / 'endpoint'
            path.write_bytes(b'fixture')
            info = path.stat()
            identity = (info.st_dev, info.st_ino)
            error = PermissionError('sharing violation')
            error.winerror = 32
            unlink = type(path).unlink
            calls = []
            def delayed(target):
                calls.append(target)
                if len(calls) == 1:
                    raise error
                unlink(target)
            with patch.object(type(path), 'unlink', delayed):
                remove_owned_endpoint(path, identity)
            self.assertEqual(len(calls), 2)
            self.assertFalse(path.exists())
            path.write_bytes(b'fixture')
            info = path.stat()
            identity = (info.st_dev, info.st_ino)
            with patch.object(type(path), 'unlink', side_effect=PermissionError('denied')) as denied:
                with self.assertRaises(PermissionError):
                    remove_owned_endpoint(path, identity)
                denied.assert_called_once()
            remove_owned_endpoint(path, (info.st_dev, info.st_ino + 1))
            self.assertTrue(path.exists())

    def test_stale_or_unlocked_record_is_not_contacted(self):
        with tempfile.TemporaryDirectory(prefix='cg-domain-stale-') as temporary:
            directory = Path(temporary)
            if os.name == 'nt':
                sys.path.insert(0, str(ROOT / 'tests/deployment'))
                from windows_secure_files import private_acl
                private_acl(directory)
            record, lock = endpoint('web', directory)
            with socket.socket() as fake:
                fake.bind(('127.0.0.1', 0));fake.listen(1);fake.settimeout(.2)
                payload={'schema':1,'port':fake.getsockname()[1],
                         'instance':os.urandom(16).hex(),'secret':os.urandom(32).hex()}
                publish_private_file(record,json.dumps(payload).encode())
                with self.assertRaisesRegex(ValueError, '缺少可信锁'):
                    request('web', directory, 'stop')
                fd,guard=open_private_lock(lock)
                close_private_lock(fd,guard)
                self.assertIsNone(request('web', directory, 'stop'))
                with self.assertRaises(socket.timeout):
                    fake.accept()

    def test_real_component_status_wrong_credential_stop_and_restart(self):
        with tempfile.TemporaryDirectory(prefix='cg-domain-ipc-') as temporary:
            directory = Path(temporary)
            if os.name == 'nt':
                sys.path.insert(0, str(ROOT / 'tests/deployment'))
                from windows_secure_files import private_acl
                private_acl(directory)
            code = ('import sys;from pathlib import Path;from domain_process import serve;'
                    'serve("web",Path(sys.argv[1]),[sys.executable,"-c","import time;time.sleep(60)"])')
            for iteration in range(2):
                launch=os.urandom(16)
                proc = subprocess.Popen([sys.executable, '-c', code, str(directory)],
                    cwd=ROOT/'management', stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True,
                    env={**os.environ,'CG_DOMAIN_LAUNCH_INSTANCE':launch.hex()})
                try:
                    deadline = time.monotonic() + 12
                    while time.monotonic() < deadline:
                        if proc.poll() is not None:
                            self.fail('supervisor failed: ' + proc.stderr.read())
                        try:
                            value = request('web', directory, 'status')
                            if value:
                                break
                        except EndpointTransition:
                            pass
                        time.sleep(.05)
                    else:
                        self.fail('supervisor did not become ready')
                    self.assertTrue(json.loads(value)['running'])
                    with self.assertRaisesRegex(ValueError,'another launch'):
                        request('web',directory,'stop',expected_instance=os.urandom(16))
                    self.assertTrue(json.loads(request('web',directory,'status'))['running'])
                    port, instance, secret = _record(endpoint('web', directory)[0])
                    self.assertEqual(instance,launch)
                    with self.assertRaises(AuthenticationError):
                        client_request(port, instance, os.urandom(len(secret)), b'stop')
                    self.assertTrue(json.loads(request('web', directory, 'status'))['running'])
                    if iteration==0:
                        self.assertEqual(request('web',directory,'stop',expected_instance=instance),'OK')
                    else:
                        self.assertEqual(stop_component('web',directory),'组件已停止')
                    self.assertEqual(proc.wait(timeout=15), 0, proc.stderr.read())
                    self.assertIsNone(request('web', directory, 'status'))
                finally:
                    if proc.poll() is None:
                        proc.terminate()
                        proc.wait(timeout=10)
                    proc.stderr.close()


if __name__ == '__main__':
    unittest.main()
