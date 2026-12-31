"""Isolated cross-platform development reset safety contract."""
import contextlib
import io
import os
from pathlib import Path
import sys
import subprocess
import json
import socket
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
MARKER = b'{"web_port":9606,"web_host":"127.0.0.1"}'
sys.path.insert(0, str(ROOT / 'management'))

import joint
from file_lock import lock_exclusive_nonblocking
from platform_support.secure_files import (
    ensure_private_directory,
    create_private_file,
    read_private_file,
)


class DevReset(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix='cg-reset-')
        self.addCleanup(self.temp.cleanup)

        self.base = Path(self.temp.name).resolve()
        self.root = self.base / 'state'
        ensure_private_directory(self.root)

        create_private_file(self.root / 'joint.json', MARKER)
        self.outside = self.base / 'unrelated.txt'
        self.outside.write_bytes(b'keep')

    def reset(self, confirmation='RESET'):
        with contextlib.redirect_stdout(io.StringIO()):
            joint.dev_reset(self.root, False, confirmation)

    def assert_unchanged(self):
        self.assertTrue(self.root.is_dir())
        self.assertEqual(
            (self.root / 'joint.json').read_bytes(), MARKER,
        )
        self.assertEqual(self.outside.read_bytes(), b'keep')
        self.assertEqual(
            list(self.base.glob('.common-ground-retired-*')), [],
        )
        self.assertEqual(list(self.base.glob('.cg-reset-locks-*')), [])

    def test_unknown_file_is_preserved(self):
        unknown = self.root / 'personal.txt'
        unknown.write_bytes(b'private')
        with self.assertRaises(ValueError):
            self.reset()
        self.assert_unchanged()
        self.assertEqual(unknown.read_bytes(), b'private')

    def test_unrelated_gate_lock_is_not_recognized(self):
        unknown = self.root / 'gate.lock'
        create_private_file(unknown, b'not a lifecycle gate')
        with self.assertRaises(ValueError):
            self.reset()
        self.assert_unchanged()
        self.assertEqual(unknown.read_bytes(), b'not a lifecycle gate')

    def test_unknown_nested_lifecycle_directory_is_preserved(self):
        packages = self.root / 'packages'; ensure_private_directory(packages)
        unknown = packages / '.cg-lifecycle'; ensure_private_directory(unknown)
        create_private_file(unknown / 'gate.lock', b'private')
        with self.assertRaises(ValueError):
            self.reset()
        self.assert_unchanged()
        self.assertTrue(unknown.is_dir())

    def test_unrecognized_file_in_lifecycle_directory_is_preserved(self):
        gate = self.root / '.cg-lifecycle'; ensure_private_directory(gate)
        create_private_file(gate / 'ledger.json', b'private')
        with self.assertRaises(ValueError):
            self.reset()
        self.assert_unchanged()
        self.assertTrue((gate / 'ledger.json').is_file())

    def test_unknown_directory_is_preserved(self):
        unknown = self.root / 'personal'
        unknown.mkdir()
        with self.assertRaises(ValueError):
            self.reset()
        self.assert_unchanged()
        self.assertTrue(unknown.is_dir())

    def test_unconfirmed_reset_does_not_move_state(self):
        from unittest.mock import patch
        with patch.object(sys.stdin, 'isatty', return_value=False):
            with self.assertRaises(ValueError):
                self.reset('NO')
        self.assert_unchanged()

    def test_output_failure_releases_locks_and_leaves_data(self):
        from unittest.mock import patch
        lock=self.root/'ledger.json.lock'
        create_private_file(lock,b'')
        with patch('builtins.print', side_effect=BrokenPipeError):
            with self.assertRaises(BrokenPipeError): self.reset()
        self.assert_unchanged()
        fd=os.open(lock,os.O_RDWR)
        try:lock_exclusive_nonblocking(fd)
        finally:os.close(fd)

    def test_missing_recognition_marker_is_refused(self):
        (self.root / 'joint.json').unlink()
        with self.assertRaises(ValueError):
            self.reset()
        self.assertTrue(self.root.is_dir())
        self.assertEqual(self.outside.read_bytes(), b'keep')

    def test_marker_filename_without_project_configuration_is_refused(self):
        (self.root/'joint.json').write_bytes(b'{}')
        with self.assertRaisesRegex(ValueError, '标记'):self.reset()
        self.assertTrue(self.root.is_dir())
        self.assertEqual((self.root/'joint.json').read_bytes(),b'{}')

    def test_large_valid_legacy_ledger_can_be_recognized(self):
        (self.root/'joint.json').unlink()
        record={'schema':1,'server_id':'synthetic','registrations':[],
                'nonces':[['pair',[0]*32,1]]*14000,'requests':[]}
        payload=json.dumps(record).encode()
        self.assertGreater(len(payload),1024*1024)
        create_private_file(self.root/'server-ledger.json',payload)
        self.reset()
        retired=list(self.base.glob('.common-ground-retired-*'))
        self.assertEqual((retired[0]/'0-state'/'server-ledger.json').read_bytes(),payload)

    def test_source_parent_with_dotdot_is_refused(self):
        with self.assertRaisesRegex(ValueError, '源码目录'):
            joint.dev_reset(ROOT/'..', False, 'RESET')

    def test_active_lock_prevents_reset(self):
        lock = self.root / 'ledger.json.lock'
        create_private_file(lock, b'')
        fd = os.open(lock, os.O_RDWR)
        try:
            lock_exclusive_nonblocking(fd)
            with self.assertRaises(ValueError):
                self.reset()
            self.assert_unchanged()
        finally:
            os.close(fd)

    def test_other_process_lock_prevents_reset(self):
        lock = self.root / 'ledger.json.lock'
        create_private_file(lock, b'')
        code = ('import os,sys; from file_lock import lock_exclusive_nonblocking; '
                'f=os.open(sys.argv[1],os.O_RDWR); lock_exclusive_nonblocking(f); '
                'print("ready",flush=True); sys.stdin.read()')
        child = subprocess.Popen([sys.executable, '-c', code, str(lock)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            env={**os.environ, 'PYTHONPATH': str(ROOT / 'management')}, text=True)
        try:
            self.assertEqual(child.stdout.readline().strip(), 'ready')
            with self.assertRaises(ValueError): self.reset()
            self.assert_unchanged()
        finally:
            child.stdin.close(); child.wait(timeout=10)
            child.stdout.close(); child.stderr.close()

    def test_other_process_with_private_lock_guard_prevents_reset(self):
        lock = self.root/'ledger.json.lock'
        create_private_file(lock, b'')
        code = ('import sys; from platform_support.secure_files import open_private_lock; '
                'from file_lock import lock_exclusive_nonblocking; '
                'fd,guard=open_private_lock(sys.argv[1]); lock_exclusive_nonblocking(fd); '
                'print("ready",flush=True); sys.stdin.read()')
        child = subprocess.Popen([sys.executable, '-c', code, str(lock)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            env={**os.environ, 'PYTHONPATH': os.pathsep.join((str(ROOT),str(ROOT/'management')))}, text=True)
        try:
            self.assertEqual(child.stdout.readline().strip(), 'ready')
            with self.assertRaisesRegex(ValueError, '正在使用'): self.reset()
            self.assert_unchanged()
        finally:
            child.stdin.close(); child.wait(timeout=10)
            child.stdout.close(); child.stderr.close()

    @unittest.skipIf(os.name == 'nt', 'reproduction uses POSIX path enumeration')
    def test_lock_created_after_enumeration_prevents_reset(self):
        """A newly started independent actor must not be moved while holding its lock."""
        from unittest.mock import patch
        server=self.root/'server';ensure_private_directory(server)
        create_private_file(server/'ledger.json', b'{}')
        original=Path.rglob;children=[];observed=[]
        def race(path,pattern):
            entries=list(original(path,pattern))
            if path==self.root and pattern=='*.lock':
                code=('import sys\nfrom file_lock import lock_exclusive_nonblocking\n'
                      'from platform_support.secure_files import open_private_lock\n'
                      'try:\n f,guard=open_private_lock(sys.argv[1]);lock_exclusive_nonblocking(f)\n'
                      'except BlockingIOError:\n print("blocked",flush=True)\n'
                      'else:\n print("ready",flush=True);sys.stdin.read()')
                child=subprocess.Popen([sys.executable,'-c',code,str(server/'ledger.json.lock')],
                    stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,
                    env={**os.environ,'PYTHONPATH':os.pathsep.join((str(ROOT),str(ROOT/'management')))})
                children.append(child)
                observed.append(child.stdout.readline().strip())
            return iter(entries)
        try:
            with patch.object(Path,'rglob',new=race):self.reset()
            self.assertEqual(observed,['blocked'],'new actor acquired a lock while reset was in progress')
            self.assertFalse(self.root.exists())
        finally:
            for child in children:
                child.stdin.close();child.wait(timeout=10);child.stdout.close();child.stderr.close()

    def test_rust_initialization_cannot_start_during_reset(self):
        """The Rust ledger entry point must participate in lifecycle exclusion."""
        from unittest.mock import patch
        from runtime_paths import server_executable
        server=self.root/'server';ensure_private_directory(server)
        original=Path.rglob;observed=[]
        def attempt():
            observed.append(subprocess.run([str(server_executable(ROOT)),'auth-init','S1',str(server/'ledger.json')],
                cwd=ROOT,capture_output=True,timeout=20))
        def race(path,pattern):
            entries=list(original(path,pattern))
            if path==self.root and pattern=='*.lock':attempt()
            return iter(entries)
        if os.name=='nt':
            from platform_support.windows_secure_files import ResetDirectoryGuard
            move=ResetDirectoryGuard.move
            def guarded_move(guard,destination):
                attempt();return move(guard,destination)
            fault=patch.object(ResetDirectoryGuard,'move',new=guarded_move)
        else:fault=patch.object(Path,'rglob',new=race)
        with fault:self.reset()
        self.assertEqual(len(observed),1)
        self.assertNotEqual(observed[0].returncode,0,'Rust initialized a ledger during reset')

    def test_symlink_is_refused(self):
        try:
            (self.root/'server').symlink_to(self.base, target_is_directory=True)
        except (OSError, NotImplementedError):
            self.skipTest('platform does not allow creating a symbolic link')
        with self.assertRaises(ValueError): self.reset()
        self.assert_unchanged()

    @unittest.skipIf(os.name == 'nt', 'Windows rejects reparse points via handle checks')
    def test_symlink_in_parent_path_is_refused(self):
        alias=self.base/'alias'
        alias.symlink_to(self.base, target_is_directory=True)
        with self.assertRaises(ValueError):
            joint.dev_reset(alias/'state', False, 'RESET')
        self.assert_unchanged()

    @unittest.skipUnless(os.name == 'nt', 'Windows junctions are not applicable')
    def test_junction_is_refused(self):
        outside = self.base/'outside-directory'
        outside.mkdir()
        (outside/'keep').write_bytes(b'keep')
        junction = self.root/'server'
        result = subprocess.run(['cmd.exe', '/d', '/c', 'mklink', '/J', str(junction), str(outside)],
                                capture_output=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        try:
            with self.assertRaises(ValueError): self.reset()
            self.assert_unchanged()
            self.assertEqual((outside/'keep').read_bytes(), b'keep')
        finally:
            os.rmdir(junction)

    @unittest.skipUnless(os.name == 'nt', 'Windows junctions are not applicable')
    def test_junction_in_parent_path_is_refused(self):
        alias=self.base/'alias'
        result=subprocess.run(['cmd.exe','/d','/c','mklink','/J',str(alias),str(self.base)], capture_output=True)
        self.assertEqual(result.returncode,0,result.stderr)
        try:
            with self.assertRaises(ValueError):joint.dev_reset(alias/'state',False,'RESET')
            self.assert_unchanged()
        finally:
            os.rmdir(alias)

    def test_unsafe_private_file_is_refused(self):
        target = self.root/'joint.json'
        if os.name == 'nt':
            sys.path.insert(0, str(ROOT/'tests/deployment'))
            from windows_secure_files import private_acl
            import win32security
            private_acl(target, extra_sid=win32security.ConvertStringSidToSid('S-1-1-0'))
        else:
            target.chmod(0o644)
        with self.assertRaises(ValueError): self.reset()
        self.assert_unchanged()

    def test_unsafe_directory_is_refused(self):
        if os.name == 'nt':
            sys.path.insert(0, str(ROOT/'tests/deployment'))
            from windows_secure_files import private_acl
            import win32security
            private_acl(self.root, extra_sid=win32security.ConvertStringSidToSid('S-1-1-0'))
        else:
            self.root.chmod(0o755)
        with self.assertRaises(ValueError): self.reset()
        self.assert_unchanged()

    def test_partial_move_reports_recovery_locations(self):
        from unittest.mock import patch
        legacy = self.base / '.common-ground-dev'
        ensure_private_directory(legacy)
        create_private_file(legacy/'joint.json', MARKER)
        if os.name == 'nt':
            from platform_support.windows_secure_files import ResetDirectoryGuard
            rename = ResetDirectoryGuard.move
            def fail_second(guard, destination):
                if guard.path == legacy: raise OSError('synthetic move failure')
                return rename(guard, destination)
            fault = patch.object(ResetDirectoryGuard, 'move', new=fail_second)
        else:
            rename = os.rename
            def fail_second(source, destination):
                if Path(source) == legacy: raise OSError('synthetic move failure')
                return rename(source, destination)
            fault = patch.object(os, 'rename', side_effect=fail_second)
        with patch.object(Path, 'home', return_value=self.base), fault:
            with self.assertRaisesRegex(ValueError, '隔离未全部完成') as error:
                with contextlib.redirect_stdout(io.StringIO()):
                    joint.dev_reset(self.root, True, 'RESET')
        retired = list(self.base.glob('.common-ground-retired-*'))
        self.assertEqual(len(retired), 1)
        self.assertIn(str(retired[0]), str(error.exception))
        self.assertEqual((retired[0]/'0-state'/'joint.json').read_bytes(), MARKER)
        self.assertEqual((legacy/'joint.json').read_bytes(), MARKER)
        self.assertFalse(self.root.exists())

    def test_setup_cannot_recreate_root_before_reset_finishes(self):
        """The lifecycle boundary must cover new setup, not only old inode locks."""
        from unittest.mock import patch
        env={**os.environ,'CG_SETUP_PREPARED':'1','HOME':str(self.base)}
        if os.name=='nt':
            env['USERPROFILE']=str(self.base)
            command=[os.environ.get('COMSPEC','cmd.exe'),'/d','/c',str(ROOT/'cg.cmd')]
            from platform_support.windows_secure_files import ResetDirectoryGuard
            move=ResetDirectoryGuard.move
            def after_move(guard,destination):
                move(guard,destination)
                outcome.append(subprocess.run([*command,'setup','--data-dir',str(self.root)],
                    cwd=ROOT,env=env,capture_output=True,timeout=30))
            fault=patch.object(ResetDirectoryGuard,'move',new=after_move)
        else:
            command=[str(ROOT/'cg')];move=os.rename
            def after_move(source,destination):
                move(source,destination)
                outcome.append(subprocess.run([*command,'setup','--data-dir',str(self.root)],
                    cwd=ROOT,env=env,capture_output=True,timeout=30))
            fault=patch.object(os,'rename',side_effect=after_move)
        outcome=[]
        with fault:self.reset()
        self.assertEqual(len(outcome),1)
        self.assertNotEqual(outcome[0].returncode,0,'concurrent setup recreated the root during reset')
        self.assertFalse(self.root.exists())

    @unittest.skipUnless(os.name == 'nt', 'Windows handle transaction is not applicable')
    def test_lock_remains_held_during_and_after_move(self):
        from unittest.mock import patch
        from platform_support.windows_secure_files import ResetDirectoryGuard
        lock = self.root/'ledger.json.lock'
        create_private_file(lock, b'')
        move = ResetDirectoryGuard.move
        code = ('import os,sys; from file_lock import lock_exclusive_nonblocking; '
                'f=os.open(sys.argv[1],os.O_RDWR);\n'
                'try: lock_exclusive_nonblocking(f)\n'
                'except BlockingIOError: sys.exit(0)\n'
                'else: sys.exit(1)')
        def locked(path):
            child = subprocess.run([sys.executable, '-c', code, str(path)],
                env={**os.environ, 'PYTHONPATH': str(ROOT/'management')}, capture_output=True)
            self.assertEqual(child.returncode, 0, child.stderr)
        def checked_move(guard, destination):
            locked(lock)
            move(guard, destination)
            locked(destination/'ledger.json.lock')
        with patch.object(ResetDirectoryGuard, 'move', new=checked_move):
            self.reset()
        retired = list(self.base.glob('.common-ground-retired-*'))
        self.assertEqual(len(retired), 1)
        self.assertTrue((retired[0]/'0-state'/'ledger.json.lock').exists())

    @unittest.skipUnless(os.name == 'nt', 'Windows handle transaction is not applicable')
    def test_substituted_lock_alias_is_rejected(self):
        from unittest.mock import patch
        import platform_support.windows_secure_files as secure
        create_private_file(self.root/'ledger.json.lock', b'')
        create_private_file(self.root/'ledger.json', b'different file')
        link = os.link
        def substitute(source, destination, **kwargs):
            return link(self.root/'ledger.json', destination, **kwargs)
        with patch.object(secure.os, 'link', side_effect=substitute):
            with self.assertRaisesRegex(ValueError, 'does not identify'): self.reset()
        self.assert_unchanged()

    @unittest.skipUnless(os.name == 'nt', 'Windows hard-link transaction is not applicable')
    def test_lock_alias_creation_error_is_not_reported_as_contention(self):
        from unittest.mock import patch
        import errno
        import platform_support.windows_secure_files as secure
        create_private_file(self.root/'ledger.json.lock', b'')
        with patch.object(secure.os, 'link', side_effect=OSError(errno.ENOSPC, 'synthetic disk full')):
            with self.assertRaises(OSError) as error: self.reset()
        self.assertEqual(error.exception.errno, errno.ENOSPC)
        self.assert_unchanged()

    def test_confirmed_reset_quarantines_complete_state(self):
        create_private_file(
            self.root / 'ledger.json', b'{"test":true}',
        )
        create_private_file(self.root / 'ledger.json.lock', b'')

        self.reset()

        self.assertFalse(self.root.exists())
        retired = list(self.base.glob('.common-ground-retired-*'))
        self.assertEqual(len(retired), 1)

        state = retired[0] / '0-state'
        self.assertFalse(ensure_private_directory(retired[0]))
        self.assertEqual(read_private_file(state/'joint.json', 128), MARKER)
        self.assertEqual((state / 'joint.json').read_bytes(), MARKER)
        self.assertEqual(
            (state / 'ledger.json').read_bytes(), b'{"test":true}',
        )
        self.assertTrue((state / 'ledger.json.lock').is_file())
        self.assertEqual(self.outside.read_bytes(), b'keep')
        self.assertEqual(list(self.base.glob('.cg-reset-locks-*')), [])

    def test_stale_authenticated_endpoint_requires_lock_and_is_quarantined(self):
        from unittest.mock import patch
        with socket.socket() as s:
            s.bind(('127.0.0.1', 0)); port = s.getsockname()[1]
        record = {'schema':1,'port':port,'instance':'11'*16,'secret':'22'*32}
        create_private_file(self.root/'joint.endpoint', json.dumps(record).encode())
        with self.assertRaisesRegex(ValueError, '缺少可信锁'): self.reset()
        self.assert_unchanged()
        create_private_file(self.root/'joint.sock.lock', b'')
        # A closed TCP port may time out rather than refuse on Windows. Test
        # the explicit refused-connection branch independently of firewall policy.
        with patch.object(joint, 'client_request', side_effect=ConnectionRefusedError):
            self.reset()
        retired = list(self.base.glob('.common-ground-retired-*'))
        self.assertEqual(len(retired), 1)
        self.assertTrue((retired[0]/'0-state'/'joint.endpoint').exists())

    def test_endpoint_timeout_is_not_treated_as_stopped(self):
        from unittest.mock import patch
        record = {'schema':1,'port':23456,'instance':'11'*16,'secret':'22'*32}
        create_private_file(self.root/'joint.endpoint', json.dumps(record).encode())
        create_private_file(self.root/'joint.sock.lock', b'')
        with patch.object(joint, 'client_request', side_effect=TimeoutError):
            with self.assertRaises(TimeoutError): self.reset()
        self.assert_unchanged()

    def test_unicode_and_spaces_are_preserved(self):
        root = self.base / '测试 data 空格'
        ensure_private_directory(root)
        create_private_file(root/'joint.json', MARKER)
        with contextlib.redirect_stdout(io.StringIO()):
            joint.dev_reset(root, False, 'RESET')
        retired = list(self.base.glob('.common-ground-retired-*'))
        self.assertEqual(len(retired), 1)
        self.assertEqual((retired[0]/('0-'+root.name)/'joint.json').read_bytes(), MARKER)
        self.assertFalse(root.exists())

    def test_known_web_component_configuration_is_quarantined(self):
        web=self.root/'web'
        ensure_private_directory(web)
        create_private_file(web/'config.json', b'{}')
        create_private_file(web/'.cg-web.lock', b'')
        self.reset()
        retired=list(self.base.glob('.common-ground-retired-*'))
        self.assertEqual(len(retired), 1)
        self.assertEqual(read_private_file(retired[0]/'0-state'/'web'/'config.json',16), b'{}')


if __name__ == '__main__':
    unittest.main()
