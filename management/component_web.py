"""Independent Web lifecycle, configuration and inspection."""
import argparse, json, os, secrets, socket, sys
from pathlib import Path
from urllib.parse import urlsplit
from versioning import version_info
from domain_process import request,serve
from startup_timing import mark
from platform_support.secure_files import ensure_private_directory, ensure_private_tree, replace_private_file, write_private_file
ROOT=Path(__file__).resolve().parent.parent
DIR=Path.home()/'.common-ground'/'web'
CFG=DIR/'config.json'

def validate(host,port,url):
    if not isinstance(host,str) or not host or any(c.isspace() for c in host):raise ValueError('网页客户端 主机地址无效')
    if not isinstance(port,int) or not 1<=port<=65535:raise ValueError('网页客户端 端口无效')
    if url:
        u=urlsplit(url)
        if u.scheme not in ('http','https') or not u.hostname or u.username or u.password or u.path not in ('','/') or u.query or u.fragment:raise ValueError('控制端 URL 无效')

def config():
    if not CFG.exists():return {'host':'127.0.0.1','port':9606,'controller_url':None}
    if CFG.is_symlink():raise ValueError('网页客户端 配置不能是符号链接')
    data=json.loads(CFG.read_text());validate(data['host'],data['port'],data.get('controller_url'));return data

def save(data):
    from platform_support.lifecycle import component_roots,lifecycle_gates
    with lifecycle_gates(component_roots(DIR)):
        return _save(data)

def _save(data):
    ensure_private_tree(DIR);ensure_private_directory(DIR)
    if CFG.exists() and CFG.is_symlink():raise ValueError('网页客户端 配置不能是符号链接')
    tmp=DIR/('.config-'+secrets.token_hex(16)+'.tmp');created=False
    try:
        write_private_file(tmp,json.dumps(data,ensure_ascii=False,indent=2).encode('utf8'));created=True
        replace_private_file(tmp,CFG);created=False
    finally:
        if created:tmp.unlink(missing_ok=True)

def main():
    p=argparse.ArgumentParser(prog='./cg-web', description='Common Ground 命令行管理', formatter_class=argparse.RawDescriptionHelpFormatter, epilog='命令说明：\n  setup       安装依赖并初始化配置\n  update      更新源码并重新构建\n  start       启动服务\n  stop        停止服务\n  status      查看运行状态\n  version     查看版本\n  inspect     检查配置及诊断信息\n  configure   更新配置')
    p.add_argument('action',choices=('setup','update','start','stop','status','version','inspect','configure'))
    p.add_argument('--host');p.add_argument('--port',type=int);p.add_argument('--controller-url');p.add_argument('--json',action='store_true')
    a=p.parse_args()
    if a.action=='version':
        result=version_info('web');print(json.dumps(result,ensure_ascii=False) if a.json else (result['build_version'] if result['build_verified'] else result['version']));return
    if a.action in ('setup','update'):
        from component_build import prepare,update_source,optional
        if a.action=='update':update_source()
        prepare('web')
        if a.action=='setup':optional('git','Git',sys.stdin.isatty())
        if a.action=='setup' and not CFG.exists():save(config())
        return
    if a.action=='stop':
        from domain_process import stop_component
        print(stop_component('web',DIR));return
    current=config()
    if a.action=='configure':
        if request('web',DIR,'status') is not None:raise SystemExit('请先停止独立 网页客户端 服务')
        current.update({key:value for key,value in (('host',a.host),('port',a.port),('controller_url',a.controller_url)) if value is not None})
        validate(current['host'],current['port'],current.get('controller_url'));save(current)
        print('网页客户端 配置已更新');return
    if a.action=='start':
        from versioning import require_builds
        mark('web.verify_build_begin')
        require_builds('web')
        mark('web.verify_build_end')
        current.update({key:value for key,value in (('host',a.host),('port',a.port),('controller_url',a.controller_url)) if value is not None})
        validate(current['host'],current['port'],current.get('controller_url'))
        command=[sys.executable,str(ROOT/'management/web_server.py'),'--host',current['host'],'--port',str(current['port'])]
        if current.get('controller_url'):command+=['--controller-url',current['controller_url']]
        mark('web.supervisor_begin')
        serve('web',DIR,command,runtime=current);return
    result={'component':'web','built':(ROOT/'client/dist/index.html').is_file(),'configuration':current}
    if a.action=='status':
        result['process']=json.loads(request('web',DIR,'status') or 'null')
        result['running']=result['process'] is not None
        result['runtime']=result['process'].get('runtime') if result['process'] else None
    if a.json:print(json.dumps(result,ensure_ascii=False))
    else:
        effective=result.get('runtime') or current
        print('Common Ground · 网页客户端\n版本：'+version_info('web')['version'])
        print('管理进程：'+('运行中' if result.get('running') else '未运行或未查询'))
        print(f"网页客户端监听配置：{effective['host']}:{effective['port']}")
        print('网页客户端 访问地址：http://'+('localhost' if effective['host'] in ('0.0.0.0','127.0.0.1','::') else effective['host'])+':'+str(effective['port']))
        print('控制端目标：'+str(effective.get('controller_url') or '客户端默认 localhost:9605（远程部署请显式配置）'))
        print('客户端构建：'+('存在' if result['built'] else '缺失'))
        print('详细诊断：./cg-web inspect --json')
if __name__=='__main__':
    try:main()
    except (ValueError,OSError,RuntimeError) as exc:raise SystemExit(f'操作未完成：{exc}')
