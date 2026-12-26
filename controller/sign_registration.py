"""Sign public pair registration locally; prints only the signature."""
import os
import stat
import struct
import sys
from pathlib import Path
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

def field(s):
    b=s.encode();
    if not 0<len(b)<=256:raise ValueError('invalid identifier')
    return struct.pack('>I',len(b))+b

def main():
    if len(sys.argv)!=6:raise SystemExit('usage: sign_registration.py SERVER PAIR A_PUBLIC_HEX B_PUBLIC_HEX PRIVATE_FILE')
    server,pair,a,b,path=sys.argv[1:];info=os.lstat(path)
    if not stat.S_ISREG(info.st_mode) or info.st_mode&0o077:raise ValueError('private file permissions')
    raw=Path(path).read_bytes();key=Ed25519PrivateKey.from_private_bytes(raw) if len(raw)==32 else serialization.load_der_private_key(raw,password=None)
    if not isinstance(key,Ed25519PrivateKey):raise ValueError('not Ed25519')
    ap,bp=bytes.fromhex(a),bytes.fromhex(b)
    if len(ap)!=32 or len(bp)!=32 or ap==bp:raise ValueError('invalid pair')
    pub=key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw)
    if pub not in (ap,bp):raise ValueError('key does not belong to pair')
    message=b'CommonGround\0M5.4\0registration\0v1\0'+field(pair)+field(server)+struct.pack('>I',1)+ap+bp
    print(key.sign(message).hex())
if __name__=='__main__':main()
