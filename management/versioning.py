"""Local build provenance and centralized exact-version policy."""
import hashlib,json,os,tempfile,re,subprocess
from pathlib import Path
from runtime_paths import server_executable
ROOT=Path(__file__).resolve().parent.parent
KINDS=('server','controller','web')

def project_version():return (ROOT/'VERSION').read_text(encoding='utf-8').strip()

def component_version(kind):
    if kind=='server':
        return re.search(r'^version\s*=\s*"([^"]+)"', (ROOT/'server/Cargo.toml').read_text(),re.M).group(1)
    if kind=='controller':return (ROOT/'controller/VERSION').read_text().strip()
    if kind=='web':return json.loads((ROOT/'client/package.json').read_text())['version']
    return project_version()

def build_commit():
    try:
        value=subprocess.check_output(['git','rev-parse','--short=12','HEAD'],cwd=ROOT,text=True,stderr=subprocess.DEVNULL).strip()
        return value if re.fullmatch(r'[0-9a-f]{12,64}',value) else None
    except (OSError,subprocess.CalledProcessError):return None

def check_compatibility(local,remote):return bool(local) and local==remote

def tree(path):return sorted(p for p in path.rglob('*') if p.is_file())

def paths(kind):
    if kind=='server':return [server_executable(ROOT),ROOT/'server/Cargo.toml',ROOT/'server/Cargo.lock',ROOT/'gateway/server_gateway.py']+sorted((ROOT/'platform_support').glob('*.py'))+tree(ROOT/'server/src')+tree(ROOT/'server/config')
    if kind=='controller':return sorted((ROOT/'controller').glob('*.py'))+[ROOT/'controller/VERSION',ROOT/'controller/requirements.txt',ROOT/'controller/.venv/pyvenv.cfg',ROOT/'gateway/controller_gateway.py']+sorted((ROOT/'platform_support').glob('*.py'))
    if kind=='web':return [ROOT/'server/config/battle.json']+tree(ROOT/'client/dist')+tree(ROOT/'client/src')+[p for p in sorted((ROOT/'client').iterdir()) if p.is_file() and p.name in ('package.json','package-lock.json','index.html','vite.config.js','vite.config.ts','test-card-definitions.js','tsconfig.json')]
    return []

def fingerprint(kind):
    files=paths(kind)
    if not files or (kind=='web' and not (ROOT/'client/dist/index.html').is_file()):raise ValueError('missing build')
    digest=hashlib.sha256()
    for path in files:
        digest.update(str(path.relative_to(ROOT)).encode()+b'\0')
        with path.open('rb') as stream:
            for chunk in iter(lambda:stream.read(1024*1024),b''):digest.update(chunk)
        digest.update(b'\0')
    return digest.hexdigest()

def record_build(kind,commit=None):
    directory=ROOT/'artifacts'/'build-versions';directory.mkdir(parents=True,exist_ok=True)
    version=component_version(kind)
    record={'version':version,'build_version':version+('+g'+commit if commit else ''),'fingerprint':fingerprint(kind)}
    fd,tmp=tempfile.mkstemp(dir=directory)
    try:
        with os.fdopen(fd,'w') as stream:json.dump(record,stream)
        os.replace(tmp,directory/(kind+'.json'))
    finally:
        if os.path.exists(tmp):os.unlink(tmp)

def version_info(component):
    source=component_version(component);result={'component':component,'version':source,'compatibility':'exact','built_version':None,'build_version':None,'build_verified':False}
    if os.environ.get('CG_DISTRIBUTION')=='1':
        from distribution_runtime import verify
        try:
            manifest=verify(ROOT); built=manifest['versions'][component]
            result.update(built_version=built,build_version=manifest['build_version'],
                          build_verified=check_compatibility(source,built) and check_compatibility(source,project_version()))
        except (OSError,ValueError,KeyError,TypeError):pass
        return result
    try:
        record=json.loads((ROOT/'artifacts/build-versions'/ (component+'.json')).read_text())
        result['built_version']=record['version']
        result['build_version']=record.get('build_version',record['version'])
        result['build_verified']=check_compatibility(source,record['version']) and check_compatibility(source,project_version()) and record['fingerprint']==fingerprint(component)
    except (OSError,ValueError,KeyError,TypeError):pass
    return result

def require_builds(*kinds):
    for kind in kinds:
        if not version_info(kind)['build_verified']:raise ValueError(f'{ {"server":"服务器","controller":"控制端","web":"网页客户端"}[kind]} 构建缺失、版本不一致或未验证；请运行 ./cg-{kind} setup')

def all_versions():
    components={kind:version_info(kind) for kind in KINDS}
    return {'project':project_version(),'components':components,'compatibility_policy':'exact','builds_verified':all(x['build_verified'] for x in components.values())}
