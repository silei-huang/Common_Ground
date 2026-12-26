"""Synchronize release and component versions; does not commit or tag."""
import argparse,json,re
from pathlib import Path
ROOT=Path(__file__).resolve().parent.parent

def changes(version):
    if not re.fullmatch(r'(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)',version):raise ValueError('Expected X.Y.Z')
    result={ROOT/'VERSION':version+'\n',ROOT/'controller/VERSION':version+'\n'}
    for name,package in [('server/Cargo.toml','common-ground-server'),('server/Cargo.lock','common-ground-server')]:
        path=ROOT/name
        text,n=re.subn(r'(?m)(^name = "'+package+r'"\nversion = ")[^"]+("$)',lambda m:m[1]+version+m[2],path.read_text())
        if n!=1:raise ValueError(f'Unexpected package layout: {name}')
        result[path]=text
    for name in ('client/package.json','client/package-lock.json'):
        path=ROOT/name;data=json.loads(path.read_text());data['version']=version
        if name.endswith('lock.json'):data['packages']['']['version']=version
        result[path]=json.dumps(data,ensure_ascii=False,indent=2)+'\n'
    return result

if __name__=='__main__':
    parser=argparse.ArgumentParser();parser.add_argument('version');parser.add_argument('--check',action='store_true');args=parser.parse_args()
    for path,text in changes(args.version).items():
        if args.check:
            if path.suffix=='.json':assert json.loads(path.read_text())==json.loads(text),path
            else:assert path.read_text()==text,path
        else:path.write_text(text)
