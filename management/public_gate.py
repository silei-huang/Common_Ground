"""Private inherited readiness gate for the public launcher and joint manager."""
import os
import queue
import select
import subprocess
import threading


def spawn_with_gate(command, read_fd, *, env, **kwargs):
    """Spawn with only the gate read end explicitly inherited by the child."""
    child_env = dict(env)
    child_env.pop('CG_PUBLIC_READY_FD', None)
    child_env.pop('CG_PUBLIC_READY_HANDLE', None)
    if os.name != 'nt':
        child_env['CG_PUBLIC_READY_FD'] = str(read_fd)
        return subprocess.Popen(command, env=child_env, pass_fds=(read_fd,), **kwargs)
    import msvcrt
    handle = msvcrt.get_osfhandle(read_fd)
    startup = subprocess.STARTUPINFO()
    startup.lpAttributeList = {'handle_list': [handle]}
    child_env['CG_PUBLIC_READY_HANDLE'] = str(handle)
    os.set_handle_inheritable(handle, True)
    try:
        return subprocess.Popen(command, env=child_env, startupinfo=startup,
                                close_fds=True, **kwargs)
    finally:
        os.set_handle_inheritable(handle, False)


def inherited_gate(env):
    """Consume a gate from the child environment; reject conflicting formats."""
    fd_value = env.pop('CG_PUBLIC_READY_FD', None)
    handle_value = env.pop('CG_PUBLIC_READY_HANDLE', None)
    if fd_value is not None and handle_value is not None:
        raise ValueError('conflicting public readiness gates')
    if handle_value is not None:
        if os.name != 'nt':
            raise ValueError('Windows readiness handle on non-Windows host')
        import msvcrt
        return msvcrt.open_osfhandle(int(handle_value), os.O_RDONLY | os.O_BINARY)
    return int(fd_value) if fd_value is not None else None


def wait_gate(fd, stopping, children):
    """Wait for verification while still noticing shutdown and child exits."""
    results = None
    if os.name == 'nt' and not stopping.is_set():
        results = queue.Queue(maxsize=1)
        def read_gate():
            try:
                results.put(os.read(fd, 1))
            except OSError as error:
                results.put(error)
        threading.Thread(target=read_gate, daemon=True).start()
    try:
        while not stopping.is_set():
            if any(child.poll() is not None for _, child in children):
                raise RuntimeError('组件在等待公网检查时退出')
            if results is None:
                if not select.select([fd], [], [], .25)[0]:
                    continue
                result = os.read(fd, 1)
            else:
                try:
                    result = results.get(timeout=.25)
                except queue.Empty:
                    continue
            if isinstance(result, OSError):
                raise result
            if result != b'1':
                raise RuntimeError('公网检查未通过，取消开放管理界面')
            return True
        return False
    finally:
        os.close(fd)
