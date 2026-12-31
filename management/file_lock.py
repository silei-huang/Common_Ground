"""Nonblocking exclusive file locks shared by management entry points.

The caller owns the descriptor and must keep it open for the critical section.
"""
import errno


def lock_exclusive_nonblocking(fd):
    # Lazy import keeps read-only help/version commands usable before dependencies
    # are installed; actual lock operations always require the approved library.
    import portalocker

    if not isinstance(fd, int) or fd < 0:
        raise OSError(errno.EBADF, 'invalid file descriptor')
    try:
        portalocker.lock(fd, portalocker.LOCK_EX | portalocker.LOCK_NB)
    except portalocker.exceptions.AlreadyLocked as error:
        raise BlockingIOError(errno.EAGAIN, 'file lock is already held') from error
    except portalocker.exceptions.LockException as error:
        raise OSError(errno.EIO, 'file lock failed') from error
