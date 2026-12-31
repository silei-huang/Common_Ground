"""Offline authorization uses the same protected private files on each platform."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from platform_support.secure_files import read_private_file


class WizardPrivateFiles(unittest.TestCase):
    def test_offline_roundtrip_and_private_file_protection(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            if os.name == 'nt':
                sys.path.insert(0, str(ROOT / 'tests' / 'deployment'))
                from windows_secure_files import private_acl
                private_acl(directory)

            def wizard(*arguments, ok=True):
                result = subprocess.run(
                    [sys.executable, str(ROOT / 'controller' / 'authorization_wizard.py'),
                     *map(str, arguments)], cwd=ROOT, capture_output=True, text=True,
                )
                self.assertEqual(result.returncode == 0, ok, result.stderr)

            file = lambda name: directory / name
            wizard('server-info', 'S1', 'ws://localhost:9004/battle', file('info'))
            wizard('a-request', file('info'), file('draft'), file('request'))
            wizard('b-approve', file('request'), file('controller'), file('response'))
            wizard('a-sign', file('draft'), file('response'), file('launcher'), file('registration'))
            launcher = json.loads(read_private_file(file('launcher'), 65536))
            controller = json.loads(read_private_file(file('controller'), 65536))
            self.assertEqual(launcher['pair_id'], controller['pair_id'])
            self.assertNotIn('private_pkcs8', file('registration').read_text())
            wizard('a-request', file('info'), file('draft'), file('other'), ok=False)
            if os.name == 'nt':
                import win32security
                private_acl(file('draft'), extra_sid=win32security.ConvertStringSidToSid('S-1-1-0'))
                wizard('a-sign', file('draft'), file('response'), file('other-a'), file('other-r'), ok=False)
            else:
                file('draft').chmod(0o644)
                wizard('a-sign', file('draft'), file('response'), file('other-a'), file('other-r'), ok=False)


if __name__ == '__main__':
    unittest.main()
