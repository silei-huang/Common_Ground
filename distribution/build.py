#!/usr/bin/env python3
"""Build a self-contained, locally verifiable Common Ground distribution.

The runtime archive is an independently obtained python-build-standalone FULL
archive. Its expected SHA-256 must be supplied out of band. A generated wheel
lock and wheelhouse permit subsequent offline builds with identical inputs.
"""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import shutil
import stat
import subprocess
import sys
import sysconfig
import tarfile
import tempfile
import zipfile

ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT/'management'))
from distribution_runtime import MANIFEST, records, verify


def digest(path):
    h=hashlib.sha256()
    with Path(path).open('rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''):h.update(chunk)
    return h.hexdigest()


def run(*args, **kwargs):
    print('+', ' '.join(map(str,args)),flush=True)
    subprocess.run(list(map(str,args)),check=True,**kwargs)


def source_identity():
    head=subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip()
    paths=subprocess.check_output(['git','ls-files','-z','--cached','--others','--exclude-standard'],cwd=ROOT).split(b'\0')
    h=hashlib.sha256()
    for raw in sorted(set(paths)):
        if not raw:continue
        path=ROOT/os.fsdecode(raw)
        if not os.path.lexists(path):continue
        h.update(raw+b'\0')
        if path.is_symlink():h.update(b'L'+os.fsencode(os.readlink(path)))
        elif path.is_file():
            h.update(b'F')
            with path.open('rb') as stream:
                for chunk in iter(lambda:stream.read(1024*1024),b''):h.update(chunk)
    status=subprocess.check_output(['git','status','--porcelain=v1','--untracked-files=all'],cwd=ROOT,text=True).splitlines()
    return {'head':head,'working_tree_sha256':h.hexdigest(),'status':status}


def collect_web_licenses(bundle):
    lock=json.loads((ROOT/'client/package-lock.json').read_text());inventory=[]
    for name,metadata in sorted(lock.get('packages',{}).items()):
        if not name or 'node_modules/' not in name:continue
        directory=ROOT/'client'/name
        if not directory.is_dir():continue
        licenses=[p for p in directory.iterdir() if p.is_file() and p.name.lower().startswith(('license','licence','copying','notice'))]
        safe=name.replace('/','__').replace('\\','__')
        target=bundle/'licenses/web-build'/safe
        if licenses:
            target.mkdir(parents=True)
            for path in licenses:shutil.copy2(path,target/path.name)
        inventory.append({'path':name,'version':metadata.get('version'),'license':metadata.get('license'),
                          'license_files':[p.name for p in licenses],
                          'note':None if licenses else 'build-only package; no license file found in installed package'})
    (bundle/'licenses/web-build-dependencies.json').write_text(json.dumps(inventory,indent=2,sort_keys=True)+'\n')


def safe_extract(archive, dest):
    """Read only the trusted runtime, metadata and license portions of a verified archive."""
    def acceptable(name):
        p=PurePosixPath(name)
        return (not p.is_absolute() and '..' not in p.parts and p.parts and p.parts[0]=='python'
                and (name=='python/PYTHON.json' or name.startswith(('python/install/','python/licenses/'))))
    if str(archive).endswith('.zip'):
        with zipfile.ZipFile(archive) as z:
            for item in z.infolist():
                name=item.filename.rstrip('/')
                if not acceptable(name):continue
                mode=(item.external_attr >> 16) & 0o170000
                if mode==stat.S_IFLNK:raise ValueError('runtime ZIP contains a symbolic link')
                if item.file_size>256*1024*1024:raise ValueError('runtime file too large')
                target=dest.joinpath(*PurePosixPath(name).parts)
                if item.is_dir():target.mkdir(parents=True,exist_ok=True);continue
                target.parent.mkdir(parents=True,exist_ok=True)
                with z.open(item) as src,target.open('xb') as out:shutil.copyfileobj(src,out)
        return
    proc=None
    if str(archive).endswith('.tar.zst'):
        zstd=shutil.which('zstd')
        if not zstd:raise RuntimeError('zstd is required for .tar.zst runtime archives')
        proc=subprocess.Popen([zstd,'-dc',str(archive)],stdout=subprocess.PIPE)
        stream=proc.stdout;mode='r|'
    else:
        stream=str(archive);mode='r|gz'
    try:
        with tarfile.open(fileobj=stream if proc else None,name=None if proc else stream,mode=mode) as tar:
            for item in tar:
                if not acceptable(item.name.rstrip('/')):continue
                if item.size>256*1024*1024:raise ValueError('runtime file too large')
                tar.extract(item,path=dest,filter='data')
    finally:
        if proc:
            proc.stdout.close();code=proc.wait()
            if code:raise RuntimeError('runtime decompression failed')


def copy_runtime(extracted, bundle):
    meta=json.loads((extracted/'python/PYTHON.json').read_text())
    host=subprocess.check_output(['rustc','-vV'],text=True)
    triple=next(line.split(': ',1)[1] for line in host.splitlines() if line.startswith('host: '))
    if meta.get('target_triple')!=triple:raise ValueError('runtime and Rust target architectures do not match')
    version=meta.get('python_version','')
    if not version.startswith(f'{sys.version_info.major}.{sys.version_info.minor}.'):
        raise ValueError('runtime and build Python minor versions differ')
    source=extracted/'python/install';target=bundle/'runtime/python';target.mkdir(parents=True)
    if os.name=='nt':
        for name in ('python.exe','python3.dll','python311.dll','vcruntime140.dll','vcruntime140_1.dll'):
            if (source/name).is_file():shutil.copy2(source/name,target/name)
        if not (target/'python.exe').is_file() or not (target/'python311.dll').is_file():raise ValueError('missing Windows Python runtime')
        for name in ('DLLs','Lib'):
            if (source/name).is_dir():shutil.copytree(source/name,target/name,ignore=shutil.ignore_patterns('site-packages','__pycache__','test','tests'))
        for path in source.glob('python*._pth'):
            lines=[x for x in path.read_text().splitlines() if x.strip() and not x.lstrip().startswith('#')]
            if '../deps' not in lines:lines.append('../deps')
            if 'import site' not in lines:lines.append('import site')
            (target/path.name).write_text('\n'.join(lines)+'\n')
    else:
        (target/'bin').mkdir()
        executable=source/'bin/python3.11'
        if not executable.is_file():raise ValueError('missing portable Python executable')
        shutil.copy2(executable,target/'bin/python3')
        shutil.copytree(source/'lib',target/'lib',symlinks=True,
                        ignore=shutil.ignore_patterns('site-packages','__pycache__','test','tests'))
    licenses=extracted/'python/licenses'
    if not licenses.is_dir() or not any(licenses.iterdir()):raise ValueError('runtime archive lacks third-party license texts')
    shutil.copytree(licenses,bundle/'licenses/python-runtime')
    shutil.copy2(extracted/'python/PYTHON.json',bundle/'licenses/python-runtime/PYTHON.json')
    return {'version':version,'target_triple':triple,'metadata_sha256':digest(extracted/'python/PYTHON.json')}


VM_SUFFIXES = ('.vdi', '.vmdk', '.vhd', '.vhdx', '.vbox', '.vbox-prev', '.sav', '.iso')

def local_artifact(name):
    lower = name.lower()
    return (name.startswith('._') or lower in {'.ds_store', '__macosx', 'cg-windows', '.local-vm'}
            or lower.endswith(VM_SUFFIXES)
            or lower == 'w1-progress.md'
            or (lower.startswith('w1-r') and lower.endswith('-progress.md')))

def check_bundle_boundary(bundle):
    for path in bundle.rglob('*'):
        if local_artifact(path.name):
            raise ValueError(f'local artifact in distribution: {path.relative_to(bundle)}')


def copy_application(bundle):
    for directory in ('management','platform_support','gateway','controller'):
        (bundle/directory).mkdir(parents=True)
        for path in (ROOT/directory).glob('*.py'):
            if local_artifact(path.name):continue
            if path.is_symlink():raise ValueError(f'unexpected source link: {path}')
            shutil.copy2(path,bundle/directory/path.name)
    for name in ('VERSION','LICENSE','COPYRIGHT','THIRD_PARTY_NOTICES.md'):
        shutil.copy2(ROOT/name,bundle/name)
    for name in ('controller/VERSION','controller/requirements.txt','server/Cargo.toml','client/package.json'):
        target=bundle/name;target.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(ROOT/name,target)
    shutil.copytree(ROOT/'server/config',bundle/'server/config',ignore=lambda _, names: [n for n in names if local_artifact(n)])
    shutil.copytree(ROOT/'client/dist',bundle/'client/dist',symlinks=True,ignore=lambda _, names: [n for n in names if local_artifact(n)])
    binary='common-ground-server.exe' if os.name=='nt' else 'common-ground-server'
    dest=bundle/'server/bin';dest.mkdir(parents=True)
    shutil.copy2(ROOT/'server/target/release'/binary,dest/binary)
    if os.name=='nt':shutil.copy2(ROOT/'management/windows-entry.cmd',bundle/'management/windows-entry.cmd')


def wheel_inputs(inputs, existing=None):
    wheels=inputs/'wheels';wheels.mkdir(parents=True)
    requirements=ROOT/'controller/requirements.txt'
    if existing:
        lock=json.loads((existing/'wheel-lock.json').read_text())
        if lock.get('requirements_sha256')!=digest(requirements) or lock.get('platform')!=sysconfig.get_platform():
            raise ValueError('wheel lock does not match requirements or platform')
        for item in lock['wheels']:
            name=item['filename']
            if Path(name).name!=name or not name.endswith('.whl'):raise ValueError('invalid wheel name')
            source=existing/'wheels'/name
            if digest(source)!=item['sha256']:raise ValueError('wheel checksum mismatch')
            shutil.copy2(source,wheels/name)
    else:
        run(sys.executable,'-m','pip','download','--disable-pip-version-check','--index-url','https://pypi.org/simple','--only-binary=:all:','--dest',wheels,'-r',requirements,cwd=ROOT)
        selected=sorted(wheels.glob('*.whl'))
        if not selected:raise ValueError('wheel download produced no wheels')
        lock={'schema':1,'platform':sysconfig.get_platform(),'python':f'{sys.version_info.major}.{sys.version_info.minor}',
              'requirements_sha256':digest(requirements),'wheels':[{'filename':p.name,'sha256':digest(p)} for p in selected]}
    (inputs/'wheel-lock.json').write_text(json.dumps(lock,indent=2,sort_keys=True)+'\n')
    return lock


def install_dependencies(inputs, lock, bundle):
    dest=bundle/'runtime/deps';dest.mkdir(parents=True)
    wheels=[inputs/'wheels'/x['filename'] for x in lock['wheels']]
    run(sys.executable,'-m','pip','install','--no-index','--no-deps','--no-compile','--target',dest,*wheels,cwd=ROOT)
    for unwanted in (dest/'bin',dest/'Scripts'):
        if unwanted.exists():shutil.rmtree(unwanted)
    # Python's isolated Windows runtime ignores PYTHONPATH; the bundled ._pth
    # includes this directory and sitecustomize enables pywin32 DLL lookup.
    (dest/'sitecustomize.py').write_text("import os,site\n_base=os.path.dirname(__file__)\nsite.addsitedir(_base)\n_dll=os.path.join(_base,'pywin32_system32')\nif os.name=='nt' and os.path.isdir(_dll): _handle=os.add_dll_directory(_dll)\n")
    for info in sorted(dest.glob('*.dist-info')):
        licenses=[p for p in info.rglob('*') if p.is_file() and p.name.lower().startswith(('license','licence','copying','notice'))]
        target=bundle/'licenses/python-packages'/info.name
        for path in licenses:
            out=target/path.relative_to(info);out.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(path,out)
        if not licenses:
            from email.parser import Parser
            import zipfile
            metadata=Parser().parsestr((info/'METADATA').read_text(encoding='utf-8'))
            prefix=info.name.removesuffix('.dist-info').lower()
            matching=[w for w in wheels if w.name.lower().startswith(prefix+'-')]
            recovered=[]
            if len(matching)==1:
                with zipfile.ZipFile(matching[0]) as archive:
                    for member in archive.infolist():
                        parts=member.filename.split('/')
                        if member.is_dir() or '..' in parts:continue
                        name=parts[-1].lower()
                        if not name.startswith(('license','licence','copying','notice')):continue
                        if name.endswith(('.py','.pyc','.dll','.pyd','.exe','.so')):continue
                        if member.file_size>2*1024*1024:continue
                        raw=archive.read(member)
                        try:text=raw.decode('utf-8-sig')
                        except UnicodeDecodeError:continue
                        if not text.strip():continue
                        target.mkdir(parents=True,exist_ok=True)
                        out=target/f'wheel-license-{len(recovered)}.txt'
                        out.write_bytes(raw)
                        recovered.append(member.filename)
            if not recovered:
                print('License metadata:',metadata.get('License'))
                print('Declared license files:',metadata.get_all('License-File',[]))
                if len(matching)==1:
                    with zipfile.ZipFile(matching[0]) as archive:
                        print('Wheel license candidates:',[
                            n for n in archive.namelist()
                            if any(k in n.lower() for k in ('license','licence','copying','notice','copyright'))
                        ])
                raise ValueError(f'Python dependency has no bundled license: {info.name}')
            (target/'wheel-license-sources.json').write_text(json.dumps(recovered,indent=2))



def verify_runtime(bundle):
    python=bundle/'runtime/python'/('python.exe' if os.name=='nt' else 'bin/python3')
    code="import aiohttp,cryptography,portalocker; import sys; " + ("import win32file" if os.name=='nt' else "print(sys.version)")
    env={**os.environ,'PYTHONPATH':str(bundle/'runtime/deps'),'PYTHONNOUSERSITE':'1','PYTHONDONTWRITEBYTECODE':'1'}
    run(python,'-c',code,cwd=bundle,env=env)


def collect_rust_licenses(bundle,triple):
    raw=subprocess.check_output(['cargo','metadata','--offline','--locked','--format-version','1',
                                 '--filter-platform',triple,'--manifest-path',str(ROOT/'server/Cargo.toml')],cwd=ROOT)
    metadata=json.loads(raw);active={node['id'] for node in metadata['resolve']['nodes']};entries=[]
    for pkg in metadata['packages']:
        if pkg['id'] not in active or pkg['source'] is None:continue
        source=Path(pkg['manifest_path']).parent
        candidates=[p for p in source.iterdir() if p.is_file() and p.name.lower().startswith(('license','licence','copying','notice','unlicense'))]
        if pkg.get('license_file'):
            candidate=source/pkg['license_file']
            if candidate.is_file() and candidate not in candidates:candidates.append(candidate)
        if not candidates:raise ValueError(f"Rust dependency has no license text: {pkg['name']} {pkg['version']}")
        target=bundle/'licenses/rust'/f"{pkg['name']}-{pkg['version']}";target.mkdir(parents=True)
        for path in candidates:shutil.copy2(path,target/path.name)
        entries.append({'name':pkg['name'],'version':pkg['version'],'license':pkg.get('license')})
    (bundle/'licenses/rust-dependencies.json').write_text(json.dumps(entries,indent=2,sort_keys=True)+'\n')


def wrappers(bundle):
    commands={'cg':('joint.py',[]),'cg-server':('cg_cli.py',['server']),
              'cg-controller':('cg_cli.py',['controller']),'cg-web':('component_web.py',[]),
              'cg-public':('public_start.py',[]),'play':('public_start.py',['--simple'])}
    for name,(script,args) in commands.items():
        if os.name=='nt':
            text=('@echo off\r\nsetlocal DisableDelayedExpansion\r\n'
                  'set "CG_DISTRIBUTION=1"\r\nset "CG_SETUP_PREPARED=1"\r\n'
                  'set "PYTHONNOUSERSITE=1"\r\nset "PYTHONDONTWRITEBYTECODE=1"\r\n'
                  'set "PYTHONPATH=%~dp0runtime\\deps"\r\nset "CG_PORTABLE_PYTHON=%~dp0runtime\\python\\python.exe"\r\n'
                  '"%CG_PORTABLE_PYTHON%" "%~dp0management\\distribution_runtime.py" || exit /b 1\r\n'
                  f'call "%~dp0management\\windows-entry.cmd" {name} %*\r\nexit /b %errorlevel%\r\n')
            (bundle/(name+'.cmd')).write_bytes(text.encode())
        else:
            extra=' '.join(args)
            text=("#!/bin/sh\nROOT=$(CDPATH= cd -- \"$(dirname -- \"$0\")\" && pwd)\n"
                  'export CG_DISTRIBUTION=1 CG_SETUP_PREPARED=1 PYTHONNOUSERSITE=1 PYTHONDONTWRITEBYTECODE=1\n'
                  'export PYTHONPATH="$ROOT/runtime/deps"\n'
                  '"$ROOT/runtime/python/bin/python3" "$ROOT/management/distribution_runtime.py" || exit $?\n'
                  f'exec "$ROOT/runtime/python/bin/python3" "$ROOT/management/{script}" {extra} "$@"\n')
            path=bundle/name;path.write_text(text);path.chmod(0o755)


def archive_bundle(bundle,out):
    if os.name=='nt':
        path=out/'common-ground.zip'
        with zipfile.ZipFile(path,'w',compression=zipfile.ZIP_DEFLATED,compresslevel=6) as z:
            for p in sorted(bundle.rglob('*')):
                if p.is_symlink():raise ValueError('Windows distribution contains symbolic link')
                if not p.is_file():continue
                info=zipfile.ZipInfo('common-ground/'+p.relative_to(bundle).as_posix(),(2020,1,1,0,0,0))
                info.compress_type=zipfile.ZIP_DEFLATED;info.external_attr=(p.stat().st_mode & 0xffff)<<16
                z.writestr(info,p.read_bytes())
    else:
        path=out/'common-ground.tar.gz'
        with path.open('wb') as f,gzip.GzipFile(filename='',mode='wb',fileobj=f,mtime=0) as compressed,tarfile.open(fileobj=compressed,mode='w') as tar:
            for p in [bundle,*sorted(bundle.rglob('*'))]:
                info=tar.gettarinfo(str(p),'common-ground'+('/'+p.relative_to(bundle).as_posix() if p!=bundle else ''))
                info.uid=info.gid=0;info.uname=info.gname='';info.mtime=0
                if info.isfile():
                    with p.open('rb') as src:tar.addfile(info,src)
                else:tar.addfile(info)
    (out/'SHA256SUMS').write_text(f'{digest(path)}  {path.name}\n')
    return path


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--runtime-archive',type=Path,required=True)
    parser.add_argument('--runtime-sha256',required=True,help='SHA-256 obtained independently from runtime provider')
    parser.add_argument('--output',type=Path,required=True,help='new output directory; never overwrites an existing one')
    parser.add_argument('--inputs',type=Path,help='reuse a previous wheel-lock.json and wheels directory')
    args=parser.parse_args()
    if sys.version_info[:2]!=(3,11):raise ValueError('build requires Python 3.11')
    if len(args.runtime_sha256)!=64 or digest(args.runtime_archive)!=args.runtime_sha256.lower():raise ValueError('runtime archive checksum mismatch')
    identity=source_identity()
    output=args.output.absolute()
    if output.exists():raise FileExistsError('output already exists; refusing to overwrite')
    output.parent.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='.cg-distribution-',dir=output.parent) as tmp:
        root=Path(tmp);extracted=root/'extract';extracted.mkdir();safe_extract(args.runtime_archive,extracted)
        bundle=root/'result/common-ground';bundle.mkdir(parents=True);inputs=root/'result/inputs';inputs.mkdir()
        runtime=copy_runtime(extracted,bundle)
        run('cargo','build','--release','--locked','--manifest-path',ROOT/'server/Cargo.toml',cwd=ROOT)
        from runtime_paths import npm_command
        run(*npm_command(),'--prefix',ROOT/'client','run','build',cwd=ROOT)
        copy_application(bundle)
        lock=wheel_inputs(inputs,args.inputs);install_dependencies(inputs,lock,bundle);verify_runtime(bundle)
        collect_rust_licenses(bundle,runtime['target_triple']);collect_web_licenses(bundle);wrappers(bundle)
        final_identity=source_identity()
        if final_identity['working_tree_sha256']!=identity['working_tree_sha256'] or final_identity['head']!=identity['head']:
            raise ValueError('source tree changed during build')
        commit=identity['head']
        version=(ROOT/'VERSION').read_text().strip()
        from versioning import component_version
        if any(component_version(kind)!=version for kind in ('server','controller','web')):
            raise ValueError('component versions do not match project version')
        check_bundle_boundary(bundle)
        manifest={'schema':1,'version':version,'build_version':version+'+g'+commit[:12],
                  'versions':{x:version for x in ('server','controller','web')},'source':identity,
                  'runtime':runtime,'runtime_archive_sha256':args.runtime_sha256.lower(),
                  'wheel_lock_sha256':digest(inputs/'wheel-lock.json'),'files':records(bundle)}
        (bundle/MANIFEST).write_text(json.dumps(manifest,sort_keys=True,separators=(',',':'))+'\n')
        verify(bundle)
        archive=archive_bundle(bundle,root/'result')
        (root/'result'/'build.json').write_text(json.dumps({'archive':archive.name,'sha256':digest(archive),
                    'runtime':runtime,'commit':commit,'source':identity,'runtime_archive_sha256':args.runtime_sha256.lower(),'wheel_lock_sha256':digest(inputs/'wheel-lock.json')},indent=2)+'\n')
        os.rename(root/'result',output)
    print('Distribution:',output,flush=True)
    return 0

if __name__=='__main__':
    try:raise SystemExit(main())
    except (OSError,ValueError,RuntimeError,subprocess.CalledProcessError) as exc:raise SystemExit(f'distribution build failed: {exc}')
