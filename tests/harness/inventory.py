"""Conservative static inventory: candidates are not automatically executable."""
import ast
import re
from pathlib import Path

SUFFIXES={'.py','.mjs','.js','.ts','.ps1','.sh'}

# These are measured diagnostics or inputs to those tools, not acceptance
# checks.  Several deliberately depend on a private historical Git baseline.
# Keep them visible in reports without presenting their absence as a pass.
MANUAL_BENCHMARKS={
    'tests/deployment/ci_web_probe.py': 'interactive Web startup diagnostic',
    'tests/performance/browser-baseline.py': 'historical browser benchmark',
    'tests/performance/config.mjs': 'prints timing measurements without assertions',
    'tests/performance/flow-pairs.py': 'paired benchmark needs historical Git baseline',
    'tests/performance/gateway.py': 'gateway throughput measurement',
    'tests/performance/internal-flow.py': 'internal flow instrumentation',
    'tests/performance/latency.mjs': 'interactive latency measurement',
    'tests/performance/network.mjs': 'parameterized network measurement',
    'tests/performance/paired.py': 'paired benchmark needs historical Git baseline',
    'tests/performance/preflight.mjs': 'paired browser benchmark needs historical Git baseline',
    'tests/performance/scenarios.py': 'snapshot size and CPU measurement',
    'tests/performance/static-baseline.py': 'historical Web benchmark',
    'tests/performance/static-cpu.py': 'gzip CPU benchmark',
}
FIXTURES={
    'tests/deployment/pty-bridge.py': 'terminal bridge invoked by authorization/code-server.mjs',
    'tests/performance/preflight-server.py': 'local server for preflight.mjs',
    'tests/performance/static-proxy.mjs': 'static benchmark helper',
    'tests/performance/vite.config.mjs': 'Vite configuration for performance fixture',
}


def scan(root,registered):
    root=Path(root);files=[]
    for path in sorted((root/'tests').rglob('*')):
        if path.is_file() and path.suffix in SUFFIXES and '__pycache__' not in path.parts:
            files.append(path)
    by_path={p.relative_to(root).as_posix():p for p in files}
    references={name:[] for name in by_path}
    for name,path in by_path.items():
        if path.suffix not in ('.py','.mjs','.js','.ts'):continue
        try:text=path.read_text(encoding='utf8')
        except (OSError,UnicodeError):continue
        # Resolve only literal relative imports; dynamic imports remain explicitly unknown.
        for raw in re.findall(r'''(?:from\s*|import\s*\(|import\s*)["'](\.{1,2}/[^"']+)["']''',text):
            target=(path.parent/raw).resolve()
            try:relative=target.relative_to(root).as_posix()
            except ValueError:continue
            if relative in references:references[relative].append(name)
    for name,path in by_path.items():
        evidence=[]
        try:text=path.read_text(encoding='utf8')
        except (OSError,UnicodeError):text=''
        if path.suffix=='.py':
            try:
                tree=ast.parse(text)
                tests=[node.name for node in ast.walk(tree) if isinstance(node,(ast.FunctionDef,ast.AsyncFunctionDef)) and node.name.startswith('test_')]
                if tests:evidence.append(f'{len(tests)} test functions')
                if re.search(r'__name__\s*==\s*["\']__main__["\']',text):evidence.append('main guard')
            except SyntaxError:evidence.append('syntax not parsed')
        elif path.suffix in ('.mjs','.js','.ts'):
            if re.search(r'\bassert\b',text):evidence.append('assert reference')
            if 'playwright' in text or 'browser-dependency' in text:evidence.append('browser dependency')
            if re.search(r'\bspawn\s*\(',text):evidence.append('spawns child process')
        if name in registered:classification='registered'
        elif name in MANUAL_BENCHMARKS:classification='manual-benchmark'
        elif name in FIXTURES or name.startswith(('tests/support/','tests/harness/')) or name in ('tests/run.py','tests/run-local-regression.py','tests/browser-dependency.mjs'):classification='support-or-entrypoint'
        else:classification='unclassified'
        if name in MANUAL_BENCHMARKS:evidence.append(MANUAL_BENCHMARKS[name])
        if name in FIXTURES:evidence.append(FIXTURES[name])
        yield {'path':name,'classification':classification,'evidence':evidence,
               'literal_importers':references[name]}
