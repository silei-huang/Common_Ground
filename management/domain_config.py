"""Conservative, atomic single-domain listener configuration."""
import json,os,ipaddress,secrets
from file_lock import lock_exclusive_nonblocking
from domain_process import endpoint
from cg_cli import read_private
from platform_support.secure_files import close_private_lock, open_private_lock, replace_private_file, write_private_file

def configure(kind,dest,args):
    if kind not in ('server','controller'):raise ValueError('不支持的组件')
    if args.battle_url or args.management_url or args.server_link or args.allow_remote_management:
        raise ValueError('此入口暂不修改对接地址、身份或远程管理策略；未修改配置')
    path=dest/'start.json';data=read_private(path)
    fields=('server_port','gateway_port','management_gateway_port','gateway_host','management_gateway_host') if kind=='server' else ('controller_port','gateway_port','gateway_host')
    for key in ('server_port','controller_port','gateway_port','management_gateway_port','gateway_host','management_gateway_host'):
        if key not in fields and getattr(args,key,None) is not None:raise ValueError('不属于此组件的配置项')
    _,lock=endpoint(kind,dest)
    fd,guard=open_private_lock(lock)
    try:
        try:lock_exclusive_nonblocking(fd)
        except BlockingIOError:raise ValueError('请先停止组件')
        data=read_private(path)
        changes={k:getattr(args,k) for k in fields if getattr(args,k,None) is not None}
        if not changes:raise ValueError('请指定需要修改的监听配置项')
        if kind=='server' and 'management_gateway_port' not in data:data['management_gateway_port']=data['gateway_port']+2
        data.update(changes)
        ports=[data[k] for k in fields if k.endswith('_port') and k in data]
        if kind=='server' and 'management_gateway_port' not in data:ports.append(data['gateway_port']+2)
        if any(type(p)!=int or not 1<=p<=65535 for p in ports) or len(set(ports))!=len(ports):raise ValueError('端口无效或重复')
        for key in ('gateway_host','management_gateway_host'):
            if key in changes:
                host=changes[key]
                if host!='localhost':ipaddress.ip_address(host)
                if key=='management_gateway_host' and host not in ('localhost','127.0.0.1','::1') and not data.get('allow_remote_management'):raise ValueError('远程管理未启用')
        tmp=dest/('.configure-'+secrets.token_hex(16)+'.tmp');created=False
        try:
            write_private_file(tmp,json.dumps(data,ensure_ascii=False,indent=2).encode('utf-8'));created=True
            replace_private_file(tmp,path);created=False
        finally:
            if created:tmp.unlink(missing_ok=True)
        print('监听配置已更新；身份及授权数据未修改。对接地址不会自动变更，请核对其他组件配置。')
    finally:close_private_lock(fd,guard)
