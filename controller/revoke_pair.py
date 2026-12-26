"""Local Controller administrator requests B revocation; prints confirmation state only."""
import asyncio,json,os,sys
from pathlib import Path
from aiohttp import ClientSession
from main import secret_file,secret_text
async def run():
    if len(sys.argv)!=2:raise SystemExit('usage: revoke_pair.py PAIR_ID')
    config=json.loads(secret_file(os.environ['CG_CONTROLLER_CONFIG'],1024*1024));host=os.environ.get('CG_CONTROLLER_ADMIN_HOST','127.0.0.1');port=int(os.environ.get('CG_CONTROLLER_BIND_PORT','9604'))
    headers={'X-CG-Gateway':secret_text(config['controller_gateway_secret_file']),'Authorization':'Bearer '+secret_text(config['controller_admin_secret_file'])}
    async with ClientSession() as session:
        async with session.post(f'http://{host}:{port}/admin/pairs/{sys.argv[1]}/revoke',headers=headers) as response:
            if response.status!=200:raise SystemExit(f'revocation failed: HTTP {response.status}')
            result=await response.json();print('Server confirmed' if result['server_confirmed'] else 'Locally disabled; Server confirmation pending')
if __name__=='__main__':asyncio.run(run())
