"""Server Gateway: authenticated management and ticket-protected battle WS.
TLS termination belongs to a configured external reverse proxy. Secrets stay in local files.
"""
import asyncio
import base64
import hashlib
import hmac
import ipaddress
import os
import secrets
import ssl
import struct
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from platform_support.secure_files import read_private_file


def read_secret(env):
    path = os.environ[env]
    try:
        value = read_private_file(path, 128).decode('ascii').strip()
    except ValueError as error:
        raise ValueError(f'{env} must name a private regular file') from error
    if len(value) != 64 or any(c not in '0123456789abcdefABCDEF' for c in value):
        raise ValueError(f'{env} must contain 64 hexadecimal characters')
    return value


def masked_text(payload):
    body = payload.encode('utf-8')
    key = secrets.token_bytes(4)
    length = len(body)
    if length < 126:
        header = bytes((0x81, 0x80 | length))
    elif length < 65536:
        header = bytes((0x81, 0x80 | 126)) + struct.pack('!H', length)
    else:
        raise ValueError('frame too large')
    return header + key + bytes(v ^ key[i % 4] for i, v in enumerate(body))


async def read_headers(reader):
    data = await asyncio.wait_for(reader.readuntil(b'\r\n\r\n'), 5)
    if len(data) > 8192:
        raise ValueError('headers too large')
    lines = data.decode('iso-8859-1').split('\r\n')
    method, path, version = lines[0].split(' ')
    if method != 'GET' or version != 'HTTP/1.1' or path not in ('/battle', '/management'):
        raise ValueError('invalid route')
    headers = {}
    for line in lines[1:]:
        if not line:
            continue
        if ':' not in line or line[0].isspace():
            raise ValueError('invalid header')
        name, value = line.split(':', 1)
        name = name.lower()
        if name in headers:
            raise ValueError('duplicate header')
        headers[name] = value.strip()
    key = headers.get('sec-websocket-key', '')
    try:
        if len(base64.b64decode(key, validate=True)) != 16:
            raise ValueError('invalid key')
    except Exception as exc:
        raise ValueError('invalid key') from exc
    if headers.get('upgrade', '').lower() != 'websocket' or 'upgrade' not in [x.strip().lower() for x in headers.get('connection', '').split(',')] or headers.get('sec-websocket-version') != '13':
        raise ValueError('invalid upgrade')
    if 'transfer-encoding' in headers or headers.get('content-length', '0') != '0':
        raise ValueError('request body forbidden')
    return path, headers, key


async def pipe(reader, writer):
    while data := await reader.read(65536):
        writer.write(data)
        await writer.drain()


def management_peer_allowed(peer,allow_remote):
    if allow_remote:return True
    try:
        if not peer:return False
        address=ipaddress.ip_address(peer[0]);return (address.ipv4_mapped or address).is_loopback if isinstance(address,ipaddress.IPv6Address) else address.is_loopback
    except ValueError:return False

async def handle(reader, writer, settings, allowed_path=None):
    upstream = None
    try:
        path, headers, key = await read_headers(reader)
        if allowed_path is not None and path != allowed_path:raise PermissionError('route not available on this listener')
        role = 'management' if path == '/management' else 'battle'
        if role == 'management':
            peer=writer.get_extra_info('peername')
            if not management_peer_allowed(peer,settings.get('management_remote',False)):
                raise PermissionError('remote management disabled')
            auth = headers.get('authorization', '')
            if not hmac.compare_digest(auth, 'Bearer ' + settings['access']):
                raise PermissionError('unauthorized')
        options = {'ssl': settings['tls'], 'server_hostname': settings['tls_name']} if settings['tls'] else {}
        upstream_reader, upstream = await asyncio.wait_for(asyncio.open_connection(settings['host'], settings['port'], **options), 5)
        request = (f'GET / HTTP/1.1\r\nHost: upstream\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n\r\n').encode('ascii')
        upstream.write(request)
        await upstream.drain()
        response = await asyncio.wait_for(upstream_reader.readuntil(b'\r\n\r\n'), 5)
        expected = base64.b64encode(hashlib.sha1((key + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').encode('ascii')).digest()).decode('ascii')
        lines = response.decode('iso-8859-1').split('\r\n')
        response_headers = {}
        for line in lines[1:]:
            if ':' in line:
                name, value = line.split(':', 1)
                response_headers[name.lower()] = value.strip()
        if not lines[0].startswith('HTTP/1.1 101 ') or response_headers.get('sec-websocket-accept') != expected:
            raise ValueError('upstream upgrade failed')
        import json
        auth = json.dumps({'type':'gateway_auth','role':role,'secret':settings[role]}, separators=(',', ':'))
        upstream.write(masked_text(auth))
        await upstream.drain()
        writer.write(response)
        await writer.drain()
        tasks = [asyncio.create_task(pipe(reader, upstream)), asyncio.create_task(pipe(upstream_reader, writer))]
        _, pending = await asyncio.wait(tasks, return_when=asyncio.FIRST_COMPLETED)
        for task in pending:
            task.cancel()
        await asyncio.gather(*tasks, return_exceptions=True)
    except (ValueError, PermissionError, KeyError, OSError, asyncio.TimeoutError, asyncio.IncompleteReadError, asyncio.LimitOverrunError):
        if not writer.is_closing():
            writer.write(b'HTTP/1.1 403 Forbidden\r\nConnection: close\r\nContent-Length: 0\r\n\r\n')
            try:
                await writer.drain()
            except OSError:
                pass
    finally:
        if upstream:
            upstream.close()
        writer.close()


async def main():
    remote=os.environ.get('CG_GATEWAY_MANAGEMENT_REMOTE','0')
    if remote not in ('0','1'):raise ValueError('CG_GATEWAY_MANAGEMENT_REMOTE must be 0 or 1')
    tls_mode=os.environ.get('CG_GATEWAY_SERVER_TLS','0')
    if tls_mode not in ('0','1'):raise ValueError('CG_GATEWAY_SERVER_TLS must be 0 or 1')
    tls=ssl.create_default_context(cafile=os.environ.get('CG_GATEWAY_SERVER_CA')) if tls_mode=='1' else None
    settings={'management_remote':remote=='1','host':os.environ['CG_GATEWAY_SERVER_HOST'],'port':int(os.environ['CG_GATEWAY_SERVER_PORT']),
              'tls':tls,'tls_name':os.environ.get('CG_GATEWAY_SERVER_TLS_NAME',os.environ['CG_GATEWAY_SERVER_HOST']),
              'management':read_secret('CG_GATEWAY_MANAGEMENT_SECRET_FILE'),
              'battle':read_secret('CG_GATEWAY_BATTLE_SECRET_FILE'),
              'access':read_secret('CG_GATEWAY_MANAGEMENT_ACCESS_FILE')}
    if len({settings['management'],settings['battle'],settings['access']}) != 3:
        raise ValueError('gateway secrets must be distinct')
    host=os.environ.get('CG_GATEWAY_BIND_HOST','127.0.0.1');port=int(os.environ.get('CG_GATEWAY_BIND_PORT','9602'))
    management_host=os.environ.get('CG_GATEWAY_MANAGEMENT_HOST','127.0.0.1')
    management_port=int(os.environ.get('CG_GATEWAY_MANAGEMENT_PORT',str((port+1 if port==9602 else port+2))))
    if management_host.lower()!='localhost' and not management_peer_allowed((management_host,0),False) and remote!='1':raise ValueError('remote management bind requires explicit permission')
    if not (1<=port<=65535 and 1<=management_port<=65535) or port==management_port:raise ValueError('invalid gateway listener ports')
    # The public listener never serves management, including through loopback tunnels.
    public=await asyncio.start_server(lambda r,w:handle(r,w,settings,'/battle'),host,port,limit=8192)
    try:
        management=await asyncio.start_server(lambda r,w:handle(r,w,settings,'/management'),management_host,management_port,limit=8192)
    except BaseException:
        public.close();await public.wait_closed();raise
    print(f'Server gateway battle={host}:{port} management={management_host}:{management_port}',flush=True)
    async with public,management:
        await asyncio.gather(public.serve_forever(),management.serve_forever())

if __name__ == '__main__':
    asyncio.run(main())
