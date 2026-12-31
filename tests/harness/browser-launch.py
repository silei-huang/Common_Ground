"""Run one legacy browser script against an owned, loopback-only Vite server."""
import os
import queue
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import time
import threading

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'management'))


def blocked(message):
    print(message,file=sys.stderr)
    raise SystemExit(75)


def main():
    check_only=sys.argv[1:]==['--check-only']
    self_start=len(sys.argv)==3 and sys.argv[1]=='--self-start'
    if not (len(sys.argv)==2 or self_start):raise SystemExit('usage: browser-launch.py [--self-start] TEST | --check-only')
    if not check_only:
        test=(ROOT/sys.argv[-1]).resolve()
        allowed=ROOT/'tests' if self_start else ROOT/'tests/client'
        if not test.is_file() or not test.is_relative_to(allowed) or test.suffix!='.mjs':
            raise ValueError('browser test is not a registered test file')
    module=os.environ.get('CG_PLAYWRIGHT_MODULE')
    if module and not Path(module).is_file():blocked('CG_PLAYWRIGHT_MODULE does not name an existing file')
    if not module:
        check=subprocess.run(['node','--input-type=module','-e',"await import('playwright-core')"],cwd=ROOT,capture_output=True,timeout=10)
        if check.returncode:blocked('playwright-core is not available; set CG_PLAYWRIGHT_MODULE')
    chrome=os.environ.get('CG_CHROME_PATH')
    if not chrome and os.environ.get('CG_BUNDLED_CHROMIUM'):
        probe=subprocess.run(['node','--input-type=module','-e',"import {chromium} from './tests/browser-dependency.mjs'; console.log(chromium.executablePath())"],cwd=ROOT,capture_output=True,text=True,timeout=10)
        if probe.returncode:blocked('could not locate bundled Chromium')
        chrome=probe.stdout.strip()
    if chrome and not Path(chrome).is_file():blocked('CG_CHROME_PATH does not name an existing browser')
    if not chrome:
        candidates=[shutil.which('google-chrome'),shutil.which('chromium'),
                    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome']
        if os.name=='nt':
            candidates += [str(Path(os.environ.get('PROGRAMFILES','C:/Program Files'))/'Google/Chrome/Application/chrome.exe'),
                           str(Path(os.environ.get('LOCALAPPDATA',''))/'Google/Chrome/Application/chrome.exe')]
        chrome=next((p for p in candidates if p and Path(p).is_file()),None)
        if not chrome:blocked('Chrome or Chromium is not available')
    os.environ['CG_CHROME_PATH']=str(chrome)
    if check_only:return 0
    if self_start:
        return subprocess.call(['node','--experimental-strip-types',str(test)],cwd=ROOT)
    with socket.socket() as probe:
        try:probe.bind(('127.0.0.1',5173))
        except OSError:blocked('127.0.0.1:5173 is occupied; refusing to use an unrelated server')
    vite=ROOT/'client/node_modules/vite/bin/vite.js'
    if not vite.is_file():blocked('project Vite dependency is not installed')
    server=subprocess.Popen(['node',str(vite),'--host','127.0.0.1','--port','5173','--strictPort','--clearScreen','false'],
                            cwd=ROOT/'client',stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT,text=True,encoding='utf8',errors='replace')
    events=queue.Queue(maxsize=128)
    def collect():
        for line in server.stdout:
            try:events.put_nowait(line)
            except queue.Full:pass
    thread=threading.Thread(target=collect,daemon=True);thread.start()
    try:
        deadline=time.monotonic()+30
        while time.monotonic()<deadline:
            if server.poll() is not None:raise RuntimeError(f'owned Vite server exited: {server.returncode}')
            try:line=events.get(timeout=.1)
            except queue.Empty:continue
            if 'ready in' in line:break
        else:raise RuntimeError('owned Vite server did not become ready')
        return subprocess.call(['node','--experimental-strip-types',str(test)],cwd=ROOT)
    finally:
        if server.poll() is None:
            if os.name=='nt':
                subprocess.run(['taskkill','/PID',str(server.pid),'/T','/F'],capture_output=True,timeout=15)
            else:server.terminate()
            try:server.wait(timeout=5)
            except subprocess.TimeoutExpired:server.kill();server.wait(timeout=5)
        thread.join(timeout=2)
        server.stdout.close()

if __name__=='__main__':raise SystemExit(main())
