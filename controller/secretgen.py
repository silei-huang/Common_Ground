"""Create a random gateway secret in a new private local file."""
import os,secrets,sys
if len(sys.argv)!=2:raise SystemExit('usage: secretgen.py SECRET_FILE')
fd=os.open(sys.argv[1],os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
with os.fdopen(fd,'w') as out:out.write(secrets.token_hex(32)+'\n');out.flush();os.fsync(out.fileno())
