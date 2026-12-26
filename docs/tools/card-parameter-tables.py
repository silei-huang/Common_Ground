#!/usr/bin/env python3
"""Check or regenerate explicitly delimited card parameter documentation."""
import argparse
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
START = '<!-- BEGIN GENERATED CARD PARAMETERS -->'
END = '<!-- END GENERATED CARD PARAMETERS -->'


def render(parameters):
    lines = [
        START,
        '## 当前默认非等级参数（配置快照）',
        '',
        '下表逐项列出当前 `server/config/battle.json` 中该定义的默认数值，供核对配置；配置文件是实际权威来源。字段可由效果实现、公共路径或兼容逻辑消费，列入本表不代表每一项均已单独验证，也不代表原版精确数值。具体单位和生效条件以本页机制说明及对应实现为准；等级数值另见等级表。',
        '',
        '| 配置键 | 当前默认值 |',
        '| --- | ---: |',
    ]
    for key, value in parameters.items():
        if isinstance(value, bool) or not isinstance(value, (int, float)):
            raise ValueError(f'unsupported parameter type for {key}')
        lines.append(f'| `{key}` | {value} |')
    lines.append(END)
    return '\n'.join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write', action='store_true', help='update only delimited generated sections')
    args = parser.parse_args()
    definitions = json.loads((ROOT / 'server/config/battle.json').read_text())['card_definitions']
    files = sorted((ROOT / 'docs/specifications/cards').glob('*.md'))
    count = 0
    failures = []
    for path in files:
        text = path.read_text()
        begin, end = text.count(START), text.count(END)
        definition = definitions.get(path.stem)
        params = definition.get('parameters', {}) if definition else {}
        if not begin and not end:
            if params:
                failures.append(f'{path.relative_to(ROOT)}: missing generated section')
            continue
        if begin != 1 or end != 1 or text.index(START) > text.index(END) or not params:
            failures.append(f'{path.relative_to(ROOT)}: invalid markers or missing parameters')
            continue
        start = text.index(START)
        finish = text.index(END, start) + len(END)
        expected = render(params)
        if text[start:finish] != expected:
            if args.write:
                path.write_text(text[:start] + expected + text[finish:])
            else:
                failures.append(f'{path.relative_to(ROOT)}: section differs from default configuration')
        count += 1
    print(f'checked {count} generated parameter sections; {len(failures)} errors')
    for failure in failures:
        print(failure)
    return int(bool(failures))


if __name__ == '__main__':
    raise SystemExit(main())
