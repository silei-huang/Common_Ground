"""Optional Cloudflare Quick Tunnel supervisor; core state changes use cg only."""
import builtins, argparse, asyncio, datetime, email.utils, json, os, queue, re, shutil, signal, socket, subprocess, sys, tempfile, threading, time
from pathlib import Path
from startup_timing import mark
from public_gate import spawn_with_gate
from runtime_paths import management_command
from urllib.parse import urlsplit
ROOT=Path(__file__).resolve().parent.parent
URL=re.compile(r'https://[a-z0-9-]+\.trycloudflare\.com',re.I)

SIMPLE=False
STAGE='配置错误'
DETAIL=None

from domain_display import display_label

def print(*args, **kwargs):
    if not SIMPLE:
        return builtins.print(*args, **kwargs)
    if DETAIL is not None:
        kwargs.pop('file',None)
        builtins.print(*args,file=DETAIL,**kwargs)

def brief(message):
    if SIMPLE:builtins.print(message,flush=True)

class StartupError(Exception):pass
class PermanentPublicError(StartupError):pass

def cg_command(platform=None):
    # The Windows wrapper uses the same management entry point without trying
    # to execute the Unix shell script as a native executable.
    return management_command('cg', ROOT, platform=platform)

def retry_delay(attempt,lines):
    text='\n'.join(lines)
    if not re.search(r'(?<!\d)429(?!\d)',text):return min(attempt,3)
    match=re.search(r'retry[-_ ]after["\']?\s*[:=]\s*["\']?([^"\'\r\n}]+)',text,re.I)
    if match:
        value=match.group(1).strip().rstrip(',')
        try:seconds=float(value)
        except ValueError:
            try:seconds=(email.utils.parsedate_to_datetime(value)-datetime.datetime.now(datetime.timezone.utc)).total_seconds()
            except (ValueError,TypeError,OverflowError):seconds=None
        if seconds is not None and seconds>=0:return min(seconds,300)
    return (5,10,20)[attempt-1]

def cli(action,data_dir,*args):
    result=subprocess.run([*cg_command(),action,'--data-dir',str(data_dir),*map(str,args)],cwd=ROOT,text=True,capture_output=True)
    if result.returncode:raise StartupError(f'cg {action} 失败：{result.stderr.strip() or result.stdout.strip()}')
    return result.stdout

def terminate(process,timeout=5):
    if process.poll() is not None:return
    process.terminate()
    try:process.wait(timeout=timeout)
    except subprocess.TimeoutExpired:process.kill();process.wait()

def available(port):
    with socket.socket() as s:
        # A recently closed HTTP connection may leave TIME_WAIT, which is not
        # a live listener and must not prevent a normal immediate restart.
        s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        try:s.bind(('127.0.0.1',port))
        except OSError:return False
    return True

class Tunnel:
    def __init__(self,executable,name,port,logdir,timeout=45):
        self.executable=executable;self.name=name;self.port=port;self.logdir=logdir;self.timeout=timeout;self.process=None;self.reader=None;self.url=None;self.stopped=threading.Event();self.disconnected=False
    def start(self):
        last='连接超时'
        for attempt in range(1,5):
            mark("tunnel.attempt",component=self.name,attempt=attempt)
            events=queue.Queue(maxsize=256);ready=threading.Event();path=self.logdir/f'{self.name}-{attempt}.log'
            try:
                self.process=subprocess.Popen([self.executable,'tunnel','--no-autoupdate','--url',f'http://127.0.0.1:{self.port}'],stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,bufsize=1)
            except OSError as error:
                last=f'无法启动进程：{error}'
                if attempt<4:
                    print(f'{self.name.replace("Controller", "控制端").replace("Battle", "战斗").replace("Web", "网页客户端")} 正在重试（{attempt+1}/4）…',flush=True);time.sleep(min(attempt,3));continue
                raise StartupError(f'{self.name.replace("Controller", "控制端").replace("Battle", "战斗").replace("Web", "网页客户端")} 隧道 4 次尝试均失败：{last}；日志目录：{self.logdir}') from error
            process=self.process
            def reader():
                fd=os.open(path,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
                with os.fdopen(fd,'w',encoding='utf8') as log, process.stdout:
                    for line in process.stdout:
                        log.write(line);log.flush()
                        if not ready.is_set():
                            try:events.put_nowait(line)
                            except queue.Full:pass
                        if self.url and not self.stopped.is_set() and ('connection terminated' in line.lower() or 'connection closed' in line.lower() or 'failed to serve tunnel connection' in line.lower()):
                            if not self.disconnected:print(f'\n{self.name.replace("Controller", "控制端").replace("Battle", "战斗").replace("Web", "网页客户端")} 隧道连接中断；等待 cloudflared 同地址恢复，不更换域名。日志：{path}',flush=True)
                            self.disconnected=True
                        if self.url and not self.stopped.is_set() and 'registered tunnel connection' in line.lower() and self.disconnected:
                            self.disconnected=False;print(f'\n{self.name.replace("Controller", "控制端").replace("Battle", "战斗").replace("Web", "网页客户端")} 隧道连接已恢复。',flush=True)
            self.reader=threading.Thread(target=reader,daemon=True);self.reader.start()
            until=time.monotonic()+self.timeout;found=None;connected=False;tail=[]
            while time.monotonic()<until:
                if process.poll() is not None:last=f'进程退出，状态 {process.returncode}';break
                try:line=events.get(timeout=.1)
                except queue.Empty:continue
                tail.append(line.strip());tail=tail[-4:]
                match=URL.search(line)
                if match and not found:
                    found=match.group(0).lower();mark("tunnel.url_received",component=self.name,attempt=attempt)
                if 'registered tunnel connection' in line.lower() and not connected:
                    connected=True;mark('tunnel.registered',component=self.name,attempt=attempt)
                if found and connected:
                    self.url=found;ready.set();return found
            else:last='等待公网地址或连接注册超时'
            terminate(process);self.reader.join(timeout=2);self.process=None
            while not events.empty():
                try:tail.append(events.get_nowait().strip())
                except queue.Empty:break
            tail=tail[-20:]
            if tail:last+='；最后日志：'+tail[-1][:300]
            if attempt<4:
                print(f'{self.name.replace("Controller", "控制端").replace("Battle", "战斗").replace("Web", "网页客户端")} 正在重试（{attempt+1}/4）…',flush=True);time.sleep(retry_delay(attempt,tail))
        raise StartupError(f'{self.name.replace("Controller", "控制端").replace("Battle", "战斗").replace("Web", "网页客户端")} 隧道 4 次尝试均失败：{last}；完整日志：{self.logdir}')
    def close(self):
        self.stopped.set()
        if self.process:terminate(self.process)
        if self.reader:self.reader.join(timeout=2)

async def resolve_public(controller,battle,web):
    loop=asyncio.get_running_loop()
    for url in (controller,battle,web):
        parsed=urlsplit(url)
        await loop.getaddrinfo(parsed.hostname,parsed.port or 443,type=socket.SOCK_STREAM)

async def check_public(controller,battle,web):
    from aiohttp import ClientSession,ClientTimeout
    async with ClientSession(timeout=ClientTimeout(total=12)) as session:
        async with session.get(web+'/') as response:
            if response.status in (400,401,403,405):raise PermanentPublicError(f'网页客户端公网入口拒绝请求：HTTP {response.status}')
            if response.status!=200:raise StartupError(f'网页客户端公网入口尚未就绪：HTTP {response.status}')
            if 'id="app"' not in await response.text():raise PermanentPublicError('网页客户端 公网入口返回了非本项目页面，请检查地址配置')
        async with session.get(controller+'/rooms/'+'0'*32) as response:
            if response.status in (400,401,403,405):raise PermanentPublicError(f'控制端公网入口拒绝请求：HTTP {response.status}')
            if response.status!=404:raise StartupError(f'控制端公网入口尚未就绪：HTTP {response.status}')
        async with session.ws_connect(battle):pass

def wait_public(controller,battle,web,check_alive,timeout=180,interval=2):
    from aiohttp import ClientError,ClientConnectorCertificateError,ClientSSLError,InvalidURL,WSServerHandshakeError
    deadline=time.monotonic()+timeout
    for label,operation in [('DNS 解析',resolve_public),('公网入口',check_public)]:
        print(f'等待{label}就绪（总时限 {timeout:g} 秒）…',flush=True)
        last=None
        mark("public.check_begin",stage=label)
        while True:
            check_alive()
            remaining=deadline-time.monotonic()
            if remaining<=0:raise StartupError(f'{label}等待超时：{last or "未完成"}')
            try:
                asyncio.run(asyncio.wait_for(operation(controller,battle,web),timeout=min(12,remaining)))
                mark("public.check_ready",stage=label)
                print(f'{label}已就绪。',flush=True);break
            except (ClientConnectorCertificateError,ClientSSLError,InvalidURL) as error:raise PermanentPublicError(f'{label}证书或地址错误：{error}') from error
            except WSServerHandshakeError as error:
                if error.status in (400,401,403,405):raise PermanentPublicError(f'战斗公网入口拒绝连接：HTTP {error.status}') from error
                last=error
            except PermanentPublicError:raise
            except (OSError,asyncio.TimeoutError,StartupError,ClientError) as error:last=error
            remaining=deadline-time.monotonic()
            if remaining<=0:raise StartupError(f'{label}等待超时：{last or "未完成"}')
            time.sleep(min(interval,remaining))

def main():
    global SIMPLE, STAGE, DETAIL
    p=argparse.ArgumentParser(description='依次建立三个 Cloudflare Quick Tunnel 并启动联合服务；不安装 cloudflared。')
    p.add_argument('--data-dir',default=str(Path.home()/'.common-ground'),help='联合数据目录（默认 ~/.common-ground；可指定独立测试目录）');p.add_argument('--cloudflared',help='cloudflared 可执行文件路径；默认从 PATH 查找')
    for option,default in [('server-port',9601),('server-gateway-port',9602),('controller-port',9604),('controller-gateway-port',9605),('web-port',9606),('management-gateway-port',9603)]:p.add_argument('--'+option,type=int,default=None,help=f'仅初始化时指定；默认 {default}')
    p.add_argument('--tunnel-timeout',type=float,default=45,help='每次隧道建立超时秒数（默认 45）')
    p.add_argument('--public-timeout',type=float,default=180,help='DNS 与三个公网入口的总等待秒数（默认 180）')
    p.add_argument('--simple',action='store_true',help='使用简易授权管理界面')
    args=p.parse_args();SIMPLE=args.simple;STAGE='环境或依赖错误';brief('正在启动游戏……');root=Path(args.data_dir).expanduser().absolute();executable=shutil.which(args.cloudflared or 'cloudflared')
    if not executable or not os.path.isfile(executable) or not os.access(executable,os.X_OK):raise StartupError('找不到可执行的 cloudflared；请自行安装或使用 --cloudflared 指定路径')
    STAGE='配置错误'
    if not 1<=args.tunnel_timeout<=300:raise StartupError('隧道超时必须在 1–300 秒之间')
    if not 1<=args.public_timeout<=300:raise StartupError('公网检查超时必须在 1–300 秒之间')
    if any(value is not None and not 1<=value<=65535 for value in (args.server_port,args.server_gateway_port,args.controller_port,args.controller_gateway_port,args.web_port,args.management_gateway_port)):raise StartupError('端口必须在 1–65535 之间')
    mark("public.begin")
    info=json.loads(cli('inspect',root))
    mark("public.inspected")
    if info['running']:raise StartupError('联合服务正在运行；不会停止或修改该服务')
    setup_args=[]
    for key in ('server_port','server_gateway_port','controller_port','controller_gateway_port','web_port','management_gateway_port'):
        value=getattr(args,key)
        if value is not None:setup_args+=['--'+key.replace('_','-'),str(value)]
    if info['initialized']:
        for key,arg in [('controller_gateway','controller_gateway_port'),('battle_gateway','server_gateway_port'),('web','web_port'),('server','server_port'),('controller','controller_port'),('management_gateway','management_gateway_port')]:
            value=getattr(args,arg)
            if value is not None and value!=info['ports'][key]:raise StartupError('指定端口与已有配置不一致；不会更改现有端口')
        ports=info['ports']
    else:ports={'controller_gateway':args.controller_gateway_port or 9605,'battle_gateway':args.server_gateway_port or 9602,'web':args.web_port or 9606}
    exposed=[ports[k] for k in ('controller_gateway','battle_gateway','web')]
    if len(set(exposed))!=3 or any(not 1<=x<=65535 for x in exposed):raise StartupError('公网入口端口无效或重复')
    if any(not available(x) for x in exposed):raise StartupError('一个或多个入口端口已被占用；不会停止已有进程')
    logdir=Path(tempfile.mkdtemp(prefix='cg-public-'));os.chmod(logdir,0o700)
    if SIMPLE:DETAIL=(logdir/'simple-start.log').open('a',encoding='utf8',buffering=1)
    print(f'隧道详细日志目录：{logdir}',flush=True)
    tunnels=[];process=None;gate_write=None
    try:
        STAGE='网络连接错误';brief('正在建立公网连接……')
        for name,key in [('Controller','controller_gateway'),('Battle','battle_gateway'),('Web','web')]:
            tunnel=Tunnel(executable,name,ports[key],logdir,args.tunnel_timeout);tunnels.append(tunnel);print(f'正在创建 {name.replace("Controller", "控制端").replace("Battle", "战斗").replace("Web", "网页客户端")} 隧道…',flush=True);tunnel.start();print(f'{name.replace("Controller", "控制端").replace("Battle", "战斗").replace("Web", "网页客户端")} 隧道已创建并完成连接注册。',flush=True)
        mark("public.tunnels_ready")
        controller=tunnels[0].url;battle='wss://'+urlsplit(tunnels[1].url).netloc+'/battle';web=tunnels[2].url
        STAGE='配置错误'
        if info['initialized']:print(cli('configure',root,'--controller-url',controller,'--battle-url',battle,'--web-url',web),end='',flush=True)
        else:print(cli('setup',root,*setup_args,'--controller-url',controller,'--battle-url',battle,'--web-url',web),end='',flush=True)
        print(f'控制端网关 ({ports["controller_gateway"]})：{controller}\n战斗网关 ({ports["battle_gateway"]})：{battle}\n网页客户端 ({ports["web"]})：{web}',flush=True)
        mark("public.configured")
        STAGE='本地服务启动错误'
        gate_read,gate_write=os.pipe()
        try:process=spawn_with_gate([*cg_command(),'start','--data-dir',str(root),*(['--simple'] if args.simple else [])],gate_read,cwd=ROOT,env=os.environ,stderr=DETAIL if SIMPLE else None)
        finally:os.close(gate_read)
        deadline=time.monotonic()+90
        while time.monotonic()<deadline:
            if process.poll() is not None:raise StartupError(f'联合服务启动失败（退出码 {process.returncode}）')
            if any(t.process.poll() is not None for t in tunnels):raise StartupError('隧道在启动期间退出')
            result=subprocess.run([*cg_command(),'status','--data-dir',str(root)],cwd=ROOT,capture_output=True,text=True)
            if result.returncode==0:
                status=json.loads(result.stdout)
                components=status.get('components')
                if status.get('supervisor')=='running' and isinstance(components,dict) and components and all(components.values()):break
            time.sleep(.2)
        else:raise StartupError('等待本地服务就绪超时')
        mark("public.local_ready")
        if status['public_urls']!={'controller':controller,'battle':battle,'web':web}:raise StartupError('实际生效地址与隧道地址不一致')
        print('本地服务已就绪；隧道已注册，但公网 DNS 与入口仍需检查。',flush=True)
        def check_alive():
            if process.poll() is not None:raise PermanentPublicError('联合服务在公网检查期间退出')
            if any(t.process.poll() is not None for t in tunnels):raise PermanentPublicError('隧道在公网检查期间退出')
        STAGE='网络连接错误'
        wait_public(controller,battle,web,check_alive,args.public_timeout)
        STAGE='本地服务运行错误'
        mark("public.ready")
        os.write(gate_write,b'1');os.close(gate_write);gate_write=None
        print('三个公网入口均已实际连通；联合管理界面可继续使用。',flush=True)
        while process.poll() is None:
            for tunnel in tunnels:
                if tunnel.process.poll() is not None and not tunnel.disconnected:
                    tunnel.disconnected=True;print(f'\n{display_label(tunnel.name)} 隧道已退出，不会自动更换公网地址。',flush=True)
            time.sleep(.3)
        if process.returncode:raise StartupError(f'联合服务退出，状态 {process.returncode}')
    finally:
        for tunnel in tunnels:tunnel.stopped.set()
        if process and process.poll() is None:terminate(process,20)
        if gate_write is not None:os.close(gate_write)
        for tunnel in reversed(tunnels):tunnel.close()

def entry():
    previous=signal.getsignal(signal.SIGTERM)
    def interrupted(_signum,_frame):raise KeyboardInterrupt
    signal.signal(signal.SIGTERM,interrupted)
    try:
        try:main()
        except KeyboardInterrupt:
            if SIMPLE:brief('\n服务已结束。')
            else:print('\n已取消并清理本次启动的进程。',file=sys.stderr)
            return 130
        except (StartupError,OSError,ValueError,KeyError,json.JSONDecodeError) as error:
            print(f'公网启动失败：{error}',file=sys.stderr)
            if SIMPLE:brief(f'操作失败：{STAGE}。\n如需进一步排查，请使用 ./cg 或 ./cg-public。')
            return 1
    finally:
        signal.signal(signal.SIGTERM,previous)
        if DETAIL is not None:DETAIL.close()
    return 0
if __name__=='__main__':sys.exit(entry())
