"""Path representation normalization must not equate distinct targets."""
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from platform_support.windows_secure_files import _normal_path


class WindowsPathNormalization(unittest.TestCase):
    def test_extended_prefix_and_case_are_equivalent(self):
        self.assertEqual(_normal_path('\\\\?\\C:\\Users\\Example\\File'),
                         _normal_path('c:\\users\\example\\file'))

    def test_different_paths_and_short_names_are_not_guessed_equal(self):
        self.assertNotEqual(_normal_path('C:\\Users\\RUNNER~1'),
                            _normal_path('C:\\Users\\runneradmin'))
        self.assertNotEqual(_normal_path('C:\\A\\File'), _normal_path('C:\\B\\File'))

    def test_unc_is_not_silently_accepted(self):
        with self.assertRaises(ValueError):
            _normal_path('\\\\?\\UNC\\host\\share\\file')


if __name__ == '__main__':
    unittest.main()
