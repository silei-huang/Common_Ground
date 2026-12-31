"""Component-scoped dependency preparation and source updates."""
import argparse, json, os, shutil, subprocess, sys
from pathlib import Path
from console_io import configure_console_output
from runtime_paths import npm_command, requires_posix_c_compiler, venv_python
from versioning import version_info,record_build,all_versions,build_commit
ROOT=Path(__file__).resolve().parent.parent

def run(*args,env=None):
    print('+', ' '.join(map(str,args)),flush=True)
    subprocess.run(list(map(str,args)),cwd=ROOT,check=True,env=env)

def missing_tools(kinds):
    tools=[('Python 3',(sys.executable,),'python','python3')]
    if set(kinds)&{'server','controller'}:
        tools.append(('Python venv/pip',(), 'python','python3-venv'))
    if 'server' in kinds:
        tools.append(('Rust/Cargo',('rustc','cargo'),'rust','rustc cargo'))
        if requires_posix_c_compiler():tools.append(('C compiler',('cc',),None,'build-essential'))
    if 'web' in kinds:tools.append(('Node.js/npm',('node','npm'),'node','nodejs npm'))
    missing=[]
    for item in tools:
        if item[1]:
            absent=not all(shutil.which(c) for c in item[1])
        else:
            absent=subprocess.run([sys.executable,'-c','import venv, ensurepip'],capture_output=True).returncode!=0
        if absent:missing.append(item)
    return missing

def install_tools(items):
    if sys.platform=='darwin' and shutil.which('brew'):
        packages=list(dict.fromkeys(i[2] for i in items if i[2]))
        if any(i[2] is None for i in items):run('xcode-select','--install')
        if packages:run('brew','install',*packages)
    elif sys.platform.startswith('linux') and shutil.which('apt-get'):
        packages=list(dict.fromkeys(p for i in items for p in i[3].split()))
        prefix=[] if os.geteuid()==0 else ['sudo']
        run(*prefix,'apt-get','install',*packages)
    else:raise RuntimeError('没有受支持的自动安装工具；请手动安装后重试')

def confirm_required(kinds):
    missing=missing_tools(kinds)
    if not missing:return
    print('缺少必需系统依赖：'+ '、'.join(i[0] for i in missing),flush=True)
    if not sys.stdin.isatty():raise RuntimeError('非交互环境不自动安装系统依赖')
    if input('是否安装以上全部必需依赖（可能修改系统环境）？[Y/n] ').strip().lower() not in ('','y','yes'):
        raise RuntimeError('已拒绝安装必需依赖，终止准备')
    install_tools(missing)
    remaining=missing_tools(kinds)
    if remaining:raise RuntimeError('必需依赖仍缺失：'+'、'.join(i[0] for i in remaining))

def optional(command,description,interactive):
    path=shutil.which(command)
    if path:return path
    if not interactive:print(f'可选工具 {description} 未安装；已跳过',flush=True);return None
    answer=input(f'缺少可选工具 {description}，是否现在安装？[Y/n] ').strip().lower()
    if answer not in ('','y','yes'):return None
    try:install_tools([(description,(command,),command,command)])
    except (OSError,RuntimeError,subprocess.CalledProcessError) as exc:
        print(f'可选工具 {description} 安装失败，已跳过：{exc}',flush=True);return None
    return shutil.which(command)

def prepare(kind):
    if os.environ.get('CG_DISTRIBUTION')=='1':
        from versioning import require_builds
        require_builds(*(('server','controller','web') if kind=='all' else (kind,)))
        return
    kinds=('server','controller','web') if kind=='all' else (kind,)
    confirm_required(kinds)
    commit=build_commit()
    if set(kinds)&{'server','controller'}:
        python=venv_python(ROOT)
        if not python.exists():run(sys.executable,'-m','venv',ROOT/'controller/.venv')
        run(python,'-m','pip','install','-r',ROOT/'controller/requirements.txt')
    if 'server' in kinds:
        run('cargo','build','--locked','--manifest-path',ROOT/'server/Cargo.toml')
    if 'web' in kinds:
        npm=npm_command()
        run(*npm,'--prefix',ROOT/'client','ci');run(*npm,'--prefix',ROOT/'client','run','build',env={**os.environ,'CG_BUILD_COMMIT':commit or ''})
    for component in kinds:record_build(component,commit)

def update_source():
    if os.environ.get('CG_DISTRIBUTION')=='1':raise RuntimeError('发行包不能自行更新源码，请安装新的发行包')
    from domain_process import request
    from joint import request as joint_request
    root=Path.home()/'.common-ground'
    if json.loads(joint_request(root,'status')).get('supervisor')!='stopped':raise RuntimeError('请先停止联合服务')
    for kind in ('server','controller','web'):
        if request(kind,root/kind,'status') is not None:raise RuntimeError('请先停止全部共享源码组件')
    git=optional('git','Git',sys.stdin.isatty())
    if not git:raise RuntimeError('Git 不可用，无法自动更新源码')
    if not (ROOT/'.git').exists():raise RuntimeError('当前不是 Git 仓库；ZIP 源码请手动下载新版')
    def output(*args):return subprocess.check_output([git,*args],cwd=ROOT,text=True).strip()
    if output('status','--porcelain'):raise RuntimeError('工作区存在未提交的修改，拒绝自动覆盖')
    branch=output('symbolic-ref','--quiet','--short','HEAD')
    upstream=output('rev-parse','--abbrev-ref','--symbolic-full-name','@{upstream}')
    if not branch or not upstream:raise RuntimeError('缺少分支或上游配置')
    run(git,'fetch','--prune')
    run(git,'merge','--ff-only',upstream)

def main():
    configure_console_output()
    p=argparse.ArgumentParser();p.add_argument('kind',choices=('server','controller','web','all'));p.add_argument('action',choices=('setup','update','build','version'));p.add_argument('--json',action='store_true');a=p.parse_args()
    try:
        if a.action=='version':
            if a.kind=='all':
                print(json.dumps(all_versions(),ensure_ascii=False))
            else:print(json.dumps(version_info(a.kind),ensure_ascii=False))
            return
        if a.action=='update':update_source()
        prepare(a.kind)
        if a.action in ('setup','build'):
            optional('git','Git',sys.stdin.isatty())
            if a.kind=='all':optional('cloudflared','cloudflared',sys.stdin.isatty())
    except (OSError,RuntimeError,subprocess.CalledProcessError,EOFError) as exc:
        raise SystemExit(f'依赖或更新失败：{exc}')
if __name__=='__main__':main()
