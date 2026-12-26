"""Local joint supervisor. Domain supervisors and authorization stores remain separate."""
import argparse, asyncio, collections, errno, fcntl, ipaddress, json, os, queue, re, select, signal, socket, stat, subprocess, sys, tempfile, threading, time
from pathlib import Path
from startup_timing import mark
from urllib.parse import urlsplit
ROOT=Path(__file__).resolve().parent.parent

from domain_display import display_label, aligned

CONSOLE_HELP = """管理命令
  申请审批
    pending-list          查看待审批申请
    request-history       查看申请历史
    approve ID            批准指定申请
    reject ID             拒绝指定申请
  授权码
    code-create 秒数 备注  创建一次性授权码
    code-list             查看授权码
    code-cancel ID        取消指定授权码
  已有授权
    auth-list             查看已有授权
    revoke ID             撤销指定授权
  其他
    logs                  查看详细日志（需以 CG_VERBOSE=1 启动）
    help                  查看完整命令
    Ctrl+C                停止本次服务"""

def public_url(value, battle=False):
    try:
        u=urlsplit(value);port=u.port
    except ValueError:raise ValueError('公网地址或端口无效')
    schemes=('ws','wss') if battle else ('http','https')
    path=('/battle',) if battle else ('','/')
    if u.scheme not in schemes or not u.hostname or u.username or u.password or u.path not in path or u.query or u.fragment or port==0 or any(c.isspace() for c in value):
        raise ValueError('战斗 地址必须是无凭据的 ws(s)://主机/battle；控制端地址必须是不含路径的 http(s)://主机' if battle else '控制端地址必须是不含凭据和路径的 http(s)://主机')
    return value.rstrip('/') if not battle else value

def inspect_deployment(root):
    if not root.exists():return {'initialized':False,'running':False}
    if root.is_dir() and not any(root.iterdir()):return {'initialized':False,'running':False}
    if not (root/'joint.json').is_file():raise ValueError('数据目录存在但缺少联合配置，不会覆盖')
    try:
        running=json.loads(request(root,'status')).get('supervisor')!='stopped'
    except ValueError:
        if not verified_stopped(root,OSError(errno.ENOENT,'inspect')):raise ValueError('无法确认联合服务是否停止')
        running=False
    joint=json.loads((root/'joint.json').read_text());server=json.loads((root/'server/start.json').read_text());controller=json.loads((root/'controller/start.json').read_text())
    battle=joint.get('battle_url')
    if battle is None:battle=json.loads((root/'controller/controller.json').read_text())['servers'][server['server_id']]['battle_url']
    return {'initialized':True,'running':running,'ports':{'server':server['server_port'],'controller':controller['controller_port'],'management_gateway':server.get('management_gateway_port',server['gateway_port']+2),'controller_gateway':controller['gateway_port'],'battle_gateway':server['gateway_port'],'web':joint['web_port']},'public_urls':{'controller':joint.get('controller_url'),'battle':battle,'web':joint.get('web_url')}}

def update_deployment(root,controller_url,battle_url,web_url=None):
    if not controller_url or not battle_url:raise ValueError('请同时提供 --controller-url 和 --battle-url，确保地址成对更新')
    controller_url=public_url(controller_url);battle_url=public_url(battle_url,True)
    if web_url:web_url=public_url(web_url)
    if (urlsplit(controller_url).scheme=='https' or (web_url and urlsplit(web_url).scheme=='https')) and urlsplit(battle_url).scheme!='wss':raise ValueError('HTTPS 部署必须使用 wss:// 战斗 地址')
    if web_url and urlsplit(web_url).scheme=='https' and urlsplit(controller_url).scheme!='https':raise ValueError('HTTPS 网页客户端 必须使用 HTTPS 控制端地址')
    joint_path=root/'joint.json'
    if not joint_path.is_file():raise ValueError('尚未完成联合初始化，请先执行 setup')
    joint=json.loads(joint_path.read_text());server=json.loads((root/'server/start.json').read_text());control=json.loads((root/'controller/controller.json').read_text())
    if not isinstance(joint,dict) or server['server_id'] not in control['servers']:raise ValueError('联合配置与本地 服务器 身份不一致')
    locks=[]
    try:
        # Hold all existing domain locks throughout the single atomic configuration replacement.
        for path in (root/'joint.sock.lock',Path(str(control['controller_state_file'])+'.lock'),Path(str(server['ledger'])+'.lock')):
            fd=os.open(path,os.O_RDWR|os.O_CREAT|getattr(os,'O_NOFOLLOW',0),0o600);locks.append(fd)
            info=os.fstat(fd)
            if not stat.S_ISREG(info.st_mode) or info.st_uid!=os.geteuid() or info.st_mode&0o077:raise ValueError('服务锁不可信，未更改配置')
            try:fcntl.flock(fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
            except OSError:raise ValueError('联合服务或独立服务仍在运行，请先自行停止后更新')
        if (root/'joint.sock').exists():
            info=os.lstat(root/'joint.sock')
            if not stat.S_ISSOCK(info.st_mode) or info.st_uid!=os.geteuid():raise ValueError('联合管理端点不可信，未更改配置')
            probe=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);probe.settimeout(1)
            try:result=probe.connect_ex(str(root/'joint.sock'))
            finally:probe.close()
            if result!=errno.ECONNREFUSED:raise ValueError('联合管理端点状态不明，未更改配置')
        old=joint.get('battle_url',control['servers'][server['server_id']]['battle_url'])
        joint.update(controller_url=controller_url,battle_url=battle_url,web_url=web_url)
        fd,tmp=tempfile.mkstemp(prefix='.joint-',dir=root)
        try:
            os.fchmod(fd,0o600)
            with os.fdopen(fd,'w') as f:json.dump(joint,f,ensure_ascii=False,indent=2);f.flush();os.fsync(f.fileno())
            os.replace(tmp,joint_path)
            dfd=os.open(root,os.O_RDONLY)
            try:os.fsync(dfd)
            finally:os.close(dfd)
        finally:
            if os.path.exists(tmp):os.unlink(tmp)
        print('公网地址已原子更新；服务身份、密钥及授权账本保持不变。')
        if old!=battle_url:print('战斗 地址已变化：旧授权包绑定旧地址，需在新入口重新申请授权；旧授权不会自动撤销。')
    finally:
        for fd in reversed(locks):os.close(fd)

def root_path(value):return Path(value or (Path.home()/'.common-ground')).expanduser().absolute()
def call(*args):return subprocess.run([str(ROOT/args[0]),*map(str,args[1:])],cwd=ROOT,check=True)
def setup(root,args):
    if args.battle_url:args.battle_url=public_url(args.battle_url,True)
    if args.web_url:args.web_url=public_url(args.web_url)
    if args.web_url and urlsplit(args.web_url).scheme=='https' and (not args.controller_url or urlsplit(args.controller_url).scheme!='https'):raise ValueError('HTTPS 网页客户端 必须使用 HTTPS 控制端地址')
    if args.battle_url and (args.controller_url and urlsplit(args.controller_url).scheme=='https' or args.web_url and urlsplit(args.web_url).scheme=='https') and urlsplit(args.battle_url).scheme!='wss':raise ValueError('HTTPS 部署必须使用 wss:// 战斗 地址')
    if args.controller_url:args.controller_url=public_url(args.controller_url)
    if (root/'server').exists() or (root/'controller').exists():
        if args.controller_url or args.battle_url or args.web_url:raise ValueError('已有数据目录未更改；请使用 configure --controller-url ... --battle-url ... 更新公网地址')
        if all((root/p).is_file() for p in ('joint.json','server/start.json','controller/start.json')):
            try:
                joint=json.loads((root/'joint.json').read_text())
                server=json.loads((root/'server/start.json').read_text())
                controller=json.loads((root/'controller/start.json').read_text())
                if not isinstance(joint,dict) or type(joint.get('web_port')) is not int or not 1<=joint['web_port']<=65535 or not isinstance(server,dict) or not isinstance(controller,dict):raise ValueError('invalid configuration')
            except (OSError,ValueError,TypeError):raise ValueError('现有联合配置无效，不会覆盖；请检查或运行 ./cg dev-reset 查看受控重建范围')
            for option,actual in [('server-port',server.get('server_port')),('server-gateway-port',server.get('gateway_port')),('controller-port',controller.get('controller_port')),('controller-gateway-port',controller.get('gateway_port')),('web-port',joint.get('web_port')),('management-gateway-port',server.get('management_gateway_port',server.get('gateway_port',9004)+2)),('web-host',joint.get('web_host','127.0.0.1')),('server-gateway-host',server.get('gateway_host','127.0.0.1')),('controller-gateway-host',controller.get('gateway_host','127.0.0.1'))]:
                if any(arg=='--'+option or arg.startswith('--'+option+'=') for arg in sys.argv[1:]) and getattr(args,option.replace('-','_'))!=actual:raise ValueError(f'已有配置的 --{option} 不同；不会静默忽略或覆盖')
            print('已存在联合配置，保留原有数据；可直接运行 ./cg start。',flush=True);return
        raise ValueError('检测到旧版或不完整配置，不会覆盖。请先运行 ./cg dev-reset 查看范围并确认隔离，再运行 ./cg setup；也可保留现有目录并使用 --data-dir 指定新目录')
    def loopback(value):
        if not value or value.lower()=='localhost':return True
        try:return ipaddress.ip_address(value).is_loopback
        except ValueError:return False
    public_controller=urlsplit(args.controller_url).hostname if args.controller_url else None
    if not args.battle_url and any(not loopback(host) for host in (args.web_host,args.server_gateway_host,args.controller_gateway_host,public_controller)):
        raise ValueError('对外配置必须明确指定客户端可达的 --battle-url；不会自动公布 localhost')
    management_port=args.management_gateway_port if args.management_gateway_port is not None else args.server_gateway_port+1
    ports=[args.server_port,args.server_gateway_port,args.controller_port,args.controller_gateway_port,args.web_port,management_port]
    if any(not 1<=port<=65535 for port in ports) or len(set(ports))!=len(ports):raise ValueError('服务端口无效或重复；请调整端口及 --management-gateway-port')
    management_host='127.0.0.1' # same-machine Controller uses the dedicated local listener
    os.environ['CG_SETUP_PREPARED']='1'
    call('cg-server','setup','--data-dir',root/'server','--yes','--server-port',args.server_port,'--gateway-port',args.server_gateway_port,'--gateway-host',args.server_gateway_host or '127.0.0.1','--management-gateway-port',management_port,'--battle-url',args.battle_url or f'ws://localhost:{args.server_gateway_port}/battle','--management-url',f'ws://{management_host}:{management_port}/management')
    call('cg-controller','setup','--data-dir',root/'controller','--server-link',root/'server/controller-link.private.json','--yes','--controller-port',args.controller_port,'--gateway-port',args.controller_gateway_port,'--gateway-host',args.controller_gateway_host or '127.0.0.1')
    fd=os.open(root/'joint.json',os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
    with os.fdopen(fd,'w') as f:json.dump({'web_port':args.web_port,'web_host':args.web_host or '127.0.0.1','controller_url':args.controller_url or f'http://127.0.0.1:{args.controller_gateway_port}','battle_url':args.battle_url or f'ws://localhost:{args.server_gateway_port}/battle','web_url':args.web_url or f'http://localhost:{args.web_port}'},f)
    print('同机设置完成；开发 网页客户端 资源请先执行 npm --prefix client run build。',flush=True)

async def probe_server_gateways(public_host, public_port, management_port, secret):
    """Probe the isolated routes independently, including authenticated management."""
    from aiohttp import ClientSession,ClientTimeout
    result={'server':False,'server_gateway':False,'server_management_gateway':False}
    try:
        if not secret:raise ValueError('management credentials unavailable')
        async with ClientSession(timeout=ClientTimeout(total=2)) as session:
            async with session.ws_connect(f"ws://127.0.0.1:{management_port}/management",headers={'Authorization':'Bearer '+secret}) as ws:
                await ws.send_json({'type':'server_info'});answer=await ws.receive_json()
                if answer.get('type')=='server_info':result['server']=result['server_management_gateway']=True
    except Exception:pass
    try:
        async with ClientSession(timeout=ClientTimeout(total=2)) as session:
            async with session.ws_connect(f"ws://{public_host}:{public_port}/battle"):
                result['server_gateway']=True
    except Exception:pass
    return result

def run(root,args):
    from versioning import require_builds
    mark("joint.begin")
    require_builds('server','controller','web')
    mark("joint.build_verified")
    server=root/'server';controller=root/'controller';sockpath=root/'joint.sock'
    if not (server/'start.json').is_file() or not (controller/'start.json').is_file():raise ValueError('尚未完成同机设置，请运行 ./cg setup')
    if not (ROOT/'client/dist/index.html').is_file():raise ValueError('网页客户端 构建不存在，请先运行 npm --prefix client run build')
    if not (root/'joint.json').is_file():raise ValueError('发现旧版配置但缺少联合配置。请运行 ./cg dev-reset 查看并确认隔离，再运行 ./cg setup；现有数据不会自动删除')
    joint=json.loads((root/'joint.json').read_text());web_port=joint['web_port'];web_host=args.web_host or joint.get('web_host','127.0.0.1')
    controller_url=args.controller_url or joint.get('controller_url')
    server_start=json.loads((server/'start.json').read_text());s_host=args.server_gateway_host or server_start.get('gateway_host','127.0.0.1');management_port=args.management_gateway_port or server_start.get('management_gateway_port',server_start['gateway_port']+2)
    c_host=args.controller_gateway_host or json.loads((controller/'start.json').read_text()).get('gateway_host','127.0.0.1')
    battle_url=joint.get('battle_url') or json.loads((controller/'controller.json').read_text())['servers'][server_start['server_id']]['battle_url']
    public_url(battle_url,True)
    if controller_url:public_url(controller_url)
    def probe_host(host):return '127.0.0.1' if host=='0.0.0.0' else ('[::1]' if host=='::' else ('['+host+']' if ':' in host and not host.startswith('[') else host))
    lockpath=root/'joint.sock.lock'
    if sockpath.exists() and not lockpath.exists():raise ValueError('联合套接字缺少可验证的锁；请检查所属进程和路径，不会自动删除')
    lockfd=os.open(lockpath,os.O_RDWR|os.O_CREAT|getattr(os,'O_NOFOLLOW',0),0o600)
    try:fcntl.flock(lockfd,fcntl.LOCK_EX|fcntl.LOCK_NB)
    except OSError:os.close(lockfd);raise ValueError('联合服务正在运行或管理锁被占用')
    try:
        info=os.lstat(lockpath)
        if not stat.S_ISREG(info.st_mode) or info.st_uid!=os.geteuid() or info.st_mode&0o077:raise ValueError('联合管理锁不可信')
        # configure holds the same lock; load the effective pair only after acquiring it.
        joint=json.loads((root/'joint.json').read_text());web_port=joint['web_port'];web_host=args.web_host or joint.get('web_host','127.0.0.1')
        controller_url=args.controller_url or joint.get('controller_url')
        battle_url=joint.get('battle_url') or json.loads((controller/'controller.json').read_text())['servers'][server_start['server_id']]['battle_url']
        public_url(battle_url,True)
        if controller_url:public_url(controller_url)
        try:info=os.lstat(sockpath)
        except FileNotFoundError:info=None
        if info:
            if not stat.S_ISSOCK(info.st_mode) or info.st_uid!=os.geteuid():raise ValueError('联合管理端点不是当前用户的套接字')
            probe=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);probe.settimeout(1)
            try:result=probe.connect_ex(str(sockpath))
            finally:probe.close()
            if result!=errno.ECONNREFUSED:raise ValueError('联合管理端点仍在使用或状态未知')
            sockpath.unlink()
    except BaseException:os.close(lockfd);raise
    listener=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM)
    try:listener.bind(str(sockpath))
    except OSError as error:listener.close();os.close(lockfd);raise ValueError('联合管理端点已存在；请先检查 ./cg status，不会自动删除已有文件') from error
    os.chmod(sockpath,0o600);socket_identity=(os.lstat(sockpath).st_dev,os.lstat(sockpath).st_ino);listener.listen(4);listener.settimeout(.5)
    children=[];stopping=threading.Event();output=queue.Queue(maxsize=1000);recent=collections.deque(maxlen=100);recent_lock=threading.Lock()
    def drain(name,stream):
        for line in iter(stream.readline,''):
            if name!='server' or line.startswith('[Server]'):
                with recent_lock:recent.append((name,line))
            if name=='server' and not line.startswith('['):
                try:output.put_nowait(line)
                except queue.Full:
                    if line.strip()=='__CG_COMMAND_DONE__':
                        try:output.get_nowait();output.put_nowait(line)
                        except (queue.Empty,queue.Full):pass
    def stop(*_):stopping.set()
    signal.signal(signal.SIGINT,stop);signal.signal(signal.SIGTERM,stop)
    def status(timing=False):
        from aiohttp import ClientSession,ClientTimeout
        c=json.loads((controller/'controller.json').read_text());s=json.loads((server/'start.json').read_text());cstart=json.loads((controller/'start.json').read_text())
        async def health():
            result={'server':False,'server_gateway':False,'server_management_gateway':False,'controller':False,'controller_gateway':False,'web':False}
            try:
                target=c['servers'][s['server_id']];secret=Path(target['management_access_file']).read_text().strip()
            except (KeyError,OSError,TypeError):secret=None
            started=time.monotonic()
            result.update(await probe_server_gateways(probe_host(s_host),s['gateway_port'],management_port,secret))
            if timing:mark('health.server_group', seconds=round(time.monotonic()-started,3), result=dict(result))
            started=time.monotonic()
            try:
                async with ClientSession(timeout=ClientTimeout(total=2)) as session:
                    async with session.get(f"http://{probe_host(c_host)}:{cstart['gateway_port']}/rooms/"+'0'*32) as response:
                        if response.status==404:result['controller']=result['controller_gateway']=True
            except Exception:pass
            if timing:mark("health.controller_group",seconds=round(time.monotonic()-started,3),ok=result["controller"])
            started=time.monotonic()
            try:
                async with ClientSession(timeout=ClientTimeout(total=2)) as session:
                    async with session.get(f'http://{probe_host(web_host)}:{web_port}/') as response:
                        body=await response.text()
                        result['web']=response.status==200 and 'id="app"' in body
                        if not result['web'] and os.environ.get('CG_HEALTH_DIAGNOSTICS')=='1':
                            print(f'[Web health] HTTP={response.status}; body_length={len(body)}; app_marker={"id="+chr(34)+"app"+chr(34) in body}',file=sys.stderr,flush=True)
            except Exception as exc:
                if os.environ.get('CG_HEALTH_DIAGNOSTICS')=='1':
                    print(f'[Web health] {type(exc).__name__}: {exc}',file=sys.stderr,flush=True)
            if timing:mark("health.web",seconds=round(time.monotonic()-started,3),ok=result["web"])
            return result
        return {'supervisor':'running','components':asyncio.run(health()),'ports':{'server':s['server_port'],'server_gateway':s['gateway_port'],'server_management_gateway':management_port,'controller':cstart['controller_port'],'controller_gateway':cstart['gateway_port'],'web':web_port},'public_urls':{'controller':controller_url,'battle':battle_url,'web':joint.get('web_url')},'bind_hosts':{'server_gateway':s_host,'controller_gateway':c_host,'web':web_host},'domains':{name:child.poll() is None for name,child in children}}
    def serve():
        while not stopping.is_set():
            try:conn,_=listener.accept()
            except socket.timeout:continue
            except OSError:break
            with conn:
                conn.settimeout(8)
                try:
                    command=conn.recv(32).decode('ascii').strip()
                    if command=='status':conn.sendall(json.dumps(status()).encode())
                    elif command=='stop':conn.sendall(b'OK');stopping.set()
                except (OSError,UnicodeError):pass
    threading.Thread(target=serve,daemon=True).start()
    try:
        for name,cmd in [('server',[str(ROOT/'cg-server'),'start','--data-dir',str(server)]),('controller',[str(ROOT/'cg-controller'),'start','--data-dir',str(controller)]),('web',[str(ROOT/'cg-web'),'start','--port',str(web_port),'--host',web_host,*(['--controller-url',controller_url] if controller_url else [])])]:
            mark("joint.spawn",component=name)
            child=subprocess.Popen(cmd,cwd=ROOT,stdin=subprocess.PIPE if name=='server' else subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,bufsize=1,env={**os.environ,'CG_JOINT_CONSOLE':'1','CG_SERVER_GATEWAY_HOST':s_host,'CG_CONTROLLER_GATEWAY_HOST':c_host,'CG_GATEWAY_MANAGEMENT_PORT':str(management_port),'CG_LOCAL_SERVER_ID':server_start['server_id'],'CG_LOCAL_BATTLE_URL':battle_url,'CG_LOCAL_BATTLE_GATEWAY_PORT':str(server_start['gateway_port']),'CG_LOCAL_PREVIOUS_MANAGEMENT_PORT':str(server_start.get('management_gateway_port',server_start['gateway_port']+2)),'CG_LOCAL_MANAGEMENT_PORT':str(management_port)});children.append((name,child));threading.Thread(target=drain,args=(name,child.stdout),daemon=True).start();time.sleep(.5)
            if child.poll() is not None:raise RuntimeError(f'{display_label(name)} 启动失败；已停止本次启动的服务')
        deadline=time.monotonic()+60
        seen=set()
        while True:
            report=status(timing=True)
            for component,ok in report["components"].items():
                if ok and component not in seen:
                    seen.add(component);mark("joint.first_healthy",component=component)
            if all(report['components'].values()):break
            for name,child in children:
                if child.poll() is not None:raise RuntimeError(f'{display_label(name)} 启动失败；请检查配置和端口')
            if time.monotonic()>=deadline:
                if os.environ.get('CG_HEALTH_DIAGNOSTICS')=='1':
                    with recent_lock:
                        for name,line in recent:
                            if name=='web':
                                print('[Web process] '+line.rstrip(),file=sys.stderr,flush=True)
                raise RuntimeError('组件健康检查失败：'+', '.join(k for k,v in report['components'].items() if not v))
            time.sleep(.2)
        mark("joint.ready")
        gate=os.environ.get('CG_PUBLIC_READY_FD')
        if gate is not None:
            try:
                fd=int(gate)
                while not stopping.is_set():
                    if any(child.poll() is not None for _,child in children):raise RuntimeError('组件在等待公网检查时退出')
                    if select.select([fd],[],[],.25)[0]:
                        if os.read(fd,1)!=b'1':raise RuntimeError('公网检查未通过，取消开放管理界面')
                        break
                if stopping.is_set():return
            finally:os.close(fd)
        mark("joint.console_ready")
        if args.simple:
            from simple_console import run_simple
            run_simple(Path(server_start['admin_socket']),joint.get('web_url'),stopping,children)
            return
        print('Common Ground · 联合服务\n\n服务状态',flush=True)
        for name,label in [('server','服务器'),('server_gateway','战斗网关'),('server_management_gateway','管理网关'),('controller','控制端'),('controller_gateway','控制端网关'),('web','网页客户端')]:
            print(f"  {aligned(label)} {report['ports'][name]}  已就绪",flush=True)
        print('\n公网地址',flush=True)
        for label,url in [('控制端',controller_url),('战斗',battle_url),('网页客户端',joint.get('web_url'))]:
            print(f'  {aligned(label)} {url or "未配置"}',flush=True)
        print(f'\n本地访问\n  网页客户端监听：{web_host}:{web_port}\n  本机访问地址： http://{probe_host(web_host)}:{web_port}/',flush=True)
        print('\n常用命令\n  pending-list  查看待审批申请\n  approve ID    批准指定申请\n  code-list     查看授权码\n  help          查看完整命令\n\n详细日志：CG_VERBOSE=1 启动后输入 logs',flush=True)
        while not output.empty():output.get_nowait()
        if sys.stdin.isatty():print('cg> ',end='',flush=True)
        while not stopping.wait(.25):
            for name,child in children:
                if child.poll() is not None:raise RuntimeError(f'{display_label(name)} 已退出；停止本次联合服务')
            if sys.stdin.isatty() and select.select([sys.stdin],[],[],0)[0]:
                line=sys.stdin.readline()
                if not line:continue
                if not line.strip():pass
                elif line.strip()=='help':print(CONSOLE_HELP,flush=True)
                elif line.strip()=='logs':
                    if os.environ.get('CG_VERBOSE')!='1':print('请以 CG_VERBOSE=1 启动后查看详细日志。',flush=True)
                    else:
                        with recent_lock:lines=list(recent)
                        for name,entry in lines:
                            if name!='server' or entry.startswith('[Server]'):print(f'[{name}] {entry}',end='',flush=True)
                else:
                    children[0][1].stdin.write(line);children[0][1].stdin.flush()
                    deadline=time.monotonic()+8
                    while time.monotonic()<deadline:
                        try:reply=output.get(timeout=.2)
                        except queue.Empty:continue
                        if reply.strip()=='__CG_COMMAND_DONE__':break
                        if not reply.startswith(('[Server] Snapshot ','[Server] Queue ')):print(reply,end='',flush=True)
                    else:print('管理命令超时，请检查 服务器。',flush=True)
                print('cg> ',end='',flush=True)
    finally:
        stopping.set();listener.close()
        for _,child in reversed(children):
            if child.poll() is None:child.terminate()
        for _,child in reversed(children):
            try:child.wait(timeout=5)
            except subprocess.TimeoutExpired:child.kill();child.wait()
        try:
            info=os.lstat(sockpath)
            if sockpath.is_socket() and (info.st_dev,info.st_ino)==socket_identity:sockpath.unlink()
        except OSError:pass
        os.close(lockfd)
        print('联合服务已停止。',flush=True)

def verified_stopped(root, error):
    """Prove absence using the supervisor lock; never remove an uncertain endpoint."""
    if error.errno not in (errno.ENOENT, errno.ECONNREFUSED):return False
    sockpath=root/'joint.sock';lockpath=root/'joint.sock.lock'
    try:
        fd=os.open(lockpath,os.O_RDONLY|getattr(os,'O_NOFOLLOW',0))
    except FileNotFoundError:
        try:os.lstat(sockpath)
        except FileNotFoundError:return True
        return False
    try:
        info=os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_uid!=os.geteuid() or info.st_mode&0o077:return False
        try:fcntl.flock(fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
        except OSError:return False
        try:info=os.lstat(sockpath)
        except FileNotFoundError:return True
        if not stat.S_ISSOCK(info.st_mode) or info.st_uid!=os.geteuid():return False
        probe=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);probe.settimeout(1)
        try:return probe.connect_ex(str(sockpath))==errno.ECONNREFUSED
        finally:probe.close()
    finally:os.close(fd)

def request(root,command):
    client=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);client.settimeout(8)
    try:
        client.connect(str(root/'joint.sock'));client.sendall((command+'\n').encode());response=client.recv(65536).decode()
        if command=='stop':
            if response!='OK':raise ValueError('联合管理进程未确认停止请求')
            deadline=time.monotonic()+20
            while not verified_stopped(root,OSError(errno.ECONNREFUSED,'stop')):
                if time.monotonic()>=deadline:raise ValueError('联合停止已请求，但尚未确认管理锁释放')
                time.sleep(.1)
        return response
    except OSError as error:
        if verified_stopped(root,error):
            if command=='stop':return '联合服务未运行，无需停止'
            if command=='status':return json.dumps({'supervisor':'stopped','running':False},ensure_ascii=False)
        raise ValueError(f'无法连接联合管理进程：{error}') from error
    finally:client.close()

def dev_reset(root,include_legacy,confirmation):
    """Quarantine identified development state only; never delete unknown content."""
    candidates=[root]
    if include_legacy:candidates.append(Path.home()/'.common-ground-dev')
    if root==ROOT or ROOT.is_relative_to(root):raise ValueError('禁止将源码目录或其父目录作为重置目标')
    names={'joint.json','joint.sock.lock','start.json','ledger.json','ledger.json.lock','admin.sock.lock','management.secret','battle.secret','gateway-access.secret','server-info.json','controller-link.private.json','controller.json','state.json','state.json.lock','gateway.secret','admin.secret','server-access.secret','server-start.json','controller-start.json','server-ledger.json','server-ledger.json.lock','controller-state.json','controller-state.json.lock','controller-gateway.secret','controller-admin.secret','registration.json','a.pk8','b.key'}
    dirs={'server','controller','launcher','packages','server-packages','b-packages','online-pending','online-received'}
    stale_admin_sockets=[]
    def inspect(path,depth=0):
        if path.is_symlink() or not path.is_dir():raise ValueError('目标不是可信目录，拒绝处理：'+str(path))
        if path.stat().st_uid!=os.geteuid():raise ValueError('目录不属于当前用户，拒绝处理')
        for entry in path.iterdir():
            if entry.is_symlink():raise ValueError('发现符号链接，拒绝自动处理：'+str(entry))
            if entry.is_dir():
                if entry.name not in dirs:raise ValueError('发现未识别目录，未处理：'+str(entry))
                inspect(entry,depth+1)
            elif entry.is_file():
                if entry.name not in names and not (entry.suffix=='.json' and path.name in ('packages','server-packages','b-packages')) and not (path.name in ('online-pending','online-received') and re.fullmatch(r'[0-9a-f]{32}\.json',entry.name)) and not (path.name=='launcher' and (entry.name.startswith('draft-') or entry.name.startswith('authorization-')) and entry.suffix=='.json'):
                    raise ValueError('发现未识别文件，未处理：'+str(entry))
            elif entry.name=='admin.sock' and path.name=='server' and stat.S_ISSOCK(entry.lstat().st_mode) and entry.lstat().st_uid==os.geteuid():
                lock=path/'admin.sock.lock'
                if lock.is_symlink() or not lock.is_file() or lock.stat().st_uid!=os.geteuid():raise ValueError('管理套接字缺少可信锁，未处理：'+str(entry))
                stale_admin_sockets.append(entry)
            else:raise ValueError('发现正在使用的套接字或特殊文件，先停止服务：'+str(entry))
    existing=[]
    for candidate in candidates:
        if candidate.exists():
            if not any((candidate/name).is_file() for name in ('joint.json','server/start.json','server-ledger.json','controller.json')):raise ValueError('目录缺少可识别的测试配置标记，未处理：'+str(candidate))
            inspect(candidate);existing.append(candidate)
    if not existing:print('没有找到可识别的测试数据。');return
    locks=[]
    try:
        for path in existing:
            for lockpath in path.rglob('*.lock'):
                fd=os.open(lockpath,os.O_RDONLY|getattr(os,'O_NOFOLLOW',0))
                try:fcntl.flock(fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
                except OSError:os.close(fd);raise ValueError('检测到正在使用的数据；请先停止相关服务')
                locks.append(fd)
        for path in stale_admin_sockets:
            client=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);client.settimeout(1)
            try:
                result=client.connect_ex(str(path))
                if result!=errno.ECONNREFUSED:raise ValueError('管理套接字仍在使用或状态未知，未处理：'+str(path))
            finally:client.close()
    except BaseException:
        for fd in locks:os.close(fd)
        raise
    print('拟隔离以下完整目录（不会删除仓库源码或浏览器卡组）：')
    for path in existing:
        print(' -',path)
        for relative in ('server/start.json','controller/start.json','joint.json'):
            source=path/relative
            if not source.is_file():continue
            try:
                config=json.loads(source.read_text())
                if not isinstance(config,dict):raise ValueError('invalid configuration')
                ports={key:config[key] for key in ('server_port','controller_port','gateway_port','web_port') if type(config.get(key)) is int}
                if ports:print('   已配置端口',relative,ports)
            except (OSError,ValueError,TypeError):print('   无法读取端口配置：',relative)
    print('已检查相关数据锁及可识别的管理套接字；若状态未知则不会重置。')
    try:
        if confirmation!='RESET':
            if not sys.stdin.isatty() or input('确认后输入 RESET：').strip()!='RESET':raise ValueError('未确认；没有移动任何数据')
        target=root.parent/('.common-ground-retired-'+str(int(time.time()))+'-'+os.urandom(6).hex())
        target.mkdir(mode=0o700)
        for index,path in enumerate(existing):os.rename(path,target/(str(index)+'-'+path.name))
        print('已隔离到受保护目录：',target,'；可运行 ./cg setup 生成全新测试身份。')
    finally:
        for fd in locks:os.close(fd)

def main():
    parser=argparse.ArgumentParser(prog='./cg', description='Common Ground 命令行管理', formatter_class=argparse.RawDescriptionHelpFormatter, epilog='命令说明：\n  setup       安装依赖并初始化配置\n  update      更新源码并重新构建\n  start       启动服务\n  stop        停止服务\n  status      查看运行状态\n  version     查看版本\n  inspect     检查配置及诊断信息\n  configure   更新配置\n  dev-reset   隔离测试数据（谨慎使用）');parser.add_argument('action',choices=['setup','configure','inspect','start','status','stop','version','update','dev-reset']);parser.add_argument('--local',action='store_true',help='使用本机地址启动（根据已配置端口更新地址）');parser.add_argument('--data-dir',help='联合数据目录（默认 ~/.common-ground；可指定独立测试目录）');parser.add_argument('--confirm');parser.add_argument('--server-port',type=int,default=9601);parser.add_argument('--server-gateway-port',type=int,default=9602);parser.add_argument('--controller-port',type=int,default=9604);parser.add_argument('--controller-gateway-port',type=int,default=9605);parser.add_argument('--web-port',type=int,default=9606);parser.add_argument('--management-gateway-port',type=int);parser.add_argument('--web-host');parser.add_argument('--server-gateway-host');parser.add_argument('--controller-gateway-host');parser.add_argument('--controller-url',help='浏览器可达的控制端网关 HTTP(S) URL');parser.add_argument('--battle-url',help='客户端可达的 ws(s)://主机/battle');parser.add_argument('--web-url',help='玩家访问的 网页客户端 HTTP(S) URL（可选）');parser.add_argument('--simple',action='store_true',help='简易授权管理界面，仅用于 start');args=parser.parse_args();root=root_path(args.data_dir)
    try:
        if args.simple and args.action != 'start':raise ValueError('--simple 仅用于 start')
        if args.local and args.action != 'start':raise ValueError('--local 仅用于 start')
        if args.local and (args.controller_url or args.battle_url or args.web_url):raise ValueError('--local 不可与显式地址同时使用')
        if args.action not in ('setup','configure') and args.web_url:raise ValueError('网页客户端 公网地址请使用 configure 更新')
        if args.action in ('inspect','status','stop','version','update','dev-reset') and (args.controller_url or args.battle_url):raise ValueError('此操作不接受公网地址参数；请使用 configure')
        if args.action=='configure' and any(arg.split('=')[0] in ('--server-port','--server-gateway-port','--controller-port','--controller-gateway-port','--web-port','--management-gateway-port','--web-host','--server-gateway-host','--controller-gateway-host') for arg in sys.argv[1:]):raise ValueError('configure 仅更新公网地址，不更改监听配置')
        if args.action=='version':
            from versioning import all_versions
            print(json.dumps(all_versions(),ensure_ascii=False))
        elif args.action=='setup':
            if os.environ.get('CG_SETUP_PREPARED')!='1':
                from component_build import prepare,optional
                prepare('all')
                optional('git','Git',sys.stdin.isatty())
                optional('cloudflared','cloudflared',sys.stdin.isatty())
            setup(root,args)
        elif args.action=='update':
            if inspect_deployment(root).get('running'):raise ValueError('联合服务正在运行，请先执行 ./cg stop')
            from component_build import update_source,prepare
            update_source()
            prepare('all')
        elif args.action=='configure':update_deployment(root,args.controller_url,args.battle_url,args.web_url)
        elif args.action=='inspect':print(json.dumps(inspect_deployment(root),ensure_ascii=False))
        elif args.action=='dev-reset':dev_reset(root,args.data_dir is None,args.confirm)
        elif args.action=='start':
            if args.local:
                info=inspect_deployment(root)
                if not info['initialized']:raise ValueError('尚未完成联合初始化，请先执行 setup')
                ports=info['ports'];controller_url=f"http://127.0.0.1:{ports['controller_gateway']}";battle_url=f"ws://127.0.0.1:{ports['battle_gateway']}/battle";web_url=f"http://localhost:{ports['web']}"
                if info['running']:
                    raise ValueError('联合服务正在运行；请自行停止后切换本地地址')
                update_deployment(root,controller_url,battle_url,web_url)
            if args.battle_url:raise ValueError('请使用 configure 更新 战斗 URL；启动不会更改授权地址')
            run(root,args)
        else:print(request(root,args.action))
    except (ValueError,RuntimeError,OSError,KeyError,TypeError,subprocess.CalledProcessError) as error:print('操作未完成：',error,file=sys.stderr);raise SystemExit(1)
if __name__=='__main__':main()
