"""CI Web startup differential diagnostic."""
import asyncio
import os
import platform
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path
import aiohttp

os.chdir(Path(__file__).resolve().parents[2])
print(platform.platform(), platform.machine(), flush=True)
print(sys.executable, sys.version, flush=True)
print("PATH Python:", shutil.which("python3"), flush=True)
subprocess.run(["python3", "--version"], check=True)

async def probe(url):
    async with aiohttp.ClientSession(
        timeout=aiohttp.ClientTimeout(total=5)
    ) as session:
        async with session.get(url) as r:
            return r.status, await r.text()

failures = []
with tempfile.TemporaryDirectory(prefix="cgw-", dir="/tmp") as tmp:
    env = dict(os.environ, HOME=tmp)
    for mode in ("system-python", "venv-python", "managed"):
        print("====", mode, "====", flush=True)
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            port = s.getsockname()[1]
        args = ["--host", "127.0.0.1", "--port", str(port)]
        cmd = (
            ["./cg-web", "start", *args] if mode == "managed"
            else ["python3" if mode == "system-python" else sys.executable,
                  "management/web_server.py", *args]
        )
        log = Path(tmp) / (mode + ".log")
        with log.open("w") as f:
            proc = subprocess.Popen(cmd, env=env, stdout=f, stderr=f,
                                    start_new_session=True)
            try:
                for _ in range(75):
                    if proc.poll() is not None:
                        break
                    try:
                        with socket.create_connection(
                            ("127.0.0.1", port), timeout=.2
                        ):
                            break
                    except OSError:
                        time.sleep(.2)
                for path in ("/", "/index.html", "/runtime-config.json"):
                    url = f"http://127.0.0.1:{port}" + path
                    for client in ("curl", "urllib", "aiohttp"):
                        try:
                            start = time.monotonic()
                            if client == "curl":
                                body = subprocess.check_output(
                                    ["curl", "--noproxy", "*", "-fsS",
                                     "--max-time", "5", url], text=True)
                                status = 200
                            elif client == "urllib":
                                with urllib.request.urlopen(url, timeout=5) as r:
                                    status, body = r.status, r.read().decode()
                            else:
                                status, body = asyncio.run(probe(url))
                            assert status == 200
                            assert path == "/runtime-config.json" or 'id="app"' in body
                            print(mode, path, client, "PASS",
                                  round(time.monotonic()-start, 3), flush=True)
                        except Exception as exc:
                            failures.append((mode, path, client))
                            print(mode, path, client, "FAIL", repr(exc), flush=True)
            finally:
                if mode == "managed":
                    subprocess.run(["./cg-web", "stop"], env=env,
                                   timeout=25, check=False)
                if proc.poll() is None:
                    os.killpg(proc.pid, signal.SIGTERM)
                    try:
                        proc.wait(timeout=15)
                    except subprocess.TimeoutExpired:
                        os.killpg(proc.pid, signal.SIGKILL)
                        proc.wait()
        print(log.read_text(), flush=True)
print("Diagnostic failures:", failures, flush=True)
sys.exit(bool(failures))
