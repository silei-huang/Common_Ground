"""Private inherited stop signal for component supervisors on Windows."""
import os
import subprocess
import threading


def spawn_with_stop(command, *, env, **kwargs):
    read_fd, write_fd = os.pipe()
    child_env = dict(env)
    child_env.pop('CG_SUPERVISOR_STOP_FD', None)
    child_env.pop('CG_SUPERVISOR_STOP_HANDLE', None)
    try:
        if os.name == 'nt':
            import msvcrt
            handle = msvcrt.get_osfhandle(read_fd)
            startup = subprocess.STARTUPINFO()
            startup.lpAttributeList = {'handle_list': [handle]}
            child_env['CG_SUPERVISOR_STOP_HANDLE'] = str(handle)
            os.set_handle_inheritable(handle, True)
            try:
                child = subprocess.Popen(command, env=child_env, startupinfo=startup,
                                         close_fds=True, **kwargs)
            finally:
                os.set_handle_inheritable(handle, False)
        else:
            child_env['CG_SUPERVISOR_STOP_FD'] = str(read_fd)
            child = subprocess.Popen(command, env=child_env, pass_fds=(read_fd,), **kwargs)
    except BaseException:
        os.close(write_fd)
        raise
    finally:
        os.close(read_fd)
    return child, write_fd


def watch_stop(callback, env):
    fd_value = env.pop('CG_SUPERVISOR_STOP_FD', None)
    handle_value = env.pop('CG_SUPERVISOR_STOP_HANDLE', None)
    if fd_value is not None and handle_value is not None:
        raise ValueError('conflicting supervisor stop handles')
    if handle_value is not None:
        if os.name != 'nt':
            raise ValueError('Windows stop handle on non-Windows host')
        import msvcrt
        fd = msvcrt.open_osfhandle(int(handle_value), os.O_RDONLY | os.O_BINARY)
    elif fd_value is not None:
        fd = int(fd_value)
    else:
        return None
    def read_stop():
        try:
            # EOF also stops a child whose management parent exited unexpectedly.
            os.read(fd, 1)
        except OSError:
            pass
        finally:
            os.close(fd)
            callback()
    thread = threading.Thread(target=read_stop, daemon=True)
    thread.start()
    return thread
