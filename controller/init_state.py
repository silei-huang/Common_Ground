"""Explicitly initialize a new Controller authorization state; never overwrite."""
import os,sys
if len(sys.argv)!=2:raise SystemExit('usage: init_state.py STATE_FILE')
fd=os.open(sys.argv[1],os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
with os.fdopen(fd,'w') as out:out.write('{"schema":1,"disabled":{}}');out.flush();os.fsync(out.fileno())
