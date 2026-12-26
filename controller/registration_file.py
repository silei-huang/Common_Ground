"""Combine public pair identities and public signatures; no private keys are read."""
import json,os,sys
if len(sys.argv)!=8:raise SystemExit('usage: registration_file.py SERVER PAIR A_PUBLIC_HEX B_PUBLIC_HEX A_SIGNATURE_HEX B_SIGNATURE_HEX OUTPUT')
server,pair,a,b,sa,sb,path=sys.argv[1:]
def fixed(value,n):
    data=bytes.fromhex(value)
    if len(data)!=n:raise ValueError('incorrect public key or signature length')
    return list(data)
record={'server_id':server,'pair_id':pair,'version':1,'a_public':fixed(a,32),'b_public':fixed(b,32),'a_signature':fixed(sa,64),'b_signature':fixed(sb,64)}
fd=os.open(path,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
with os.fdopen(fd,'w') as out:json.dump(record,out,separators=(',',':'));out.flush();os.fsync(out.fileno())
