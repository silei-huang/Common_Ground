"""Supervise one administrative domain; never starts the other domain."""
import ipaddress, json, os, signal, socket, subprocess, sys, threading, time
from datetime import datetime
from pathlib import Path
from runtime_paths import server_executable
from console_io import configure_console_output
from urllib.parse import urlsplit

ROOT=Path(__file__).resolve().parent.parent
sys.path.insert(0,str(ROOT))
from platform_support.secure_files import read_private_file

from domain_display import display_label

def loopback_host(host):
    if host.lower()=='localhost':return True
    try:
        address=ipaddress.ip_address(host)
        return (address.ipv4_mapped or address).is_loopback if isinstance(address,ipaddress.IPv6Address) else address.is_loopback
    except ValueError:return False

def gateway_upstream(kind,cfg,env):
    if kind=='server':
        bind=str(cfg.get('bind_host','127.0.0.1'));host=str(cfg.get('gateway_upstream_host', '127.0.0.1' if bind=='0.0.0.0' else '::1' if bind=='::' else bind));port=int(cfg.get('gateway_upstream_port',cfg.get('server_port',9001)))
        if not 1<=port<=65535:raise ValueError('网关 上游端口无效')
        if 'gateway_upstream_host' in cfg and not loopback_host(host) and env.get('CG_GATEWAY_SERVER_TLS')!='1':raise ValueError('显式非本机 服务器 上游必须启用 TLS')
        return host,str(port)
    raw=str(cfg.get('gateway_upstream',f"http://127.0.0.1:{cfg.get('controller_port',9002)}"));url=urlsplit(raw)
    try:port=url.port
    except ValueError:raise ValueError('控制端上游端口无效')
    if url.scheme not in ('http','https') or not url.hostname or url.username or url.password or url.path not in ('','/') or url.query or url.fragment or port==0:raise ValueError('控制端上游地址无效')
    if not loopback_host(url.hostname) and url.scheme!='https':raise ValueError('非本机控制端上游必须使用 HTTPS')
    return raw.rstrip('/')

def admin_summary(data):
    kind=data.get('type')
    def local_time(value):
        if value is None:return '无'
        try:return datetime.fromtimestamp(value).astimezone().strftime('%Y-%m-%d %H:%M:%S %Z')
        except (ValueError,TypeError,OverflowError,OSError):return '时间无效'
    if kind in ('pending_list','request_history'):
        states={'pending':'待审批','approved':'已批准','rejected':'已拒绝','expired':'已过期'}
        rows=[f"  {i}. {x['id']}  {states.get(x['outcome'],x['outcome'])}  {local_time(x['created'])}  留言：{x['message'] or '无留言'}" for i,x in enumerate(data.get('requests',[]),1)]
        title='待审批申请' if kind=='pending_list' else '申请历史（当前 服务器 内存中可查询的记录）'
        return title+'：\n'+('\n'.join(rows) if rows else '  无')
    if kind=='code_list':
        rows=[f"  {i}. {x['id']}  备注：{x['note'] or '无'}  到期：{local_time(x['expires'])}  使用：{local_time(x['used_at'])}  {'已取消' if x['cancelled'] else '未取消'}  授权：{x['pair_id'] or '无'}" for i,x in enumerate(data.get('codes',[]),1)]
        return '授权码记录：\n'+('\n'.join(rows) if rows else '  无')
    if kind=='authorization_list':
        rows=[f"  {i}. {x['pair_id']}  {'已撤销' if x['revoked'] else '有效'}" for i,x in enumerate(data.get('authorizations',[]),1)]
        return '授权记录：\n'+('\n'.join(rows) if rows else '  无')
    if kind=='code_created':return f"授权码已创建，编号 {data['id']}，到期时间 {data['expires']}。请现在转交此一次性码：{data['code']}"
    return {'pending_approved':'申请已批准','pending_rejected':'申请已拒绝','code_cancelled':'授权码已取消','revocation_confirmed':'授权已撤销','request_rejected':'服务端拒绝操作；可能已处理、过期或编号无效，服务端未提供具体原因'}.get(kind,'操作未完成；请核对输入和服务状态')

def run(kind):
    configure_console_output()
    if len(sys.argv)!=2:raise SystemExit(f'usage: {Path(sys.argv[0]).name} CONFIG.json')
    cfg=json.loads(read_private_file(sys.argv[1],1024*1024));env=os.environ.copy()
    def val(name,default=None):
        v=cfg.get(name,default)
        if v is None:raise ValueError(f'missing configuration: {name}')
        return str(v)
    if kind=='server':
        bind=val('bind_host','127.0.0.1');port=val('server_port',9001);gateway_port=val('gateway_port',9004)
        server_env={'CG_SERVER_MODE':'managed','CG_MANAGED_SERVER_ID':val('server_id'),'CG_MANAGED_AUTH_LEDGER':val('ledger'),'CG_MANAGED_ADMIN_SOCKET':val('admin_socket'),'CG_MANAGED_MANAGEMENT_SECRET_FILE':val('management_secret'),'CG_MANAGED_BATTLE_SECRET_FILE':val('battle_secret'),'CG_MANAGED_BIND':f'{bind}:{port}','CG_MANAGED_CAPACITY':val('capacity',2)}
        if cfg.get('package_directory'):server_env['CG_AUTH_PACKAGE_DIR']=str(cfg['package_directory'])
        upstream_host,upstream_port=gateway_upstream('server',cfg,env)
        gateway_env={'CG_GATEWAY_SERVER_HOST':upstream_host,'CG_GATEWAY_SERVER_PORT':upstream_port,'CG_GATEWAY_BIND_HOST':os.environ.get('CG_SERVER_GATEWAY_HOST',val('gateway_host','127.0.0.1')),'CG_GATEWAY_BIND_PORT':gateway_port,'CG_GATEWAY_MANAGEMENT_SECRET_FILE':val('management_secret'),'CG_GATEWAY_BATTLE_SECRET_FILE':val('battle_secret'),'CG_GATEWAY_MANAGEMENT_ACCESS_FILE':val('gateway_access_secret'),'CG_GATEWAY_MANAGEMENT_REMOTE':os.environ.get('CG_GATEWAY_MANAGEMENT_REMOTE','1' if cfg.get('allow_remote_management') is True else '0'),'CG_GATEWAY_MANAGEMENT_HOST':os.environ.get('CG_GATEWAY_MANAGEMENT_HOST',val('management_gateway_host','127.0.0.1')),'CG_GATEWAY_MANAGEMENT_PORT':os.environ.get('CG_GATEWAY_MANAGEMENT_PORT',val('management_gateway_port',int(gateway_port)+2))}
        commands=[('Server',[val('server_binary',server_executable(ROOT))],server_env),('Server Gateway',[sys.executable,str(ROOT/'gateway/server_gateway.py')],gateway_env)]
    else:
        port=val('controller_port',9002);gateway_port=val('gateway_port',9003)
        from local_route import local_environment
        controller_env={**local_environment(Path(sys.argv[1]).parent),'CG_CONTROLLER_CONFIG':val('controller_config'),'CG_CONTROLLER_BIND_PORT':port}
        controller_env.update({k:v for k,v in env.items() if k.startswith('CG_LOCAL_')})
        gateway_env={'CG_CONTROLLER_GATEWAY_SECRET_FILE':val('gateway_secret'),'CG_CONTROLLER_GATEWAY_UPSTREAM':gateway_upstream('controller',cfg,env),'CG_CONTROLLER_GATEWAY_HOST':os.environ.get('CG_CONTROLLER_GATEWAY_HOST',val('gateway_host','127.0.0.1')),'CG_CONTROLLER_GATEWAY_PORT':gateway_port}
        commands=[('Controller',[sys.executable,str(ROOT/'controller/main.py')],controller_env),('Controller Gateway',[sys.executable,str(ROOT/'gateway/controller_gateway.py')],gateway_env)]
    children=[];stopping=False
    def stop(_signum=None,_frame=None):
        nonlocal stopping
        stopping=True
    signal.signal(signal.SIGINT,stop);signal.signal(signal.SIGTERM,stop)
    from process_control import watch_stop
    watch_stop(stop,os.environ)
    env.pop('CG_SUPERVISOR_STOP_FD',None);env.pop('CG_SUPERVISOR_STOP_HANDLE',None)
    def log(name,stream):
        for line in iter(stream.readline,''):
            if name=='Server' and line.startswith('Snapshot ') and 'stalled_disconnect' not in line and env.get('CG_VERBOSE')!='1':continue
            print(f'[{name}] {line}',end='',flush=True)
    def server_console():
        joint=env.get('CG_JOINT_CONSOLE')=='1'
        lists={}
        def pending_view(data,history=False):
            now=int(time.time());rows=[]
            for item in data.get('requests',[]):
                row=dict(item)
                if row.get('outcome')=='pending' and (not isinstance(row.get('created'),int) or not 0<=now-row['created']<120):row['outcome']='expired'
                if (row.get('outcome')!='pending')==history:rows.append(row)
            return {'type':'request_history' if history else 'pending_list','requests':rows}
        def request(payload):
            from admin_endpoint import admin_request
            return admin_request(val('admin_socket'),payload)
        if not joint:
            print('服务器 管理：pending-list | request-history | approve 申请编号 | reject 申请编号 | code-create 秒数 备注 | code-list | code-cancel 编号 | auth-list | revoke 授权编号',flush=True)
            print('cg-server> ',end='',flush=True)
        for line in sys.stdin:
            if stopping:return
            words=line.strip().split(maxsplit=2)
            if not words:continue
            try:
                if words==['help']:
                    print('pending-list（待审批） / request-history（可查询的申请历史） / approve 编号 / reject 编号 / code-create 秒数 备注 / code-list / code-cancel 编号 / auth-list / revoke 编号',flush=True);continue
                if words[0]=='code-create' and len(words)>=2:payload={'type':'code_create','lifetime':int(words[1]),'note':words[2] if len(words)>2 else ''}
                elif words==['code-list']:payload={'type':'code_list'}
                elif words in (['pending-list'],['request-history']):payload={'type':'pending_list'}
                elif words==['auth-list']:payload={'type':'authorization_list'}
                elif words[0]=='approve' and len(words)==2:payload={'type':'pending_approve','id':words[1]}
                elif words[0]=='reject' and len(words)==2:payload={'type':'pending_reject','id':words[1]}
                elif words[0]=='code-cancel' and len(words)==2:payload={'type':'code_cancel','id':words[1]}
                elif words[0]=='revoke' and len(words)==2:payload={'type':'revoke','pair_id':words[1]}
                else:print('无法识别管理命令',flush=True);continue
                lookup={'pending_approve':('pending_list','requests','id'),'pending_reject':('pending_list','requests','id'),'code_cancel':('code_list','codes','id'),'revoke':('authorization_list','authorizations','pair_id')}
                if payload['type'] in lookup:
                    list_type,field,id_field=lookup[payload['type']];argument=payload[id_field]
                    if argument.isdecimal() and len(argument)<(16 if list_type=='code_list' else 32):
                        snapshot=lists.get(list_type)
                        if not snapshot or int(argument)<1 or int(argument)>len(snapshot):raise ValueError('列表序号无效；请先查看对应列表')
                        target=snapshot[int(argument)-1]
                        current=request({'type':list_type})
                        if list_type=='pending_list' and current.get('type')=='pending_list':current=pending_view(current)
                        if current.get('type')!=list_type or [x[id_field] for x in current.get(field,[])]!=snapshot:raise ValueError('列表已变化，请重新查看后操作')
                        payload[id_field]=target
                    elif len(argument)<(16 if list_type=='code_list' else 32):
                        snapshot=lists.get(list_type,[]);matches=[x for x in snapshot if x.startswith(argument)]
                        if len(matches)!=1:raise ValueError('编号不完整或不唯一；请先查看对应列表并使用完整编号')
                        payload[id_field]=matches[0]
                    if list_type=='pending_list':
                        current=request({'type':'pending_list'})
                        if current.get('type')!='pending_list' or payload[id_field] not in [x[id_field] for x in pending_view(current)['requests']]:raise ValueError('申请不存在、已处理或已过期；请重新查看待审批列表')
                result=request(payload)
                if result.get('type')=='pending_list':
                    result=pending_view(result,words==['request-history'])
                    if words==['request-history']:lists.pop('pending_list',None)
                for list_type,field,id_field in [('pending_list','requests','id'),('code_list','codes','id'),('authorization_list','authorizations','pair_id')]:
                    if result.get('type')==list_type:lists[list_type]=[x[id_field] for x in result.get(field,[])]
                if payload['type'] in lookup:lists.pop(lookup[payload['type']][0],None)
                print(admin_summary(result),flush=True)
            except (OSError,ValueError,KeyError,TypeError) as error:print('服务器 管理失败：',error,flush=True)
            finally:print('__CG_COMMAND_DONE__' if joint else 'cg-server> ',end='\n' if joint else '',flush=True)
    admin_endpoint=None
    try:
        if kind=='server':
            from admin_endpoint import AdminEndpoint
            admin_endpoint=AdminEndpoint(val('admin_socket'))
            commands[0][2].update(admin_endpoint.environment)
        for index,(name,command,extra) in enumerate(commands):
            child=subprocess.Popen(command,cwd=ROOT,env={**env,**extra,'PYTHONUNBUFFERED':'1'},stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,bufsize=1)
            children.append((name,child));threading.Thread(target=log,args=(name,child.stdout),daemon=True).start()
            listen_port=int(port if index==0 else gateway_port)
            host=extra.get('CG_GATEWAY_BIND_HOST',extra.get('CG_CONTROLLER_GATEWAY_HOST','127.0.0.1'))
            deadline=time.monotonic()+10
            while time.monotonic()<deadline:
                if child.poll() is not None:raise RuntimeError(f'{name} 启动失败，端口可能被占用；请检查上方组件日志')
                try:
                    with socket.create_connection((((('127.0.0.1' if host=='0.0.0.0' else '::1' if host=='::' else host)) if index else '127.0.0.1'),listen_port),timeout=.2):break
                except OSError:time.sleep(.1)
            else:raise RuntimeError(f'{name} 启动超时，请运行 inspect 检查配置')
            print(f'{display_label(name)} 已就绪',flush=True)
        if env.get('CG_JOINT_CONSOLE')!='1':
            from domain_display import describe,render
            render(kind,describe(kind,Path(sys.argv[1]).parent,cfg),startup=True)
        if kind=='server' and (sys.stdin.isatty() or env.get('CG_JOINT_CONSOLE')=='1'):threading.Thread(target=server_console,daemon=True).start()
        while not stopping:
            for name,child in children:
                if child.poll() is not None:raise RuntimeError(f'{name} exited with status {child.returncode}')
            time.sleep(0.2)
    except (OSError,RuntimeError,ValueError) as error:
        if env.get('CG_HEALTH_DIAGNOSTICS')=='1':
            import traceback
            traceback.print_exc()
        print(f'启动或运行失败：{error}',file=sys.stderr,flush=True)
        raise SystemExit(1)
    finally:
        for _,child in reversed(children):
            if child.poll() is None:child.terminate()
        for _,child in reversed(children):
            try:child.wait(timeout=5)
            except subprocess.TimeoutExpired:child.kill();child.wait()
        if admin_endpoint is not None:admin_endpoint.close()

if __name__=='__main__':raise SystemExit('use start_server.py or start_controller.py')
