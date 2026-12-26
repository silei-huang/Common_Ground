"""Create one local Ed25519 credential without printing or overwriting private data."""
import os
import sys
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

def main():
    if len(sys.argv)!=3 or sys.argv[1] not in ('a','b'):
        raise SystemExit('usage: keygen.py a|b PRIVATE_FILE')
    kind,path=sys.argv[1:];key=Ed25519PrivateKey.generate()
    if kind=='a':raw=key.private_bytes(serialization.Encoding.DER,serialization.PrivateFormat.PKCS8,serialization.NoEncryption())
    else:raw=key.private_bytes(serialization.Encoding.Raw,serialization.PrivateFormat.Raw,serialization.NoEncryption())
    descriptor=os.open(path,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
    with os.fdopen(descriptor,'wb') as out:out.write(raw);out.flush();os.fsync(out.fileno())
    print(key.public_key().public_bytes(serialization.Encoding.Raw,serialization.PublicFormat.Raw).hex())
if __name__=='__main__':main()
