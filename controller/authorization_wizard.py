"""Offline, file-based authorization setup. Never transfers private keys between roles."""
import argparse, base64, json, os, re, secrets, subprocess, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "management"))
from runtime_paths import server_executable
from platform_support.secure_files import create_private_file, read_private_file
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey, Ed25519PublicKey
from sign_registration import field
import struct

def read(path,max_size=65536):
    with open(path,'rb') as f:
        data=f.read(max_size+1)
    if len(data)>max_size:raise ValueError('file too large')
    return json.loads(data)

def read_private(path,max_size=65536):
    return json.loads(read_private_file(path,max_size))

def write_private(path,data):
    create_private_file(path,json.dumps(data,separators=(',',':')).encode('utf-8'))

def write(path,data):
    fd=os.open(path,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
    with os.fdopen(fd,'w') as f:json.dump(data,f,separators=(',',':'));f.flush();os.fsync(f.fileno())

def public(key):return key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw).hex()
def message(r):return b'CommonGround\0M5.4\0registration\0v1\0'+field(r['pair_id'])+field(r['server_id'])+struct.pack('>I',1)+bytes.fromhex(r['a_public'])+bytes.fromhex(r['b_public'])
def main():
    p=argparse.ArgumentParser(description=__doc__);sub=p.add_subparsers(dest='command',required=True)
    x=sub.add_parser('server-info');x.add_argument('server_id');x.add_argument('server_url');x.add_argument('output')
    x=sub.add_parser('a-request');x.add_argument('info');x.add_argument('private_draft');x.add_argument('public_request')
    x=sub.add_parser('b-approve');x.add_argument('request');x.add_argument('private_package');x.add_argument('public_response')
    x=sub.add_parser('a-sign');x.add_argument('private_draft');x.add_argument('public_response');x.add_argument('launcher_package');x.add_argument('registration')
    x=sub.add_parser('server-install');x.add_argument('server_id');x.add_argument('ledger');x.add_argument('registration');x.add_argument('package_directory');x.add_argument('--server-binary',default=str(server_executable()))
    x=sub.add_parser('inspect');x.add_argument('public_file')
    x=sub.add_parser('server-list');x.add_argument('ledger')
    x=sub.add_parser('controller-list');x.add_argument('package_directory');x.add_argument('state_file')
    args=p.parse_args()
    if args.command=='server-info':
        field(args.server_id)
        if not args.server_url.startswith(('ws://','wss://')):raise ValueError('server URL must be ws:// or wss://')
        write(args.output,{'schema':1,'server_id':args.server_id,'server_url':args.server_url})
    elif args.command=='a-request':
        info=read(args.info)
        if set(info)!={'schema','server_id','server_url'} or info['schema']!=1:raise ValueError('invalid server information')
        field(info['server_id']);key=Ed25519PrivateKey.generate();raw=key.private_bytes(serialization.Encoding.DER,serialization.PrivateFormat.PKCS8,serialization.NoEncryption())
        draft={**info,'a_public':public(key),'private_pkcs8':base64.b64encode(raw).decode()}
        write_private(args.private_draft,draft);write(args.public_request,{k:v for k,v in draft.items() if k!='private_pkcs8'})
    elif args.command=='b-approve':
        request=read(args.request)
        if set(request)!={'schema','server_id','server_url','a_public'} or request['schema']!=1:raise ValueError('invalid A request')
        Ed25519PublicKey.from_public_bytes(bytes.fromhex(request['a_public']));key=Ed25519PrivateKey.generate();pair=secrets.token_hex(16)
        record={'schema':1,'server_id':request['server_id'],'server_url':request['server_url'],'pair_id':pair,'a_public':request['a_public'],'b_public':public(key)}
        response={**record,'b_signature':key.sign(message(record)).hex()}
        private=key.private_bytes(serialization.Encoding.Raw,serialization.PrivateFormat.Raw,serialization.NoEncryption())
        write_private(args.private_package,{'schema':1,'pair_id':pair,'server_id':record['server_id'],'a_public':record['a_public'],'b_private_hex':private.hex()});write(args.public_response,response)
        print('Inspect and send only the public response to A:',record['server_id'],pair,record['a_public'],record['b_public'])
    elif args.command=='a-sign':
        draft=read_private(args.private_draft);response=read(args.public_response)
        if any(draft.get(k)!=response.get(k) for k in ('schema','server_id','server_url','a_public')):raise ValueError('response does not match request')
        key=serialization.load_der_private_key(base64.b64decode(draft['private_pkcs8'],validate=True),password=None)
        if not isinstance(key,Ed25519PrivateKey) or public(key)!=draft['a_public']:raise ValueError('A key mismatch')
        Ed25519PublicKey.from_public_bytes(bytes.fromhex(response['b_public'])).verify(bytes.fromhex(response['b_signature']),message(response))
        sig=key.sign(message(response)).hex()
        record={'server_id':response['server_id'],'pair_id':response['pair_id'],'version':1,'a_public':list(bytes.fromhex(response['a_public'])),'b_public':list(bytes.fromhex(response['b_public'])),'a_signature':list(bytes.fromhex(sig)),'b_signature':list(bytes.fromhex(response['b_signature']))}
        package={**draft,'pair_id':response['pair_id'],'b_public':response['b_public']}
        write_private(args.launcher_package,package);write(args.registration,record)
        print('Inspect Server and pair, then send only the registration to Server:',response['server_id'],response['pair_id'])
    elif args.command=='server-install':
        record=read(args.registration)
        if record['server_id']!=args.server_id:raise ValueError('Server ID mismatch')
        if not isinstance(record['pair_id'],str) or not re.fullmatch(r'[0-9a-f]{32}',record['pair_id']):raise ValueError('invalid package pair ID')
        dest=Path(args.package_directory)/(record['pair_id']+'.json')
        if dest.exists():raise FileExistsError(dest)
        write(dest,record)
        try:subprocess.run([args.server_binary,'auth-approve',args.server_id,args.ledger,args.registration],check=True)
        except Exception:
            dest.unlink()
            raise
        print('Approved and installed:',record['pair_id'])
    elif args.command=='inspect':
        item=read(args.public_file)
        for key in ('server_id','server_url','pair_id','a_public','b_public'):
            if key in item:print(f'{key}: {item[key]}')
    elif args.command=='server-list':
        ledger=read(args.ledger,16*1024*1024)
        for record in ledger['registrations']:
            print(f"server={record['server_id']} pair={record['pair_id']} approved={record['server_approved']} revoked={record['revoked']}")
    elif args.command=='controller-list':
        state=read_private(args.state_file,16*1024*1024)
        for path in sorted(Path(args.package_directory).glob('*.json')):
            package=read_private(path);pair=package['pair_id'];disabled=state['disabled'].get(pair)
            print(f"server={package['server_id']} pair={pair} disabled={disabled is not None} server_confirmed={bool(disabled and disabled.get('confirmed'))}")
if __name__=='__main__':main()
