#!/usr/bin/env python3
"""Build and test one frozen source tree; never push or publish."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import urllib.request
import urllib.parse
import gzip
import shutil
from build import ROOT, digest, source_identity


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--output',type=Path,required=True)
    p.add_argument('--runtime',type=Path)
    p.add_argument('--runtime-sha256')
    p.add_argument('--linux-filename')
    p.add_argument('--linux-sha256')
    p.add_argument('--inputs',type=Path)
    p.add_argument('--full',action='store_true')
    a=p.parse_args()
    os.chdir(ROOT)
    if source_identity()['status']:p.error('acceptance requires a clean committed worktree')
    triple=next(x.split(': ',1)[1] for x in subprocess.check_output(['rustc','-vV'],text=True).splitlines() if x.startswith('host: '))
    lock=json.loads((ROOT/'distribution/runtime-lock.json').read_text())
    entry=lock['targets'].get(triple)
    if entry is None:
        if triple!='x86_64-unknown-linux-gnu' or not a.linux_filename or not a.linux_sha256:
            p.error('no locked runtime for target; Linux needs independently verified filename and SHA-256')
        if not a.linux_filename.startswith('cpython-'+lock['python']+'+'+lock['release']+'-'+triple+'-') or not a.linux_filename.endswith('-full.tar.zst') or Path(a.linux_filename).name!=a.linux_filename:
            p.error('unexpected Linux runtime filename')
        entry={'filename':a.linux_filename,'sha256':a.linux_sha256}
    output=a.output.resolve()
    with tempfile.TemporaryDirectory(prefix='cg-release-input-') as tmp:
        temp=Path(tmp)
        runtime=a.runtime.resolve() if a.runtime else temp/entry['filename']
        expected=a.runtime_sha256 or entry['sha256']
        if expected not in (entry['sha256'],entry.get('local_gzip_sha256')) or not expected or len(expected)!=64:
            p.error('runtime checksum is not locked for target')
        if not a.runtime:
            url='https://github.com/astral-sh/python-build-standalone/releases/download/'+lock['release']+'/'+urllib.parse.quote(entry['filename'])
            with urllib.request.urlopen(url,timeout=120) as src,runtime.open('xb') as dst:shutil.copyfileobj(src,dst)
        if digest(runtime)!=expected:raise ValueError('runtime checksum mismatch')
        original=expected
        if runtime.name.endswith('.zst') and not shutil.which('zstd'):
            import zstandard
            converted=temp/'runtime.tar.gz'
            with runtime.open('rb') as src, zstandard.ZstdDecompressor().stream_reader(src) as reader, converted.open('xb') as raw, gzip.GzipFile(fileobj=raw,mode='wb',mtime=0,filename='') as dst:
                shutil.copyfileobj(reader,dst)
            runtime=converted;expected=digest(runtime)
        cmd=[sys.executable,'distribution/build.py','--runtime-archive',str(runtime),'--runtime-sha256',expected,'--output',str(output)]
        if a.inputs:cmd+=['--inputs',str(a.inputs.resolve())]
        subprocess.run(cmd,check=True)
        (output/'runtime-provenance.json').write_text(json.dumps({'target':triple,'provider_sha256':entry['sha256'],'input_sha256':original,'builder_sha256':expected},indent=2)+'\n')
    env={**os.environ,'CG_TEST_DISTRIBUTION':str(output/'common-ground')}
    cmd=[sys.executable,'tests/run.py','--report-root',str(output/'test-reports')]
    cmd+=['--group','full','--group','ci-platform','--group','privileged'] if a.full else ['--id','distribution.integrity','--id','distribution.deployment']
    return subprocess.call(cmd,env=env)

if __name__=='__main__':raise SystemExit(main())
