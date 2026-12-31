"""Conservative Windows private-file operations through validated handles.

This adapter deliberately rejects paths and ACLs it cannot establish as safe.
Directories must already exist and have a trusted owner and protected DACL.
"""
import ntpath
import errno
import os
import re
from contextlib import ExitStack, contextmanager
from pathlib import Path

# Documented Win32 flags not exported consistently by every pywin32 build.
_FILE_FLAG_OPEN_REPARSE_POINT = 0x00200000
_SE_DACL_PROTECTED = 0x1000
# Documented MoveFileEx flags are not exported by pywin32's win32con module.
_MOVEFILE_REPLACE_EXISTING = 0x00000001
_MOVEFILE_WRITE_THROUGH = 0x00000008


def _verify_private_acl(handle, user_sid):
    import win32con
    import win32security

    descriptor = win32security.GetSecurityInfo(
        handle, win32security.SE_FILE_OBJECT,
        win32security.OWNER_SECURITY_INFORMATION | win32security.DACL_SECURITY_INFORMATION,
    )
    if descriptor.GetSecurityDescriptorOwner() != user_sid:
        raise ValueError('private file owner is not the current user')
    control, _ = descriptor.GetSecurityDescriptorControl()
    if not control & _SE_DACL_PROTECTED:
        raise ValueError('private file DACL is not protected')
    acl = descriptor.GetSecurityDescriptorDacl()
    if acl is None:
        raise ValueError('private file has a null DACL')
    trusted = (
        user_sid,
        win32security.CreateWellKnownSid(win32security.WinLocalSystemSid, None),
        win32security.CreateWellKnownSid(win32security.WinBuiltinAdministratorsSid, None),
    )
    for index in range(acl.GetAceCount()):
        entry = acl.GetAce(index)
        ace_type = entry[0][0]
        if ace_type == win32con.ACCESS_DENIED_ACE_TYPE:
            continue
        if ace_type != win32con.ACCESS_ALLOWED_ACE_TYPE or len(entry) != 3:
            raise ValueError('unsupported private file ACL entry')
        if entry[2] not in trusted:
            raise ValueError('private file ACL grants another principal access')


def _verify_directory_host(handle, user_sid):
    """Allow a nonprivate parent only if other users cannot replace its child."""
    import ntsecuritycon
    import win32con
    import win32security

    descriptor = win32security.GetSecurityInfo(
        handle, win32security.SE_FILE_OBJECT,
        win32security.OWNER_SECURITY_INFORMATION | win32security.DACL_SECURITY_INFORMATION,
    )
    trusted = (user_sid,
               win32security.CreateWellKnownSid(win32security.WinLocalSystemSid, None),
               win32security.CreateWellKnownSid(win32security.WinBuiltinAdministratorsSid, None))
    if descriptor.GetSecurityDescriptorOwner() not in trusted:
        raise ValueError('private directory host has an untrusted owner')
    acl = descriptor.GetSecurityDescriptorDacl()
    if acl is None:
        raise ValueError('private directory host has a null DACL')
    dangerous = (ntsecuritycon.FILE_DELETE_CHILD | win32con.DELETE | win32con.WRITE_DAC |
                 win32con.WRITE_OWNER | win32con.GENERIC_ALL)
    for index in range(acl.GetAceCount()):
        entry = acl.GetAce(index)
        ace_type = entry[0][0]
        if ace_type == win32con.ACCESS_DENIED_ACE_TYPE:
            continue
        if ace_type != win32con.ACCESS_ALLOWED_ACE_TYPE or len(entry) != 3:
            raise ValueError('unsupported private directory host ACL entry')
        if entry[2] not in trusted and entry[1] & dangerous:
            raise ValueError('private directory host permits replacement by another principal')


def _normal_path(value):
    # GetFinalPathNameByHandle returns a Win32 extended-length path. Reject UNC
    # and device namespaces until their identity semantics are explicitly covered.
    if value.startswith('\\\\?\\UNC\\'):
        raise ValueError('network private paths are not supported')
    if value.startswith('\\\\?\\'):
        value = value[4:]
    return ntpath.normcase(ntpath.normpath(value))


def _private_path_and_user(path):
    import win32api
    import win32con
    import win32security

    absolute = Path(os.path.abspath(os.fspath(path)))
    if not re.fullmatch(r'[A-Za-z]:\\', absolute.anchor) or len(absolute.parts) < 2:
        raise ValueError('private path must be a local absolute file path')
    token = win32security.OpenProcessToken(win32api.GetCurrentProcess(), win32con.TOKEN_QUERY)
    try:
        user_sid = win32security.GetTokenInformation(token, win32security.TokenUser)[0]
    finally:
        token.Close()
    return absolute, user_sid


def _open_handle(candidate, *, directory, write_security=False, write_data=False, delete_access=False):
    import ntsecuritycon
    import pywintypes
    import win32con
    import win32file
    flags = _FILE_FLAG_OPEN_REPARSE_POINT
    if directory:
        flags |= win32con.FILE_FLAG_BACKUP_SEMANTICS
    access = ntsecuritycon.FILE_READ_ATTRIBUTES | win32con.READ_CONTROL
    if write_security:
        access |= win32con.WRITE_DAC | win32con.WRITE_OWNER
    if delete_access:
        access |= win32con.DELETE
    if not directory:
        access |= win32con.GENERIC_READ
        if write_data:
            access |= win32con.GENERIC_WRITE
    # Omitting FILE_SHARE_DELETE keeps validated path components from being
    # renamed or removed while the file is opened and checked.
    sharing = win32con.FILE_SHARE_READ | (win32con.FILE_SHARE_WRITE if directory or write_data else 0)
    try:
        handle = win32file.CreateFile(str(candidate), access, sharing, None,
                                      win32con.OPEN_EXISTING, flags, None)
    except pywintypes.error as error:
        if error.winerror in (2, 3):
            raise FileNotFoundError(errno.ENOENT, 'private path not found', str(candidate)) from error
        raise
    try:
        attributes = win32file.GetFileInformationByHandle(handle)[0]
        if attributes & win32con.FILE_ATTRIBUTE_REPARSE_POINT:
            raise ValueError('reparse points are not trusted')
        if bool(attributes & win32con.FILE_ATTRIBUTE_DIRECTORY) != directory:
            raise ValueError('unexpected private path object type')
        final = win32file.GetFinalPathNameByHandle(handle, 0)
        if _normal_path(final) != _normal_path(str(candidate)):
            # A legitimate DOS 8.3 alias may differ from the normalized
            # handle path. Verify object identity, not a guessed spelling.
            # Previously validated ancestor handles remain open without
            # FILE_SHARE_DELETE while the second handle is acquired.
            normalized = _normal_path(final)
            if not re.match(r'^[a-z]:\\', normalized):
                raise ValueError('private path resolved outside a local drive')
            if ntpath.splitdrive(normalized)[0] != ntpath.splitdrive(_normal_path(str(candidate)))[0]:
                raise ValueError('private path resolved to a different volume')
            verify_access = access & ~win32con.DELETE if delete_access else access
            verify_sharing = sharing | win32con.FILE_SHARE_DELETE if delete_access else sharing
            verify = win32file.CreateFile(final, verify_access, verify_sharing, None,
                                          win32con.OPEN_EXISTING, flags, None)
            try:
                first = win32file.GetFileInformationByHandle(handle)
                second = win32file.GetFileInformationByHandle(verify)
                if second[0] & win32con.FILE_ATTRIBUTE_REPARSE_POINT:
                    raise ValueError('resolved private path is a reparse point')
                if bool(second[0] & win32con.FILE_ATTRIBUTE_DIRECTORY) != directory:
                    raise ValueError('unexpected resolved private path object type')
                if (first[8], first[9]) == (0, 0) or (second[8], second[9]) == (0, 0):
                    raise ValueError('private file object identity is unavailable')
                if (first[4], first[8], first[9]) != (second[4], second[8], second[9]):
                    raise ValueError('private path resolved to a different file object')
            finally:
                verify.Close()
        return handle
    except BaseException:
        handle.Close()
        raise



@contextmanager
def _validated_parent(absolute, user_sid, *, directory_host=False):
    # Holding each ancestor without delete sharing prevents renaming it while
    # the child is opened or created. Only the immediate parent must be private.
    with ExitStack() as stack:
        current = Path(absolute.anchor)
        parent_handle = _open_handle(current, directory=True)
        stack.callback(parent_handle.Close)
        for component in absolute.parts[1:-1]:
            current = current / component
            parent_handle = _open_handle(current, directory=True)
            stack.callback(parent_handle.Close)
        if directory_host:
            _verify_directory_host(parent_handle, user_sid)
        else:
            _verify_private_acl(parent_handle, user_sid)
        yield parent_handle


def read_private_file(path, max_size):
    import win32con
    import win32file

    absolute, user_sid = _private_path_and_user(path)
    with _validated_parent(absolute, user_sid):
        with ExitStack() as stack:
            handle = _open_handle(absolute, directory=False)
            stack.callback(handle.Close)
            if win32file.GetFileType(handle) != win32con.FILE_TYPE_DISK:
                raise ValueError('private file is not a disk file')
            _verify_private_acl(handle, user_sid)
            parts = []
            remaining = max_size + 1
            while remaining:
                _, chunk = win32file.ReadFile(handle, min(remaining, 65536))
                if not chunk:
                    break
                parts.append(chunk)
                remaining -= len(chunk)
            result = b''.join(parts)
            if len(result) > max_size:
                raise ValueError('private file too large')
            return result


def create_private_file(path, data):
    """Exclusively create a private file under an already protected directory.

    No data is written until the new handle's owner and protected DACL have
    been set and verified. A failed creation can leave an empty or partially
    written file; callers must handle it as a failed transaction.
    """
    import ntsecuritycon
    import pywintypes
    import win32con
    import win32file
    import win32security

    if not isinstance(data, bytes):
        raise TypeError('private file data must be bytes')
    absolute, user_sid = _private_path_and_user(path)
    acl = win32security.ACL()
    acl.AddAccessAllowedAceEx(win32security.ACL_REVISION, 0,
                              ntsecuritycon.FILE_ALL_ACCESS, user_sid)
    descriptor = win32security.SECURITY_DESCRIPTOR()
    descriptor.SetSecurityDescriptorDacl(1, acl, 0)
    descriptor.SetSecurityDescriptorControl(_SE_DACL_PROTECTED, _SE_DACL_PROTECTED)
    attributes = pywintypes.SECURITY_ATTRIBUTES()
    attributes.SECURITY_DESCRIPTOR = descriptor
    with _validated_parent(absolute, user_sid):
        handle = win32file.CreateFile(
            str(absolute), win32con.GENERIC_WRITE | win32con.READ_CONTROL |
            win32con.WRITE_DAC | win32con.WRITE_OWNER, 0, attributes,
            win32con.CREATE_NEW, _FILE_FLAG_OPEN_REPARSE_POINT, None,
        )
        try:
            flags = (win32security.OWNER_SECURITY_INFORMATION |
                     win32security.DACL_SECURITY_INFORMATION |
                     win32security.PROTECTED_DACL_SECURITY_INFORMATION)
            win32security.SetSecurityInfo(handle, win32security.SE_FILE_OBJECT,
                                          flags, user_sid, None, acl, None)
            _verify_private_acl(handle, user_sid)
            if win32file.GetFileType(handle) != win32con.FILE_TYPE_DISK:
                raise ValueError('private file is not a disk file')
            for offset in range(0, len(data), 65536):
                _, written = win32file.WriteFile(handle, data[offset:offset + 65536])
                if written != min(65536, len(data) - offset):
                    raise OSError('incomplete private file write')
            win32file.FlushFileBuffers(handle)
        finally:
            handle.Close()


def ensure_private_directory(path):
    """Create or validate one private directory beneath a protected parent."""
    import ntsecuritycon
    import pywintypes
    import win32con
    import win32file
    import win32security

    absolute, user_sid = _private_path_and_user(path)
    # An existing private directory can be validated directly while all its
    # ancestors are held. Its parent need not itself be private; operations
    # that rely on the directory retain the ancestor handles for their lifetime.
    try:
        with ExitStack() as stack:
            current = Path(absolute.anchor)
            handle = _open_handle(current, directory=True)
            stack.callback(handle.Close)
            for component in absolute.parts[1:]:
                current = current / component
                handle = _open_handle(current, directory=True)
                stack.callback(handle.Close)
            _verify_private_acl(handle, user_sid)
        return False
    except FileNotFoundError:
        pass
    acl = win32security.ACL()
    acl.AddAccessAllowedAceEx(
        win32security.ACL_REVISION,
        win32con.OBJECT_INHERIT_ACE | win32con.CONTAINER_INHERIT_ACE,
        ntsecuritycon.FILE_ALL_ACCESS, user_sid,
    )
    descriptor = win32security.SECURITY_DESCRIPTOR()
    descriptor.SetSecurityDescriptorDacl(1, acl, 0)
    descriptor.SetSecurityDescriptorControl(_SE_DACL_PROTECTED, _SE_DACL_PROTECTED)
    attributes = pywintypes.SECURITY_ATTRIBUTES()
    attributes.SECURITY_DESCRIPTOR = descriptor
    with _validated_parent(absolute, user_sid, directory_host=True):
        try:
            win32file.CreateDirectory(str(absolute), attributes)
            created = True
        except pywintypes.error as error:
            if error.winerror != 183:
                raise
            created = False
        handle = _open_handle(absolute, directory=True, write_security=created)
        try:
            if created:
                flags = (win32security.OWNER_SECURITY_INFORMATION |
                         win32security.DACL_SECURITY_INFORMATION |
                         win32security.PROTECTED_DACL_SECURITY_INFORMATION)
                win32security.SetSecurityInfo(handle, win32security.SE_FILE_OBJECT,
                                              flags, user_sid, None, acl, None)
            _verify_private_acl(handle, user_sid)
        finally:
            handle.Close()
        return created


def move_private_file(source, destination, *, replace):
    """Publish a flushed private file within one validated private directory."""
    import pywintypes
    import win32file

    source, user_sid = _private_path_and_user(source)
    destination, dest_sid = _private_path_and_user(destination)
    if user_sid != dest_sid or _normal_path(str(source.parent)) != _normal_path(str(destination.parent)):
        raise ValueError('private file replacement requires one directory')
    if _normal_path(str(source)) == _normal_path(str(destination)):
        raise ValueError('private file replacement source equals destination')
    with _validated_parent(source, user_sid):
        handle = _open_handle(source, directory=False)
        try:
            _verify_private_acl(handle, user_sid)
        finally:
            handle.Close()
        if replace:
            try:
                existing = _open_handle(destination, directory=False)
            except FileNotFoundError:
                pass
            else:
                try:
                    _verify_private_acl(existing, user_sid)
                finally:
                    existing.Close()
        flags = _MOVEFILE_WRITE_THROUGH
        if replace:
            flags |= _MOVEFILE_REPLACE_EXISTING
        win32file.MoveFileEx(str(source), str(destination), flags)


def open_private_lock(path, *, create=True):
    """Open a private lock and retain ancestor handles until its owner closes it."""
    import msvcrt
    import ntsecuritycon
    import pywintypes
    import win32con
    import win32api
    import win32file
    import win32security

    absolute, user_sid = _private_path_and_user(path)
    guard = _validated_parent(absolute, user_sid)
    guard.__enter__()
    handle = None
    try:
        acl = win32security.ACL()
        acl.AddAccessAllowedAceEx(win32security.ACL_REVISION, 0,
                                  ntsecuritycon.FILE_ALL_ACCESS, user_sid)
        descriptor = win32security.SECURITY_DESCRIPTOR()
        descriptor.SetSecurityDescriptorDacl(1, acl, 0)
        descriptor.SetSecurityDescriptorControl(_SE_DACL_PROTECTED, _SE_DACL_PROTECTED)
        attributes = pywintypes.SECURITY_ATTRIBUTES()
        attributes.SECURITY_DESCRIPTOR = descriptor
        if not create:
            handle = _open_handle(absolute, directory=False, write_data=True)
        else:
            try:
                handle = win32file.CreateFile(
                    str(absolute), win32con.GENERIC_READ | win32con.GENERIC_WRITE |
                    win32con.READ_CONTROL | win32con.WRITE_DAC | win32con.WRITE_OWNER,
                    win32con.FILE_SHARE_READ | win32con.FILE_SHARE_WRITE, attributes,
                    win32con.CREATE_NEW, _FILE_FLAG_OPEN_REPARSE_POINT, None,
                )
                flags = (win32security.OWNER_SECURITY_INFORMATION |
                         win32security.DACL_SECURITY_INFORMATION |
                         win32security.PROTECTED_DACL_SECURITY_INFORMATION)
                win32security.SetSecurityInfo(handle, win32security.SE_FILE_OBJECT,
                                              flags, user_sid, None, acl, None)
            except pywintypes.error as error:
                if handle is not None or error.winerror not in (80, 183):
                    raise
                handle = _open_handle(absolute, directory=False, write_data=True)
        info = win32file.GetFileInformationByHandle(handle)
        if (info[0] & (win32con.FILE_ATTRIBUTE_REPARSE_POINT |
                       win32con.FILE_ATTRIBUTE_DIRECTORY)) or win32file.GetFileType(handle) != win32con.FILE_TYPE_DISK:
            raise ValueError('unsafe private lock object')
        _verify_private_acl(handle, user_sid)
        # The fd owns the detached handle; the guard remains held by the caller.
        raw_handle = handle.Detach()
        handle = None
        try:
            fd = msvcrt.open_osfhandle(raw_handle, os.O_RDWR | os.O_BINARY)
        except BaseException:
            win32api.CloseHandle(raw_handle)
            raise
        return fd, guard
    except BaseException:
        if handle is not None:
            handle.Close()
        guard.__exit__(None, None, None)
        raise


class ResetDirectoryGuard:
    """Pin the reset root and lock its files through private external links.

    Opening a descendant prevents moving a Windows directory even with delete
    sharing. A hard link outside the root locks the same file without keeping
    a source-descendant handle open during the handle-based rename.
    """
    def __init__(self, path, lock_dir):
        self.path, self.user = _private_path_and_user(path)
        self.lock_dir = Path(lock_dir)
        self.stack = ExitStack()
        self.root = None
        self.count = 0

    @staticmethod
    def _call(operation, *args, **kwargs):
        import pywintypes
        from platform_support.secure_files import _windows_call
        try:
            return operation(*args, **kwargs)
        except pywintypes.error as error:
            if error.winerror == 32:
                raise BlockingIOError(errno.EAGAIN, 'private entry is in use') from error
            def fail():raise error
            return _windows_call(fail)

    def __enter__(self):
        import pywintypes
        try:
            self.stack.enter_context(_validated_parent(self.path, self.user, directory_host=True))
            self.root = self._call(_open_handle, self.path, directory=True, delete_access=True)
            self.stack.callback(self.root.Close)
            self._call(_verify_private_acl, self.root, self.user)
            return self
        except pywintypes.error as error:
            self.stack.close()
            if error.winerror == 32:
                raise BlockingIOError(errno.EAGAIN, 'reset root is in use') from error
            raise OSError(errno.EIO, f'Windows reset root check failed (WinError {error.winerror})') from error
        except BaseException:
            self.stack.close()
            raise

    def __exit__(self, *args):
        self.stack.close()

    def verify(self, path, directory):
        handle = self._call(_open_handle, path, directory=directory)
        try:
            self._call(_verify_private_acl, handle, self.user)
        finally:
            handle.Close()

    def lock(self, path):
        import win32file
        from management.file_lock import lock_exclusive_nonblocking
        from platform_support.secure_files import close_private_lock, open_private_lock
        source = self._call(_open_handle, path, directory=False, write_data=True)
        alias = self.lock_dir / ('lock-' + str(self.count))
        self.count += 1
        try:
            self._call(_verify_private_acl, source, self.user)
            source_info = win32file.GetFileInformationByHandle(source)
            os.link(path, alias, follow_symlinks=False)
            self.stack.callback(alias.unlink)
            fd, guard = open_private_lock(alias,lifecycle=False)
            self.stack.callback(close_private_lock, fd, guard)
            import msvcrt
            alias_info = win32file.GetFileInformationByHandle(msvcrt.get_osfhandle(fd))
            if (source_info[4],source_info[8],source_info[9]) != (alias_info[4],alias_info[8],alias_info[9]):
                raise ValueError('reset lock alias does not identify the source file')
            if (source_info[8],source_info[9]) == (0,0):
                raise ValueError('reset lock identity is unavailable')
            lock_exclusive_nonblocking(fd)
        finally:
            source.Close()

    def read(self, path, limit):
        import win32file
        handle = self._call(_open_handle, path, directory=False)
        try:
            self._call(_verify_private_acl, handle, self.user)
            _, data = win32file.ReadFile(handle, limit + 1)
            if len(data) > limit:raise ValueError('private file too large')
            return data
        finally:
            handle.Close()

    def move(self, destination):
        import ctypes
        from ctypes import wintypes
        class RenameInfo(ctypes.Structure):
            _fields_ = [('replace', wintypes.BOOLEAN), ('root', wintypes.HANDLE),
                        ('length', wintypes.ULONG)]
        class IoStatus(ctypes.Structure):
            _fields_ = [('status', ctypes.c_void_p), ('information', ctypes.c_size_t)]
        # NtSetInformationFile takes an NT path and renames the pinned handle;
        # it does not re-resolve the untrusted source path at commit time.
        raw = ('\\??\\' + os.fspath(destination)).encode('utf-16-le')
        offset = RenameInfo.length.offset + ctypes.sizeof(wintypes.ULONG)
        buffer = ctypes.create_string_buffer(offset + len(raw))
        info = RenameInfo.from_buffer(buffer)
        info.replace = 0; info.root = None; info.length = len(raw)
        ctypes.memmove(ctypes.addressof(buffer) + offset, raw, len(raw))
        status = IoStatus()
        ntdll = ctypes.WinDLL('ntdll')
        rename = ntdll.NtSetInformationFile
        rename.argtypes = (wintypes.HANDLE, ctypes.POINTER(IoStatus), ctypes.c_void_p,
                           wintypes.ULONG, ctypes.c_int)
        rename.restype = ctypes.c_long
        result = rename(int(self.root), ctypes.byref(status), buffer, len(buffer), 10)
        if result < 0:
            ntdll.RtlNtStatusToDosError.argtypes = (ctypes.c_long,)
            ntdll.RtlNtStatusToDosError.restype = wintypes.ULONG
            raise ctypes.WinError(ntdll.RtlNtStatusToDosError(result))
