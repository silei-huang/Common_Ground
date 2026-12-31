"""Interactive wrapper around the existing three-party authorization wizard."""
import os, secrets, subprocess, sys
from pathlib import Path
from runtime_paths import server_executable
ROOT=Path(__file__).resolve().parent.parent
WIZARD=ROOT/'controller/authorization_wizard.py'

def public_json(path):
    import json
    with open(path,'rb') as source:data=source.read(65537)
    if len(data)>65536:raise ValueError('授权文件过大')
    return json.loads(data)

def choose(title,save=False):
    try:
        import tkinter as tk
        from tkinter import filedialog
        root=tk.Tk();root.withdraw();root.attributes('-topmost',True)
        path=(filedialog.asksaveasfilename(title=title,defaultextension='.json') if save else filedialog.askopenfilename(title=title))
        root.destroy()
        if not path:raise ValueError('未选择文件，操作已取消')
        return path
    except Exception as error:raise ValueError('文件选择器不可用或已取消；可使用 --input/--output 参数') from error

def confirm(text,yes):
    print(text)
    if not yes and input('确认继续？输入 yes：').strip()!='yes':raise ValueError('操作已取消')

def run(kind,action,dest,args):
    from platform_support.lifecycle import component_roots,lifecycle_gates
    with lifecycle_gates(component_roots(dest)):
        return _run(kind,action,dest,args)

def _run(kind,action,dest,args):
    def wizard(*values):subprocess.run([sys.executable,str(WIZARD),*map(str,values)],cwd=ROOT,check=True)
    def generate(private,*values):
        try:wizard(*values)
        except BaseException:
            # These are random, newly allocated files in our own private directory.
            Path(private).unlink(missing_ok=True)
            raise
    source=lambda title: str(args.input or choose(title))
    output=lambda title: str(args.output or choose(title,True))
    if kind in ('server','controller') and action=='revoke':
        from cg_cli import read_private
        selected=Path(source('选择本域授权目录中的授权文件'))
        directory=(dest/'packages').resolve()
        if selected.parent.resolve()!=directory or selected.is_symlink():raise ValueError('请选择本域授权目录中的普通文件')
        item=public_json(selected) if kind=='server' else read_private(selected)
        pair=item.get('pair_id')
        if not isinstance(pair,str) or not pair or len(pair)>256:raise ValueError('授权文件无效')
        confirm('即将撤销这项授权，已开始的对局不会因此停止。',args.yes)
        cfg=read_private(dest/'start.json')
        if kind=='server':
            binary=server_executable(ROOT)
            if Path(cfg['admin_socket']).exists():
                if os.name!='nt' and Path(cfg['admin_socket']).is_socket():
                    subprocess.run([str(binary),'auth-revoke-live',cfg['admin_socket'],pair],check=True)
                else:
                    from admin_endpoint import admin_request
                    result=admin_request(cfg['admin_socket'],{'type':'revoke','pair_id':pair})
                    if result.get('type')!='revocation_confirmed':raise ValueError('Server 拒绝在线撤销')
            else:subprocess.run([str(binary),'auth-revoke',cfg['server_id'],cfg['ledger'],pair],check=True)
        else:
            env={**os.environ,'CG_CONTROLLER_CONFIG':cfg['controller_config'],'CG_CONTROLLER_BIND_PORT':str(cfg['controller_port'])}
            subprocess.run([sys.executable,str(ROOT/'controller/revoke_pair.py'),pair],env=env,check=True)
    elif kind=='server' and action=='authorize':
        registration=source('选择 A 提供的注册文件');wizard('inspect',registration);confirm('请确认配对与服务器信息。批准后将写入本地账本。',args.yes)
        wizard('server-install',__import__('json').loads((dest/'start.json').read_text())['server_id'],dest/'ledger.json',registration,dest/'packages')
    elif kind=='controller' and action=='authorize':
        import json
        from cg_cli import read_private
        request=source('选择 A 提供的申请文件');item=public_json(request);config=read_private(dest/'controller.json')
        server=config.get('servers',{}).get(item.get('server_id'))
        if not server or server.get('battle_url')!=item.get('server_url'):raise ValueError('申请中的 服务器 与本控制端配置不一致；请先核对 服务器 连接资料')
        wizard('inspect',request);confirm('请核对申请信息；B 私钥仅保存在本控制端。',args.yes)
        package=dest/'packages'/('pair-'+secrets.token_hex(12)+'.json');response=output('保存发给申请人的应答文件');generate(package,'b-approve',request,package,response);print('请将应答文件交给申请人：',response)
    elif kind=='launcher' and action=='request':
        from platform_support.secure_files import ensure_private_directory,ensure_private_tree
        info=source('选择 服务器 提供的公开信息');wizard('inspect',info);confirm('请核对服务器信息；A 私钥只保存在本机。',args.yes)
        ensure_private_tree(dest);ensure_private_directory(dest);draft=dest/('draft-'+secrets.token_hex(12)+'.json');request=output('保存发给控制端的申请文件');generate(draft,'a-request',info,draft,request);print('本机私有草稿：',draft,'；请将申请文件交给控制端：',request)
    elif kind=='launcher' and action=='complete':
        from platform_support.secure_files import ensure_private_directory,ensure_private_tree
        response=source('选择控制端提供的应答文件');draft=str(args.draft or choose('选择此前保存在本机的 A 私有草稿'));wizard('inspect',response);confirm('请核对应答并确认签名。',args.yes)
        ensure_private_tree(dest);ensure_private_directory(dest);package=dest/('authorization-'+secrets.token_hex(12)+'.json');registration=output('保存交给 服务器 的注册文件');generate(package,'a-sign',draft,response,package,registration);print('Launcher 使用的私有授权包：',package,'；只将公开注册文件交给 服务器：',registration)
    else:raise ValueError('不支持的授权操作')

def migrate_a(dest,args):
    from platform_support.lifecycle import component_roots,lifecycle_gates
    with lifecycle_gates(component_roots(dest)):
        return _migrate_a(dest,args)

def _migrate_a(dest,args):
    """Import only when old A key and both public signatures can be verified."""
    import base64,json,stat,struct
    from cryptography.hazmat.primitives import serialization
    from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey,Ed25519PublicKey
    from cryptography.exceptions import InvalidSignature
    registration=Path(args.input or choose('选择旧版双签名注册文件'))
    oldkey=Path(args.draft or choose('选择旧版 A 私钥文件'))
    info=Path(args.info or choose('选择可信 服务器 公开信息文件'))
    from platform_support.lifecycle import component_roots,lifecycle_gates
    with lifecycle_gates(component_roots(oldkey.parent)):
        from platform_support.secure_files import read_private_file,create_private_file,ensure_private_directory,ensure_private_tree
        raw=read_private_file(oldkey,65536)
        reg=public_json(registration);server=public_json(info)
        if server.get('schema')!=1 or server.get('server_id')!=reg.get('server_id') or not isinstance(server.get('server_url'),str):raise ValueError('服务器 信息与注册不符；请联系 服务器 管理者核对')
        def field(value):
            data=value.encode()
            if not 0<len(data)<=256:raise ValueError('注册标识无效')
            return len(data).to_bytes(4,'big')+data
        a=bytes(reg['a_public']);b=bytes(reg['b_public']);version=reg['version']
        if len(a)!=32 or len(b)!=32 or a==b or version!=1:raise ValueError('旧注册密钥或版本无效')
        message=b'CommonGround\0M5.4\0registration\0v1\0'+field(reg['pair_id'])+field(reg['server_id'])+struct.pack('>I',version)+a+b
        try:
            Ed25519PublicKey.from_public_bytes(a).verify(bytes(reg['a_signature']),message)
            Ed25519PublicKey.from_public_bytes(b).verify(bytes(reg['b_signature']),message)
        except (ValueError,InvalidSignature):raise ValueError('旧注册签名无效；请重新办理授权')
        key=serialization.load_der_private_key(raw,password=None)
        if not isinstance(key,Ed25519PrivateKey) or key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)!=a:raise ValueError('旧私钥与注册中的 A 公钥不匹配')
        confirm('已核验 A/B 注册签名及 A 私钥。将备份旧材料并生成本地 A 包；服务器 是否仍批准须由其账本决定。',args.yes)
        ensure_private_tree(dest);ensure_private_directory(dest)
        backup=dest/('migration-backup-'+secrets.token_hex(12));ensure_private_directory(backup)
        for data,name in ((raw,'old-a.pk8'),(registration.read_bytes(),'registration.json'),(info.read_bytes(),'server-info.json')):
            create_private_file(backup/name,data)
        package={'schema':1,'server_id':server['server_id'],'server_url':server['server_url'],'pair_id':reg['pair_id'],'a_public':a.hex(),'b_public':b.hex(),'private_pkcs8':base64.b64encode(raw).decode()}
        target=dest/('authorization-'+secrets.token_hex(12)+'.json')
        create_private_file(target,json.dumps(package,separators=(',',':')).encode())
        print('已保存 A 授权包：',target,'；原材料备份：',backup,'。若 服务器 未批准或已撤销，请联系 服务器 管理者。')

def migrate_controller(dest,args):
    from platform_support.lifecycle import component_roots,lifecycle_gates
    with lifecycle_gates(component_roots(dest)):
        return _migrate_controller(dest,args)

def _migrate_controller(dest,args):
    """Copy an existing B grant only after validating both registration signatures."""
    import json,stat,struct
    from cryptography.hazmat.primitives import serialization
    from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey,Ed25519PublicKey
    from cryptography.exceptions import InvalidSignature
    registration=Path(args.input or choose('选择旧版双签名注册文件'))
    old_config=Path(args.info or choose('选择旧版控制端配置文件'))
    from contextlib import ExitStack
    from platform_support.lifecycle import component_roots,lifecycle_gates
    with ExitStack() as stack:
        stack.enter_context(lifecycle_gates(component_roots(old_config.parent)))
        from platform_support.secure_files import read_private_file,create_private_file,ensure_private_directory
        def private(path):
            return read_private_file(path,16*1024*1024)
        reg=public_json(registration);cfg=json.loads(private(old_config));pair=reg['pair_id'];item=cfg['pairs'][pair]
        if item.get('enabled') is not True or item['server_id']!=reg['server_id'] or item['a_public'].lower()!=bytes(reg['a_public']).hex():raise ValueError('旧控制端配对与注册不一致或已禁用')
        state_file=Path(cfg['controller_state_file']); stack.enter_context(lifecycle_gates(component_roots(state_file.parent))); old_state=json.loads(private(state_file))
        if old_state.get('schema')!=1 or not isinstance(old_state.get('disabled'),dict):raise ValueError('旧授权状态无法验证，不能迁移')
        if pair in old_state['disabled']:raise ValueError('该授权已在旧控制端禁用，不能通过迁移恢复')
        a,b=bytes(reg['a_public']),bytes(reg['b_public']);version=reg['version']
        if len(a)!=32 or len(b)!=32 or a==b or version!=1:raise ValueError('旧注册密钥或版本无效')
        def field(v):
            raw=v.encode()
            if not 0<len(raw)<=256:raise ValueError('标识无效')
            return len(raw).to_bytes(4,'big')+raw
        message=b'CommonGround\0M5.4\0registration\0v1\0'+field(pair)+field(reg['server_id'])+struct.pack('>I',version)+a+b
        try:
            Ed25519PublicKey.from_public_bytes(a).verify(bytes(reg['a_signature']),message);Ed25519PublicKey.from_public_bytes(b).verify(bytes(reg['b_signature']),message)
        except (ValueError,InvalidSignature):raise ValueError('旧注册签名无效；请重新办理授权')
        bfile=Path(item['b_private_file']) if 'b_private_file' in item else None
        if bfile:stack.enter_context(lifecycle_gates(component_roots(bfile.parent)))
        raw=private(bfile) if bfile else bytes.fromhex(item['b_private_hex'])
        key=Ed25519PrivateKey.from_private_bytes(raw) if len(raw)==32 else serialization.load_pem_private_key(raw,password=None)
        if not isinstance(key,Ed25519PrivateKey) or key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)!=b:raise ValueError('旧 B 私钥与注册不匹配')
        rawkey=key.private_bytes(serialization.Encoding.Raw,serialization.PrivateFormat.Raw,serialization.NoEncryption())
        current=json.loads(private(dest/'controller.json'));new_state=json.loads(private(dest/'state.json'))
        if reg['server_id'] not in current['servers'] or pair in new_state.get('disabled',{}):raise ValueError('新控制端没有对应 服务器 或该配对已禁用')
        for path in (dest/'packages').glob('*.json'):
            other=json.loads(private(path))
            if other.get('pair_id')==pair or other.get('a_public')==a.hex() or other.get('b_private_hex')==rawkey.hex():raise ValueError('该配对或密钥已存在')
        confirm('已核验旧 B 密钥与双方签名。将备份材料并复制 B 包；不改变 服务器 批准或撤销。',args.yes)
        backup=dest/('migration-backup-'+secrets.token_hex(12));ensure_private_directory(backup)
        sources=[(old_config,'controller.json'),(state_file,'state.json'),(registration,'registration.json')]
        if bfile:sources.append((bfile,'b.key'))
        for source,name in sources:
            data=source.read_bytes() if source==registration else private(source)
            create_private_file(backup/name,data)
        package={'schema':1,'pair_id':pair,'server_id':reg['server_id'],'a_public':a.hex(),'b_private_hex':rawkey.hex()}
        target=dest/'packages'/('pair-'+secrets.token_hex(12)+'.json')
        create_private_file(target,json.dumps(package,separators=(',',':')).encode())
        print('已导入 B 包，备份保存于：',backup,'。需重启控制端；服务器 仍独立决定批准及撤销。')

def migrate_server(dest,args):
    from platform_support.lifecycle import component_roots,lifecycle_gates
    with lifecycle_gates(component_roots(dest)):
        return _migrate_server(dest,args)

def _migrate_server(dest,args):
    """Import an offline Server identity and its ledger without changing approval state."""
    import json,shutil,stat,tempfile
    from file_lock import lock_exclusive_nonblocking
    from cg_cli import read_private,write,validate_url
    from platform_support.secure_files import (open_private_lock,close_private_lock,read_private_file,
        create_private_file,ensure_private_directory,ensure_private_tree,make_private_directory)
    old_config=Path(args.input or choose('选择旧版 服务器 启动配置'))
    cfg=read_private(old_config);needed=('server_id','ledger','management_secret','battle_secret','gateway_access_secret')
    if any(not isinstance(cfg.get(k),str) for k in needed):raise ValueError('旧配置缺少账本或管理密钥路径，不能安全导入；请保留原资料并重新办理授权')
    if dest.exists():raise ValueError('新 服务器 配置目录已存在，不会覆盖现有账本')
    validate_url(args.battle_url);validate_url(args.management_url,management=True)
    ledger=Path(cfg['ledger']);lock=Path(str(ledger)+'.lock')
    try:lockfd,lockguard=open_private_lock(lock,create=False)
    except (OSError,ValueError):raise ValueError('旧账本锁文件不存在或不安全，无法验证 服务器 是否停机；不会复制账本')
    try:
        try:lock_exclusive_nonblocking(lockfd)
        except OSError:raise ValueError('旧 服务器 仍在使用账本；请先停止 服务器 再迁移')
        records=read_private(ledger)
        if records.get('schema')!=1 or records.get('server_id')!=cfg['server_id'] or not isinstance(records.get('registrations'),list):raise ValueError('旧账本无效或与 服务器 不匹配')
        for name in ('management_secret','battle_secret','gateway_access_secret'):
            read_private_file(Path(cfg[name]),65536)
        confirm('旧 服务器 已停机。将备份并复制原账本和密钥，保留所有批准及撤销状态；不会初始化新账本。',args.yes)
        old_directory=Path(cfg['package_directory']) if cfg.get('package_directory') else None
        if old_directory is not None:
            enabled=set()
            ledger_by_pair={record.get('pair_id'):record for record in records['registrations']}
            fields=('server_id','pair_id','version','a_public','b_public','a_signature','b_signature')
            if old_directory.is_dir():
                for path in old_directory.glob('*.json'):
                    try:
                        if path.is_symlink() or not path.is_file():raise ValueError('invalid package file')
                        item=public_json(path);pair=item['pair_id'];old=ledger_by_pair[pair]
                        if pair in enabled or any(item.get(k)!=old.get(k) for k in fields):raise ValueError('package mismatch')
                        enabled.add(pair)
                    except (OSError,ValueError,KeyError):raise ValueError('旧授权目录存在无效文件；请先核对，未迁移')
            missing=[record for record in records['registrations'] if record.get('server_approved') and not record.get('revoked') and record.get('pair_id') not in enabled]
            if missing:confirm(f'旧目录有 {len(missing)} 项已批准但未启用的授权。迁移将重新启用它们；已撤销授权不会恢复。',args.yes)
        ensure_private_tree(dest.parent);stage=make_private_directory(dest.parent,'.cg-migrate-')
        try:
            ensure_private_directory(stage/'packages');ensure_private_directory(stage/'backup')
            def copy(source,path):
                create_private_file(path,read_private_file(source,16*1024*1024))
            copy(old_config,stage/'backup/start.json');copy(ledger,stage/'backup/ledger.json');copy(ledger,stage/'ledger.json')
            mapping={'management_secret':'management.secret','battle_secret':'battle.secret','gateway_access_secret':'gateway-access.secret'}
            for key,name in mapping.items():copy(cfg[key],stage/'backup'/name);copy(cfg[key],stage/name)
            fields=('server_id','pair_id','version','a_public','b_public','a_signature','b_signature')
            seen=set()
            for item in records['registrations']:
                if item.get('server_id')!=cfg['server_id'] or not item.get('server_approved') or not isinstance(item.get('pair_id'),str) or item['pair_id'] in seen:raise ValueError('旧账本注册无效；未迁移')
                seen.add(item['pair_id']);write(stage/'packages'/('pair-'+secrets.token_hex(12)+'.json'),{k:item[k] for k in fields})
            def p(name):return str(dest/name)
            new={'schema':1,'server_id':cfg['server_id'],'ledger':p('ledger.json'),'admin_socket':p('admin.sock'),'management_secret':p('management.secret'),'battle_secret':p('battle.secret'),'gateway_access_secret':p('gateway-access.secret'),'package_directory':p('packages'),'server_port':cfg.get('server_port',9001),'gateway_port':cfg.get('gateway_port',9004),'capacity':cfg.get('capacity',2)}
            write(stage/'start.json',new);write(stage/'server-info.json',{'schema':1,'server_id':cfg['server_id'],'server_url':args.battle_url})
            write(stage/'controller-link.private.json',{'schema':1,'server_id':cfg['server_id'],'battle_url':args.battle_url,'management_url':args.management_url,'management_access':read_private_file(cfg['gateway_access_secret'],65536).decode()})
            os.rename(stage,dest)
        except BaseException:shutil.rmtree(stage,ignore_errors=True);raise
    finally:close_private_lock(lockfd,lockguard)
    print('已复制旧账本、授权和备份；原文件未改动。启用前请用 doctor 检查，旧 服务器 不应同时使用同一身份。')
