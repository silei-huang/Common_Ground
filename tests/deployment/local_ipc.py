"""Exercise authenticated local management frames over real loopback sockets."""
import os
from pathlib import Path
import socket
import struct
import sys
import threading
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'management'))
import local_ipc


class LocalIPC(unittest.TestCase):
    def start_server(self, *, count=1):
        listener = socket.socket()
        listener.bind(('127.0.0.1', 0))
        listener.listen(3)
        listener.settimeout(5)
        instance, secret = os.urandom(16), os.urandom(32)
        received, errors = [], []
        def serve():
            try:
                for _ in range(count):
                    conn, _ = listener.accept()
                    with conn:
                        try:
                            local_ipc.server_request(conn, instance, secret,
                                lambda payload: received.append(payload) or b'ok', timeout=2)
                        except (OSError, ValueError) as error:
                            errors.append(error)
            finally:
                listener.close()
        thread = threading.Thread(target=serve, daemon=True)
        thread.start()
        self.addCleanup(lambda: thread.join(timeout=6))
        return listener.getsockname()[1], instance, secret, received, errors, thread

    def test_valid_request_and_wrong_key(self):
        port, instance, secret, received, errors, thread = self.start_server(count=2)
        self.assertEqual(local_ipc.client_request(port, instance, secret, b'status'), b'ok')
        with self.assertRaisesRegex(local_ipc.AuthenticationError, 'server authentication'):
            local_ipc.client_request(port, instance, os.urandom(32), b'stop')
        thread.join(timeout=5)
        self.assertFalse(thread.is_alive())
        self.assertEqual(received, [b'status'])
        self.assertEqual(len(errors), 1)

    def test_replay_and_oversized_message_are_rejected(self):
        port, instance, secret, received, errors, thread = self.start_server(count=3)
        client_nonce = os.urandom(32)
        with socket.create_connection(('127.0.0.1', port), timeout=2) as conn:
            conn.sendall(client_nonce)
            server_nonce = local_ipc._receive_exact(conn, 32)
            local_ipc._receive_exact(conn, 32)
            payload = b'status'
            frame = local_ipc._tag(secret, b'request\0', instance, client_nonce, server_nonce, payload) + payload
            local_ipc._send_frame(conn, frame)
            local_ipc._read_frame(conn)
        with socket.create_connection(('127.0.0.1', port), timeout=2) as conn:
            conn.sendall(client_nonce)
            local_ipc._receive_exact(conn, 64)
            local_ipc._send_frame(conn, frame)
            self.assertEqual(conn.recv(1), b'')
        with socket.create_connection(('127.0.0.1', port), timeout=2) as conn:
            conn.sendall(os.urandom(32))
            local_ipc._receive_exact(conn, 64)
            conn.sendall(struct.pack('!I', local_ipc.MAX_MESSAGE + 1))
            self.assertEqual(conn.recv(1), b'')
        thread.join(timeout=5)
        self.assertFalse(thread.is_alive())
        self.assertEqual(received, [b'status'])
        self.assertEqual(len(errors), 2)


if __name__ == '__main__':
    unittest.main()
