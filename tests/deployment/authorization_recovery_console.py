import io,sys,unittest
from pathlib import Path
from unittest.mock import patch
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'management'))
import simple_console as console

class Terminal(io.StringIO):
    def isatty(self):return True

class Recovery(unittest.TestCase):
    def test_stale_prompt_cannot_approve_next(self):
        first='a'*32;second='b'*32
        def row(i):return {'id':i,'created':100,'outcome':'pending','message':i}
        polls=iter([[row(first)],[row(second)],[row(second)]])
        actions=[]
        def request(path,payload):
            if payload['type']=='pending_list':return {'type':'pending_list','requests':next(polls)}
            actions.append(payload);return {'type':'pending_approved'}
        class Stop:
            n=0
            def wait(self,t):self.n+=1;return self.n>3
        out=io.StringIO()
        with patch.object(console,'request',request),patch.object(console.time,'time',return_value=100),patch.object(console.time,'monotonic',side_effect=[0,0,3,3,3]),patch.object(console.sys,'stdin',Terminal('y\ny '+second+'\n')),patch.object(console.select,'select',side_effect=[([],[],[]),([1],[],[]),([1],[],[])]),patch.object(console.sys,'stdout',out):
            console.run_simple(None,'test',Stop(),[])
        self.assertEqual(actions,[{'type':'pending_approve','id':second}])
        self.assertIn('当前申请已失效',out.getvalue())
        self.assertIn('请确认当前申请',out.getvalue())
