"""Cross-process data-directory lifecycle gates.

The gate is a stable object in the candidate's parent, not inside a directory
that a reset can move. Participants hold a shared lock; reset holds exclusive.
Callers must explicitly retain the returned context for the whole operation.
"""
from contextlib import contextmanager, ExitStack
import errno
import os
from pathlib import Path
import stat

from platform_support.secure_files import close_private_lock, ensure_private_directory, ensure_private_tree, open_private_lock


def _verify_parent(parent):
    if os.name=='nt':return  # ensure_private_directory validates Windows ancestry and host ACL.
    path=Path(os.path.abspath(parent))
    current=Path(path.anchor)
    for part in path.parts[1:]:
        current=current/part
        info=os.lstat(current)
        if not stat.S_ISDIR(info.st_mode):raise ValueError('lifecycle parent contains a link or non-directory')
        if info.st_uid not in (0,os.geteuid()) or (info.st_mode&0o022 and not info.st_mode&stat.S_ISVTX):
            raise ValueError('lifecycle parent is not trusted')


@contextmanager
def lifecycle_gate(root, *, exclusive=False):
    import portalocker
    absolute=os.path.abspath(root)
    root=Path(absolute if os.name=='nt' else os.path.realpath(absolute))
    if root.parent==root:raise ValueError('invalid lifecycle root')
    current=root.parent
    while not os.path.lexists(current):current=current.parent
    _verify_parent(current)
    ensure_private_tree(root.parent)
    _verify_parent(root.parent)
    directory=root.parent/'.cg-lifecycle'
    ensure_private_directory(directory)
    fd,guard=open_private_lock(directory/'gate.lock',lifecycle=False)
    try:
        try:
            portalocker.lock(fd,(portalocker.LOCK_EX if exclusive else portalocker.LOCK_SH)|portalocker.LOCK_NB)
        except portalocker.exceptions.AlreadyLocked as error:
            raise BlockingIOError(errno.EAGAIN,'data directory lifecycle is in use') from error
        yield
    finally:
        close_private_lock(fd,guard)


@contextmanager
def lifecycle_gates(roots, *, exclusive=False):
    # Gate names are per parent; deduplicate sibling roots and acquire in a
    # stable order so independent multi-root operations cannot invert locks.
    def key(root):
        parent=os.path.abspath(Path(root).parent)
        return os.path.normcase(parent if os.name=='nt' else os.path.realpath(parent))
    unique={key(root):Path(root) for root in roots}
    with ExitStack() as stack:
        for key in sorted(unique):stack.enter_context(lifecycle_gate(unique[key],exclusive=exclusive))
        yield


def component_roots(directory):
    directory=Path(directory)
    roots=[directory]
    if directory.name.lower() in ('server','controller','web'):
        roots.append(directory.parent)
    return roots
