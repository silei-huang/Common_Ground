"""Private local Server administrative endpoint, owned by its supervisor."""
import errno
import json
import os
from pathlib import Path
import secrets
import socket
import stat

from domain_process import _record, remove_owned_endpoint
from file_lock import lock_exclusive_nonblocking
from local_ipc import client_request
from platform_support.secure_files import close_private_lock, open_private_lock, publish_private_file


class AdminEndpoint:
    def __init__(self, path):
        self.path = Path(path)
        lock_path = str(self.path) + '.lock'
        if os.path.lexists(self.path) and not os.path.lexists(lock_path):
            raise ValueError('Server 管理端点缺少可信锁')
        self.fd, self.guard = open_private_lock(lock_path)
        self.identity = None
        try:
            lock_exclusive_nonblocking(self.fd)
            if os.path.lexists(self.path):
                info = os.lstat(self.path)
                if stat.S_ISSOCK(info.st_mode) and os.name != 'nt' and info.st_uid == os.geteuid():
                    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as probe:
                        probe.settimeout(1)
                        if probe.connect_ex(str(self.path)) != errno.ECONNREFUSED:
                            raise ValueError('旧 Server 管理端点仍在使用或状态未知')
                else:
                    port, instance, secret = _record(self.path)
                    try:
                        client_request(port, instance, secret, b'{"type":"pending_list"}', timeout=(5 if os.name=='nt' else 1))
                    except ConnectionRefusedError:
                        pass
                    else:
                        raise ValueError('Server 管理端点仍在使用或状态未知')
                self.path.unlink()
            with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
                probe.bind(('127.0.0.1', 0))
                port = probe.getsockname()[1]
            instance = secrets.token_bytes(16)
            secret = secrets.token_bytes(32)
            record = {'schema': 1, 'port': port, 'instance': instance.hex(), 'secret': secret.hex()}
            publish_private_file(self.path, json.dumps(record, separators=(',', ':')).encode())
            info = os.lstat(self.path)
            self.identity = (info.st_dev, info.st_ino)
            self.environment = {'CG_MANAGED_ADMIN_TCP_PORT': str(port),
                                'CG_MANAGED_ADMIN_INSTANCE': instance.hex(),
                                'CG_MANAGED_ADMIN_CREDENTIAL': secret.hex()}
        except BaseException:
            close_private_lock(self.fd, self.guard)
            raise

    def close(self):
        try:
            if self.identity is not None:
                remove_owned_endpoint(self.path, self.identity)
        finally:
            close_private_lock(self.fd, self.guard)


def admin_request(path, payload):
    path = Path(path)
    lock = Path(str(path) + '.lock')
    if not os.path.lexists(lock) or not os.path.lexists(path):
        raise ValueError('Server 管理端点未就绪')
    fd, guard = open_private_lock(lock)
    try:
        try:
            lock_exclusive_nonblocking(fd)
        except BlockingIOError:
            pass
        else:
            raise ValueError('Server 管理锁未被持有')
    finally:
        close_private_lock(fd, guard)
    port, instance, secret = _record(path)
    reply = client_request(port, instance, secret,
                           json.dumps(payload, separators=(',', ':')).encode(), timeout=5)
    return json.loads(reply)
