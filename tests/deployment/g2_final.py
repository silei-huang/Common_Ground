import sys,tempfile,unittest
from pathlib import Path
from unittest.mock import patch
sys.path.insert(0,str(Path(__file__).resolve().parents[2]/'management'))
import versioning as v
from local_route import effective_url
class Final(unittest.TestCase):
    def test_route(self):
        env={'CG_LOCAL_SERVER_ID':'local','CG_LOCAL_BATTLE_GATEWAY_PORT':'9602','CG_LOCAL_PREVIOUS_MANAGEMENT_PORT':'9604','CG_LOCAL_MANAGEMENT_PORT':'9603'}
        old='ws://127.0.0.1:9602/management'
        self.assertEqual(effective_url('local',old,env),'ws://127.0.0.1:9603/management')
        self.assertEqual(effective_url('remote',old,env),old)
        remote='wss://example.org:9602/management'
        self.assertEqual(effective_url('local',remote,env),remote)
    def test_build(self):
        with tempfile.TemporaryDirectory() as tmp,patch.object(v,'ROOT',Path(tmp)):
            root=Path(tmp);(root/'VERSION').write_text('0.1.0');p=root/'client/dist/index.html';p.parent.mkdir(parents=True);p.write_text('a');(root/'server/config').mkdir(parents=True);(root/'server/config/battle.json').write_text('{}');(root/'client/package.json').write_text('{"version":"0.1.0"}')
            self.assertFalse(v.version_info('web')['build_verified']);v.record_build('web');v.require_builds('web')
            p.write_text('b');self.assertFalse(v.version_info('web')['build_verified'])
            with self.assertRaises(ValueError):v.require_builds('web')
            v.record_build('web');(root/'VERSION').write_text('0.2.0');self.assertFalse(v.version_info('web')['build_verified'])
