"""Adapt legacy loopback management routes without changing stored credentials."""
import json
from urllib.parse import urlsplit

def local_environment(directory):
    path=directory.parent/'server'/'start.json'
    try:
        from cg_cli import read_private
        cfg=read_private(path)
        port=int(cfg['gateway_port'])
        management=int(cfg.get('management_gateway_port',port+2))
        return {'CG_LOCAL_SERVER_ID':cfg['server_id'],'CG_LOCAL_BATTLE_GATEWAY_PORT':str(port),'CG_LOCAL_PREVIOUS_MANAGEMENT_PORT':str(port+2),'CG_LOCAL_MANAGEMENT_PORT':str(management)}
    except (OSError,ValueError,KeyError,TypeError):return {}

def effective_url(server_id,url,env):
    u=urlsplit(url)
    if server_id==env.get('CG_LOCAL_SERVER_ID') and u.scheme=='ws' and u.hostname in ('localhost','127.0.0.1','::1') and u.path=='/management' and not (u.username or u.password or u.query or u.fragment) and str(u.port) in (env.get('CG_LOCAL_BATTLE_GATEWAY_PORT'),env.get('CG_LOCAL_PREVIOUS_MANAGEMENT_PORT')) and env.get('CG_LOCAL_MANAGEMENT_PORT'):
        return f"ws://127.0.0.1:{int(env['CG_LOCAL_MANAGEMENT_PORT'])}/management"
    return url
