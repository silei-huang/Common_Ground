import sys, unittest
from pathlib import Path
from unittest.mock import patch
sys.path.insert(0,str(Path(__file__).resolve().parents[2]/'management'))
import component_build as b
class Dependencies(unittest.TestCase):
    def test_required_batch(self):
        missing=[('Rust',('cargo',),'rust','cargo'),('Node',('node',),'node','nodejs')]
        with patch.object(b,'missing_tools',side_effect=[missing,[]]),patch.object(b.sys.stdin,'isatty',return_value=True),patch('builtins.input',return_value='y') as ask,patch.object(b,'install_tools') as install:
            b.confirm_required(('server','web'));ask.assert_called_once();install.assert_called_once_with(missing)
    def test_refusal_and_noninteractive(self):
        for interactive in (True,False):
            with patch.object(b,'missing_tools',return_value=[('Rust',(),None,'cargo')]),patch.object(b.sys.stdin,'isatty',return_value=interactive),patch('builtins.input',return_value='n') as ask,patch.object(b,'install_tools') as install:
                with self.assertRaises(RuntimeError):b.confirm_required(('server',))
                install.assert_not_called();self.assertEqual(ask.call_count,int(interactive))
    def test_shared_environment(self):
        with patch.object(b,'confirm_required') as confirm,patch.object(b,'run') as run,patch.object(b,'record_build'):
            b.prepare('all');confirm.assert_called_once();calls=[tuple(map(str,c.args)) for c in run.call_args_list];self.assertEqual(sum('pip' in c for c in calls),1);self.assertEqual(sum('cargo' in c for c in calls),1);self.assertEqual(sum('ci' in c for c in calls),1)
    def test_optional_failure(self):
        with patch.object(b.shutil,'which',return_value=None),patch('builtins.input',return_value='y'),patch.object(b,'install_tools',side_effect=RuntimeError('failed')):
            self.assertIsNone(b.optional('cloudflared','cloudflared',True))
