"""Safety properties of private-file reads (run in an isolated directory)."""
import os
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from platform_support.secure_files import (close_private_lock, create_private_file, ensure_private_directory,
    open_private_lock, read_private_file, replace_private_file, write_private_file)


class PrivateFileReads(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix='cg-secure-')
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.path = self.root / 'private'
        self.path.write_bytes(b'fixture')
        self.path.chmod(0o600)

    def test_private_file_and_bounded_read(self):
        self.assertEqual(read_private_file(self.path, 7), b'fixture')
        with self.assertRaises(ValueError):
            read_private_file(self.path, 6)

    def test_exclusive_private_creation_never_replaces_existing_file(self):
        target = self.root / 'new'
        create_private_file(target, b'new')
        self.assertEqual(read_private_file(target, 3), b'new')
        with self.assertRaises(FileExistsError):
            create_private_file(target, b'overwritten')
        self.assertEqual(read_private_file(target, 3), b'new')

    def test_private_directory_rejects_insecure_existing_and_symlink(self):
        directory = self.root / 'private-dir'
        ensure_private_directory(directory)
        ensure_private_directory(directory)
        directory.chmod(0o755)
        with self.assertRaisesRegex(ValueError, 'unsafe private directory'):
            ensure_private_directory(directory)
        link = self.root / 'directory-link'
        link.symlink_to(directory, target_is_directory=True)
        with self.assertRaisesRegex(ValueError, 'unsafe private directory'):
            ensure_private_directory(link)

    def test_publish_and_replace(self):
        target = self.root / 'state'
        temporary = self.root / 'state.tmp'
        write_private_file(target, b'old')
        with self.assertRaises(FileExistsError):
            write_private_file(target, b'not allowed')
        write_private_file(temporary, b'new')
        replace_private_file(temporary, target)
        self.assertEqual(read_private_file(target, 3), b'new')
        self.assertFalse(temporary.exists())

    def test_private_lock_rejects_insecure_file_and_symlink(self):
        lock = self.root / 'state.lock'
        fd, guard = open_private_lock(lock)
        close_private_lock(fd, guard)
        lock.chmod(0o644)
        with self.assertRaisesRegex(ValueError, 'unsafe private lock'):
            open_private_lock(lock)
        lock.unlink()
        lock.symlink_to(self.path)
        with self.assertRaises(OSError):
            open_private_lock(lock)

    def test_insecure_mode_and_nonregular_file_fail(self):
        self.path.chmod(0o644)
        with self.assertRaises(ValueError):
            read_private_file(self.path, 16)
        with self.assertRaises(ValueError):
            read_private_file(self.root, 16)

    def test_private_read_rejects_other_owner(self):
        info = os.stat(self.path)
        replacement = SimpleNamespace(st_mode=info.st_mode, st_size=info.st_size,
                                      st_uid=os.geteuid()+1)
        with mock.patch('platform_support.secure_files.os.fstat', return_value=replacement):
            with self.assertRaisesRegex(ValueError, 'permissions'):
                read_private_file(self.path, 16)

    def test_final_symlink_and_swap_before_open_are_rejected(self):
        target = self.root / 'target'
        target.write_bytes(b'other')
        target.chmod(0o600)
        self.path.unlink()
        self.path.symlink_to(target)
        with self.assertRaises(ValueError):
            read_private_file(self.path, 16)
        self.path.unlink()
        self.path.write_bytes(b'fixture')
        self.path.chmod(0o600)
        real_open = os.open
        def swap(path, flags, *args):
            self.path.unlink()
            self.path.symlink_to(target)
            return real_open(path, flags, *args)
        with mock.patch('platform_support.secure_files.os.open', side_effect=swap):
            with self.assertRaises(ValueError):
                read_private_file(self.path, 16)


if __name__ == '__main__':
    unittest.main()
