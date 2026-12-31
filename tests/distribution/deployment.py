"""Exercise the production distribution without development tools on PATH."""
import os
import hashlib
import json
import tarfile
import zipfile
from pathlib import PurePosixPath
from pathlib import Path
import sys
import tempfile
import unittest

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'tests/deployment'))
sys.path.insert(0,str(ROOT/'management'))
from windows_native import DeploymentContract
from distribution_runtime import verify


class DistributionDeployment(DeploymentContract,unittest.TestCase):
    distribution=True

    def test_distribution_deployment(self):
        source=Path(os.environ['CG_TEST_DISTRIBUTION']).resolve()
        manifest=verify(source)
        with tempfile.TemporaryDirectory(prefix='cg-dist-test-') as tmp:
            self.deployment_root=Path(tmp)/'独立发行 package'
            # Exercise the actual deliverable, not a copy of the staging tree.
            build=json.loads((source.parent/'build.json').read_text())
            name=build['archive']
            self.assertIn(name,('common-ground.zip','common-ground.tar.gz'))
            archive=source.parent/name
            with archive.open('rb') as stream:
                self.assertEqual(hashlib.file_digest(stream,'sha256').hexdigest(),build['sha256'])
            self.assertEqual((source.parent/'SHA256SUMS').read_text().strip(),
                             f"{build['sha256']}  {name}")
            extract=Path(tmp)/'archive';extract.mkdir()
            if name.endswith('.zip'):
                with zipfile.ZipFile(archive) as z:
                    for item in z.infolist():
                        path=PurePosixPath(item.filename)
                        self.assertTrue(path.parts and path.parts[0]=='common-ground')
                        self.assertFalse(path.is_absolute() or '..' in path.parts or '\\' in item.filename or ':' in item.filename)
                        self.assertNotEqual((item.external_attr>>16)&0o170000,0o120000)
                    z.extractall(extract)
            else:
                with tarfile.open(archive,'r:gz') as tar:
                    for item in tar.getmembers():
                        path=PurePosixPath(item.name)
                        self.assertTrue(path.parts and path.parts[0]=='common-ground')
                        self.assertFalse(path.is_absolute() or '..' in path.parts)
                    tar.extractall(extract,filter='data')
            (extract/'common-ground').rename(self.deployment_root)
            self.assertEqual(verify(self.deployment_root),manifest)
            self.exercise_deployment()
            self.assertEqual(verify(self.deployment_root),manifest)


if __name__=='__main__':
    candidate=os.environ.get('CG_TEST_DISTRIBUTION')
    if not candidate or not Path(candidate).is_dir():
        print('BLOCKED: CG_TEST_DISTRIBUTION must identify an extracted distribution',file=sys.stderr)
        raise SystemExit(75)
    unittest.main()
