"""Build isolated Windows ACL fixtures for the independent-user CI check."""
import os
from pathlib import Path
import subprocess
import sys

if os.name!='nt':raise RuntimeError('Windows runner required')
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT))
sys.path.insert(0,str(ROOT/'tests/deployment'))
import ntsecuritycon
import win32security
from windows_secure_files import private_acl
from platform_support.secure_files import create_private_file,ensure_private_directory

base=Path(sys.argv[1])
everyone=win32security.ConvertStringSidToSid('S-1-1-0')
read_access=ntsecuritycon.FILE_GENERIC_READ|ntsecuritycon.FILE_GENERIC_EXECUTE
if len(sys.argv)>2 and sys.argv[2]=='protect-probe':
    private_acl(base,extra_sid=everyone,extra_mask=read_access)
    raise SystemExit(0)
private_acl(base,extra_sid=everyone,extra_mask=read_access)
public=base/'public.txt';public.write_text('fixture',encoding='ascii')
private_acl(public,extra_sid=everyone,extra_mask=read_access)
directory=base/'private';ensure_private_directory(directory)
create_private_file(directory/'credential',b'synthetic fixture')
binary=ROOT/'server/target/debug/common-ground-server.exe'
subprocess.run([str(binary),'auth-init','S1',str(directory/'ledger')],cwd=ROOT,
               check=True,capture_output=True,timeout=30)
