"""Local joint supervisor. Domain supervisors and authorization stores remain separate."""
import argparse, asyncio, collections, errno, ipaddress, json, os, queue, re, secrets, select, signal, socket, stat, subprocess, sys, tempfile, threading, time
from contextlib import ExitStack
from pathlib import Path
from file_lock import lock_exclusive_nonblocking
from console_io import ConsoleInput
from startup_timing import mark
from public_gate import inherited_gate, wait_gate
from runtime_paths import management_command
from urllib.parse import urlsplit
ROOT=Path(__file__).resolve().parent.parent
sys.path.insert(0,str(ROOT))
from domain_process import remove_owned_endpoint, _record, request as domain_request
from local_ipc import client_request, server_request
from platform_support.secure_files import close_private_lock, create_private_file, ensure_private_directory, make_private_directory, open_private_lock, publish_private_file, read_private_file, replace_private_file, write_private_file
from platform_support.lifecycle import lifecycle_gates

from domain_display import display_label, aligned

def private_json(path):return json.loads(read_private_file(path,16*1024*1024))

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
    joint=private_json((root/'joint.json'));server=private_json((root/'server/start.json'));controller=private_json((root/'controller/start.json'))
    battle=joint.get('battle_url')
    if battle is None:battle=private_json((root/'controller/controller.json'))['servers'][server['server_id']]['battle_url']
    return {'initialized':True,'running':running,'ports':{'server':server['server_port'],'controller':controller['controller_port'],'management_gateway':server.get('management_gateway_port',server['gateway_port']+2),'controller_gateway':controller['gateway_port'],'battle_gateway':server['gateway_port'],'web':joint['web_port']},'public_urls':{'controller':joint.get('controller_url'),'battle':battle,'web':joint.get('web_url')}}

def update_deployment(root,controller_url,battle_url,web_url=None):
    if not controller_url or not battle_url:raise ValueError('请同时提供 --controller-url 和 --battle-url，确保地址成对更新')
    controller_url=public_url(controller_url);battle_url=public_url(battle_url,True)
    if web_url:web_url=public_url(web_url)
    if (urlsplit(controller_url).scheme=='https' or (web_url and urlsplit(web_url).scheme=='https')) and urlsplit(battle_url).scheme!='wss':raise ValueError('HTTPS 部署必须使用 wss:// 战斗 地址')
    if web_url and urlsplit(web_url).scheme=='https' and urlsplit(controller_url).scheme!='https':raise ValueError('HTTPS 网页客户端 必须使用 HTTPS 控制端地址')
    joint_path=root/'joint.json'
    if not joint_path.is_file():raise ValueError('尚未完成联合初始化，请先执行 setup')
    joint=private_json(joint_path);server=private_json((root/'server/start.json'));control=private_json((root/'controller/controller.json'))
    if not isinstance(joint,dict) or server['server_id'] not in control['servers']:raise ValueError('联合配置与本地 服务器 身份不一致')
    locks=[]
    try:
        # Hold all existing domain locks throughout the single atomic configuration replacement.
        for path in (root/'joint.sock.lock',Path(str(control['controller_state_file'])+'.lock'),Path(str(server['ledger'])+'.lock')):
            fd,guard=open_private_lock(path);locks.append((fd,guard))
            try:lock_exclusive_nonblocking(fd)
            except OSError:raise ValueError('联合服务或独立服务仍在运行，请先自行停止后更新')
        if os.path.lexists(root/'joint.endpoint'):
            port,instance,secret=_record(root/'joint.endpoint')
            try:client_request(port,instance,secret,b'status',timeout=(5 if os.name=='nt' else 1))
            except ConnectionRefusedError:pass
            else:raise ValueError('联合管理端点状态不明，未更改配置')
        if (root/'joint.sock').exists():
            info=os.lstat(root/'joint.sock')
            if not stat.S_ISSOCK(info.st_mode) or info.st_uid!=os.geteuid():raise ValueError('联合管理端点不可信，未更改配置')
            probe=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);probe.settimeout(1)
            try:result=probe.connect_ex(str(root/'joint.sock'))
            finally:probe.close()
            if result!=errno.ECONNREFUSED:raise ValueError('联合管理端点状态不明，未更改配置')
        old=joint.get('battle_url',control['servers'][server['server_id']]['battle_url'])
        joint.update(controller_url=controller_url,battle_url=battle_url,web_url=web_url)
        tmp=root/('.joint-'+secrets.token_hex(16)+'.tmp');created=False
        try:
            write_private_file(tmp,json.dumps(joint,ensure_ascii=False,indent=2).encode('utf8'));created=True
            replace_private_file(tmp,joint_path);created=False
        finally:
            if created:tmp.unlink(missing_ok=True)
        print('公网地址已原子更新；服务身份、密钥及授权账本保持不变。')
        if old!=battle_url:print('战斗 地址已变化：旧授权包绑定旧地址，需在新入口重新申请授权；旧授权不会自动撤销。')
    finally:
        for fd,guard in reversed(locks):close_private_lock(fd,guard)

def root_path(value):return Path(value or (Path.home()/'.common-ground')).expanduser().absolute()
def call(*args):return subprocess.run([*management_command(args[0]),*map(str,args[1:])],cwd=ROOT,check=True)
def setup(root,args):
    with lifecycle_gates([root]):
        return _setup(root,args)

def _setup(root,args):
    if args.battle_url:args.battle_url=public_url(args.battle_url,True)
    if args.web_url:args.web_url=public_url(args.web_url)
    if args.web_url and urlsplit(args.web_url).scheme=='https' and (not args.controller_url or urlsplit(args.controller_url).scheme!='https'):raise ValueError('HTTPS 网页客户端 必须使用 HTTPS 控制端地址')
    if args.battle_url and (args.controller_url and urlsplit(args.controller_url).scheme=='https' or args.web_url and urlsplit(args.web_url).scheme=='https') and urlsplit(args.battle_url).scheme!='wss':raise ValueError('HTTPS 部署必须使用 wss:// 战斗 地址')
    if args.controller_url:args.controller_url=public_url(args.controller_url)
    if (root/'server').exists() or (root/'controller').exists():
        if args.controller_url or args.battle_url or args.web_url:raise ValueError('已有数据目录未更改；请使用 configure --controller-url ... --battle-url ... 更新公网地址')
        if all((root/p).is_file() for p in ('joint.json','server/start.json','controller/start.json')):
            try:
                joint=private_json((root/'joint.json'))
                server=private_json((root/'server/start.json'))
                controller=private_json((root/'controller/start.json'))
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
    create_private_file(root/'joint.json',json.dumps({'web_port':args.web_port,'web_host':args.web_host or '127.0.0.1','controller_url':args.controller_url or f'http://127.0.0.1:{args.controller_gateway_port}','battle_url':args.battle_url or f'ws://localhost:{args.server_gateway_port}/battle','web_url':args.web_url or f'http://localhost:{args.web_port}'}).encode('utf8'))
    print('同机设置完成。' if os.environ.get('CG_DISTRIBUTION')=='1' else '同机设置完成；开发 网页客户端 资源请先执行 npm --prefix client run build。',flush=True)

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
    server=root/'server';controller=root/'controller';sockpath=root/'joint.endpoint';legacy_sockpath=root/'joint.sock'
    if not (server/'start.json').is_file() or not (controller/'start.json').is_file():raise ValueError('尚未完成同机设置，请运行 ./cg setup')
    if not (ROOT/'client/dist/index.html').is_file():raise ValueError('网页客户端 构建不存在，请先运行 npm --prefix client run build')
    if not (root/'joint.json').is_file():raise ValueError('发现旧版配置但缺少联合配置。请运行 ./cg dev-reset 查看并确认隔离，再运行 ./cg setup；现有数据不会自动删除')
    joint=private_json((root/'joint.json'));web_port=joint['web_port'];web_host=args.web_host or joint.get('web_host','127.0.0.1')
    controller_url=args.controller_url or joint.get('controller_url')
    server_start=private_json((server/'start.json'));s_host=args.server_gateway_host or server_start.get('gateway_host','127.0.0.1');management_port=args.management_gateway_port or server_start.get('management_gateway_port',server_start['gateway_port']+2)
    c_host=args.controller_gateway_host or private_json((controller/'start.json')).get('gateway_host','127.0.0.1')
    battle_url=joint.get('battle_url') or private_json((controller/'controller.json'))['servers'][server_start['server_id']]['battle_url']
    public_url(battle_url,True)
    if controller_url:public_url(controller_url)
    def probe_host(host):return '127.0.0.1' if host=='0.0.0.0' else ('[::1]' if host=='::' else ('['+host+']' if ':' in host and not host.startswith('[') else host))
    lockpath=root/'joint.sock.lock'
    if (os.path.lexists(sockpath) or os.path.lexists(legacy_sockpath)) and not lockpath.exists():raise ValueError('联合端点缺少可验证的锁；请检查所属进程和路径，不会自动删除')
    ensure_private_directory(root)
    lockfd,lockguard=open_private_lock(lockpath)
    try:lock_exclusive_nonblocking(lockfd)
    except OSError:close_private_lock(lockfd,lockguard);raise ValueError('联合服务正在运行或管理锁被占用')
    try:
        # configure holds the same lock; load the effective pair only after acquiring it.
        joint=private_json((root/'joint.json'));web_port=joint['web_port'];web_host=args.web_host or joint.get('web_host','127.0.0.1')
        controller_url=args.controller_url or joint.get('controller_url')
        battle_url=joint.get('battle_url') or private_json((controller/'controller.json'))['servers'][server_start['server_id']]['battle_url']
        public_url(battle_url,True)
        if controller_url:public_url(controller_url)
        try:info=os.lstat(legacy_sockpath)
        except FileNotFoundError:info=None
        if info:
            if os.name=='nt':raise ValueError('存在未知旧管理端点，请人工检查')
            if not stat.S_ISSOCK(info.st_mode) or info.st_uid!=os.geteuid():raise ValueError('联合管理端点不是当前用户的套接字')
            probe=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);probe.settimeout(1)
            try:result=probe.connect_ex(str(legacy_sockpath))
            finally:probe.close()
            if result!=errno.ECONNREFUSED:raise ValueError('联合管理端点仍在使用或状态未知')
            legacy_sockpath.unlink()
        if os.path.lexists(sockpath):
            port,old_instance,old_secret=_record(sockpath)
            try:client_request(port,old_instance,old_secret,b'status',timeout=(5 if os.name=='nt' else 1))
            except ConnectionRefusedError:pass
            else:raise ValueError('联合管理端点仍在使用或状态未知')
            sockpath.unlink()
    except BaseException:close_private_lock(lockfd,lockguard);raise
    listener=socket.socket(socket.AF_INET,socket.SOCK_STREAM)
    try:
        listener.bind(('127.0.0.1',0));listener.listen(4);listener.settimeout(.5)
        instance=secrets.token_bytes(16);secret=secrets.token_bytes(32)
        record={'schema':1,'port':listener.getsockname()[1],'instance':instance.hex(),'secret':secret.hex()}
        publish_private_file(sockpath,json.dumps(record,separators=(',',':')).encode())
    except BaseException:
        listener.close();close_private_lock(lockfd,lockguard);raise
    socket_identity=(os.lstat(sockpath).st_dev,os.lstat(sockpath).st_ino)
    children=[];launch_instances={};stopping=threading.Event();output=queue.Queue(maxsize=1000);recent=collections.deque(maxlen=100);recent_lock=threading.Lock()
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
        c=private_json((controller/'controller.json'));s=private_json((server/'start.json'));cstart=private_json((controller/'start.json'))
        async def health():
            result={'server':False,'server_gateway':False,'server_management_gateway':False,'controller':False,'controller_gateway':False,'web':False}
            try:
                target=c['servers'][s['server_id']];secret=read_private_file(target['management_access_file'],4096).decode('ascii').strip()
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
                try:
                    def handle(payload):
                        command=payload.decode('ascii').strip()
                        if command=='status':return json.dumps(status()).encode()
                        if command=='stop':stopping.set();return b'OK'
                        raise ValueError('invalid management request')
                    server_request(conn,instance,secret,handle,timeout=8)
                except (OSError,UnicodeError,ValueError):pass
    threading.Thread(target=serve,daemon=True).start()
    console_input=None
    try:
        for name,cmd in [('server',[*management_command('cg-server'),'start','--data-dir',str(server)]),('controller',[*management_command('cg-controller'),'start','--data-dir',str(controller)]),('web',[*management_command('cg-web'),'start','--port',str(web_port),'--host',web_host,*(['--controller-url',controller_url] if controller_url else [])])]:
            mark("joint.spawn",component=name)
            launch_instances[name]=secrets.token_bytes(16)
            child=subprocess.Popen(cmd,cwd=ROOT,stdin=subprocess.PIPE if name=='server' else subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,bufsize=1,env={**os.environ,'CG_DOMAIN_LAUNCH_INSTANCE':launch_instances[name].hex(),'CG_JOINT_CONSOLE':'1','CG_SERVER_GATEWAY_HOST':s_host,'CG_CONTROLLER_GATEWAY_HOST':c_host,'CG_GATEWAY_MANAGEMENT_PORT':str(management_port),'CG_LOCAL_SERVER_ID':server_start['server_id'],'CG_LOCAL_BATTLE_URL':battle_url,'CG_LOCAL_BATTLE_GATEWAY_PORT':str(server_start['gateway_port']),'CG_LOCAL_PREVIOUS_MANAGEMENT_PORT':str(server_start.get('management_gateway_port',server_start['gateway_port']+2)),'CG_LOCAL_MANAGEMENT_PORT':str(management_port)});children.append((name,child));threading.Thread(target=drain,args=(name,child.stdout),daemon=True).start();time.sleep(.5)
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
        gate=inherited_gate(os.environ)
        if gate is not None and not wait_gate(gate,stopping,children):return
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
        if sys.stdin.isatty():
            console_input=ConsoleInput(sys.stdin,selector=select.select)
            print('cg> ',end='',flush=True)
        while not stopping.wait(.25):
            for name,child in children:
                if child.poll() is not None:raise RuntimeError(f'{display_label(name)} 已退出；停止本次联合服务')
            if console_input is not None:
                ready,line=console_input.poll()
                if not ready or not line:continue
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
        if console_input is not None:console_input.close()
        stopping.set();listener.close()
        for name,child in reversed(children):
            if child.poll() is None:
                directory=(Path.home()/'.common-ground'/'web') if name=='web' else root/name
                requested=False
                try:
                    requested=domain_request(name,directory,'stop',expected_instance=launch_instances[name])=='OK'
                except FileNotFoundError:pass
                except Exception as error:print(f'组件停止请求失败（{type(error).__name__}），将停止本次启动的进程。',file=sys.stderr,flush=True)
                if child.poll() is None:
                    if requested:
                        try:child.wait(timeout=15)
                        except subprocess.TimeoutExpired:
                            print(f'组件 {name} 未在正常停止期限内退出。',file=sys.stderr,flush=True)
                            child.terminate()
                    else:child.terminate()
        for _,child in reversed(children):
            try:child.wait(timeout=5)
            except subprocess.TimeoutExpired:child.kill();child.wait()
        try:
            remove_owned_endpoint(sockpath, socket_identity)
        finally:
            close_private_lock(lockfd,lockguard)
        print('联合服务已停止。',flush=True)

def verified_stopped(root, error):
    """Prove absence using the supervisor lock; never remove an uncertain endpoint."""
    if error.errno not in (errno.ENOENT, errno.ECONNREFUSED):return False
    if os.path.lexists(root/'joint.endpoint') or os.name=='nt':
        try:return domain_request('joint',root,'status') is None
        except (OSError,ValueError):return False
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
        try:lock_exclusive_nonblocking(fd)
        except OSError:return False
        try:info=os.lstat(sockpath)
        except FileNotFoundError:return True
        if not stat.S_ISSOCK(info.st_mode) or info.st_uid!=os.geteuid():return False
        probe=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);probe.settimeout(1)
        try:return probe.connect_ex(str(sockpath))==errno.ECONNREFUSED
        finally:probe.close()
    finally:os.close(fd)

def request(root,command):
    if os.path.lexists(root/'joint.endpoint') or os.name=='nt':
        try:
            response=domain_request('joint',root,command)
            if response is None:
                if command=='stop':return '联合服务未运行，无需停止'
                if command=='status':return json.dumps({'supervisor':'stopped','running':False},ensure_ascii=False)
                raise ValueError('联合服务未运行')
            if command=='stop':
                if response!='OK':raise ValueError('联合管理进程未确认停止请求')
                deadline=time.monotonic()+20
                while not verified_stopped(root,OSError(errno.ECONNREFUSED,'stop')):
                    if time.monotonic()>=deadline:raise ValueError('联合停止已请求，但尚未确认管理锁释放')
                    time.sleep(.1)
            return response
        except OSError as error:raise ValueError(f'无法连接联合管理进程：{error}') from error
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
    roots=[root]
    if include_legacy:roots.append(Path.home()/'.common-ground-dev')
    source_root=ROOT.resolve()
    for candidate in roots:
        resolved=candidate.resolve()
        if resolved==source_root or source_root.is_relative_to(resolved) or resolved.is_relative_to(source_root):
            raise ValueError('禁止将源码目录、其父目录或其内部目录作为重置目标')
    try:
        with lifecycle_gates(roots,exclusive=True):
            return _dev_reset(root,include_legacy,confirmation)
    except BlockingIOError as error:
        raise ValueError('检测到正在使用的数据；请先停止相关服务') from error

def _dev_reset(root,include_legacy,confirmation):
    """Quarantine identified development state only; never delete unknown content."""
    candidates=[root]
    if include_legacy:candidates.append(Path.home()/'.common-ground-dev')
    resolved_root=root.resolve()
    source_root=ROOT.resolve()
    if resolved_root==source_root or source_root.is_relative_to(resolved_root) or resolved_root.is_relative_to(source_root):raise ValueError('禁止将源码目录、其父目录或其内部目录作为重置目标')
    names={'joint.json','joint.sock.lock','joint.endpoint','start.json','ledger.json','ledger.json.lock','admin.sock.lock','admin.sock','management.secret','battle.secret','gateway-access.secret','server-info.json','controller-link.private.json','controller.json','state.json','state.json.lock','gateway.secret','admin.secret','server-access.secret','server-start.json','controller-start.json','server-ledger.json','server-ledger.json.lock','controller-state.json','controller-state.json.lock','controller-gateway.secret','controller-admin.secret','registration.json','a.pk8','b.key','.cg-server.sock','.cg-server.lock','.cg-controller.sock','.cg-controller.lock','.cg-web.sock','.cg-web.lock'}
    dirs={'server','controller','web','launcher','packages','server-packages','b-packages','online-pending','online-received','.cg-lifecycle'}
    stale_admin_sockets=[]
    def verify_unix_ancestors(path):
        if '..' in path.parts:raise ValueError('目标路径包含上级目录，拒绝处理')
        current=Path(path.anchor)
        for part in path.parts[1:-1]:
            current=current/part
            info=current.lstat()
            if not stat.S_ISDIR(info.st_mode) or stat.S_ISLNK(info.st_mode):
                raise ValueError('目标路径包含链接或非目录，拒绝处理：'+str(current))
            if info.st_uid not in (0,os.geteuid()) or (info.st_mode&0o022 and not info.st_mode&stat.S_ISVTX):
                raise ValueError('目标路径的上级目录不可信：'+str(current))
    def inspect(path,depth=0,guard=None):
        if path.is_symlink() or not path.is_dir():raise ValueError('目标不是可信目录，拒绝处理：'+str(path))
        if guard is None:
            if path.stat().st_uid!=os.geteuid() or path.stat().st_mode&0o077:raise ValueError('目录不属于当前用户或权限不安全，拒绝处理')
        elif depth:guard.verify(path,True)
        for entry in path.iterdir():
            if path.name=='.cg-lifecycle' and entry.name!='gate.lock':raise ValueError('生命周期目录含未识别内容，未处理：'+str(entry))
            if entry.name=='.cg-lifecycle' and not (depth==0 or (depth==1 and path.name in ('server','controller','web'))):raise ValueError('未识别位置的生命周期目录，未处理：'+str(entry))
            if entry.is_symlink():raise ValueError('发现符号链接，拒绝自动处理：'+str(entry))
            if entry.is_dir():
                if entry.name not in dirs:raise ValueError('发现未识别目录，未处理：'+str(entry))
                inspect(entry,depth+1,guard)
            elif entry.is_file():
                if entry.name not in names and not (path.name=='.cg-lifecycle' and entry.name=='gate.lock') and not (path.name=='web' and entry.name=='config.json') and not (entry.suffix=='.json' and path.name in ('packages','server-packages','b-packages')) and not (path.name in ('online-pending','online-received') and re.fullmatch(r'[0-9a-f]{32}\.json',entry.name)) and not (path.name=='launcher' and (entry.name.startswith('draft-') or entry.name.startswith('authorization-')) and entry.suffix=='.json'):
                    raise ValueError('发现未识别文件，未处理：'+str(entry))
                if guard is not None:guard.verify(entry,False)
                elif entry.stat().st_uid!=os.geteuid() or entry.stat().st_mode&0o077:raise ValueError('文件不属于当前用户或权限不安全，拒绝处理：'+str(entry))
            elif entry.name=='admin.sock' and path.name=='server' and stat.S_ISSOCK(entry.lstat().st_mode) and entry.lstat().st_uid==os.geteuid():
                lock=path/'admin.sock.lock'
                if lock.is_symlink() or not lock.is_file() or lock.stat().st_uid!=os.geteuid():raise ValueError('管理套接字缺少可信锁，未处理：'+str(entry))
                stale_admin_sockets.append(entry)
            else:raise ValueError('发现正在使用的套接字或特殊文件，先停止服务：'+str(entry))
    def recognized(candidate,guard):
        reader=guard.read if guard is not None else read_private_file
        for name in ('joint.json','server/start.json','server-ledger.json','controller.json'):
            marker=candidate/name
            if not marker.is_file():continue
            try:value=json.loads(reader(marker,16*1024*1024))
            except (OSError,ValueError,TypeError):continue
            if not isinstance(value,dict):continue
            if name=='joint.json' and type(value.get('web_port')) is int and 1<=value['web_port']<=65535 and any(isinstance(value.get(k),str) and value[k] for k in ('web_host','controller_url','battle_url','web_url')):return True
            if name=='server/start.json' and value.get('schema')==1 and all(isinstance(value.get(k),str) and value[k] for k in ('server_id','ledger','admin_socket','management_secret')):return True
            if name=='server-ledger.json' and value.get('schema')==1 and isinstance(value.get('server_id'),str) and bool(value['server_id']) and all(isinstance(value.get(k),list) for k in ('registrations','nonces','requests')):return True
            if name=='controller.json' and all(isinstance(value.get(k),str) and value[k] for k in ('controller_gateway_secret_file','controller_state_file')) and isinstance(value.get('servers'),dict):return True
        return False
    existing=[];locks=[];guards={};stack=ExitStack()
    try:
        for candidate in candidates:
            if os.path.lexists(candidate):
                resolved_candidate=candidate.resolve()
                if resolved_candidate==source_root or source_root.is_relative_to(resolved_candidate) or resolved_candidate.is_relative_to(source_root):raise ValueError('禁止将源码目录、其父目录或其内部目录作为重置目标')
                if candidate.is_symlink() or not candidate.is_dir():raise ValueError('目标不是可信目录，拒绝处理：'+str(candidate))
                guard=None
                if os.name=='nt':
                    from platform_support.windows_secure_files import ResetDirectoryGuard
                    staging=make_private_directory(candidate.parent,'.cg-reset-locks-')
                    stack.callback(staging.rmdir)
                    try:guard=stack.enter_context(ResetDirectoryGuard(candidate,staging))
                    except BlockingIOError as error:raise ValueError('检测到正在使用的数据；请先停止相关服务') from error
                    guards[candidate]=guard
                else:verify_unix_ancestors(candidate)
                if not recognized(candidate,guard):raise ValueError('目录缺少可识别的测试配置标记，未处理：'+str(candidate))
                try:inspect(candidate,guard=guard)
                except BlockingIOError as error:raise ValueError('检测到正在使用的数据；请先停止相关服务') from error
                existing.append(candidate)
        if not existing:
            print('没有找到可识别的测试数据。');stack.close();return
        for path in existing:
            for lockpath in path.rglob('*.lock'):
                if os.name=='nt':
                    try:guards[path].lock(lockpath)
                    except BlockingIOError as error:raise ValueError('检测到正在使用的数据；请先停止相关服务') from error
                    continue
                fd=os.open(lockpath,os.O_RDONLY|getattr(os,'O_NOFOLLOW',0))
                try:lock_exclusive_nonblocking(fd)
                except OSError:os.close(fd);raise ValueError('检测到正在使用的数据；请先停止相关服务')
                locks.append(fd)
        for path in stale_admin_sockets:
            client=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);client.settimeout(1)
            try:
                result=client.connect_ex(str(path))
                if result!=errno.ECONNREFUSED:raise ValueError('管理套接字仍在使用或状态未知，未处理：'+str(path))
            finally:client.close()
        for path in existing:
            for record,lock in ((path/'joint.endpoint',path/'joint.sock.lock'),
                                (path/'server/admin.sock',path/'server/admin.sock.lock'),
                                (path/'server/.cg-server.sock',path/'server/.cg-server.lock'),
                                (path/'controller/.cg-controller.sock',path/'controller/.cg-controller.lock'),
                                (path/'web/.cg-web.sock',path/'web/.cg-web.lock')):
                if not record.is_file():continue
                if not lock.is_file():raise ValueError('管理端点缺少可信锁，未处理：'+str(record))
                reader=guards[path].read if os.name=='nt' else read_private_file
                port,instance,secret=_record(record,reader=reader)
                try:client_request(port,instance,secret,b'status',timeout=(5 if os.name=='nt' else 1))
                except ConnectionRefusedError:pass
                else:raise ValueError('管理端点仍在使用或状态未知，未处理：'+str(record))
    except BaseException:
        for fd in locks:os.close(fd)
        stack.close()
        raise
    try:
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
        if confirmation!='RESET':
            if not sys.stdin.isatty() or input('确认后输入 RESET：').strip()!='RESET':raise ValueError('未确认；没有移动任何数据')
        target=make_private_directory(root.parent,'.common-ground-retired-'+str(int(time.time()))+'-')
        for index,path in enumerate(existing):
            try:
                if os.name=='nt':guards[path].move(target/(str(index)+'-'+path.name))
                else:os.rename(path,target/(str(index)+'-'+path.name))
            except OSError as error:
                raise ValueError(f'隔离未全部完成；已移动的数据位于 {target}，未移动的目录 {path} 仍在原位置，请检查后手动恢复') from error
        print('已隔离到受保护目录：',target,'；可运行 ./cg setup 生成全新测试身份。')
    finally:
        for fd in locks:os.close(fd)
        stack.close()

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
