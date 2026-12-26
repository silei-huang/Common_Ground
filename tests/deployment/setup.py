import base64, hashlib, json, os, subprocess, tempfile, unittest
from pathlib import Path
ROOT=Path(__file__).resolve().parent.parent.parent
class Setup(unittest.TestCase):
 def test_legacy_detection_is_read_only_and_reports_missing_package(self):
  with tempfile.TemporaryDirectory() as tmp:
   home=Path(tmp);old=home/'.common-ground-dev';old.mkdir();packages=old/'packages';packages.mkdir()
   (old/'a.pk8').write_bytes(b'private-test-key');(old/'registration.json').write_text('{}')
   (old/'server-start.json').write_text(json.dumps({'package_directory':str(packages)}))
   (old/'controller-start.json').write_text('{}');(old/'controller.json').write_text(json.dumps({'pairs':{'legacy-pair':{'b_private_hex':'private-test-secret'}}}))
   (old/'server-ledger.json').write_text(json.dumps({'registrations':[{'pair_id':'legacy-pair','server_approved':True,'revoked':False}]}))
   before={p.name:p.read_bytes() for p in old.iterdir() if p.is_file()}
   proc=subprocess.run([str(ROOT/'cg-server'),'inspect','--json'],cwd=ROOT,env={**os.environ,'HOME':tmp},stdin=subprocess.DEVNULL,capture_output=True,text=True,check=True)
   result=json.loads(proc.stdout);self.assertEqual(result['legacy']['controller_pairs_missing_server_package'],1)
   self.assertNotIn('private-test-secret',proc.stdout);self.assertNotIn('private-test-key',proc.stdout)
   self.assertEqual(before,{p.name:p.read_bytes() for p in old.iterdir() if p.is_file()})
   self.assertFalse((home/'.common-ground').exists())
 def test_setup_isolated_domains_and_non_destructive_repeat(self):
  with tempfile.TemporaryDirectory() as tmp:
   home=Path(tmp);env={**os.environ,'HOME':tmp}
   def run(*args,success=True):
    cmd=[str(ROOT/args[0]),*args[1:]] if args[0]!='cg-auth' else [str(ROOT/'controller/.venv/bin/python'),str(ROOT/'management/cg_cli.py'),'launcher',*args[1:]]
    p=subprocess.run(cmd,env={**env,'CG_SETUP_PREPARED':'1'},cwd=ROOT,stdin=subprocess.DEVNULL,capture_output=True,text=True)
    self.assertEqual(p.returncode==0,success,p.stdout+p.stderr);return p
   run('cg-server','setup');server=home/'.common-ground/server';ledger=server/'ledger.json';secret=server/'management.secret'
   original=(ledger.read_bytes(),secret.read_bytes())
   self.assertEqual(json.loads(ledger.read_text())['registrations'],[])
   self.assertEqual(secret.stat().st_mode&0o777,0o600)
   run('cg-server','setup',success=False);self.assertEqual((ledger.read_bytes(),secret.read_bytes()),original)
   run('cg-controller','setup',success=False)
   unsafe=home/'unsafe-link.json';unsafe.write_text(json.dumps({'schema':1,'server_id':'x','battle_url':'ws://example.com/battle','management_url':'ws://example.com/management','management_access':'x'*64}));unsafe.chmod(0o600)
   run('cg-controller','setup','--server-link',str(unsafe),success=False)
   run('cg-controller','setup','--server-link',str(server/'controller-link.private.json'))
   ctrl=home/'.common-ground/controller';self.assertFalse((ctrl/'ledger.json').exists())
   self.assertNotIn('management.secret',(ctrl/'controller.json').read_text())
   report=json.loads(run('cg-controller','inspect','--json').stdout);self.assertEqual(report['server_connectivity'],[False])
   secret.chmod(0o644);report=json.loads(run('cg-server','inspect','--json').stdout);self.assertTrue(any('权限不安全' in issue for issue in report['issues']));secret.chmod(0o600)
   missing=server/'battle.secret';saved=missing.read_bytes();missing.unlink();report=json.loads(run('cg-server','inspect','--json').stdout);self.assertTrue(any('密钥缺失' in issue for issue in report['issues']));missing.write_bytes(saved);missing.chmod(0o600)
   before=hashlib.sha256(ledger.read_bytes()).hexdigest()
   run('cg-server','inspect');run('cg-controller','inspect')
   self.assertEqual(hashlib.sha256(ledger.read_bytes()).hexdigest(),before)
   request=home/'request.json';response=home/'response.json';registration=home/'registration.json'
   run('cg-auth','request','--input',str(server/'server-info.json'),'--output',str(request),'--yes')
   draft=next((home/'.common-ground/launcher').glob('draft-*.json'))
   run('cg-controller','authorize','--input',str(request),'--output',str(response),'--yes')
   run('cg-auth','complete','--input',str(response),'--draft',str(draft),'--output',str(registration),'--yes')
   run('cg-server','authorize','--input',str(registration),'--yes')
   a=json.loads(next((home/'.common-ground/launcher').glob('authorization-*.json')).read_text())
   b=json.loads(next((ctrl/'packages').glob('*.json')).read_text())
   self.assertEqual(a['pair_id'],b['pair_id']);self.assertNotIn('b_private_hex',a);self.assertNotIn('private_pkcs8',b)
   self.assertEqual(len(json.loads(ledger.read_text())['registrations']),1)
   run('cg-server','authorize','--input',str(registration),'--yes',success=False)
   package=next((server/'packages').glob('*.json'));original_package=package.read_bytes();package.unlink()
   report=json.loads(run('cg-server','inspect','--json').stdout);self.assertTrue(any('未在包目录启用' in issue for issue in report['issues']))
   package.write_bytes(original_package);package.chmod(0o600)
   old=home/'legacy.pk8';old.write_bytes(base64.b64decode(a['private_pkcs8']));old.chmod(0o600)
   before=old.read_bytes();run('cg-auth','migrate','--input',str(registration),'--draft',str(old),'--info',str(server/'server-info.json'),'--yes')
   self.assertEqual(old.read_bytes(),before);self.assertEqual(len(list((home/'.common-ground/launcher').glob('migration-backup-*'))),1)
   old.write_bytes(b'not-a-valid-key');run('cg-auth','migrate','--input',str(registration),'--draft',str(old),'--info',str(server/'server-info.json'),'--yes',success=False)
   oldstate=home/'old-state.json';oldstate.write_text('{"schema":1,"disabled":{}}');oldstate.chmod(0o600)
   oldb=home/'old-b.key';oldb.write_bytes(bytes.fromhex(b['b_private_hex']));oldb.chmod(0o600)
   oldcfg=home/'old-controller.json';oldcfg.write_text(json.dumps({'controller_state_file':str(oldstate),'pairs':{b['pair_id']:{'enabled':True,'server_id':b['server_id'],'a_public':b['a_public'],'b_private_file':str(oldb)}}}));oldcfg.chmod(0o600)
   newctrl=home/'new-controller';run('cg-controller','setup','--data-dir',str(newctrl),'--server-link',str(server/'controller-link.private.json'))
   run('cg-controller','migrate','--data-dir',str(newctrl),'--input',str(registration),'--info',str(oldcfg),'--yes')
   self.assertEqual(json.loads(next((newctrl/'packages').glob('*.json')).read_text())['pair_id'],b['pair_id'])
   run('cg-controller','migrate','--data-dir',str(newctrl),'--input',str(registration),'--info',str(oldcfg),'--yes',success=False)
   oldstate.write_text(json.dumps({'schema':1,'disabled':{b['pair_id']:{'confirmed':True}}}))
   another=home/'other-controller';run('cg-controller','setup','--data-dir',str(another),'--server-link',str(server/'controller-link.private.json'))
   run('cg-controller','migrate','--data-dir',str(another),'--input',str(registration),'--info',str(oldcfg),'--yes',success=False)
   run('cg-server','revoke','--input',str(next((server/'packages').glob('*.json'))),'--yes')
   oldledger=ledger.read_bytes();newserver=home/'new-server'
   run('cg-server','migrate','--data-dir',str(newserver),'--input',str(server/'start.json'),'--yes')
   self.assertEqual((newserver/'ledger.json').read_bytes(),oldledger)
   self.assertTrue(json.loads((newserver/'ledger.json').read_text())['registrations'][0]['revoked'])
   self.assertIn('已撤销',run('cg-server','inspect','--data-dir',str(newserver)).stdout)
   self.assertEqual(ledger.read_bytes(),oldledger)
if __name__=='__main__':unittest.main()
