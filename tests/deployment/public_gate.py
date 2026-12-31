"""Exercise the public startup gate through a real child process."""
import os
from pathlib import Path
import subprocess
import sys
import threading
import time
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'management'))
from public_gate import inherited_gate, spawn_with_gate, wait_gate


class PublicGate(unittest.TestCase):
    def child(self):
        read_fd, write_fd = os.pipe()
        code = ("import os,sys,threading; sys.path.insert(0,sys.argv[1]); "
                "from public_gate import inherited_gate,wait_gate; "
                "fd=inherited_gate(os.environ); "
                "print('waiting',flush=True); "
                "print('open' if wait_gate(fd,threading.Event(),[]) else 'stopped',flush=True)")
        try:
            child = spawn_with_gate([sys.executable, '-c', code, str(ROOT / 'management')],
                                    read_fd, env={**os.environ, 'PYTHONIOENCODING': 'utf-8'},
                                    stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                    text=True, encoding='utf-8')
        finally:
            os.close(read_fd)
        self.addCleanup(lambda: child.poll() is None and child.kill())
        self.assertEqual(child.stdout.readline().strip(), 'waiting')
        return child, write_fd

    def test_gate_only_opens_after_success(self):
        child, write_fd = self.child()
        time.sleep(.1)
        self.assertIsNone(child.poll())
        os.write(write_fd, b'1')
        os.close(write_fd)
        out, err = child.communicate(timeout=5)
        self.assertEqual(child.returncode, 0, err)
        self.assertEqual(out.strip(), 'open')

    def test_closed_gate_rejects_startup(self):
        child, write_fd = self.child()
        os.close(write_fd)
        out, err = child.communicate(timeout=5)
        self.assertNotEqual(child.returncode, 0)
        self.assertNotIn('open', out)
        self.assertIn('公网检查未通过', err)

    def test_conflicting_gates_fail_closed(self):
        with self.assertRaisesRegex(ValueError, 'conflicting'):
            inherited_gate({'CG_PUBLIC_READY_FD': '1', 'CG_PUBLIC_READY_HANDLE': '1'})

    def test_stop_without_opening(self):
        read_fd, write_fd = os.pipe()
        stopping = threading.Event()
        stopping.set()
        try:
            self.assertFalse(wait_gate(read_fd, stopping, []))
        finally:
            os.close(write_fd)


if __name__ == '__main__':
    unittest.main()
