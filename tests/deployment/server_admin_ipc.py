"""Python supervisor talks to the production Rust Server's authenticated admin path."""
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'management'))
from admin_endpoint import AdminEndpoint, admin_request
import local_ipc
from local_ipc import AuthenticationError, client_request
from runtime_paths import server_executable
from platform_support.secure_files import read_private_file
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
sys.path.insert(0,str(ROOT/'controller'))
from main import registration_bytes


class ServerAdminIPC(unittest.TestCase):
    def test_real_rust_admin_authentication_and_commands(self):
        with tempfile.TemporaryDirectory(prefix='cg-rust-admin-') as temporary:
            root = Path(temporary)
            if os.name == 'nt':
                sys.path.insert(0, str(ROOT / 'tests/deployment'))
                from windows_secure_files import private_acl
                private_acl(root)
            def secret(name, data):
                path = root / name
                path.write_text(data * 64, encoding='ascii')
                path.chmod(0o600)
                if os.name == 'nt': private_acl(path)
                return str(path)
            manage, battle = secret('manage', 'a'), secret('battle', 'b')
            ledger = root / 'ledger'
            binary = server_executable(ROOT)
            subprocess.run([str(binary), 'auth-init', 'S1', str(ledger)], cwd=ROOT,
                           check=True, capture_output=True, timeout=20)
            first=Ed25519PrivateKey.generate();second=Ed25519PrivateKey.generate()
            public=lambda key:key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
            a=public(first);b=public(second);signed=registration_bytes('fixture-pair','S1',a,b)
            registration={'pair_id':'fixture-pair','server_id':'S1','version':1,
                          'a_public':list(a),'b_public':list(b),
                          'a_signature':list(first.sign(signed)),'b_signature':list(second.sign(signed))}
            fixture=root/'registration.json';fixture.write_text(json.dumps(registration),encoding='utf-8')
            subprocess.run([str(binary),'auth-approve','S1',str(ledger),str(fixture)],cwd=ROOT,
                           check=True,capture_output=True,timeout=20)
            if os.name == 'nt':
                self.assertTrue(read_private_file(ledger, 16 * 1024 * 1024))
                read_private_file(str(ledger) + '.lock', 1024)
            endpoint = AdminEndpoint(root / 'admin.sock')
            env = {**os.environ, **endpoint.environment,
                   'CG_SERVER_MODE':'managed', 'CG_MANAGED_SERVER_ID':'S1',
                   'CG_MANAGED_AUTH_LEDGER':str(ledger), 'CG_MANAGED_ADMIN_SOCKET':str(root/'admin.sock'),
                   'CG_MANAGED_MANAGEMENT_SECRET_FILE':manage, 'CG_MANAGED_BATTLE_SECRET_FILE':battle,
                   'CG_MANAGED_BIND':'127.0.0.1:0', 'CG_MANAGED_CAPACITY':'2'}
            proc = subprocess.Popen([str(binary)], cwd=ROOT, env=env,
                                    stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
            try:
                deadline = time.monotonic() + 15
                while time.monotonic() < deadline:
                    if proc.poll() is not None:
                        self.fail('Rust Server exited: ' + proc.stderr.read().decode(errors='replace'))
                    try:
                        result = admin_request(root/'admin.sock', {'type':'pending_list'})
                        break
                    except (ConnectionRefusedError, OSError):
                        time.sleep(.05)
                else:
                    self.fail('Rust admin endpoint did not become ready')
                self.assertEqual(result['type'], 'pending_list')
                with self.assertRaises(AuthenticationError):
                    client_request(int(endpoint.environment['CG_MANAGED_ADMIN_TCP_PORT']),
                        bytes.fromhex(endpoint.environment['CG_MANAGED_ADMIN_INSTANCE']),
                        os.urandom(32), b'{"type":"code_list"}')
                port = int(endpoint.environment['CG_MANAGED_ADMIN_TCP_PORT'])
                instance = bytes.fromhex(endpoint.environment['CG_MANAGED_ADMIN_INSTANCE'])
                secret_key = bytes.fromhex(endpoint.environment['CG_MANAGED_ADMIN_CREDENTIAL'])
                client_nonce = os.urandom(32);payload = b'{"type":"pending_list"}'
                with socket.create_connection(('127.0.0.1',port),timeout=5) as connection:
                    connection.sendall(client_nonce)
                    server_nonce=local_ipc._receive_exact(connection,32)
                    local_ipc._receive_exact(connection,32)
                    frame=local_ipc._tag(secret_key,b'request\0',instance,client_nonce,server_nonce,payload)+payload
                    local_ipc._send_frame(connection,frame)
                    local_ipc._read_frame(connection)
                with socket.create_connection(('127.0.0.1',port),timeout=5) as connection:
                    connection.sendall(client_nonce);local_ipc._receive_exact(connection,64)
                    local_ipc._send_frame(connection,frame)
                    self.assertEqual(connection.recv(1),b'')
                created = admin_request(root/'admin.sock', {'type':'code_create','lifetime':60,'note':'fixture'})
                self.assertEqual(created['type'], 'code_created')
                revoke = subprocess.run([str(binary),'auth-revoke-live',str(root/'admin.sock'),'missing-pair'],
                                        cwd=ROOT,capture_output=True,text=True,timeout=10)
                self.assertNotEqual(revoke.returncode,0)
                self.assertIn('live revocation rejected',revoke.stdout+revoke.stderr)
                accepted=subprocess.run([str(binary),'auth-revoke-live',str(root/'admin.sock'),'fixture-pair'],
                                        cwd=ROOT,capture_output=True,text=True,timeout=10)
                self.assertEqual(accepted.returncode,0,accepted.stderr)
                authorizations=admin_request(root/'admin.sock',{'type':'authorization_list'})
                self.assertTrue(any(item['pair_id']=='fixture-pair' and item['revoked']
                                    for item in authorizations['authorizations']))
                listing = admin_request(root/'admin.sock', {'type':'code_list'})
                self.assertIn(created['id'], [item['id'] for item in listing['codes']])
                if os.name == 'nt':
                    self.assertTrue(read_private_file(ledger, 16 * 1024 * 1024))
            finally:
                proc.terminate()
                try: proc.wait(timeout=10)
                except subprocess.TimeoutExpired: proc.kill();proc.wait()
                proc.stderr.close()
                endpoint.close()

    @unittest.skipUnless(os.name == 'nt', 'requires Windows ACLs')
    def test_rust_lifecycle_gate_rejects_untrusted_acl(self):
        sys.path.insert(0, str(ROOT / 'tests/deployment'))
        import win32security
        from windows_secure_files import private_acl
        with tempfile.TemporaryDirectory(prefix='cg-rust-gate-') as temporary:
            parent = Path(temporary); private_acl(parent)
            root = parent / 'data'; root.mkdir(); private_acl(root)
            ledger = root / 'ledger'; binary = server_executable(ROOT)
            initialized = subprocess.run([str(binary), 'auth-init', 'S1', str(ledger)],
                                         cwd=ROOT, capture_output=True, text=True, timeout=20)
            self.assertEqual(initialized.returncode, 0, initialized.stderr)
            before = ledger.read_bytes()
            gate = parent / '.cg-lifecycle' / 'gate.lock'
            self.assertTrue(gate.is_file())
            private_acl(gate, extra_sid=win32security.ConvertStringSidToSid('S-1-1-0'))
            rejected = subprocess.run([str(binary), 'auth-revoke', 'S1', str(ledger), 'missing'],
                                      cwd=ROOT, capture_output=True, text=True, timeout=20)
            self.assertNotEqual(rejected.returncode, 0)
            self.assertIn('ledger_lock_failed', rejected.stdout + rejected.stderr)
            self.assertEqual(ledger.read_bytes(), before)
            private_acl(gate)

    @unittest.skipUnless(os.name == 'nt', 'requires Windows ACLs')
    def test_rust_ledger_and_lock_reject_untrusted_acl(self):
        sys.path.insert(0, str(ROOT / 'tests/deployment'))
        import win32security
        from windows_secure_files import private_acl
        with tempfile.TemporaryDirectory(prefix='cg-rust-ledger-') as temporary:
            root=Path(temporary);private_acl(root);ledger=root/'ledger'
            binary=server_executable(ROOT)
            subprocess.run([str(binary),'auth-init','S1',str(ledger)],cwd=ROOT,
                           check=True,capture_output=True,timeout=20)
            before=ledger.read_bytes()
            everyone=win32security.ConvertStringSidToSid('S-1-1-0')
            private_acl(ledger,extra_sid=everyone)
            rejected=subprocess.run([str(binary),'auth-revoke','S1',str(ledger),'fixture'],
                                    cwd=ROOT,capture_output=True,text=True,timeout=20)
            self.assertNotEqual(rejected.returncode,0)
            self.assertIn('ledger_read_failed',rejected.stdout+rejected.stderr)
            self.assertEqual(ledger.read_bytes(),before)
            private_acl(ledger)
            private_acl(Path(str(ledger)+'.lock'),extra_sid=everyone)
            rejected=subprocess.run([str(binary),'auth-revoke','S1',str(ledger),'fixture'],
                                    cwd=ROOT,capture_output=True,text=True,timeout=20)
            self.assertNotEqual(rejected.returncode,0)
            self.assertIn('ledger_lock_failed',rejected.stdout+rejected.stderr)
            self.assertEqual(ledger.read_bytes(),before)


if __name__ == '__main__': unittest.main()
