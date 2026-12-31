"""Regression checks for result classification and report isolation."""
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'tests/harness'))
from registry import Test, definitions
spec=importlib.util.spec_from_file_location('cg_test_runner',ROOT/'tests/run.py')
runner=importlib.util.module_from_spec(spec);spec.loader.exec_module(runner)

class RunnerTests(unittest.TestCase):
    def test_environment_fingerprint_has_no_environment_values(self):
        with patch.dict('os.environ', {'CG_TEST_SECRET': 'sensitive-fixture-value'}):
            result=runner.environment_fingerprint(['sample'],['example'],{})
        self.assertEqual(result['selected_groups'],['sample'])
        self.assertEqual(result['selected_ids'],['example'])
        self.assertEqual(result['build_state'],'no build artifacts detected')
        self.assertNotIn('sensitive-fixture-value',json.dumps(result))

    def run_specs(self,specs,group='sample',jobs=1):
        with tempfile.TemporaryDirectory() as tmp:
            report_root=Path(tmp)/'reports'
            identity={'head':'synthetic','working_tree_sha256':'same','status':[]}
            with patch.object(runner,'definitions',return_value=specs), patch.object(runner,'source_identity',return_value=identity):
                code=runner.main(['--group',group,'--report-root',str(report_root),'--jobs',str(jobs)])
            reports=list(report_root.glob('*/report.json'))
            self.assertEqual(len(reports),1)
            return code,json.loads(reports[0].read_text())

    def test_default_cli_and_explicit_selectors(self):
        other='win32' if sys.platform!='win32' else 'linux'
        specs=[Test('native',(sys.executable,'-c','pass'),('source-full',)),
               Test('foreign',('must-not-launch',),('source-full',),platforms=(other,)),
               Test('specific',(sys.executable,'-c','pass'),('sample',))]
        identity={'head':'synthetic','working_tree_sha256':'same','status':[]}
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)/'reports'
            with patch.object(runner,'definitions',return_value=specs), patch.object(runner,'source_identity',return_value=identity), patch.object(runner,'inventory',return_value=[]):
                for args,jobs,expected in [([],4,{'native':'PASS','foreign':'SKIP'}),
                    (['--jobs','1'],1,{'native':'PASS','foreign':'SKIP'}),
                    (['--id','specific'],4,{'specific':'PASS'}),
                    (['--group','sample'],4,{'specific':'PASS'})]:
                    before=set(root.glob('*/report.json'))
                    self.assertEqual(runner.main(args+['--report-root',str(root)]),0)
                    report=json.loads((set(root.glob('*/report.json'))-before).pop().read_text())
                    self.assertEqual(report['jobs'],jobs)
                    self.assertEqual({x['id']:x['status'] for x in report['tests']},expected)
                before=set(root.glob('*/report.json'))
                for args in (['--list'],['--inventory']):
                    self.assertEqual(runner.main(args+['--report-root',str(root)]),0)
                for args,code in [(['--help'],0),(['--platform',other],2)]:
                    with self.assertRaises(SystemExit) as error:
                        runner.main(args+['--report-root',str(root)])
                    self.assertEqual(error.exception.code,code)
                self.assertEqual(set(root.glob('*/report.json')),before)

    def test_failure_and_prerequisite_block_are_not_suppressed(self):
        specs=[Test('fails',(sys.executable,'-c','import sys;sys.exit(7)'),('sample',)),
               Test('dependent',(sys.executable,'-c','pass'),('sample',),depends=('fails',))]
        code,report=self.run_specs(specs)
        self.assertEqual(code,1)
        self.assertEqual([(x['id'],x['status']) for x in report['tests']], [('fails','FAIL'),('dependent','BLOCKED')])
        self.assertEqual(report['tests'][0]['exit_code'],7)
        self.assertTrue(report['source_unchanged'])

    def test_platform_skip_and_missing_tool_are_distinct(self):
        other='win32' if sys.platform!='win32' else 'linux'
        specs=[Test('skip',(sys.executable,'-c','pass'),('sample',),platforms=(other,)),
               Test('missing',('no-such-cg-executable',),('sample',),requires=('no-such-cg-executable',))]
        code,report=self.run_specs(specs)
        self.assertEqual(code,1)
        self.assertEqual([x['status'] for x in report['tests']],['SKIP','BLOCKED'])

    def test_parallel_dependencies_and_exclusive_barrier(self):
        specs=[Test('a',(sys.executable,'-c','import time;time.sleep(.2)'),('sample',),parallel_safe=True),
               Test('b',(sys.executable,'-c','import time;time.sleep(.2)'),('sample',),parallel_safe=True),
               Test('barrier',(sys.executable,'-c','pass'),('sample',),depends=('a','b')),
               Test('after',(sys.executable,'-c','pass'),('sample',),depends=('barrier',),parallel_safe=True)]
        code,report=self.run_specs(specs,jobs=2)
        self.assertEqual(code,0)
        rows={x['id']:x for x in report['tests']}
        self.assertLess(rows['a']['started'],rows['b']['finished'])
        self.assertLess(rows['b']['started'],rows['a']['finished'])
        self.assertGreaterEqual(rows['barrier']['started'],max(rows['a']['finished'],rows['b']['finished']))
        self.assertGreaterEqual(rows['after']['started'],rows['barrier']['finished'])

    def test_parallel_port_leases_are_distinct_and_bindable(self):
        script = ('import os,socket,time; '
                  'p=int(os.environ["CG_TEST_LEASED_PORT"]); '
                  's=socket.socket(); s.bind(("127.0.0.1",p)); '
                  's.listen(); time.sleep(.15); s.close()')
        specs=[Test(f'port{i}',(sys.executable,'-c',script),('sample',),
                    parallel_safe=True,leased_port=True) for i in range(8)]
        code,report=self.run_specs(specs,jobs=4)
        self.assertEqual(code,0)
        self.assertEqual(len(report['tests']),8)
        self.assertTrue(all(row['leased_port'] for row in report['tests']))
        self.assertEqual(len({row['assigned_port'] for row in report['tests']}),8)

    def test_timeout_is_failure(self):
        specs=[Test('slow',(sys.executable,'-c','import time;time.sleep(10)'),('sample',),timeout=0.1)]
        code,report=self.run_specs(specs)
        self.assertEqual(code,1)
        self.assertEqual(report['tests'][0]['status'],'FAIL')
        self.assertIn('timed out',report['tests'][0]['reason'])

    def test_source_full_excludes_only_distribution_deployment(self):
        specs=definitions()
        full={t.id for t in specs if 'full' in t.groups}
        source={t.id for t in specs if 'source-full' in t.groups}
        self.assertEqual(full-source,{'distribution.deployment'})
        self.assertFalse(source-full)

    def test_full_cannot_hide_unclassified_assets(self):
        specs=[Test('ok',(sys.executable,'-c','pass'),('full',))]
        code,report=self.run_specs(specs,'full')
        self.assertEqual(code,1)
        self.assertEqual(report['tests'][0]['status'],'NOT RUN')
        self.assertTrue(report['unclassified_assets'])

    def test_runs_are_isolated_and_source_changes_fail_the_run(self):
        with tempfile.TemporaryDirectory() as tmp:
            report_root=Path(tmp)/'reports'
            before={'head':'a','working_tree_sha256':'first','status':[]}
            after={'head':'a','working_tree_sha256':'changed','status':[]}
            specs=[Test('ok',(sys.executable,'-c','pass'),('sample',))]
            with patch.object(runner,'definitions',return_value=specs), patch.object(runner,'source_identity',side_effect=[before,after,before,before]):
                first=runner.main(['--group','sample','--report-root',str(report_root)])
                second=runner.main(['--group','sample','--report-root',str(report_root)])
            reports=[json.loads(p.read_text()) for p in report_root.glob('*/report.json')]
            self.assertEqual((first,second),(1,0))
            self.assertEqual(len(reports),2)
            self.assertEqual(len({x['run_id'] for x in reports}),2)
            self.assertEqual({x['source_unchanged'] for x in reports},{False,True})

if __name__=='__main__':unittest.main()
