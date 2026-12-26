import fcntl, json, os, socket, sys, tempfile, threading, time, unittest
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[2]/'management'))
from joint import request
class Stop(unittest.TestCase):
    def test_wait_for_lock_release(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp); path=root/'joint.sock'
            fd=os.open(root/'joint.sock.lock',os.O_CREAT|os.O_RDWR,0o600)
            fcntl.flock(fd,fcntl.LOCK_EX)
            listener=socket.socket(socket.AF_UNIX);listener.bind(str(path));listener.listen()
            def serve():
                with listener.accept()[0] as conn:
                    conn.recv(32);conn.sendall(b'OK')
                listener.close();time.sleep(.3);path.unlink();os.close(fd)
            thread=threading.Thread(target=serve);thread.start()
            try:
                self.assertEqual(request(root,'stop'),'OK')
                self.assertEqual(json.loads(request(root,'status'))['supervisor'],'stopped')
            finally:thread.join()
