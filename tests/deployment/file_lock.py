"""Cross-process exclusive lock and abnormal-exit recovery."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'management'))
from file_lock import lock_exclusive_nonblocking


class ExclusiveLock(unittest.TestCase):
    def test_invalid_descriptor_is_not_reported_as_contention(self):
        with self.assertRaises(OSError) as failure:
            lock_exclusive_nonblocking(-1)
        self.assertNotIsInstance(failure.exception, BlockingIOError)

    def test_probe_can_lock_a_read_only_descriptor(self):
        # Existing stopped-service probes intentionally open the lock read-only.
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'state.lock'
            path.write_bytes(b'')
            fd = os.open(path, os.O_RDONLY)
            try:
                lock_exclusive_nonblocking(fd)
                other = os.open(path, os.O_RDWR)
                try:
                    with self.assertRaises(BlockingIOError):
                        lock_exclusive_nonblocking(other)
                finally:
                    os.close(other)
            finally:
                os.close(fd)

    def test_competition_and_abnormal_exit_release(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'state.lock'
            code = (
                'import os,sys; '
                'sys.path.insert(0,sys.argv[1]); '
                'from file_lock import lock_exclusive_nonblocking; '
                'fd=os.open(sys.argv[2],os.O_RDWR|os.O_CREAT,0o600); '
                'lock_exclusive_nonblocking(fd); '
                'print("locked",flush=True); '
                'sys.stdin.read()'
            )
            child = subprocess.Popen(
                [sys.executable, '-c', code, str(ROOT / 'management'), str(path)],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                text=True,
            )
            try:
                self.assertEqual(child.stdout.readline().strip(), 'locked')
                fd = os.open(path, os.O_RDWR)
                try:
                    with self.assertRaises(BlockingIOError):
                        lock_exclusive_nonblocking(fd)
                    child.kill()
                    child.wait(timeout=10)
                    lock_exclusive_nonblocking(fd)
                finally:
                    os.close(fd)
            finally:
                if child.poll() is None:
                    child.kill()
                    child.wait(timeout=10)
                for stream in (child.stdin, child.stdout, child.stderr):
                    if stream:
                        stream.close()


if __name__ == '__main__':
    unittest.main()
