import json, os
from pathlib import Path
root=Path(os.environ.get('CG_AUDIT_OUTPUT','artifacts/network-packet-audit')).resolve()
evidence=[Path(p).resolve() for p in ('docs/network-packet-audit-samples','docs/card-dictionary-study','docs/m51-card-wire-samples')]
if any(root.is_relative_to(path) for path in evidence): raise ValueError('audit output must not overwrite historical evidence')
stats=json.loads((root/'statistics.json').read_text());dec=json.JSONDecoder()
def fields(s):
 i=1;out={}
 while i<len(s)-1:
  start=i;k,j=dec.raw_decode(s,i);i=j+1;vstart=i;_,i=dec.raw_decode(s,i);out[k]={'bytes':len(s[start:i].encode()),'raw':s[vstart:i]};i+=1
 return out
for entry in stats['samples']:
 raw=(root/(entry['name']+'.json')).read_text();f=fields(raw);entry['raw_fields']={k:v['bytes'] for k,v in f.items()};p=fields(f['private']['raw']);entry['raw_private_fields']={k:v['bytes'] for k,v in p.items()};entry['raw_bytes_check']=sum(v['bytes'] for v in f.values())+len(f)-1+2
(root/'statistics.json').write_text(json.dumps(stats,ensure_ascii=False,indent=2)+'\n')
