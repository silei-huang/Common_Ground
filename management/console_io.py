"""Portable, nonblocking line polling for an interactive console."""
import os
import queue
import select
import threading


class ConsoleInput:
    def __init__(self, stream, *, selector=None, threaded=None):
        self.stream = stream
        self.selector = selector or select.select
        self.threaded = (os.name == 'nt') if threaded is None else threaded
        self.lines = queue.Queue(maxsize=16)
        self.closed = threading.Event()
        if self.threaded:
            self.thread = threading.Thread(target=self._read, daemon=True)
            self.thread.start()

    def _read(self):
        while not self.closed.is_set():
            try:
                line = self.stream.readline()
            except (OSError, ValueError) as error:
                line = error
            while not self.closed.is_set():
                try:
                    self.lines.put(line, timeout=0.1)
                    break
                except queue.Full:
                    pass
            if not isinstance(line, str) or line == '':
                return

    def poll(self):
        """Return (ready, line); EOF is a ready empty string, errors propagate."""
        if not self.threaded:
            if not self.selector([self.stream], [], [], 0)[0]:
                return False, None
            return True, self.stream.readline()
        try:
            line = self.lines.get_nowait()
        except queue.Empty:
            return False, None
        if isinstance(line, Exception):
            raise line
        return True, line

    def close(self):
        # A Windows console read can remain blocked until process exit; the
        # daemon thread never controls process shutdown or owns credentials.
        self.closed.set()


def configure_console_output(*, windows=None, streams=None):
    """Keep redirected Windows console output from failing on Unicode."""
    import sys
    if windows is None:
        windows = os.name == 'nt'
    if not windows:
        return
    if streams is None:
        streams = (sys.stdout, sys.stderr)
    for stream in streams:
        if hasattr(stream, 'reconfigure'):
            stream.reconfigure(errors='backslashreplace')
