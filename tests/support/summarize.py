#!/usr/bin/env python3
"""Summarize synthetic Battle collision traces; accepts a CSV path."""
import csv, math, sys
from collections import defaultdict
cases = defaultdict(list)
with open(sys.argv[1], newline='', encoding='utf-8') as stream:
    for row in csv.DictReader(stream):
        cases[(row['mode'], row['scenario'])].append(row)
print('| 模式 | 场景 | 主动方／目标累计路径 | 目标净位移 (x,y) | 最大重叠 | 几何接触／近接触秒数 | 主动方／目标平均及峰值速度 |')
print('| --- | --- | --- | --- | --- | --- | --- |')
for (mode, scene), rows in cases.items():
    first, last = rows[0], rows[-1]
    active = rows[1:]
    a = sum(float(r['player_speed']) / 60 for r in active)
    b = sum(float(r['target_speed']) / 60 for r in active)
    dx = float(last['target_x']) - float(first['target_x'])
    dy = float(last['target_y']) - float(first['target_y'])
    strict = 0
    for r in active:
        distance = math.hypot(float(r['player_x'])-float(r['target_x']),float(r['player_y'])-float(r['target_y']))
        if r['obstacle2_x']:
            distance = min(distance,math.hypot(float(r['player_x'])-float(r['obstacle2_x']),float(r['player_y'])-float(r['obstacle2_y'])))
        strict += distance <= 10 + 1e-6
    near = sum(int(r['contact']) for r in active)
    peak_a=max(float(r['player_speed']) for r in active);peak_b=max(float(r['target_speed']) for r in active)
    overlap=max(float(r['overlap']) for r in active)
    print(f'| {mode.upper()} | {scene} | {a:.3f} / {b:.3f} | ({dx:.3f}, {dy:.3f}) | {overlap:.3f} | {strict/60:.3f} / {near/60:.3f} | {a/4:.3f} / {b/4:.3f}；{peak_a:.3f} / {peak_b:.3f} |')
