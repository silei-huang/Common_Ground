"""Source deployment executable paths on each supported platform."""
import sys
import unittest
import tempfile
from unittest.mock import patch
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'management'))
from runtime_paths import npm_command, management_command, requires_posix_c_compiler, server_executable, venv_python


class RuntimePaths(unittest.TestCase):
    def test_paths_with_spaces_and_non_ascii(self):
        root = Path('workspace with spaces') / '目录'
        for platform, executable, python in (
            ('posix', 'common-ground-server', ('bin', 'python')),
            ('nt', 'common-ground-server.exe', ('Scripts', 'python.exe')),
        ):
            with self.subTest(platform=platform):
                self.assertEqual(server_executable(root, platform=platform),
                                 root / 'server' / 'target' / 'debug' / executable)
                self.assertEqual(venv_python(root, platform=platform),
                                 root / 'controller' / '.venv' / python[0] / python[1])

    def test_npm_command(self):
        self.assertEqual(npm_command(platform='posix'), ['npm'])
        with tempfile.TemporaryDirectory(prefix='npm path ') as tmp:
            root = Path(tmp)
            cli = root / 'node_modules/npm/bin/npm-cli.js'
            cli.parent.mkdir(parents=True)
            with patch('runtime_paths.shutil.which', side_effect=lambda name: str(root / name)):
                with self.assertRaises(RuntimeError):
                    npm_command(platform='nt')
                cli.touch()
                self.assertEqual(npm_command(platform='nt'), [str(root / 'node.exe'), str(cli)])

    def test_compiler_precheck_does_not_assume_unix_cc_on_windows(self):
        self.assertTrue(requires_posix_c_compiler(platform='posix'))
        self.assertFalse(requires_posix_c_compiler(platform='nt'))

    def test_component_commands_use_native_entry_on_windows(self):
        root = Path('目录 with spaces')
        for name in ('cg', 'cg-server', 'cg-controller', 'cg-web'):
            with self.subTest(name=name):
                self.assertEqual(management_command(name, root, platform='posix'), [str(root / name)])
                self.assertEqual(management_command(name, root, platform='nt'),
                                 [sys.executable, str(root / 'management' / 'windows_entry.py'), name])
        with self.assertRaises(ValueError):
            management_command('../unknown', root, platform='nt')


if __name__ == '__main__':
    unittest.main()
