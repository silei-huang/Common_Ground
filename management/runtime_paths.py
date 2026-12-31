"""Filesystem locations shared by the production management entry points."""
import os
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def server_executable(root=ROOT, *, platform=None):
    """The debug executable used by source deployment; not a build request."""
    name = 'common-ground-server.exe' if (os.name if platform is None else platform) == 'nt' else 'common-ground-server'
    if os.environ.get('CG_DISTRIBUTION')=='1':
        return Path(root) / 'server' / 'bin' / name
    return Path(root) / 'server' / 'target' / 'debug' / name


def venv_python(root=ROOT, *, platform=None):
    """Python inside the project environment; the caller decides whether to create it."""
    if os.environ.get('CG_DISTRIBUTION')=='1':
        base=Path(root) / 'runtime' / 'python'
        return base / ('python.exe' if (os.name if platform is None else platform)=='nt' else 'bin/python3')
    base = Path(root) / 'controller' / '.venv'
    if (os.name if platform is None else platform) == 'nt':
        return base / 'Scripts' / 'python.exe'
    return base / 'bin' / 'python'


def requires_posix_c_compiler(*, platform=None):
    """Windows Rust toolchains select their own linker; build remains authoritative."""
    return (os.name if platform is None else platform) != 'nt'


def management_command(name, root=ROOT, *, platform=None):
    """Route child services through the existing entry without a Windows shell."""
    if name not in ('cg', 'cg-server', 'cg-controller', 'cg-web', 'cg-public', 'play'):
        raise ValueError('unknown management command')
    root = Path(root)
    if (os.name if platform is None else platform) == 'nt':
        return [sys.executable, str(root / 'management' / 'windows_entry.py'), name]
    return [str(root / name)]


def npm_command(*, platform=None):
    """Invoke the standard Windows npm distribution without a batch shell."""
    if (os.name if platform is None else platform) != 'nt':
        return ['npm']
    node = shutil.which('node.exe')
    npm = shutil.which('npm.cmd')
    if not node or not npm:
        raise RuntimeError('Node.js/npm not found on PATH')
    cli = Path(npm).parent / 'node_modules' / 'npm' / 'bin' / 'npm-cli.js'
    if not cli.is_file():
        raise RuntimeError(f'Unsupported npm installation: {cli} not found')
    return [node, str(cli)]
