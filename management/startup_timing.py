"""Opt-in startup events; never write to the CLI or status JSON stream."""
import json, os, time

def mark(event, **fields):
    path=os.environ.get('CG_STARTUP_TIMING_FILE')
    if not path:return
    try:
        row=json.dumps(dict(event=event, monotonic=round(time.monotonic(),6), pid=os.getpid(), **fields))+'\n'
        fd=os.open(path,os.O_WRONLY|os.O_APPEND|os.O_CREAT,0o600)
        try:os.write(fd,row.encode())
        finally:os.close(fd)
    except OSError:pass
