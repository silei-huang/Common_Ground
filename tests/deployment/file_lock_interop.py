"""Verify Python and the Rust ledger contend on the same lock file."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'management'))
sys.path.insert(0, str(ROOT))
from file_lock import lock_exclusive_nonblocking
from runtime_paths import server_executable
from platform_support.secure_files import close_private_lock, open_private_lock


class LedgerLockInterop(unittest.TestCase):
    def test_python_lock_blocks_rust_until_released(self):
        binary = server_executable(ROOT)
        self.assertTrue(binary.is_file(), f'build the Server first: {binary}')
        with tempfile.TemporaryDirectory(prefix='cg-lock-') as directory:
            if os.name == 'nt':
                sys.path.insert(0, str(ROOT / 'tests/deployment'))
                from windows_secure_files import private_acl
                private_acl(Path(directory))
            ledger = Path(directory) / 'ledger.json'
            lock = Path(str(ledger) + '.lock')
            fd, guard = open_private_lock(lock)
            try:
                lock_exclusive_nonblocking(fd)
                command = [str(binary), 'auth-init', 'interop-fixture', str(ledger)]
                blocked = subprocess.run(command, capture_output=True, text=True, timeout=15)
                self.assertNotEqual(blocked.returncode, 0)
                self.assertIn('ledger_locked', blocked.stdout + blocked.stderr)
                self.assertFalse(ledger.exists())
            finally:
                close_private_lock(fd, guard)
            accepted = subprocess.run(command, capture_output=True, text=True, timeout=15)
            self.assertEqual(accepted.returncode, 0, accepted.stderr)
            self.assertTrue(ledger.is_file())


if __name__ == '__main__':
    unittest.main()
