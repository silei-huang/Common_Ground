"""Compatibility entry point for the centrally registered legacy regression."""
from pathlib import Path
import subprocess
import sys

root=Path(__file__).resolve().parents[1]
raise SystemExit(subprocess.call([sys.executable,str(root/'tests/run.py'),'--group','legacy'],cwd=root))
