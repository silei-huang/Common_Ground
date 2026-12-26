"""Local per-domain supervisor control socket; never signals an unverified PID."""
import argparse, hashlib, fcntl, json, os, signal, socket, stat, subprocess, sys, threading, time
from pathlib import Path
ROOT=Path(__file__).resolve().parent.parent

def endpoint(kind,directory):
    directory=directory.expanduser().resolve()
    sock=directory/f'.cg-{kind}.sock'
    lock=directory/f'.cg-{kind}.lock'
    # Darwin sun_path holds 104 bytes including the terminating NUL.
    if len(os.fsencode(sock))<=103:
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

def request(kind,directory,action):
    deadline=time.monotonic()+2
    while True:
        try:return _request_once(kind,directory,action)
        except EndpointTransition:
            if time.monotonic()>=deadline:raise
            time.sleep(.05)

def _request_once(kind,directory,action):
    sock,lock=endpoint(kind,directory)
    def absent():
        try:fd=os.open(lock,os.O_RDONLY|getattr(os,'O_NOFOLLOW',0))
        except FileNotFoundError:
            if os.path.lexists(sock):raise ValueError('管理端点缺少可信锁')
            return None
        try:
            info=os.fstat(fd)
            if not stat.S_ISREG(info.st_mode) or info.st_uid!=os.geteuid() or info.st_mode&0o077:raise ValueError('不可信的管理锁')
            try:fcntl.flock(fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
            except BlockingIOError:raise EndpointTransition('组件管理锁被占用，但无法连接管理端点')
            return None
        finally:os.close(fd)
    if not os.path.lexists(sock):return absent()
    try:info=os.lstat(sock)
    except FileNotFoundError:return absent()
    if not stat.S_ISSOCK(info.st_mode) or info.st_uid!=os.geteuid():raise ValueError('不可信的管理端点')
    with socket.socket(socket.AF_UNIX) as conn:
        conn.settimeout(2)
        try:conn.connect(str(sock))
        except (ConnectionRefusedError,FileNotFoundError):return absent()
        conn.sendall(action.encode());return conn.recv(4096).decode()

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

def serve(kind,directory,cmd,runtime=None):
    sock,lock=endpoint(kind,directory)
    directory.mkdir(parents=True,exist_ok=True)
    fd=os.open(lock,os.O_RDWR|os.O_CREAT|getattr(os,'O_NOFOLLOW',0),0o600)
    try:fcntl.flock(fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
    except BlockingIOError:raise ValueError('组件已经启动或管理锁被占用')
    if sock.exists():
        info=os.lstat(sock)
        if not stat.S_ISSOCK(info.st_mode) or info.st_uid!=os.geteuid():raise ValueError('不可信的旧管理端点')
        with socket.socket(socket.AF_UNIX) as probe:
            probe.settimeout(1)
            try:probe.connect(str(sock))
            except ConnectionRefusedError:pass
            else:raise ValueError('组件已运行')
        sock.unlink()
    listener=socket.socket(socket.AF_UNIX)
    listener.bind(str(sock));os.chmod(sock,0o600);listener.listen(2);listener.settimeout(.25)
    identity=(os.lstat(sock).st_dev,os.lstat(sock).st_ino)
    child=None;stop=threading.Event()
    def handler(*_):stop.set()
    signal.signal(signal.SIGTERM,handler);signal.signal(signal.SIGINT,handler)
    try:
        child=subprocess.Popen(cmd,cwd=ROOT,stdin=sys.stdin,stdout=sys.stdout,stderr=sys.stderr)
        while child.poll() is None and not stop.is_set():
            try:conn,_=listener.accept()
            except socket.timeout:continue
            with conn:
                conn.settimeout(2)
                try:
                    action=conn.recv(32).decode()
                    if action=='status':conn.sendall(json.dumps({'component':kind,'running':True,'pid':child.pid,'runtime':runtime}).encode())
                    elif action=='stop':conn.sendall(b'OK');stop.set()
                except (OSError,UnicodeError):pass
        if child.poll() is None:
            child.terminate()
            try:child.wait(timeout=12)
            except subprocess.TimeoutExpired:child.kill();child.wait()
        if child.returncode and not stop.is_set():raise SystemExit(child.returncode)
    finally:
        listener.close()
        try:
            info=os.lstat(sock)
            if (info.st_dev,info.st_ino)==identity:sock.unlink()
        except FileNotFoundError:pass
        os.close(fd)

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
