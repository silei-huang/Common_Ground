#!/usr/bin/env python3
"""Run explicitly registered Common Ground checks with isolated reports."""
import argparse
import datetime as dt
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile
import time
import uuid
import re
import signal
import socket
import importlib.util
import locale
from concurrent.futures import ThreadPoolExecutor, wait, FIRST_COMPLETED

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT/'tests/harness'))
sys.path.insert(0, str(ROOT))
from registry import definitions
from inventory import scan as scan_inventory
from platform_support.secure_files import ensure_private_directory, ensure_private_tree


def utc(): return dt.datetime.now(dt.timezone.utc).isoformat()


def native_architecture():
    if os.name!='nt':return platform.machine()
    try:
        import ctypes
        machine=ctypes.c_ushort();native=ctypes.c_ushort()
        kernel=ctypes.windll.kernel32
        kernel.IsWow64Process2.argtypes=[ctypes.c_void_p,ctypes.POINTER(ctypes.c_ushort),ctypes.POINTER(ctypes.c_ushort)]
        kernel.IsWow64Process2.restype=ctypes.c_int
        if not kernel.IsWow64Process2(kernel.GetCurrentProcess(),ctypes.byref(machine),ctypes.byref(native)):return None
        return {0x014c:'x86',0x8664:'x86_64',0xaa64:'arm64',0x01c4:'arm'}.get(native.value)
    except (AttributeError,OSError):return None


def environment_fingerprint(groups, ids, before):
    """Record versions and non-sensitive execution conditions, never environment values."""
    def version(command, pattern):
        try:
            output=subprocess.run(command,capture_output=True,text=True,errors='replace',timeout=10,check=True).stdout.strip()
            match=re.search(pattern,output)
            return match.group(0) if match else None
        except (OSError,subprocess.SubprocessError):return None
    browser=os.environ.get('CG_CHROME_PATH')
    if not browser and os.environ.get('CG_BUNDLED_CHROMIUM'):
        try:
            browser=subprocess.run(['node','--input-type=module','-e',
                "import {chromium} from './tests/browser-dependency.mjs';console.log(chromium.executablePath())"],
                cwd=ROOT,capture_output=True,text=True,errors='replace',timeout=10,check=True).stdout.strip()
        except (OSError,subprocess.SubprocessError):browser=None
    browser_version=version([browser,'--version'],r'(?:Chromium|Google Chrome|Chrome) [0-9.]+') if browser else None
    if not browser_version and browser and os.name=='nt':
        try:
            import win32api
            info=win32api.GetFileVersionInfo(browser,'\\')
            ms,ls=info['FileVersionMS'],info['FileVersionLS']
            browser_version='Chromium %d.%d.%d.%d'%(ms>>16,ms&0xffff,ls>>16,ls&0xffff)
        except (ImportError,OSError,ValueError):pass
    return {'os':platform.system(),'os_release':platform.release(),'architecture':platform.machine(),
            'native_architecture':native_architecture(),
            'python_version':platform.python_version(),'stdout_encoding':sys.stdout.encoding,
            'preferred_encoding':locale.getpreferredencoding(False),'utf8_mode':bool(sys.flags.utf8_mode),
            'node':version(['node','--version'],r'v[0-9.]+'),
            'rust':version(['rustc','--version'],r'rustc [0-9.]+'),
            'chromium':browser_version,'administrator':is_admin(),
            'report_directory_policy':'private directory validated by platform security layer',
            'selected_groups':list(groups),'selected_ids':list(ids),
            'build_state':'existing artifacts' if before else 'no build artifacts detected'}


def source_identity():
    def git(*args): return subprocess.check_output(['git',*args],cwd=ROOT,stderr=subprocess.DEVNULL)
    head=git('rev-parse','HEAD').decode().strip()
    paths=git('ls-files','-z','--cached','--others','--exclude-standard').split(b'\0')
    digest=hashlib.sha256()
    for raw in sorted(set(paths)):
        if not raw:continue
        path=ROOT/os.fsdecode(raw)
        if not os.path.lexists(path):continue
        digest.update(raw+b'\0')
        if path.is_symlink():digest.update(b'L'+os.fsencode(os.readlink(path)))
        elif path.is_file():
            digest.update(b'F')
            with path.open('rb') as stream:
                for chunk in iter(lambda:stream.read(1024*1024),b''):digest.update(chunk)
    return {'head':head,'working_tree_sha256':digest.hexdigest(),
            'status':git('status','--porcelain=v1','--untracked-files=all').decode('utf8','replace').splitlines()}


def is_admin():
    if os.name=='nt':
        import ctypes
        return bool(ctypes.windll.shell32.IsUserAnAdmin())
    return os.geteuid()==0


def missing_requirements(requirements):
    missing=[]
    for requirement in requirements:
        check=requirement
        if ':' in check and check.split(':',1)[0] in ('darwin','linux','win32'):
            target,check=check.split(':',1)
            if target!=sys.platform:continue
        if check.startswith('python:'):
            name=check.removeprefix('python:')
            try:present=importlib.util.find_spec(name) is not None
            except (ImportError,ValueError,ModuleNotFoundError):present=False
        else:present=shutil.which(check) is not None
        if not present:missing.append(requirement)
    return missing


def command(spec):
    result=[]
    for part in spec.command:
        if part=='{python}':result.append(sys.executable)
        elif part=='{npm}':
            sys.path.insert(0,str(ROOT/'management'))
            from runtime_paths import npm_command
            result.extend(npm_command())
        else:result.append(part)
    return result


def artifacts():
    result={}
    name='common-ground-server.exe' if os.name=='nt' else 'common-ground-server'
    candidates=[ROOT/'server/target'/profile/name for profile in ('debug','release')]
    for path in candidates:
        if path.is_file():
            result[str(path.relative_to(ROOT))]=hashlib.sha256(path.read_bytes()).hexdigest()
    dist=ROOT/'client/dist'
    if dist.is_dir():
        digest=hashlib.sha256()
        for path in sorted(p for p in dist.rglob('*') if p.is_file() and not p.is_symlink()):
            digest.update(path.relative_to(dist).as_posix().encode()+b'\0')
            with path.open('rb') as stream:
                for chunk in iter(lambda:stream.read(1024*1024),b''):digest.update(chunk)
        result['client/dist-tree']=digest.hexdigest()
    for name in ('server','controller','web'):
        path=ROOT/'artifacts/build-versions'/f'{name}.json'
        if path.is_file():result[f'build-record:{name}']=hashlib.sha256(path.read_bytes()).hexdigest()
    return result


def inventory(specs):
    registered={part for spec in specs for part in spec.command if part.startswith('tests/')}
    registered.update(path for spec in specs for path in spec.covers)
    yield from scan_inventory(ROOT,registered)


def execute(cmd, env, stdout, stderr, timeout):
    options={'start_new_session':True} if os.name!='nt' else {'creationflags':subprocess.CREATE_NEW_PROCESS_GROUP}
    process=subprocess.Popen(cmd,cwd=ROOT,env=env,stdout=stdout,stderr=stderr,**options)
    try:
        return process.wait(timeout=timeout),None
    except subprocess.TimeoutExpired:
        if os.name=='nt':
            result=subprocess.run(['taskkill','/PID',str(process.pid),'/T','/F'],capture_output=True,timeout=15)
            if result.returncode and process.poll() is None:
                process.kill()
        else:
            try:os.killpg(process.pid,signal.SIGTERM)
            except ProcessLookupError:pass
        try:process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            if os.name=='nt':process.kill()
            else:
                try:os.killpg(process.pid,signal.SIGKILL)
                except ProcessLookupError:pass
            process.wait(timeout=5)
        return None,f'timed out after {timeout} seconds; process group termination requested'


def main(argv=None):
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--jobs',type=int,default=4,help='parallel workers for explicitly isolated tests (default: 4)')
    parser.add_argument('--list',action='store_true')
    parser.add_argument('--inventory',action='store_true')
    parser.add_argument('--group',action='append',default=[],help='test group (default for execution without selectors: source-full)')
    parser.add_argument('--id',action='append',default=[])
    parser.add_argument('--platform',choices=('darwin','linux','win32'),help='filter listings; execution is restricted to the current platform')
    parser.add_argument('--report-root',type=Path,default=ROOT/'artifacts/test-runs')
    args=parser.parse_args(argv)
    if not 1<=args.jobs<=32:parser.error('--jobs must be between 1 and 32')
    specs=definitions();by_id={item.id:item for item in specs}
    if len(by_id)!=len(specs):parser.error('duplicate registry id')
    if args.inventory:
        for item in inventory(specs):print(json.dumps(item,ensure_ascii=False))
        return 0
    if not args.list and not args.id and not args.group:
        args.group=['source-full']
    unknown=set(args.id)-by_id.keys()
    if unknown:parser.error('unknown test id: '+', '.join(sorted(unknown)))
    groups={group for item in specs for group in item.groups}
    unknown_groups=set(args.group)-groups
    if unknown_groups:parser.error('unknown group: '+', '.join(sorted(unknown_groups)))
    selected=[item for item in specs if (item.id in args.id or set(item.groups)&set(args.group)) and (not args.platform or args.platform in item.platforms)]
    if args.list:
        for item in (selected if args.id or args.group else [x for x in specs if not args.platform or args.platform in x.platforms]):
            print(json.dumps(item.__dict__,ensure_ascii=False))
        return 0
    if args.platform and args.platform!=sys.platform:parser.error('cannot execute tests for a different platform')
    if not selected:parser.error('specify --id or --group')
    ordered=[];visiting=set();done=set()
    def add(item):
        if item.id in done:return
        if item.id in visiting:raise ValueError('test dependency cycle: '+item.id)
        visiting.add(item.id)
        for name in item.depends:
            if name not in by_id:raise ValueError('unknown dependency: '+name)
            if sys.platform in item.platforms:add(by_id[name])
        visiting.remove(item.id);done.add(item.id);ordered.append(item)
    for item in selected:add(item)
    identity=source_identity();run_id=dt.datetime.now(dt.timezone.utc).strftime('%Y%m%dT%H%M%SZ')+'-'+uuid.uuid4().hex
    ensure_private_tree(args.report_root)
    ensure_private_directory(args.report_root)
    out=args.report_root/run_id
    if not ensure_private_directory(out):raise FileExistsError('report run directory already exists')
    before=artifacts()
    report={'schema':1,'run_id':run_id,'started':utc(),'source':identity,'platform':sys.platform,
            'jobs':args.jobs,'architecture':platform.machine(),'python':sys.version,'artifacts_before':before,
            'environment':environment_fingerprint(args.group,args.id,before),'tests':[]}
    assets=list(inventory(specs))
    unclassified=[x['path'] for x in assets if x['classification']=='unclassified']
    report['unclassified_assets']=unclassified
    report['manual_benchmarks']=[{'path':x['path'],'status':'NOT RUN','reason':'; '.join(x['evidence'])} for x in assets if x['classification']=='manual-benchmark']
    if {'full','source-full'} & set(args.group) and unclassified:
        report['tests'].append({'id':'registry.unclassified','status':'NOT RUN',
                                'reason':f'{len(unclassified)} test assets still require classification'})
        print(f'NOT RUN registry.unclassified — {len(unclassified)} assets require classification',flush=True)
    results={}
    # Hold distinct loopback reservations for all selected single-server fixtures.
    # Release each immediately before launching its owner; never recycle within a run.
    leases={}
    try:
        for spec in ordered:
            if spec.leased_port and sys.platform in spec.platforms:
                sock=socket.socket(socket.AF_INET,socket.SOCK_STREAM)
                try:
                    sock.bind(('127.0.0.1',0))
                    leases[spec.id]=sock
                except BaseException:
                    sock.close();raise
    except BaseException:
        for sock in leases.values():sock.close()
        raise
    def run_one(spec):
        started=utc();timer=time.monotonic();reason=None;exitcode=None;cmd=[];leased_port=None
        stdout=out/(spec.id+'.stdout');stderr=out/(spec.id+'.stderr')
        try:
            if sys.platform not in spec.platforms:
                status='SKIP';reason='not applicable on this platform'
            elif any(results[x]!='PASS' for x in spec.depends):
                status='BLOCKED';reason='prerequisite did not pass'
            elif spec.administrator and not is_admin():
                status='BLOCKED';reason='administrator privileges are required'
            elif missing_requirements(spec.requires):
                status='BLOCKED';reason='required dependency missing: '+', '.join(missing_requirements(spec.requires))
            else:
                cmd=command(spec)
                with tempfile.TemporaryDirectory(prefix='cg-test-home-') as home:
                    env={**os.environ,'HOME':home,'CG_TEST_PYTHON':sys.executable,
                         'PIP_CACHE_DIR':os.environ.get('CG_TEST_PIP_CACHE_DIR') or str(Path(home)/'.cache'/'pip')}
                    env.update(dict(spec.environment))
                    env.pop('CG_TEST_LEASED_PORT',None)
                    if spec.id in leases:
                        sock=leases[spec.id]
                        leased_port=sock.getsockname()[1]
                        env['CG_TEST_LEASED_PORT']=str(leased_port)
                        sock.close()
                    if os.name=='nt':env['USERPROFILE']=home
                    # The isolated application home must not hide the already
                    # installed Rust toolchain or force an implicit reinstall.
                    env.setdefault('RUSTUP_HOME',str(Path.home()/'.rustup'))
                    env.setdefault('CARGO_HOME',str(Path.home()/'.cargo'))
                    with stdout.open('xb') as a,stderr.open('xb') as b:
                        os.chmod(stdout,0o600);os.chmod(stderr,0o600)
                        try:
                            exitcode,reason=execute(cmd,env,a,b,spec.timeout)
                            status='PASS' if exitcode==0 and reason is None else 'FAIL'
                            if exitcode in spec.blocked_exit_codes:
                                status='BLOCKED';reason='test environment prerequisite is unavailable; see stderr'
                            elif exitcode:reason='test process exited nonzero'
                        except OSError as error:
                            status='BLOCKED';reason=f'could not start test: {error}'
        except (OSError,ValueError) as error:
            status='BLOCKED';reason=str(error)
        row={'id':spec.id,'status':status,'reason':reason,'command':cmd,'started':started,'finished':utc(),
             'seconds':round(time.monotonic()-timer,3),'exit_code':exitcode,
             'stdout':stdout.name if stdout.exists() else None,'stderr':stderr.name if stderr.exists() else None,
             'declared_command':spec.command,'platforms':spec.platforms,'timeout':spec.timeout,
             'administrator':spec.administrator,'requires':spec.requires,'depends':spec.depends,'cleanup':spec.cleanup,'covers':spec.covers,'environment':spec.environment,'parallel_safe':spec.parallel_safe,'leased_port':spec.leased_port,'assigned_port':leased_port}
        if stderr.exists():
            output=stderr.read_bytes().decode('utf8','replace')
            summary=re.search(r'Ran (\d+) tests? in [\d.]+s\s+(?:OK|FAILED)(?: \(([^)]*)\))?',output)
            if summary:
                row['unittest_summary']={'ran':int(summary.group(1)),'details':summary.group(2) or ''}
        return row
    def record(row):
        results[row['id']]=row['status']
        report['tests'].append(row);print(f"{row['status']:7} {row['id']}"+(f" — {row['reason']}" if row['reason'] else ''),flush=True)
        (out/'report.json').write_text(json.dumps(report,ensure_ascii=False,indent=2),encoding='utf8')
    # Exclusive tasks are barriers. Only explicitly isolated tasks can overlap.
    # Dependency results are published by the coordinator before submission.
    pending=list(ordered)
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        active={}
        while pending or active:
            if pending and not pending[0].parallel_safe and not active:
                record(run_one(pending.pop(0)))
                continue
            while pending and pending[0].parallel_safe and len(active)<args.jobs:
                spec=pending[0]
                if sys.platform in spec.platforms and any(dep not in results for dep in spec.depends):break
                pending.pop(0)
                active[pool.submit(run_one,spec)]=spec.id
            if active:
                finished,_=wait(active,return_when=FIRST_COMPLETED)
                for future in sorted(finished,key=lambda f:active[f]):
                    record(future.result());del active[future]
            elif pending:
                raise RuntimeError('scheduler dependency not resolved: '+pending[0].id)
    for sock in leases.values():sock.close()
    report['finished']=utc();report['final_source']=source_identity();report['artifacts_after']=artifacts()
    report['source_unchanged']=report['source']['working_tree_sha256']==report['final_source']['working_tree_sha256']
    (out/'report.json').write_text(json.dumps(report,ensure_ascii=False,indent=2),encoding='utf8')
    print('Report:',out/'report.json')
    return 1 if not report['source_unchanged'] or any(x['status'] in ('FAIL','BLOCKED','NOT RUN') for x in report['tests']) else 0

if __name__=='__main__':raise SystemExit(main())
