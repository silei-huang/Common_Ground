"""Safe domain status fields; no credential material is rendered."""
import json,os,socket,unicodedata
from pathlib import Path
from versioning import project_version

def listening(host,port):
    try:
        with socket.create_connection(('127.0.0.1' if host=='0.0.0.0' else '::1' if host=='::' else host,int(port)),timeout=.3):return True
    except OSError:return False

def describe(kind,directory,cfg):
    if kind=='server':
        gp=cfg.get('gateway_port',9004)
        specs=[('Server',cfg.get('bind_host','127.0.0.1'),cfg.get('server_port',9001)),('Server Gateway',os.getenv('CG_SERVER_GATEWAY_HOST',cfg.get('gateway_host','127.0.0.1')),gp),('Server Management',os.getenv('CG_GATEWAY_MANAGEMENT_HOST',cfg.get('management_gateway_host','127.0.0.1')),int(os.getenv('CG_GATEWAY_MANAGEMENT_PORT',cfg.get('management_gateway_port',gp+2))))]
        urls={}
        try:urls['Battle']=json.loads((directory/'server-info.json').read_text())['server_url']
        except (OSError,ValueError,KeyError):pass
    else:
        specs=[('Controller','127.0.0.1',cfg.get('controller_port',9002)),('Controller Gateway',os.getenv('CG_CONTROLLER_GATEWAY_HOST',cfg.get('gateway_host','127.0.0.1')),cfg.get('gateway_port',9003))]
        urls={'控制端 监听入口':f'http://{specs[1][1]}:{specs[1][2]}'}
    return {'services':[{'name':n,'host':h,'port':p} for n,h,p in specs],'addresses':urls,'version':project_version()}

def aligned(value, width=16):
    columns=sum(2 if unicodedata.east_asian_width(c) in ('W','F') else 1 for c in value)
    return value+' '*max(1,width-columns)

def render(kind,report,startup=False):
    print(f'Common Ground · {display_label(kind)}\n版本：{report["version"]}',flush=True)
    if not startup:print('管理进程：'+('运行中' if report.get('running') else '未运行'))
    print('服务状态')
    for item in report['services']:
        label=display_label(item["name"])
        active=listening(item['host'],item['port'])
        print(f"  {aligned(label)} {item['host']}:{item['port']}  {'监听中' if active else '未监听'}")
    if report['addresses']:print('访问地址')
    for name,url in report['addresses'].items():print(f'  {display_label(name)}地址：{url}')
    if report.get('server_connectivity'):print('服务器管理连接：'+', '.join('已验证' if v else '未验证' for v in report['server_connectivity']))
    for item in report.get('connection_details',[]):print('  服务器管理探测：'+item['result'])
    print('详细诊断：./cg-'+kind+' inspect；监听不等于协议健康。',flush=True)


def display_label(name):
    for old, new in (("server", "服务器"), ("controller", "控制端"), ("web", "网页客户端"), ("Controller Gateway", "控制端网关"), ("Server Gateway", "战斗网关"), ("Server Management", "管理网关"), ("Controller", "控制端"), ("Server", "服务器"), ("Battle", "战斗"), ("Web", "网页客户端")):
        name = name.replace(old, new)
    return name
