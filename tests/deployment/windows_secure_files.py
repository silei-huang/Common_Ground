"""Windows handle/DACL checks; run only on a real Windows runner."""
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

if os.name != 'nt':
    raise RuntimeError('Windows runner required')
import ntsecuritycon
import pywintypes
import portalocker
import win32api
import win32con
import win32security
import win32file

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from platform_support.windows_secure_files import read_private_file
from platform_support.secure_files import (close_private_lock, create_private_file, ensure_private_directory,
    open_private_lock, read_private_file as public_read_private_file, replace_private_file, write_private_file)


def private_acl(path, *, extra_sid=None, extra_mask=ntsecuritycon.FILE_GENERIC_READ):
    token = win32security.OpenProcessToken(win32api.GetCurrentProcess(), win32con.TOKEN_QUERY)
    try:
        sid = win32security.GetTokenInformation(token, win32security.TokenUser)[0]
    finally:
        token.Close()
    acl = win32security.ACL()
    acl.AddAccessAllowedAceEx(win32security.ACL_REVISION, 0, ntsecuritycon.FILE_ALL_ACCESS, sid)
    if extra_sid is not None:
        acl.AddAccessAllowedAceEx(win32security.ACL_REVISION, 0, extra_mask, extra_sid)
    win32security.SetNamedSecurityInfo(
        str(path), win32security.SE_FILE_OBJECT,
        win32security.DACL_SECURITY_INFORMATION | win32security.PROTECTED_DACL_SECURITY_INFORMATION,
        None, None, acl, None,
    )
    win32security.SetNamedSecurityInfo(
        str(path), win32security.SE_FILE_OBJECT, win32security.OWNER_SECURITY_INFORMATION,
        sid, None, None, None,
    )


class WindowsPrivateFileReads(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix='cg-w1-')
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name) / '目录 with spaces'
        self.root.mkdir()
        private_acl(self.root)
        self.path = self.root / 'private.json'
        self.path.write_bytes(b'fixture')
        private_acl(self.path)

    def assert_valid_read(self):
        # Diagnostics contain only this test's temporary paths, never credentials.
        observed = []
        original = win32file.GetFinalPathNameByHandle
        def capture(handle, flags):
            result = original(handle, flags)
            observed.append(result)
            return result
        try:
            with mock.patch.object(win32file, 'GetFinalPathNameByHandle', side_effect=capture):
                result = read_private_file(self.path, 7)
        except ValueError as error:
            self.fail(f'valid synthetic path failed: {error}; requested={self.path!s}; resolved={observed!r}')
        self.assertEqual(result, b'fixture')

    def test_private_file_and_size_limit(self):
        self.assert_valid_read()
        self.assertEqual(public_read_private_file(self.path, 7), b'fixture')
        with self.assertRaisesRegex(ValueError, 'private file too large'):
            public_read_private_file(self.path, 6)

    def test_missing_path_maps_to_not_found_but_access_denied_does_not(self):
        with self.assertRaises(FileNotFoundError):
            public_read_private_file(self.root / 'missing', 16)
        with mock.patch.object(win32file, 'CreateFile', side_effect=pywintypes.error(5, 'CreateFile', 'denied')):
            with self.assertRaises(PermissionError) as error:
                public_read_private_file(self.path, 16)
        self.assertEqual(error.exception.errno, 13)

    def test_different_resolved_object_is_rejected(self):
        self.assert_valid_read()
        other = self.root / 'other.json'
        other.write_bytes(b'other')
        private_acl(other)
        original = win32file.GetFinalPathNameByHandle
        def redirected(handle, flags):
            result = original(handle, flags)
            if Path(result).name.casefold() == self.path.name.casefold():
                return str(other)
            return result
        with mock.patch.object(win32file, 'GetFinalPathNameByHandle', side_effect=redirected):
            with self.assertRaisesRegex(ValueError, 'different file object'):
                read_private_file(self.path, 16)

    def test_world_readable_file_rejected(self):
        self.assert_valid_read()
        private_acl(self.path, extra_sid=win32security.ConvertStringSidToSid('S-1-1-0'))
        with self.assertRaisesRegex(ValueError, 'ACL grants another principal access'):
            public_read_private_file(self.path, 16)

    def test_world_readable_parent_rejected(self):
        self.assert_valid_read()
        private_acl(self.root, extra_sid=win32security.ConvertStringSidToSid('S-1-1-0'))
        with self.assertRaisesRegex(ValueError, 'ACL grants another principal access'):
            public_read_private_file(self.path, 16)

    def test_unprotected_file_dacl_rejected(self):
        self.assert_valid_read()
        descriptor = win32security.GetNamedSecurityInfo(
            str(self.path), win32security.SE_FILE_OBJECT,
            win32security.DACL_SECURITY_INFORMATION,
        )
        win32security.SetNamedSecurityInfo(
            str(self.path), win32security.SE_FILE_OBJECT,
            win32security.DACL_SECURITY_INFORMATION | win32security.UNPROTECTED_DACL_SECURITY_INFORMATION,
            None, None, descriptor.GetSecurityDescriptorDacl(), None,
        )
        with self.assertRaisesRegex(ValueError, 'DACL is not protected'):
            public_read_private_file(self.path, 16)

    def test_secure_exclusive_creation(self):
        target = self.root / 'new-private.json'
        create_private_file(target, b'new fixture')
        self.assertEqual(public_read_private_file(target, 11), b'new fixture')
        with self.assertRaises(FileExistsError) as error:
            create_private_file(target, b'must not overwrite')
        self.assertEqual(error.exception.errno, 17)
        self.assertEqual(public_read_private_file(target, 11), b'new fixture')

    def test_unsafe_parent_prevents_creation(self):
        self.assert_valid_read()
        private_acl(self.root, extra_sid=win32security.ConvertStringSidToSid('S-1-1-0'))
        target = self.root / 'must-not-exist'
        with self.assertRaisesRegex(ValueError, 'ACL grants another principal access'):
            create_private_file(target, b'not written')
        self.assertFalse(target.exists())

    def test_private_directory_create_validate_and_reject_unsafe_existing(self):
        directory = self.root / 'online-pending'
        ensure_private_directory(directory)
        ensure_private_directory(directory)
        create_private_file(directory / 'secret', b'value')
        self.assertEqual(public_read_private_file(directory / 'secret', 5), b'value')
        private_acl(directory, extra_sid=win32security.ConvertStringSidToSid('S-1-1-0'))
        with self.assertRaisesRegex(ValueError, 'ACL grants another principal access'):
            ensure_private_directory(directory)

    def test_existing_private_directory_with_nonprivate_parent(self):
        private_acl(Path(self.temp.name), extra_sid=win32security.ConvertStringSidToSid('S-1-1-0'))
        ensure_private_directory(self.root)
        target = self.root / 'private-child'
        create_private_file(target, b'value')
        self.assertEqual(public_read_private_file(target, 5), b'value')

    def test_create_directory_under_readable_but_nonreplaceable_parent(self):
        parent = Path(self.temp.name)
        private_acl(parent, extra_sid=win32security.ConvertStringSidToSid('S-1-1-0'))
        directory = parent / 'private-new'
        ensure_private_directory(directory)
        create_private_file(directory / 'secret', b'value')
        self.assertEqual(public_read_private_file(directory / 'secret', 5), b'value')

    def test_create_directory_rejects_replaceable_parent(self):
        parent = Path(self.temp.name)
        private_acl(parent, extra_sid=win32security.ConvertStringSidToSid('S-1-1-0'),
                    extra_mask=ntsecuritycon.FILE_ALL_ACCESS)
        directory = parent / 'must-not-exist'
        with self.assertRaisesRegex(ValueError, 'permits replacement'):
            ensure_private_directory(directory)
        self.assertFalse(directory.exists())

    def test_publish_and_replace_preserve_permissions_and_existing_data(self):
        target = self.root / 'state.json'
        write_private_file(target, b'old')
        with self.assertRaises(FileExistsError) as error:
            write_private_file(target, b'not allowed')
        self.assertEqual(error.exception.errno, 17)
        self.assertEqual(public_read_private_file(target, 3), b'old')
        temporary = self.root / 'state.tmp'
        write_private_file(temporary, b'new')
        replace_private_file(temporary, target)
        self.assertEqual(public_read_private_file(target, 3), b'new')
        self.assertFalse(temporary.exists())

    def test_replace_rejects_untrusted_destination(self):
        target = self.root / 'state.json'
        temporary = self.root / 'state.tmp'
        write_private_file(target, b'old')
        write_private_file(temporary, b'new')
        private_acl(target, extra_sid=win32security.ConvertStringSidToSid('S-1-1-0'))
        with self.assertRaisesRegex(ValueError, 'ACL grants another principal access'):
            replace_private_file(temporary, target)
        self.assertEqual(target.read_bytes(), b'old')
        self.assertEqual(public_read_private_file(temporary, 3), b'new')

    def test_failed_publication_keeps_existing_data_and_cleans_owned_temporary(self):
        target = self.root / 'state.json'
        write_private_file(target, b'old')
        with mock.patch.object(win32file, 'MoveFileEx', side_effect=OSError('simulated failure')):
            with self.assertRaisesRegex(OSError, 'simulated failure'):
                write_private_file(self.root / 'another.json', b'new')
        self.assertEqual(public_read_private_file(target, 3), b'old')
        self.assertFalse((self.root / 'another.json').exists())
        self.assertEqual(list(self.root.glob('.cg-private-*.tmp')), [])

    def test_private_lock_is_exclusive_and_recovers(self):
        path = self.root / 'state.lock'
        first, first_guard = open_private_lock(path)
        try:
            portalocker.lock(first, portalocker.LOCK_EX | portalocker.LOCK_NB)
            second, second_guard = open_private_lock(path)
            try:
                with self.assertRaises(portalocker.exceptions.AlreadyLocked):
                    portalocker.lock(second, portalocker.LOCK_EX | portalocker.LOCK_NB)
            finally:
                close_private_lock(second, second_guard)
        finally:
            close_private_lock(first, first_guard)
        recovered, recovered_guard = open_private_lock(path)
        try:
            portalocker.lock(recovered, portalocker.LOCK_EX | portalocker.LOCK_NB)
        finally:
            close_private_lock(recovered, recovered_guard)

    def test_private_lock_rejects_insecure_existing_file(self):
        path = self.root / 'state.lock'
        create_private_file(path, b'')
        private_acl(path, extra_sid=win32security.ConvertStringSidToSid('S-1-1-0'))
        with self.assertRaisesRegex(ValueError, 'ACL grants another principal access'):
            open_private_lock(path)

    def test_private_lock_keeps_parent_from_being_replaced(self):
        directory = self.root / 'protected-parent'
        moved = self.root / 'moved-parent'
        ensure_private_directory(directory)
        fd, guard = open_private_lock(directory / 'state.lock')
        try:
            with self.assertRaises(OSError):
                os.rename(directory, moved)
            self.assertTrue(directory.exists())
        finally:
            close_private_lock(fd, guard)
        os.rename(directory, moved)
        self.assertTrue((moved / 'state.lock').is_file())


if __name__ == '__main__':
    unittest.main()
