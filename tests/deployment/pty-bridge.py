"""Bridge a test process's pipes to a child with a real controlling terminal."""
import os, pty, select, signal, sys

pid, master = pty.fork()
if pid == 0:
    os.execv(sys.argv[1], sys.argv[1:])

def terminate(_signum, _frame):
    try: os.kill(pid, signal.SIGTERM)
    except ProcessLookupError: pass

signal.signal(signal.SIGTERM, terminate)
try:
    while True:
        ready, _, _ = select.select([sys.stdin.fileno(), master], [], [], .2)
        if sys.stdin.fileno() in ready:
            data = os.read(sys.stdin.fileno(), 4096)
            if data: os.write(master, data)
            else: terminate(None, None)
        if master in ready:
            try: data = os.read(master, 65536)
            except OSError: break
            if not data: break
            os.write(sys.stdout.fileno(), data)
        if os.waitpid(pid, os.WNOHANG)[0]: break
finally:
    os.close(master)
