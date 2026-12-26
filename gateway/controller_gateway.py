"""Gateway 9605: fixed Controller-only HTTP routes; no Server proxy."""
import hmac
import os
import re
from aiohttp import ClientSession, ClientTimeout, DummyCookieJar, web
from server_gateway import read_secret

ROOM=re.compile(r'^/rooms/[0-9a-f]{32}(?:/(?:join|seats|prepare|unprepare|activate|intent|sign|confirm|reject|entry|leave|revoke))?$')
ALLOWED={('POST','/rooms'),('POST','/authorization/revoke'),('POST','join'),('POST','prepare'),('POST','unprepare'),('POST','activate'),('POST','intent'),('POST','sign'),('POST','confirm'),('POST','reject'),('POST','leave'),('POST','revoke'),('GET','room'),('GET','entry')}
ALLOWED.add(('GET','seats'))
ONLINE={'/online/servers','/online/begin','/online/complete','/online/status'}
ALLOWED.update({('GET','/online/servers'),('POST','/online/begin'),('POST','/online/complete'),('POST','/online/status')})

@web.middleware
async def cors(request,handler):
    # Browser clients never use cookies; bearer room credentials remain origin-local.
    if request.method=='OPTIONS':
        path=request.path
        if path in ('/rooms','/authorization/revoke') or path in ONLINE:kind=path
        elif ROOM.fullmatch(path):kind=path.rsplit('/',1)[-1] if path.count('/')==3 else 'room'
        else:raise web.HTTPNotFound()
        requested=request.headers.get('Access-Control-Request-Method','')
        if (requested,kind) not in ALLOWED or request.query_string:raise web.HTTPNotFound()
        response=web.Response(status=204)
        response.headers['Access-Control-Allow-Methods']=requested
        response.headers['Access-Control-Allow-Headers']='Authorization, Content-Type'
        # Cache the browser's route/method preflight only; actual requests are
        # still checked by this gateway and authenticated by Controller.
        response.headers['Access-Control-Max-Age']='600'
    else:
        try:response=await handler(request)
        except web.HTTPException as error:response=error
    response.headers['Access-Control-Allow-Origin']='*'
    return response
async def proxy(request):
    path=request.path
    if path in ('/rooms','/authorization/revoke') or path in ONLINE: kind=path
    elif ROOM.fullmatch(path):kind=path.rsplit('/',1)[-1] if path.count('/')==3 else 'room'
    else:raise web.HTTPNotFound()
    if (request.method,kind) not in ALLOWED or request.query_string:raise web.HTTPNotFound()
    headers={'X-CG-Gateway':request.app['secret']}
    if path not in ONLINE and 'Authorization' in request.headers:headers['Authorization']=request.headers['Authorization']
    if 'Content-Type' in request.headers:headers['Content-Type']=request.headers['Content-Type']
    body=await request.read()
    try:
        async with request.app['upstream_session'].request(request.method,request.app['controller']+path,headers=headers,data=body,allow_redirects=False) as response:
            data=await response.read()
            return web.Response(status=response.status,body=data,content_type=response.content_type)
    except Exception as e:raise web.HTTPBadGateway(text='controller unavailable') from e

async def upstream_session(app):
    async with ClientSession(timeout=ClientTimeout(total=15),cookie_jar=DummyCookieJar()) as session:
        app['upstream_session']=session
        yield

def make_app():
    app=web.Application(client_max_size=65536,middlewares=[cors]);app['secret']=read_secret('CG_CONTROLLER_GATEWAY_SECRET_FILE');app['controller']=os.environ['CG_CONTROLLER_GATEWAY_UPSTREAM'].rstrip('/')
    app.cleanup_ctx.append(upstream_session)
    app.router.add_route('*','/{path:.*}',proxy);return app
if __name__=='__main__':
    web.run_app(make_app(),host=os.environ.get('CG_CONTROLLER_GATEWAY_HOST','127.0.0.1'),port=int(os.environ.get('CG_CONTROLLER_GATEWAY_PORT','9605')),access_log=None)
