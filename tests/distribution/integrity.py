"""Portable bundle integrity must fail closed without reading outside its root."""
import json
import os
from pathlib import Path
import sys
import subprocess
import tempfile
import unittest

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'management'))
import distribution_runtime as distribution

class Integrity(unittest.TestCase):
    def test_local_artifacts_rejected_before_packaging(self):
        sys.path.insert(0, str(ROOT/'distribution'))
        from build import check_bundle_boundary, local_artifact
        for name in ('._main.py', '__MACOSX', '.DS_Store', 'disk.VDI', 'guest.vbox',
                     'W1-R2-progress.md', 'CG-Windows', '.local-vm'):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as tmp:
                root=Path(tmp); (root/name).touch()
                self.assertTrue(local_artifact(name))
                with self.assertRaisesRegex(ValueError, 'local artifact'):
                    check_bundle_boundary(root)
        for name in ('windows_entry.py', 'windows_native.py', 'runtime-lock.json', 'python3.dll'):
            self.assertFalse(local_artifact(name))

    def fixture(self, root):
        (root/'bin').mkdir();(root/'bin'/'server').write_bytes(b'fixture')
        manifest={'schema':1,'files':distribution.records(root),'versions':{'server':'1'}}
        (root/distribution.MANIFEST).write_text(json.dumps(manifest))
        return manifest

    def test_tampered_and_unexpected_files_fail_closed(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);self.fixture(root);distribution.verify(root)
            (root/'bin'/'server').write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError,'integrity'):distribution.verify(root)
            (root/'bin'/'server').write_bytes(b'fixture');(root/'extra').write_text('x')
            with self.assertRaisesRegex(ValueError,'integrity'):distribution.verify(root)

    def test_manifest_cannot_address_parent(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);manifest=self.fixture(root)
            manifest['files']['../outside']={'sha256':'0'*64,'executable':False}
            (root/distribution.MANIFEST).write_text(json.dumps(manifest))
            with self.assertRaisesRegex(ValueError,'unsafe'):distribution.verify(root)

    def test_external_link_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);self.fixture(root)
            try:(root/'link').symlink_to(root.parent,target_is_directory=True)
            except (OSError,NotImplementedError):self.skipTest('symbolic links unavailable')
            with self.assertRaisesRegex(ValueError,'external|reparse'):distribution.verify(root)

    def test_manifest_link_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)/'bundle';root.mkdir()
            self.fixture(root)
            manifest=root/distribution.MANIFEST
            outside=root.parent/'outside.json'
            manifest.rename(outside)
            try:manifest.symlink_to(outside)
            except (OSError,NotImplementedError):
                self.skipTest('symbolic links unavailable')
            with self.assertRaisesRegex(ValueError,'regular file|reparse'):
                distribution.verify(root)

    @unittest.skipUnless(os.name=='nt','Windows junction test')
    def test_junction_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)/'bundle';root.mkdir()
            outside=root.parent/'outside';outside.mkdir()
            (outside/'private.txt').write_text('outside fixture')
            self.fixture(root)
            link=root/'junction'
            result=subprocess.run(
                ['cmd.exe','/d','/c','mklink','/J',str(link),str(outside)],
                capture_output=True
            )
            self.assertEqual(result.returncode,0,result.stderr)
            try:
                with self.assertRaisesRegex(ValueError,'reparse'):
                    distribution.verify(root)
            finally:
                os.rmdir(link)
            self.assertTrue((outside/'private.txt').is_file())

if __name__=='__main__':unittest.main()
