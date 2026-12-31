"""Independent-process checks for the data-directory lifecycle gate."""
import os
import socket
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT))
from platform_support.lifecycle import lifecycle_gate
from platform_support.secure_files import create_private_file,ensure_private_directory

class LifecycleGate(unittest.TestCase):
    def test_exclusive_blocks_other_process_and_recovers(self):
        with tempfile.TemporaryDirectory(prefix='cg-life-') as tmp:
            parent=Path(tmp).resolve()/'private';ensure_private_directory(parent)
            root=parent/'data'
            code=('import sys;from platform_support.lifecycle import lifecycle_gate;'
                  'g=lifecycle_gate(sys.argv[1]);g.__enter__();print("ready",flush=True);sys.stdin.read()')
            env={**os.environ,'PYTHONPATH':str(ROOT)}
            with lifecycle_gate(root,exclusive=True):
                denied=subprocess.run([sys.executable,'-c',code,str(root)],input='',text=True,capture_output=True,env=env,timeout=10)
                self.assertNotEqual(denied.returncode,0)
                self.assertIn('lifecycle is in use',denied.stderr)
            child=subprocess.Popen([sys.executable,'-c',code,str(root)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env)
            try:
                self.assertEqual(child.stdout.readline().strip(),'ready')
                with self.assertRaises(BlockingIOError):
                    with lifecycle_gate(root,exclusive=True):pass
            finally:
                child.stdin.close();child.wait(timeout=10);child.stdout.close();child.stderr.close()
            with lifecycle_gate(root,exclusive=True):pass

    def test_shared_participants_can_coexist(self):
        with tempfile.TemporaryDirectory(prefix='cg-life-') as tmp:
            parent=Path(tmp).resolve()/'private';ensure_private_directory(parent)
            with lifecycle_gate(parent/'data'):
                with lifecycle_gate(parent/'data'):pass

    def test_controller_migration_cannot_read_source_during_reset(self):
        with tempfile.TemporaryDirectory(prefix='cg-life-migrate-') as tmp:
            base = Path(tmp).resolve()
            source_parent = base / 'source'; destination_parent = base / 'destination'
            ensure_private_directory(source_parent); ensure_private_directory(destination_parent)
            source = source_parent / 'controller'; destination = destination_parent / 'controller'
            ensure_private_directory(source); ensure_private_directory(destination)
            code = ("import sys; from types import SimpleNamespace; from cg_authorize import migrate_controller; "
                    "migrate_controller(sys.argv[1], SimpleNamespace(input='unused', info=sys.argv[2]))")
            env = {**os.environ, 'PYTHONPATH': os.pathsep.join((str(ROOT), str(ROOT/'management')))}
            with lifecycle_gate(source, exclusive=True):
                result = subprocess.run([sys.executable, '-c', code, str(destination), str(source/'controller.json')],
                                        text=True, capture_output=True, env=env, timeout=15)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('lifecycle is in use', result.stderr)
            self.assertEqual(list(destination.iterdir()), [])

    def test_controller_migration_preserves_verified_grant(self):
        import contextlib
        import io
        import json
        from types import SimpleNamespace
        from cryptography.hazmat.primitives import serialization
        from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
        sys.path[:0] = [str(ROOT/'management'), str(ROOT/'controller')]
        from cg_authorize import migrate_controller
        from main import registration_bytes
        with tempfile.TemporaryDirectory(prefix='cg-life-migrate-ok-') as tmp:
            base = Path(tmp).resolve()
            source = base/'old'/'controller'; destination = base/'new'/'controller'
            for directory in (source.parent, source, destination.parent, destination, destination/'packages'):
                ensure_private_directory(directory)
            first = Ed25519PrivateKey.generate(); second = Ed25519PrivateKey.generate()
            public = lambda k: k.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)
            a, b = public(first), public(second)
            message = registration_bytes('pair-fixture', 'S1', a, b)
            registration = {'pair_id':'pair-fixture', 'server_id':'S1', 'version':1,
                            'a_public':list(a), 'b_public':list(b),
                            'a_signature':list(first.sign(message)), 'b_signature':list(second.sign(message))}
            private = second.private_bytes(serialization.Encoding.Raw, serialization.PrivateFormat.Raw,
                                           serialization.NoEncryption())
            def write(path, data): create_private_file(path, json.dumps(data).encode())
            write(source/'registration.json', registration)
            write(source/'state.json', {'schema':1, 'disabled':{}})
            write(source/'controller.json', {'controller_state_file':str(source/'state.json'),
                  'pairs':{'pair-fixture':{'enabled':True,'server_id':'S1','a_public':a.hex(),
                                            'b_private_hex':private.hex()}}})
            write(destination/'controller.json', {'servers':{'S1':{}}})
            write(destination/'state.json', {'schema':1,'disabled':{}})
            args = SimpleNamespace(input=str(source/'registration.json'), info=str(source/'controller.json'), yes=True)
            with contextlib.redirect_stdout(io.StringIO()): migrate_controller(destination, args)
            packages = list((destination/'packages').glob('*.json'))
            self.assertEqual(len(packages), 1)
            package = json.loads(packages[0].read_bytes())
            self.assertEqual((package['pair_id'], package['server_id'], package['a_public']),
                             ('pair-fixture', 'S1', a.hex()))
            self.assertEqual(package['b_private_hex'], private.hex())
            self.assertTrue((source/'controller.json').exists())

    @unittest.skipUnless(os.name == 'nt', 'requires Windows ACLs')
    def test_controller_migration_rejects_untrusted_source_acl(self):
        import json
        from types import SimpleNamespace
        import win32security
        sys.path[:0] = [str(ROOT/'management'), str(ROOT/'tests/deployment')]
        from cg_authorize import migrate_controller
        from windows_secure_files import private_acl
        with tempfile.TemporaryDirectory(prefix='cg-life-migrate-acl-') as tmp:
            base=Path(tmp).resolve(); source=base/'old'; destination=base/'new'
            ensure_private_directory(source); ensure_private_directory(destination)
            registration=source/'registration.json'; config=source/'controller.json'
            create_private_file(registration,json.dumps({'pair_id':'pair'}).encode())
            create_private_file(config,b'{}')
            private_acl(config,extra_sid=win32security.ConvertStringSidToSid('S-1-1-0'))
            args=SimpleNamespace(input=str(registration),info=str(config),yes=True)
            with self.assertRaises((ValueError, PermissionError)): migrate_controller(destination,args)
            self.assertEqual(list(destination.iterdir()), [])
            private_acl(config)

    def test_launcher_migration_cannot_read_source_during_reset(self):
        with tempfile.TemporaryDirectory(prefix='cg-life-migrate-a-lock-') as tmp:
            base=Path(tmp).resolve(); source_parent=base/'source'; destination_parent=base/'destination'
            ensure_private_directory(source_parent);ensure_private_directory(destination_parent)
            source=source_parent/'launcher'; destination=destination_parent/'launcher'
            ensure_private_directory(source);ensure_private_directory(destination)
            code=("import sys;from pathlib import Path;from types import SimpleNamespace; "
                  "from cg_authorize import migrate_a; "
                  "migrate_a(Path(sys.argv[1]),SimpleNamespace(input='unused',draft=sys.argv[2],info='unused'))")
            env={**os.environ,'PYTHONPATH':os.pathsep.join((str(ROOT),str(ROOT/'management')))}
            with lifecycle_gate(source,exclusive=True):
                result=subprocess.run([sys.executable,'-c',code,str(destination),str(source/'key.pk8')],
                                      text=True,capture_output=True,env=env,timeout=15)
            self.assertNotEqual(result.returncode,0)
            self.assertIn('lifecycle is in use',result.stderr)
            self.assertEqual(list(destination.iterdir()),[])

    def test_launcher_migration_preserves_verified_key(self):
        import base64
        import contextlib
        import io
        import json
        from types import SimpleNamespace
        from cryptography.hazmat.primitives import serialization
        from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
        sys.path[:0] = [str(ROOT/'management'), str(ROOT/'controller')]
        from cg_authorize import migrate_a
        from main import registration_bytes
        with tempfile.TemporaryDirectory(prefix='cg-life-migrate-a-') as tmp:
            base=Path(tmp).resolve(); source=base/'old'; destination=base/'new'
            ensure_private_directory(source); ensure_private_directory(destination)
            first=Ed25519PrivateKey.generate(); second=Ed25519PrivateKey.generate()
            public=lambda k:k.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
            a,b=public(first),public(second); message=registration_bytes('pair-fixture','S1',a,b)
            reg={'pair_id':'pair-fixture','server_id':'S1','version':1,'a_public':list(a),'b_public':list(b),
                 'a_signature':list(first.sign(message)),'b_signature':list(second.sign(message))}
            raw=first.private_bytes(serialization.Encoding.DER,serialization.PrivateFormat.PKCS8,serialization.NoEncryption())
            create_private_file(source/'key.pk8',raw)
            create_private_file(source/'registration.json',json.dumps(reg).encode())
            create_private_file(source/'info.json',json.dumps({'schema':1,'server_id':'S1','server_url':'wss://example.invalid/battle'}).encode())
            args=SimpleNamespace(input=str(source/'registration.json'),draft=str(source/'key.pk8'),info=str(source/'info.json'),yes=True)
            with contextlib.redirect_stdout(io.StringIO()): migrate_a(destination,args)
            packages=list(destination.glob('authorization-*.json')); self.assertEqual(len(packages),1)
            package=json.loads(packages[0].read_bytes())
            self.assertEqual(package['pair_id'],'pair-fixture')
            self.assertEqual(base64.b64decode(package['private_pkcs8']),raw)
            self.assertEqual((source/'key.pk8').read_bytes(),raw)

    def test_server_migration_preserves_ledger_and_identity(self):
        import contextlib
        import io
        import json
        from types import SimpleNamespace
        sys.path.insert(0,str(ROOT/'management'))
        from cg_authorize import migrate_server
        from runtime_paths import server_executable
        from platform_support.secure_files import read_private_file
        with tempfile.TemporaryDirectory(prefix='cg-life-migrate-server-') as tmp:
            base=Path(tmp).resolve(); oldparent=base/'old'; newparent=base/'new'
            source=oldparent/'server'; destination=newparent/'server'
            for directory in (oldparent,source,newparent): ensure_private_directory(directory)
            ledger=source/'ledger.json'; binary=server_executable(ROOT)
            subprocess.run([str(binary),'auth-init','S1',str(ledger)],cwd=ROOT,check=True,capture_output=True,timeout=20)
            secrets={}
            for name in ('management_secret','battle_secret','gateway_access_secret'):
                file=source/(name+'.secret');create_private_file(file,(name*4).encode());secrets[name]=str(file)
            cfg={'server_id':'S1','ledger':str(ledger),**secrets}
            create_private_file(source/'start.json',json.dumps(cfg).encode())
            before=read_private_file(ledger,16*1024*1024)
            args=SimpleNamespace(input=str(source/'start.json'),battle_url='wss://example.invalid/battle',
                                 management_url='wss://example.invalid/management',yes=True)
            with contextlib.redirect_stdout(io.StringIO()): migrate_server(destination,args)
            self.assertEqual(read_private_file(destination/'ledger.json',16*1024*1024),before)
            installed=json.loads(read_private_file(destination/'start.json',65536))
            self.assertEqual(installed['server_id'],'S1')
            self.assertEqual(read_private_file(ledger,16*1024*1024),before)
            from platform_support.secure_files import open_private_lock,close_private_lock
            from file_lock import lock_exclusive_nonblocking
            lock=Path(str(ledger)+'.lock'); fd,guard=open_private_lock(lock,create=False)
            try:
                lock_exclusive_nonblocking(fd)
                with self.assertRaisesRegex(ValueError,'仍在使用'):
                    migrate_server(newparent/'server-busy',args)
            finally:
                close_private_lock(fd,guard)
            lock.unlink()
            with self.assertRaisesRegex(ValueError,'锁文件'):
                migrate_server(newparent/'server-missing',args)
            self.assertFalse(lock.exists())
            self.assertFalse((newparent/'server-missing').exists())

    def test_running_rust_server_prevents_reset(self):
        sys.path.insert(0,str(ROOT/'management'))
        from runtime_paths import server_executable
        import joint
        with tempfile.TemporaryDirectory(prefix='cg-life-rust-') as tmp:
            parent=Path(tmp).resolve()/'private';ensure_private_directory(parent)
            root=parent/'data';ensure_private_directory(root)
            server=root/'server';ensure_private_directory(server)
            create_private_file(root/'joint.json',b'{"web_port":9606,"web_host":"127.0.0.1"}')
            for name,byte in (('management.secret',b'a'),('battle.secret',b'b')):
                create_private_file(server/name,byte*64)
            binary=server_executable(ROOT);ledger=server/'ledger.json'
            subprocess.run([str(binary),'auth-init','S1',str(ledger)],cwd=ROOT,check=True,capture_output=True,timeout=30)
            with socket.socket() as probe:
                probe.bind(('127.0.0.1',0));port=probe.getsockname()[1]
            env={**os.environ,'CG_SERVER_MODE':'managed','CG_MANAGED_SERVER_ID':'S1',
                 'CG_MANAGED_AUTH_LEDGER':str(ledger),'CG_MANAGED_ADMIN_SOCKET':str(server/'admin.sock'),
                 'CG_MANAGED_MANAGEMENT_SECRET_FILE':str(server/'management.secret'),
                 'CG_MANAGED_BATTLE_SECRET_FILE':str(server/'battle.secret'),
                 'CG_MANAGED_BIND':f'127.0.0.1:{port}','CG_MANAGED_CAPACITY':'2'}
            with socket.socket() as probe:
                probe.bind(('127.0.0.1',0));admin_port=probe.getsockname()[1]
            env.update(CG_MANAGED_ADMIN_TCP_PORT=str(admin_port),
                       CG_MANAGED_ADMIN_INSTANCE=os.urandom(16).hex(),
                       CG_MANAGED_ADMIN_CREDENTIAL=os.urandom(32).hex())
            child=subprocess.Popen([str(binary)],cwd=ROOT,env=env,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
            try:
                deadline=time.monotonic()+20
                while time.monotonic()<deadline:
                    if child.poll() is not None:self.fail(child.stderr.read().decode(errors='replace'))
                    try:
                        with socket.create_connection(('127.0.0.1',port),timeout=.2):break
                    except OSError:time.sleep(.05)
                else:self.fail('Rust server did not become ready')
                with self.assertRaisesRegex(ValueError,'正在使用'):
                    joint.dev_reset(root,False,'RESET')
                self.assertTrue(ledger.is_file())
            finally:
                child.terminate()
                try:child.wait(timeout=10)
                except subprocess.TimeoutExpired:child.kill();child.wait(timeout=10)
                child.stderr.close()

if __name__=='__main__':unittest.main()
