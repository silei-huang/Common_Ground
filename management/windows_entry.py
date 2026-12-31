"""Windows command wrappers dispatch to the existing production entry points."""
import os
from pathlib import Path
import runpy
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent
MANAGEMENT = ROOT / 'management'
sys.path.insert(0, str(MANAGEMENT))
from console_io import configure_console_output
from runtime_paths import venv_python


def command(mode, arguments):
    """Return script and arguments without parsing or modifying user options."""
    if mode == 'cg':
        return MANAGEMENT / 'joint.py', list(arguments), 'all'
    if mode in ('cg-server', 'cg-controller'):
        kind = mode.removeprefix('cg-')
        return MANAGEMENT / 'cg_cli.py', [kind, *arguments], kind
    if mode == 'cg-web':
        return MANAGEMENT / 'component_web.py', list(arguments), 'web'
    if mode == 'cg-public':
        return MANAGEMENT / 'public_start.py', list(arguments), None
    if mode == 'play':
        return MANAGEMENT / 'public_start.py', ['--simple', *arguments], None
    raise ValueError('unknown command wrapper')


def main(argv=None):
    configure_console_output()
    argv = list(sys.argv[1:] if argv is None else argv)
    if not argv:
        raise ValueError('missing command wrapper')
    mode, arguments = argv[0], argv[1:]
    script, forwarded, kind = command(mode, arguments)
    if mode in ('cg', 'cg-server', 'cg-controller') and arguments[:1] == ['version']:
        script = MANAGEMENT / 'component_build.py'
        forwarded = [kind, 'version', *arguments[1:]]
    elif mode in ('cg', 'cg-server', 'cg-controller') and arguments[:1] == ['setup']:
        if os.environ.get('CG_SETUP_PREPARED') != '1':
            result = subprocess.run([sys.executable, str(MANAGEMENT / 'component_build.py'), kind, 'build'], cwd=ROOT)
            if result.returncode:
                return result.returncode
            os.environ['CG_SETUP_PREPARED'] = '1'
            python = venv_python(ROOT)
            if python.is_file() and Path(sys.executable).resolve() != python.resolve():
                return subprocess.call([str(python), str(script), *forwarded], cwd=ROOT)
    sys.argv = [str(script), *forwarded]
    runpy.run_path(str(script), run_name='__main__')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
