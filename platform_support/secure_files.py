"""Fail-closed, descriptor-validated reads of private regular files.

Parent-directory trust and secure creation/replacement are separate requirements;
this module does not claim to establish them.
"""
import errno
import os
from pathlib import Path
import secrets
import stat


def _windows_call(operation, *args, **kwargs):
    import pywintypes
    try:
        return operation(*args, **kwargs)
    except pywintypes.error as error:
        code = error.winerror
        if code in (2, 3):
            raise FileNotFoundError(errno.ENOENT, 'Windows private path not found') from error
        if code in (80, 183):
            raise FileExistsError(errno.EEXIST, 'Windows private path already exists') from error
        if code == 5:
            raise PermissionError(errno.EACCES, 'Windows private access denied') from error
        raise OSError(errno.EIO, f'Windows private operation failed (WinError {code})') from error


def read_private_file(path, max_size):
    if not isinstance(max_size, int) or max_size < 0:
        raise ValueError('invalid private-file size limit')
    if os.name == 'nt':
        # Validate the opened Windows object and its DACL, rather than relying
        # on POSIX-style mode bits, which do not represent Windows security.
        from platform_support.windows_secure_files import read_private_file as read_windows_private_file
        return _windows_call(read_windows_private_file, path, max_size)
    nofollow = getattr(os, 'O_NOFOLLOW', None)
    if nofollow is None:
        raise OSError(errno.ENOTSUP, 'safe private-file open is not supported')
    flags = os.O_RDONLY | nofollow | getattr(os, 'O_CLOEXEC', 0) | getattr(os, 'O_NONBLOCK', 0)
    try:
        fd = os.open(path, flags)
    except OSError as error:
        if error.errno == errno.ELOOP:
            raise ValueError('private file must not be a symbolic link') from error
        raise
    try:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_uid != os.geteuid() or info.st_mode & 0o077:
            raise ValueError('private file permissions')
        if info.st_size > max_size:
            raise ValueError('private file too large')
        chunks = []
        remaining = max_size + 1
        while remaining:
            chunk = os.read(fd, min(remaining, 65536))
            if not chunk:
                break
            chunks.append(chunk)
            remaining -= len(chunk)
        result = b''.join(chunks)
        if len(result) > max_size:
            raise ValueError('private file too large')
        return result
    finally:
        os.close(fd)


def create_private_file(path, data):
    """Create a new private file, never replacing an existing object."""
    if not isinstance(data, bytes):
        raise TypeError('private file data must be bytes')
    if os.name == 'nt':
        from platform_support.windows_secure_files import create_private_file as create_windows_private_file
        return _windows_call(create_windows_private_file, path, data)
    nofollow = getattr(os, 'O_NOFOLLOW', None)
    if nofollow is None:
        raise OSError(errno.ENOTSUP, 'safe private-file creation is not supported')
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL | nofollow, 0o600)
    with os.fdopen(fd, 'wb') as output:
        output.write(data)
        output.flush()
        os.fsync(output.fileno())


def ensure_private_directory(path):
    """Create or validate a private directory without following a link."""
    if os.name == 'nt':
        from platform_support.windows_secure_files import ensure_private_directory as ensure_windows_private_directory
        return _windows_call(ensure_windows_private_directory, path)
    try:
        os.mkdir(path, 0o700)
        created = True
    except FileExistsError:
        created = False
    info = os.lstat(path)
    if not stat.S_ISDIR(info.st_mode) or info.st_uid != os.geteuid() or info.st_mode & 0o077:
        raise ValueError('unsafe private directory')
    return created


def ensure_private_tree(path):
    """Create missing application directories, never changing an existing ACL."""
    path = Path(path).absolute()
    missing = []
    current = path
    while not os.path.lexists(current):
        missing.append(current)
        if current.parent == current:
            raise ValueError('private directory has no existing parent')
        current = current.parent
    for directory in reversed(missing):
        ensure_private_directory(directory)


def make_private_directory(parent, prefix):
    """Allocate a private staging directory without accepting collisions."""
    for _ in range(32):
        candidate = Path(parent) / (prefix + secrets.token_hex(16))
        if ensure_private_directory(candidate):
            return candidate
    raise FileExistsError('could not allocate private staging directory')


def _sync_parent(path):
    fd = os.open(Path(path).parent, os.O_RDONLY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def write_private_file(path, data):
    """Durably publish a new private file without replacing an existing file."""
    if os.name != 'nt':
        create_private_file(path, data)
        _sync_parent(path)
        return
    from platform_support.windows_secure_files import move_private_file
    path = Path(path)
    temporary = path.parent / ('.cg-private-' + secrets.token_hex(16) + '.tmp')
    created = False
    try:
        create_private_file(temporary, data)
        created = True
        _windows_call(move_private_file, temporary, path, replace=False)
        created = False
    finally:
        if created:
            temporary.unlink(missing_ok=True)


def publish_private_file(path, data):
    """Atomically publish a new complete private record without replacement."""
    if os.name == 'nt':
        return write_private_file(path, data)
    path = Path(path)
    temporary = path.parent / ('.cg-private-' + secrets.token_hex(16) + '.tmp')
    created = False
    try:
        create_private_file(temporary, data)
        created = True
        os.link(temporary, path, follow_symlinks=False)
        temporary.unlink()
        created = False
        _sync_parent(path)
    finally:
        if created:
            temporary.unlink(missing_ok=True)


def replace_private_file(source, destination):
    """Replace from a previously flushed same-directory private temporary."""
    if os.name == 'nt':
        from platform_support.windows_secure_files import move_private_file
        return _windows_call(move_private_file, source, destination, replace=True)
    os.replace(source, destination)
    _sync_parent(destination)


def open_private_lock(path, *, lifecycle=True, create=True):
    """Open the lock without following links and return its lifetime guard."""
    from contextlib import ExitStack
    stack=ExitStack()
    if lifecycle:
        from platform_support.lifecycle import component_roots, lifecycle_gates
        stack.enter_context(lifecycle_gates(component_roots(Path(path).parent)))
    try:
        fd,guard=_open_private_lock_raw(path,create=create)
        if guard is not None:stack.callback(guard.__exit__,None,None,None)
        return fd,stack
    except BaseException:
        stack.close()
        raise


def _open_private_lock_raw(path, *, create=True):
    if os.name == 'nt':
        from platform_support.windows_secure_files import open_private_lock as open_windows_private_lock
        return _windows_call(open_windows_private_lock, path, create=create)
    nofollow = getattr(os, 'O_NOFOLLOW', None)
    if nofollow is None:
        raise OSError(errno.ENOTSUP, 'safe private-lock open is not supported')
    fd = os.open(path, os.O_RDWR | (os.O_CREAT if create else 0) | nofollow, 0o600)
    try:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_uid != os.geteuid() or info.st_mode & 0o077:
            raise ValueError('unsafe private lock')
        return fd, None
    except BaseException:
        os.close(fd)
        raise


def close_private_lock(fd, guard):
    try:
        os.close(fd)
    finally:
        if guard is not None:
            guard.__exit__(None, None, None)
