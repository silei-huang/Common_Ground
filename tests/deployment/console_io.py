"""Console input polling preserves ordered lines and EOF without select on Windows."""
import io
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'management'))
from console_io import ConsoleInput, configure_console_output


class ConsoleInputTests(unittest.TestCase):
    def test_windows_output_handles_unencodable_text(self):
        raw = io.BytesIO()
        stream = io.TextIOWrapper(raw, encoding='cp1252')
        configure_console_output(windows=True, streams=(stream,))
        stream.write('可选工具未安装')
        stream.flush()
        self.assertTrue(raw.getvalue())
        self.assertEqual(stream.encoding, 'cp1252')

    def test_utf8_output_preserves_unicode(self):
        raw = io.BytesIO()
        stream = io.TextIOWrapper(raw, encoding='utf-8')
        configure_console_output(windows=True, streams=(stream,))
        stream.write('可选工具未安装')
        stream.flush()
        self.assertEqual(raw.getvalue().decode('utf-8'), '可选工具未安装')

    def test_selector_path_does_not_read_until_ready(self):
        stream = io.StringIO('one\n')
        ready = iter([([], [], []), ([stream], [], [])])
        console = ConsoleInput(stream, threaded=False, selector=lambda *_: next(ready))
        self.assertEqual(console.poll(), (False, None))
        self.assertEqual(console.poll(), (True, 'one\n'))
        console.close()

    def test_threaded_path_delivers_lines_then_eof(self):
        console = ConsoleInput(io.StringIO('one\ntwo\n'), threaded=True)
        console.thread.join(timeout=2)
        self.assertFalse(console.thread.is_alive())
        self.assertEqual(console.poll(), (True, 'one\n'))
        self.assertEqual(console.poll(), (True, 'two\n'))
        self.assertEqual(console.poll(), (True, ''))
        self.assertEqual(console.poll(), (False, None))
        console.close()

    def test_threaded_read_errors_are_not_silenced(self):
        class Broken:
            def readline(self):
                raise OSError('console failure')
        console = ConsoleInput(Broken(), threaded=True)
        console.thread.join(timeout=2)
        with self.assertRaisesRegex(OSError, 'console failure'):
            console.poll()
        console.close()


if __name__ == '__main__':
    unittest.main()
