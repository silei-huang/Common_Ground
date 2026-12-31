"""Local per-domain supervisor control socket; never signals an unverified PID."""
import argparse, hashlib, json, os, secrets, signal, socket, stat, subprocess, sys, threading, time
from pathlib import Path
from file_lock import lock_exclusive_nonblocking
from local_ipc import AuthenticationError, client_request, server_request
from process_control import spawn_with_stop
from startup_timing import mark
ROOT=Path(__file__).resolve().parent.parent
sys.path.insert(0,str(ROOT))
from platform_support.secure_files import close_private_lock, ensure_private_directory, ensure_private_tree, open_private_lock, publish_private_file, read_private_file

def endpoint(kind,directory):
    directory=directory.expanduser().resolve()
    if kind=='joint':return directory/'joint.endpoint',directory/'joint.sock.lock'
    sock=directory/f'.cg-{kind}.sock'
    lock=directory/f'.cg-{kind}.lock'
    # Darwin sun_path holds 104 bytes including the terminating NUL.
    if os.name=='nt' or len(os.fsencode(sock))<=103:
        return sock,lock
    runtime=Path('/tmp')/f'cg-domain-{os.geteuid()}'
    try:runtime.mkdir(mode=0o700)
    except FileExistsError:pass
    info=runtime.lstat()
    if not stat.S_ISDIR(info.st_mode) or info.st_uid!=os.geteuid() or info.st_mode&0o077:
        raise ValueError('不可信的短路径管理目录')
    key=hashlib.sha256(os.fsencode(directory)+b'\0'+kind.encode()).hexdigest()[:40]
    return runtime/f'{key}.sock',lock

class EndpointTransition(ValueError):
    pass

def _record(path, *, include_pid=False, reader=read_private_file):
    try:
        record=json.loads(reader(path,4096))
        fields=set(record)
        if fields not in ({'schema','port','instance','secret'},{'schema','port','instance','secret','manager_pid'}) or record['schema']!=1 or type(record['port']) is not int or not 1<=record['port']<=65535:
            raise ValueError('invalid management endpoint')
        pid=record.get('manager_pid')
        if pid is not None and (type(pid) is not int or pid<=0):raise ValueError('invalid management endpoint')
        instance=bytes.fromhex(record['instance']);secret=bytes.fromhex(record['secret'])
        if len(instance)!=16 or len(secret)!=32:raise ValueError('invalid management endpoint')
        return (record['port'],instance,secret,pid) if include_pid else (record['port'],instance,secret)
    except (KeyError,TypeError,ValueError) as error:raise ValueError('不可信的管理端点记录') from error

def request(kind,directory,action,*,expected_instance=None):
    deadline=time.monotonic()+2
    while True:
        try:return _request_once(kind,directory,action,expected_instance=expected_instance)
        except EndpointTransition:
            if time.monotonic()>=deadline:raise
            time.sleep(.05)

def _request_once(kind,directory,action,*,expected_instance=None):
    sock,lock=endpoint(kind,directory)
    def absent():
        if not os.path.lexists(lock):
            if os.path.lexists(sock):raise ValueError('管理端点缺少可信锁')
            return None
        fd,guard=open_private_lock(lock)
        try:
            try:lock_exclusive_nonblocking(fd)
            except BlockingIOError:raise EndpointTransition('组件管理锁被占用，但无法连接管理端点')
            return None
        finally:close_private_lock(fd,guard)
    if not os.path.lexists(sock):return absent()
    if not os.path.lexists(lock):raise ValueError('管理端点缺少可信锁')
    fd,guard=open_private_lock(lock)
    try:
        try:lock_exclusive_nonblocking(fd)
        except BlockingIOError:pass
        else:return None
    finally:close_private_lock(fd,guard)
    try:port,instance,secret=_record(sock)
    except FileNotFoundError:return absent()
    if expected_instance is not None and instance != expected_instance:
        raise ValueError('management endpoint belongs to another launch')
    try:return client_request(port,instance,secret,action.encode(),timeout=8 if kind=='joint' else 2).decode()
    except ConnectionRefusedError:return absent()

def stop_component(kind,directory):
    result=request(kind,directory,'stop')
    if result is None:return '组件未运行，无需停止'
    if result!='OK':raise ValueError('管理进程未确认停止请求')
    deadline=time.monotonic()+20
    while time.monotonic()<deadline:
        try:
            if request(kind,directory,'status') is None:return '组件已停止'
        except (OSError,ValueError):pass
        time.sleep(.15)
    raise ValueError('停止尚未确认，请检查组件状态')

def remove_owned_endpoint(path, identity):
    """Remove only our endpoint while holding the instance lock.

    Windows private readers deny delete sharing until their checks finish.
    Retry only sharing violations, without weakening the reader's protection.
    """
    deadline = time.monotonic() + 3
    while True:
        try:
            info = os.lstat(path)
            if not stat.S_ISREG(info.st_mode) or (info.st_dev, info.st_ino) != identity:
                return
            path.unlink()
            return
        except FileNotFoundError:
            return
        except OSError as error:
            if getattr(error, 'winerror', None) != 32 or time.monotonic() >= deadline:
                raise
            time.sleep(.05)


def serve(kind,directory,cmd,runtime=None):
    if kind=='web':mark('web.endpoint_begin')
    sock,lock=endpoint(kind,directory)
    ensure_private_tree(directory)
    ensure_private_directory(directory)
    fd,guard=open_private_lock(lock)
    try:lock_exclusive_nonblocking(fd)
    except BlockingIOError:
        close_private_lock(fd,guard);raise ValueError('组件已经启动或管理锁被占用')
    except BaseException:
        close_private_lock(fd,guard);raise
    listener=socket.socket(socket.AF_INET,socket.SOCK_STREAM)
    try:
        if os.path.lexists(sock):
            port,old_instance,old_secret=_record(sock)
            try:client_request(port,old_instance,old_secret,b'status',timeout=(5 if os.name=='nt' else 1))
            except ConnectionRefusedError:pass
            except TimeoutError as error:raise ValueError('stale management endpoint probe timed out; refusing uncertain endpoint') from error
            else:raise ValueError('组件已运行或旧管理端点状态未知')
            sock.unlink()
        listener.bind(('127.0.0.1',0));listener.listen(2);listener.settimeout(.25)
        launch=os.environ.pop('CG_DOMAIN_LAUNCH_INSTANCE',None)
        instance=bytes.fromhex(launch) if launch is not None else secrets.token_bytes(16)
        if len(instance)!=16:raise ValueError('invalid launch instance')
        secret=secrets.token_bytes(32)
        record={'schema':1,'port':listener.getsockname()[1],'instance':instance.hex(),'secret':secret.hex(),'manager_pid':os.getpid()}
        publish_private_file(sock,json.dumps(record,separators=(',',':')).encode())
    except BaseException:
        listener.close();close_private_lock(fd,guard);raise
    identity=(os.lstat(sock).st_dev,os.lstat(sock).st_ino)
    child=None;stop_write=None;stop=threading.Event()
    def handler(*_):stop.set()
    signal.signal(signal.SIGTERM,handler);signal.signal(signal.SIGINT,handler)
    try:
        if kind=='web':mark('web.child_spawn_begin')
        if kind in ('server','controller'):
            child,stop_write=spawn_with_stop(cmd,cwd=ROOT,stdin=sys.stdin,stdout=sys.stdout,stderr=sys.stderr,env=os.environ)
        else:child=subprocess.Popen(cmd,cwd=ROOT,stdin=sys.stdin,stdout=sys.stdout,stderr=sys.stderr)
        if kind=='web':mark('web.child_spawn_end')
        while child.poll() is None and not stop.is_set():
            try:conn,_=listener.accept()
            except socket.timeout:continue
            with conn:
                try:
                    def handle(payload):
                        action=payload.decode('ascii')
                        if action=='status':return json.dumps({'component':kind,'running':True,'pid':child.pid,'runtime':runtime}).encode()
                        if action=='stop':stop.set();return b'OK'
                        raise ValueError('invalid management request')
                    server_request(conn,instance,secret,handle,timeout=2)
                except (OSError,UnicodeError,ValueError):pass
        if child.poll() is None:
            if stop_write is not None:
                try:
                    try:os.write(stop_write,b'1')
                    except BrokenPipeError:pass
                finally:os.close(stop_write);stop_write=None
            else:child.terminate()
            try:child.wait(timeout=12)
            except subprocess.TimeoutExpired:child.kill();child.wait()
        if child.returncode and not stop.is_set():raise SystemExit(child.returncode)
    finally:
        if stop_write is not None:os.close(stop_write)
        listener.close()
        try:
            remove_owned_endpoint(sock, identity)
        finally:
            close_private_lock(fd,guard)

def main():
    p=argparse.ArgumentParser();p.add_argument('kind',choices=('server','controller','web'));p.add_argument('action',choices=('start','stop','status'));p.add_argument('--data-dir',type=Path);p.add_argument('command',nargs=argparse.REMAINDER);a=p.parse_args()
    directory=(a.data_dir or Path.home()/'.common-ground'/a.kind).expanduser().absolute()
    if a.action=='start':
        if not a.command:raise SystemExit('缺少组件启动命令')
        serve(a.kind,directory,a.command)
    else:
        result=request(a.kind,directory,a.action)
        if a.action=='status':print(result or json.dumps({'component':a.kind,'running':False}))
        elif result!='OK':raise SystemExit('组件未运行或未由独立管理入口启动')
if __name__=='__main__':main()
