"""Shared security code must participate in the Controller build fingerprint."""
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'management'))
import versioning


class SecurityFingerprint(unittest.TestCase):
    def test_shared_security_change_invalidates_controller_fingerprint(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for relative in (
                'controller/main.py', 'controller/VERSION',
                'controller/requirements.txt', 'controller/.venv/pyvenv.cfg',
                'gateway/controller_gateway.py', 'platform_support/secure_files.py',
            ):
                path = root / relative
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text('fixture', encoding='utf-8')
            with patch.object(versioning, 'ROOT', root):
                before = versioning.fingerprint('controller')
                (root / 'platform_support/secure_files.py').write_text('changed', encoding='utf-8')
                after = versioning.fingerprint('controller')
            self.assertNotEqual(before, after)


if __name__ == '__main__':
    unittest.main()
