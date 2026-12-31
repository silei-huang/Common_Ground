"""Verify a self-contained distribution without trusting its working directory.

The manifest detects accidental damage; authenticity requires the independently
published archive checksum. No network access or mutable user data is involved.
"""
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import stat

ROOT = Path(__file__).resolve().parent.parent
MANIFEST = 'distribution-manifest.json'


def active():
    return os.environ.get('CG_DISTRIBUTION') == '1'


def reject_reparse(path):
    info = path.lstat()
    if os.name == 'nt' and (
        getattr(info, 'st_file_attributes', 0)
        & stat.FILE_ATTRIBUTE_REPARSE_POINT
    ):
        raise ValueError('distribution contains a Windows reparse point')
    return info


def records(root):
    root=Path(root)
    reject_reparse(root)
    result={}
    for current, dirs, files in os.walk(root,followlinks=False):
        base=Path(current)
        for name in sorted(dirs+files):
            path=base/name
            relative=path.relative_to(root).as_posix()
            reject_reparse(path)
            if relative==MANIFEST:continue
            if path.is_symlink():
                target=os.readlink(path)
                if os.path.isabs(target) or not (path.parent/target).resolve().is_relative_to(root.resolve()):
                    raise ValueError('distribution contains an external symbolic link')
                result[relative]={'link':target}
            elif path.is_file():
                digest=hashlib.sha256()
                with path.open('rb') as source:
                    for chunk in iter(lambda:source.read(1024*1024),b''):digest.update(chunk)
                result[relative]={'sha256':digest.hexdigest(),'executable':bool(path.stat().st_mode & 0o111)}
            elif not path.is_dir():
                raise ValueError('distribution contains an unsupported file type')
    return result


def verify(root=ROOT):
    root=Path(root)
    reject_reparse(root)
    manifest_path=root/MANIFEST
    info=reject_reparse(manifest_path)
    if not stat.S_ISREG(info.st_mode):
        raise ValueError('distribution manifest must be a regular file')
    if info.st_size>32*1024*1024:
        raise ValueError('distribution manifest is too large')
    raw=manifest_path.read_bytes()
    if len(raw)>32*1024*1024:raise ValueError('distribution manifest is too large')
    manifest=json.loads(raw)
    if manifest.get('schema')!=1 or not isinstance(manifest.get('files'),dict):
        raise ValueError('invalid distribution manifest')
    expected=manifest['files']
    for name in expected:
        path=PurePosixPath(name)
        if path.is_absolute() or not path.parts or any(x in ('.','..') for x in path.parts) or '\\' in name:
            raise ValueError('unsafe distribution manifest path')
    actual=records(root)
    if os.name=='nt':
        # Windows does not expose portable Unix execute bits.
        for item in actual.values():item.pop('executable',None)
        expected={k:{a:b for a,b in v.items() if a!='executable'} for k,v in expected.items()}
    if actual!=expected:raise ValueError('distribution integrity check failed')
    return manifest

if __name__=='__main__':
    import sys
    try:verify()
    except (OSError,ValueError,TypeError,KeyError) as error:
        print(f'发行包完整性检查失败：{error}',file=sys.stderr)
        raise SystemExit(1)
