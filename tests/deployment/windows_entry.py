"""Windows wrappers route to the same production Python entry points."""
import os
from pathlib import Path
import subprocess
import shutil
import tempfile
import sys
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'management'))
import windows_entry
import public_start
import joint


class WindowsEntry(unittest.TestCase):
    def test_public_start_uses_native_python_entry_on_windows(self):
        self.assertEqual(public_start.cg_command('nt'),
                         [sys.executable, str(ROOT / 'management/windows_entry.py'), 'cg'])
        self.assertEqual(public_start.cg_command('posix'), [str(ROOT / 'cg')])

    def test_joint_setup_uses_shared_component_entry(self):
        with patch.object(joint, 'management_command', return_value=['python', 'entry', 'cg-server']) as command, \
                patch.object(joint.subprocess, 'run') as run:
            joint.call('cg-server', 'setup', '--data-dir', '目录 with spaces')
            command.assert_called_once_with('cg-server')
            run.assert_called_once_with(['python', 'entry', 'cg-server', 'setup', '--data-dir', '目录 with spaces'],
                                        cwd=ROOT, check=True)

    def test_dispatch_preserves_arguments(self):
        args = ['configure', '--data-dir', r'C:\带 空格\data']
        script, forwarded, kind = windows_entry.command('cg-server', args)
        self.assertEqual(script, ROOT / 'management/cg_cli.py')
        self.assertEqual(forwarded, ['server', *args])
        self.assertEqual(kind, 'server')
        script, forwarded, _ = windows_entry.command('play', ['--data-dir', 'some dir'])
        self.assertEqual(script, ROOT / 'management/public_start.py')
        self.assertEqual(forwarded, ['--simple', '--data-dir', 'some dir'])
        with self.assertRaises(ValueError):
            windows_entry.command('other', [])

    def test_all_wrapper_dispatch_contracts(self):
        args = ['status', '--data-dir', 'state with spaces']
        cases = [
            ('cg', 'joint.py', args, 'all'),
            ('cg-server', 'cg_cli.py', ['server', *args], 'server'),
            ('cg-controller', 'cg_cli.py', ['controller', *args], 'controller'),
            ('cg-web', 'component_web.py', args, 'web'),
            ('cg-public', 'public_start.py', args, None),
            ('play', 'public_start.py', ['--simple', *args], None),
        ]
        for mode, script, forwarded, kind in cases:
            with self.subTest(mode=mode):
                self.assertEqual(
                    windows_entry.command(mode, args),
                    (ROOT / 'management' / script, forwarded, kind),
                )

    @unittest.skipUnless(os.name == 'nt', 'requires Windows cmd.exe')
    def test_all_actual_wrappers_forward_arguments(self):
        with tempfile.TemporaryDirectory(prefix='cg-wrappers-') as tmp:
            root = Path(tmp)
            management = root / 'management'
            management.mkdir()

            shutil.copy2(
                ROOT / 'management/windows-entry.cmd',
                management / 'windows-entry.cmd',
            )

            (management / 'windows_entry.py').write_text(
                'import sys,json\n'
                'print(json.dumps(sys.argv[1:]))\n',
                encoding='ascii',
            )

            import json
            env = os.environ.copy()
            env['CG_PORTABLE_PYTHON'] = sys.executable

            for mode in (
                'cg', 'cg-server', 'cg-controller',
                'cg-web', 'cg-public', 'play',
            ):
                with self.subTest(mode=mode):
                    shutil.copy2(ROOT / (mode + '.cmd'), root / (mode + '.cmd'))
                    result = subprocess.run(
                        ['cmd.exe', '/d', '/c', mode + '.cmd',
                         'status', '--data-dir', 'state with spaces'],
                        cwd=root, env=env,
                        capture_output=True, text=True, timeout=30,
                    )
                    self.assertEqual(
                        result.returncode, 0,
                        result.stdout + result.stderr,
                    )
                    self.assertEqual(
                        json.loads(result.stdout),
                        [mode, 'status', '--data-dir', 'state with spaces'],
                    )

    def test_version_routes_without_running_setup(self):
        with patch.object(windows_entry.runpy, 'run_path') as run, \
                patch.object(windows_entry.subprocess, 'run') as build, \
                patch.object(sys, 'argv', ['original']):
            self.assertEqual(windows_entry.main(['cg-controller', 'version', '--json']), 0)
            self.assertEqual(sys.argv[1:], ['controller', 'version', '--json'])
            self.assertEqual(Path(sys.argv[0]), ROOT / 'management/component_build.py')
            run.assert_called_once()
            build.assert_not_called()

    def test_failed_setup_does_not_start_management(self):
        with patch.dict(os.environ, {}, clear=True), \
                patch.object(windows_entry.subprocess, 'run') as build, \
                patch.object(windows_entry.runpy, 'run_path') as run:
            build.return_value.returncode = 7
            self.assertEqual(windows_entry.main(['cg', 'setup']), 7)
            run.assert_not_called()
            self.assertNotIn('CG_SETUP_PREPARED', os.environ)

    @unittest.skipUnless(os.name == 'nt', 'requires Windows cmd.exe')
    def test_actual_cmd_version_on_windows(self):
        result = subprocess.run(['cmd.exe', '/d', '/c', str(ROOT / 'cg.cmd'), 'version'],
                                cwd=ROOT, text=True, capture_output=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('0.2.0', result.stdout)


    @unittest.skipUnless(os.name == 'nt', 'requires Windows cmd.exe')
    def test_unusable_launcher_falls_back_to_python(self):
        with tempfile.TemporaryDirectory(prefix='cg-entry-') as tmp:
            root = Path(tmp)
            management = root / 'management'
            management.mkdir()

            shutil.copy2(ROOT / 'cg.cmd', root / 'cg.cmd')
            shutil.copy2(
                ROOT / 'management/windows-entry.cmd',
                management / 'windows-entry.cmd',
            )

            # A real executable which rejects Python launcher arguments.
            fake = root / 'py.exe'
            shutil.copy2(
                Path(os.environ['SystemRoot']) / 'System32/where.exe',
                fake,
            )

            (management / 'windows_entry.py').write_text(
                'import sys\n'
                'print("fallback-entry-ran")\n'
                'print(sys.argv[1:])\n',
                encoding='ascii',
            )

            env = os.environ.copy()
            env.pop('CG_PORTABLE_PYTHON', None)
            env['PATH'] = os.pathsep.join([
                str(root),
                str(Path(sys.executable).parent),
                str(Path(os.environ['SystemRoot']) / 'System32'),
            ])

            probe = subprocess.run(
                ['cmd.exe', '/d', '/c',
                 'py -3 -c "import sys; sys.exit(0)"'],
                cwd=root, env=env,
                capture_output=True, text=True, timeout=30,
            )
            self.assertNotEqual(probe.returncode, 0)

            result = subprocess.run(
                ['cmd.exe', '/d', '/c', 'cg.cmd', 'version'],
                cwd=root, env=env,
                capture_output=True, text=True, timeout=30,
            )

            self.assertEqual(
                result.returncode, 0,
                result.stdout + result.stderr,
            )
            self.assertEqual(
                result.stdout.count('fallback-entry-ran'), 1,
            )
            self.assertIn("['cg', 'version']", result.stdout)


if __name__ == '__main__':
    unittest.main()
