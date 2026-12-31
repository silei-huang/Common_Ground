"""Serve only built client assets; no Controller proxy or management endpoints."""
from startup_timing import mark
from console_io import configure_console_output
import argparse
import gzip
import http.server
import io
import json
import os
import socket
import socketserver
import threading
from collections import OrderedDict
from pathlib import Path
from urllib.parse import unquote, urlsplit

ROOT=Path(__file__).resolve().parent.parent
DIST=ROOT/'client/dist'

class BoundHTTPServer(http.server.ThreadingHTTPServer):
    """Bind without HTTPServer's blocking reverse-DNS lookup during startup."""
    def server_bind(self):
        socketserver.TCPServer.server_bind(self)
        self.server_name,self.server_port=self.server_address[:2]

class Handler(http.server.SimpleHTTPRequestHandler):
    controller_url=None
    _compressed=OrderedDict()
    _cache_lock=threading.Lock()
    def __init__(self,*args,**kwargs):
        super().__init__(*args,directory=str(DIST),**kwargs)
    def translate_path(self,path):
        parts=[p for p in unquote(urlsplit(path).path).split('/') if p]
        if parts==['battle']:parts=['index.html']
        if any(p in ('.','..') or '\\' in p or '\0' in p for p in parts):return str(DIST/'.invalid-path')
        target=DIST.joinpath(*parts).resolve()
        if not target.is_relative_to(DIST.resolve()):return str(DIST/'.invalid-path')
        return str(target)
    def end_headers(self):
        self.send_header('X-Content-Type-Options','nosniff')
        self.send_header('Vary','Accept-Encoding')
        if urlsplit(self.path).path in ('/', '/battle', '/index.html'):
            self.send_header('Cache-Control','no-cache')
        super().end_headers()
    def send_head(self):
        if urlsplit(self.path).path=='/runtime-config.json':
            data=json.dumps({'controller_url':self.controller_url},separators=(',',':')).encode()
            self.send_response(200);self.send_header('Content-Type','application/json');self.send_header('Content-Length',str(len(data)));self.send_header('Cache-Control','no-store');self.end_headers()
            return io.BytesIO(data)
        # Preserve the standard handler's conditional and range semantics.
        if 'If-Modified-Since' in self.headers or 'Range' in self.headers:
            return super().send_head()
        accepted={}
        for item in self.headers.get('Accept-Encoding','').split(','):
            parts=[p.strip() for p in item.split(';')];name=parts[0].lower();quality=1.0
            try:
                for part in parts[1:]:
                    if part.lower().startswith('q='):quality=float(part[2:])
            except ValueError:quality=0.0
            accepted[name]=quality
        if not 0 < accepted.get('gzip',accepted.get('*',0)) <= 1:
            return super().send_head()
        path=Path(self.translate_path(self.path))
        if path.suffix.lower() not in ('.html','.js','.css','.json') or not path.is_file():
            return super().send_head()
        try:
            stat=path.stat()
            if not 256 <= stat.st_size <= 2_000_000:return super().send_head()
            key=(str(path),stat.st_mtime_ns,stat.st_size)
            with self._cache_lock:
                data=self._compressed.get(key)
                if data is None:
                    raw=path.read_bytes()
                    if len(raw)!=stat.st_size or path.stat().st_mtime_ns!=stat.st_mtime_ns:return super().send_head()
                    data=gzip.compress(raw,compresslevel=5,mtime=0)
                    if len(data)>=len(raw):return super().send_head()
                    self._compressed[key]=data
                    while len(self._compressed)>64:self._compressed.popitem(last=False)
                else:self._compressed.move_to_end(key)
        except OSError:
            return super().send_head()
        self.send_response(200)
        self.send_header('Content-Type',self.guess_type(str(path)))
        self.send_header('Content-Encoding','gzip')
        self.send_header('Content-Length',str(len(data)))
        self.send_header('Last-Modified',self.date_time_string(stat.st_mtime))
        self.end_headers()
        return io.BytesIO(data)
    def log_message(self,format,*args):
        pass

def main():
    configure_console_output()
    parser=argparse.ArgumentParser();parser.add_argument('--host',default=os.environ.get('CG_WEB_HOST','127.0.0.1'));parser.add_argument('--port',type=int,default=int(os.environ.get('CG_WEB_PORT','9606')))
    parser.add_argument('--controller-url',default=os.environ.get('CG_WEB_CONTROLLER_URL'))
    args=parser.parse_args()
    if args.controller_url:
        u=urlsplit(args.controller_url)
        try:port=u.port
        except ValueError:raise SystemExit('控制端 URL 端口无效')
        if u.scheme not in ('http','https') or not u.hostname or u.username or u.password or u.path not in ('','/') or u.query or u.fragment or port==0:raise SystemExit('控制端 URL 无效：需要不含凭据和路径的 HTTP(S) 地址')
    Handler.controller_url=args.controller_url
    if not (DIST/'index.html').is_file():raise SystemExit('客户端构建不存在，请先运行 npm --prefix client run build')
    try:
        server_type=type('IPv6HTTPServer',(BoundHTTPServer,),{'address_family':socket.AF_INET6}) if ':' in args.host else BoundHTTPServer
        mark("web.bind_begin")
        with server_type((args.host,args.port),Handler) as server:
            mark("web.listening")
            from versioning import project_version
            print(f'Common Ground · Web\n版本：{project_version()}\nWeb 已就绪：{args.host}:{server.server_port}\n控制端目标：{args.controller_url or "未显式配置"}\n客户端构建：存在\n详细诊断：./cg-web inspect',flush=True)
            mark("web.serve_begin")
            server.serve_forever()
    except OSError as error:raise SystemExit(f'Web 无法启动：{error}')
if __name__=='__main__':main()
