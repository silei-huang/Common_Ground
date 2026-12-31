// Apply the real private-DACL policy to test-owned temporary objects on Windows.
import {execFileSync} from './process.mjs';
export function protectPrivate(...paths) {
  if (process.platform !== 'win32') return;
  const script="import sys;sys.path.insert(0,'tests/deployment');from windows_secure_files import private_acl;[private_acl(p) for p in sys.argv[1:]]";
  execFileSync(process.env.CG_TEST_PYTHON ?? 'python3',['-c',script,...paths],{stdio:'pipe'});
}
