#!/usr/bin/env python3
"""Human-oriented per-domain configuration; never reads the other domain's private keys."""
import argparse, asyncio, ipaddress, json, os, secrets, shutil, socket, stat, subprocess, sys, tempfile
from pathlib import Path
from runtime_paths import server_executable
from urllib.parse import urlsplit

ROOT=Path(__file__).resolve().parent.parent
sys.path.insert(0,str(ROOT))
from platform_support.secure_files import create_private_file, ensure_private_directory, ensure_private_tree, make_private_directory, read_private_file

def validate_url(value,management=False):
    url=urlsplit(value)
    if url.scheme not in ('ws','wss') or not url.hostname or url.username or url.password or url.fragment or url.query:
        raise ValueError('连接地址必须是无凭据的 ws:// 或 wss:// 地址')
    if management and url.scheme=='ws' and url.hostname not in ('localhost','127.0.0.1','::1'):
        raise ValueError('非本机管理连接必须使用经过验证的 wss://')

def write(path, value):
    data=value if isinstance(value,str) else json.dumps(value,ensure_ascii=False,indent=2)
    create_private_file(path,data.encode('utf-8'))

def read_private(path):
    try:data=read_private_file(path,16*1024*1024)
    except ValueError as error:
        if str(error)=='private file too large':raise ValueError('配置文件过大') from error
        raise ValueError('文件权限不安全，请使用仅所有者可读取的普通文件') from error
    return json.loads(data)

def legacy_summary():
    base=Path.home()/'.common-ground-dev'
    if not base.is_dir():return None
    summary={'server_start':(base/'server-start.json').is_file(),'controller_start':(base/'controller-start.json').is_file(),'old_a_key':(base/'a.pk8').is_file(),'registration':(base/'registration.json').is_file(),'ledger':(base/'server-ledger.json').is_file()}
    try:
        server=json.loads((base/'server-start.json').read_text());ledger=json.loads((base/'server-ledger.json').read_text());control=json.loads((base/'controller.json').read_text())
        approved={r['pair_id'] for r in ledger.get('registrations',[]) if r.get('server_approved') and not r.get('revoked')}
        pairs=set(control.get('pairs',{}));directory=Path(server.get('package_directory','/nonexistent'));enabled=set()
        if directory.is_dir() and directory.resolve().is_relative_to(base.resolve()):
            for index,path in enumerate(directory.glob('*.json')):
                if index>=4096:break
                try:
                    info=os.lstat(path)
                    if not stat.S_ISREG(info.st_mode) or info.st_size>65536:continue
                    enabled.add(json.loads(path.read_text())['pair_id'])
                except (OSError,ValueError,KeyError):pass
        summary.update({'controller_pair_count':len(pairs),'approved_pair_count':len(approved),'controller_pairs_missing_server_package':len((pairs&approved)-enabled)})
    except (OSError,ValueError,KeyError,TypeError):summary['inspection']='incomplete'
    return summary

def diagnose(kind,dest,data,network=False):
    issues=[];directory=dest/'packages';packages=[];package_items={};seen_keys=set()
    def check_secret(path):
        try:
            if len(read_private_file(path,4096))<32:raise ValueError()
        except (OSError,ValueError):issues.append('运行密钥缺失或权限不安全；请恢复本域受保护文件')
    if not directory.is_dir():issues.append('授权目录缺失；请检查配置并恢复目录')
    else:
        for path in sorted(directory.glob('*.json')):
            try:
                st=os.lstat(path)
                if not stat.S_ISREG(st.st_mode) or st.st_size>65536 or len(packages)>=4096:raise ValueError('not a regular file, too large or too many packages')
                if kind=='controller':item=json.loads(read_private_file(path,65536))
                else:
                    with open(path) as f:item=json.load(f)
                if not isinstance(item,dict) or not isinstance(item.get('pair_id'),str):raise ValueError('invalid package')
                if item['pair_id'] in packages:raise ValueError('duplicate package')
                if kind=='controller':
                    from cryptography.hazmat.primitives import serialization
                    from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey,Ed25519PublicKey
                    if set(item)!={'schema','pair_id','server_id','a_public','b_private_hex'} or item['schema']!=1:raise ValueError('invalid package schema')
                    a=bytes.fromhex(item['a_public']);private=Ed25519PrivateKey.from_private_bytes(bytes.fromhex(item['b_private_hex']))
                    Ed25519PublicKey.from_public_bytes(a)
                    b=private.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
                    if a==b or a in seen_keys or b in seen_keys:raise ValueError('duplicate key')
                    seen_keys.update((a,b))
                packages.append(item['pair_id'])
                package_items[item['pair_id']]=item
            except (OSError,ValueError,TypeError,KeyError,json.JSONDecodeError):issues.append('授权目录存在损坏、重复或权限不安全的文件；请检查本域文件')
    if kind=='server':
        for field in ('management_secret','battle_secret','gateway_access_secret'):
            if field in data:check_secret(data[field])
            else:issues.append('服务器 配置缺失运行密钥路径')
        if not (server_executable(ROOT)).is_file():issues.append('服务器 程序缺失；请运行 cargo build --manifest-path server/Cargo.toml')
        try:
            ledger=read_private(dest/'ledger.json');records={x['pair_id']:x for x in ledger['registrations']}
            if len(records)!=len(ledger['registrations']):raise ValueError('duplicate ledger entries')
            if ledger['server_id']!=data['server_id']:raise ValueError('server mismatch')
            if any(p not in records for p in packages):issues.append('授权目录包含未在账本批准的配对；请由 服务器 管理者审核')
            online=set(ledger.get('online_pairs',[]))
            if any(record.get('server_approved') and not record.get('revoked') and pair not in packages and pair not in online for pair,record in records.items()):issues.append('账本中有已批准授权未在包目录启用；请由 服务器 管理者核对并安全导入')
            if any(records[p].get('revoked') for p in packages if p in records):issues.append('目录包含已撤销授权；旧文件不会恢复该授权')
            fields=('server_id','pair_id','version','a_public','b_public','a_signature','b_signature')
            if any(any(package_items[p].get(k)!=records[p].get(k) for k in fields) for p in packages if p in records):issues.append('授权文件与账本不一致；请由 服务器 管理者核对')
            from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey
            def verify_record(record):
                def field(value):
                    raw=value.encode('utf8')
                    if not 0<len(raw)<=256:raise ValueError()
                    return len(raw).to_bytes(4,'big')+raw
                a=bytes(record['a_public']);b=bytes(record['b_public']);version=record['version']
                if len(a)!=32 or len(b)!=32 or a==b or type(version)!=int or version<=0:raise ValueError()
                message=b'CommonGround\0M5.4\0registration\0v1\0'+field(record['pair_id'])+field(record['server_id'])+version.to_bytes(4,'big')+a+b
                Ed25519PublicKey.from_public_bytes(a).verify(bytes(record['a_signature']),message)
                Ed25519PublicKey.from_public_bytes(b).verify(bytes(record['b_signature']),message)
            try:
                for record in records.values():verify_record(record)
            except Exception:issues.append('账本注册签名无效；请恢复可信账本，不要重新初始化')
        except (OSError,ValueError,KeyError,TypeError,json.JSONDecodeError):issues.append('账本缺失、损坏或权限不安全；请恢复原账本，勿重新初始化')
    connectivity=[];connection_details=[]
    if kind!='server':
        try:
            config=read_private(dest/'controller.json');state=read_private(dest/'state.json')
            if not config.get('servers') or state.get('schema')!=1:raise ValueError('invalid')
            if any(item.get('server_id') not in config['servers'] for item in package_items.values()):issues.append('授权包引用未知 服务器；请核对控制端对接资料')
            for field in ('controller_gateway_secret_file','controller_admin_secret_file'):
                check_secret(config[field])
            for server in config['servers'].values():check_secret(server['management_access_file'])
            if network:
                import asyncio
                from aiohttp import ClientSession,ClientTimeout
                from local_route import local_environment,effective_url
                route_env={**local_environment(dest),**os.environ}
                async def probe(key,server):
                    try:
                        url=effective_url(key,server['management_url'],route_env)
                        validate_url(url,management=True)
                        secret=read_private_file(server['management_access_file'],4096).decode('ascii').strip()
                        async with ClientSession(timeout=ClientTimeout(total=2)) as session:
                            async with session.ws_connect(url,headers={'Authorization':'Bearer '+secret}) as ws:
                                await ws.send_json({'type':'server_info'});response=await asyncio.wait_for(ws.receive_json(),timeout=2)
                                return 'verified' if isinstance(response,dict) and response.get('type')=='server_info' else 'unexpected_response'
                    except asyncio.TimeoutError:return 'timeout'
                    except __import__('aiohttp').WSServerHandshakeError as exc:return 'authentication_rejected' if exc.status in (401,403) else f'handshake_http_{exc.status}'
                    except __import__('aiohttp').ClientConnectorError:return 'connection_failed'
                    except (ValueError, OSError):return 'configuration_or_io_error'
                    except Exception:return 'protocol_error'
                connection_details=[{'server_id':key,'result':asyncio.run(probe(key,server))} for key,server in config['servers'].items()]
                connectivity=[item['result']=='verified' for item in connection_details]
                if not all(connectivity):issues.append('无法验证一个或多个 服务器 管理连接；请根据探测结果检查地址、认证或服务状态')
        except (OSError,ValueError,KeyError,TypeError,json.JSONDecodeError):issues.append('控制端状态或 服务器 连接配置缺失；请检查受保护的连接资料')
    ports=(data.get('server_port',9001),data.get('gateway_port',9004)) if kind=='server' else (data.get('controller_port',9002),data.get('gateway_port',9003))
    listening=[]
    gateway_host=os.environ.get('CG_SERVER_GATEWAY_HOST' if kind=='server' else 'CG_CONTROLLER_GATEWAY_HOST',data.get('gateway_host','127.0.0.1'))
    gateway_probe='127.0.0.1' if gateway_host=='0.0.0.0' else '::1' if gateway_host=='::' else gateway_host
    for index,port in enumerate(ports):
        try:
            with socket.create_connection((gateway_probe if index else '127.0.0.1',int(port)),timeout=.2):listening.append(True)
        except (OSError,ValueError):listening.append(False)
    legacy=legacy_summary()
    if legacy:
        issues.append('发现旧版配置；未自动导入，请核对旧账本和授权材料')
        if legacy.get('controller_pairs_missing_server_package'):issues.append('旧环境有已批准配对未放入 服务器 授权目录；请由管理员安全迁移或核对安装')
    return {'schema':1,'domain':kind,'configuration':'ready','package_count':len(packages),'ports':list(ports),'listening':listening,'server_connectivity':connectivity,'connection_details':connection_details,'legacy':legacy,'issues':issues}

def setup(kind, dest, args):
    from platform_support.lifecycle import component_roots,lifecycle_gates
    with lifecycle_gates(component_roots(dest)):
        return _setup(kind,dest,args)

def _setup(kind, dest, args):
    if kind=='server':
        host=args.gateway_host or '127.0.0.1'
        try:local=host.lower()=='localhost' or ipaddress.ip_address(host).is_loopback
        except ValueError:local=False
        if not args.battle_url and not local:raise ValueError('对外 网关 必须明确指定客户端可达的 --battle-url')
        gateway_port=args.gateway_port or 9602;management_port=args.management_gateway_port or gateway_port+1
        if any(not 1<=p<=65535 for p in (args.server_port,gateway_port,management_port)) or len({args.server_port,gateway_port,management_port})!=3:raise ValueError('服务器 端口无效或重复')
        if not args.battle_url:args.battle_url=f'ws://localhost:{gateway_port}/battle'
        management_host=args.management_gateway_host or '127.0.0.1'
        try:management_local=ipaddress.ip_address(management_host).is_loopback
        except ValueError:management_local=management_host.lower()=='localhost'
        if not management_local and not args.allow_remote_management:raise ValueError('远程管理监听需要 --allow-remote-management')
        if not management_local and not args.management_url:raise ValueError('远程管理监听需要明确指定受信 WSS --management-url')
        local_host='[::1]' if management_host=='::1' else '127.0.0.1'
        if not args.management_url:args.management_url=f'ws://{local_host}:{management_port}/management'
    if dest.exists():raise ValueError('配置目录已存在；为保护现有身份和账本，不会覆盖。请运行 inspect。')
    ensure_private_tree(dest.parent)
    stage=make_private_directory(dest.parent,'.cg-setup-')
    def p(name):return str(dest/name)
    try:
        ensure_private_directory(stage/'packages')
        if kind=='server':
            validate_url(args.battle_url);validate_url(args.management_url,management=True)
            binary=server_executable(ROOT)
            if not binary.is_file():raise ValueError('缺少服务端程序，请先运行 cargo build --manifest-path server/Cargo.toml')
            server_id='server-'+secrets.token_hex(16)
            for name in ('management.secret','battle.secret','gateway-access.secret'):write(stage/name,secrets.token_hex(32))
            subprocess.run([str(binary),'auth-init',server_id,str(stage/'ledger.json')],check=True,stdout=subprocess.DEVNULL)
            cfg={'schema':1,'server_id':server_id,'ledger':p('ledger.json'),'admin_socket':p('admin.sock'),'management_secret':p('management.secret'),'battle_secret':p('battle.secret'),'gateway_access_secret':p('gateway-access.secret'),'package_directory':p('packages'),'server_port':args.server_port,'gateway_port':args.gateway_port or 9602,'gateway_host':args.gateway_host or '127.0.0.1','management_gateway_port':args.management_gateway_port or (args.gateway_port or 9602)+1,'management_gateway_host':args.management_gateway_host or '127.0.0.1','allow_remote_management':args.allow_remote_management,'capacity':2}
            info={'schema':1,'server_id':server_id,'server_url':args.battle_url}
            link={'schema':1,'server_id':server_id,'battle_url':args.battle_url,'management_url':args.management_url,'management_access':(stage/'gateway-access.secret').read_text()}
            write(stage/'server-info.json',info);write(stage/'controller-link.private.json',link)
        else:
            if not args.server_link:
                if not sys.stdin.isatty():raise ValueError('请在交互终端选择 服务器 管理者提供的受保护连接文件，或使用 --server-link。')
                from cg_authorize import choose
                args.server_link=Path(choose('选择 服务器 管理者提供的受保护连接文件'))
            link=read_private(args.server_link)
            if set(link)!={'schema','server_id','battle_url','management_url','management_access'} or link['schema']!=1 or not isinstance(link['management_access'],str) or len(link['management_access'])<32:raise ValueError('服务器 连接文件格式无效')
            validate_url(link['battle_url']);validate_url(link['management_url'],management=True)
            for name in ('gateway.secret','admin.secret'):write(stage/name,secrets.token_hex(32))
            write(stage/'server-access.secret',link['management_access']);write(stage/'state.json',{'schema':1,'disabled':{}})
            control={'controller_gateway_secret_file':p('gateway.secret'),'controller_admin_secret_file':p('admin.secret'),'controller_state_file':p('state.json'),'pairs_directory':p('packages'),'servers':{link['server_id']:{'management_url':link['management_url'],'management_access_file':p('server-access.secret'),'battle_url':link['battle_url']}}}
            write(stage/'controller.json',control)
            cfg={'schema':1,'controller_config':p('controller.json'),'gateway_secret':p('gateway.secret'),'controller_port':args.controller_port,'gateway_port':args.gateway_port or 9605,'gateway_host':args.gateway_host or '127.0.0.1'}
        write(stage/'start.json',cfg)
        os.rename(stage,dest)
    except BaseException:
        shutil.rmtree(stage,ignore_errors=True);raise
    print('配置完成。',dest)
    if kind=='server':print('公开介绍 server-info.json 交给申请人；controller-link.private.json 仅通过受保护渠道交给控制端管理者。')
    else:print('请将批准的 B 授权包放入 packages 目录。')

def main():
    parser=argparse.ArgumentParser(prog='./cg-server / ./cg-controller', description='Common Ground 命令行管理', formatter_class=argparse.RawDescriptionHelpFormatter, epilog='命令说明：\n  setup       安装依赖并初始化配置\n  update      更新源码并重新构建\n  start       启动服务\n  stop        停止服务\n  status      查看运行状态\n  version     查看版本\n  inspect     检查配置及诊断信息\n  configure   更新配置\n  authorize   处理授权\n  request     创建授权申请\n  complete    完成授权流程\n  migrate     迁移旧配置\n  revoke      撤销授权');parser.add_argument('kind',choices=('server','controller','launcher'));parser.add_argument('action',choices=('setup','update','start','stop','status','version','inspect','configure','authorize','request','complete','migrate','revoke'))
    parser.add_argument('--info',type=Path);parser.add_argument('--input',type=Path);parser.add_argument('--output',type=Path);parser.add_argument('--draft',type=Path);parser.add_argument('--yes',action='store_true');parser.add_argument('--json',action='store_true');parser.add_argument('--data-dir',type=Path);parser.add_argument('--server-link',type=Path);parser.add_argument('--battle-url');parser.add_argument('--management-url')
    parser.add_argument('--server-port',type=int,default=None);parser.add_argument('--controller-port',type=int,default=None);parser.add_argument('--gateway-port',type=int);parser.add_argument('--management-gateway-port',type=int);parser.add_argument('--management-gateway-host');parser.add_argument('--gateway-host',help='网关 监听地址（默认仅本机）');parser.add_argument('--allow-remote-management',action='store_true',help='允许远程控制端管理连接，需使用受控网络和安全传输')
    args=parser.parse_args();dest=(args.data_dir or Path.home()/'.common-ground'/args.kind).expanduser().absolute()
    try:
        if args.action=='version':
            from versioning import version_info
            report=version_info(args.kind)
            print(json.dumps(report,ensure_ascii=False) if args.json else (report['build_version'] if report['build_verified'] else report['version']))
            return
        if args.action=='migrate':
            args.server_port=args.server_port or 9601;args.controller_port=args.controller_port or 9604
            if not args.battle_url:args.battle_url='ws://localhost:9004/battle'
            if not args.management_url:args.management_url='ws://127.0.0.1:9006/management'
            if args.kind=='launcher':
                from cg_authorize import migrate_a
                migrate_a(dest,args);return
            if args.kind=='controller':
                from cg_authorize import migrate_controller
                migrate_controller(dest,args);return
            from cg_authorize import migrate_server
            migrate_server(dest,args);return
        if args.action in ('authorize','request','complete','revoke'):
            from cg_authorize import run
            run(args.kind,args.action,dest,args);return
        if args.action=='setup':
            args.server_port=args.server_port or 9601;args.controller_port=args.controller_port or 9604
            from component_build import prepare
            if os.environ.get('CG_SETUP_PREPARED')!='1':prepare(args.kind)
            if Path.home().joinpath('.common-ground-dev').exists() and not args.yes:
                print('发现旧版配置。新设置会创建独立身份，不会自动导入原有授权；如需保留原身份请使用 migrate。')
                if not sys.stdin.isatty() or input('确认创建独立新身份？输入 yes：').strip()!='yes':raise ValueError('已取消；原配置未改变')
            setup(args.kind,dest,args);return
        if args.action=='stop':
            from domain_process import stop_component
            print(stop_component(args.kind,dest));return
        if args.action=='update':
            from domain_process import request
            from component_build import update_source,prepare
            if request(args.kind,dest,'status'):raise ValueError('请先停止组件')
            update_source();prepare(args.kind);return
        if args.action=='configure':
            from domain_config import configure
            configure(args.kind,dest,args);return
        cfg=dest/'start.json'
        if not cfg.exists():
            if args.action in ('inspect','status'):
                issues=['尚未配置，请先运行 ./cg-'+args.kind+' setup']
                legacy=legacy_summary()
                if legacy:
                    issues.append('发现旧版配置；未自动导入，请先备份并使用 migrate')
                    if legacy.get('controller_pairs_missing_server_package'):issues.append('旧环境有已批准配对未放入 服务器 授权目录；请由管理员安全迁移或核对安装')
                report={'schema':1,'domain':args.kind,'configuration':'missing','legacy':legacy,'issues':issues}
                if args.json:print(json.dumps(report,ensure_ascii=False))
                else:
                    for issue in issues:print(issue)
                return
            raise ValueError('尚未配置。请先运行 ./cg-'+args.kind+' setup。')
        data=read_private(cfg)
        if data.get('schema')!=1:raise ValueError('配置版本无效，请先检查旧版配置；不会自动迁移。')
        if args.action=='start':
            from versioning import require_builds
            require_builds(args.kind)
            if args.gateway_host:os.environ['CG_SERVER_GATEWAY_HOST' if args.kind=='server' else 'CG_CONTROLLER_GATEWAY_HOST']=args.gateway_host
            if args.kind=='server' and args.allow_remote_management:os.environ['CG_GATEWAY_MANAGEMENT_REMOTE']='1'
            if args.kind=='server' and args.management_gateway_host:os.environ['CG_GATEWAY_MANAGEMENT_HOST']=args.management_gateway_host
            if args.kind=='server' and args.management_gateway_port:os.environ['CG_GATEWAY_MANAGEMENT_PORT']=str(args.management_gateway_port)
            report=diagnose(args.kind,dest,data)
            if any(any(word in issue for word in ('缺失','损坏','不一致','无效','未在账本批准','未在包目录启用')) for issue in report['issues']):raise ValueError('配置检查发现问题，请先运行 ./cg-'+args.kind+' inspect。')
            if any(report['listening']):raise ValueError('端口已有程序监听；请先确认对应进程或检查端口占用。')
            from domain_process import serve
            from domain_display import describe
            serve(args.kind,dest,[sys.executable,str(ROOT/'management'/('start_'+args.kind+'.py')),str(cfg)],runtime=describe(args.kind,dest,data))
            return
        report=diagnose(args.kind,dest,data,network=args.action in ('inspect','status'))
        from domain_process import request
        from domain_display import describe,render
        response=request(args.kind,dest,'status')
        report['managed_process']=json.loads(response) if response else None
        report.update(describe(args.kind,dest,data))
        report['running']=bool(response)
        if response and report['managed_process'].get('runtime'):report.update(report['managed_process']['runtime'])
        if args.json:print(json.dumps(report,ensure_ascii=False));return
        render(args.kind,report)
        print('配置版本：1；授权文件数：',report['package_count'])
        for issue in report['issues']:print('需处理：',issue)
        if args.action=='inspect':print('检查为只读操作；监听状态不代表身份或服务健康已验证。')
    except (OSError,ValueError,KeyError,EOFError,subprocess.CalledProcessError,json.JSONDecodeError) as e:
        if os.environ.get('CG_DEPLOYMENT_DIAGNOSTICS')=='1':
            import traceback
            traceback.print_exc()
        print('操作未完成：',str(e),file=sys.stderr);raise SystemExit(1)
if __name__=='__main__':
    from console_io import configure_console_output
    configure_console_output()
    main()
