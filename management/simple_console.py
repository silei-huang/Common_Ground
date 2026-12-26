"""Small local-only console for the joint supervisor; no new authorization protocol."""
import json
import re
import select
import socket
import sys
import time

CODE_LIFETIME = 600
POLL_SECONDS = 2


def request(path, payload):
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as conn:
        conn.settimeout(5)
        conn.connect(str(path))
        conn.sendall(json.dumps(payload).encode())
        conn.shutdown(socket.SHUT_WR)
        chunks = []
        while True:
            chunk = conn.recv(65536)
            if not chunk:
                break
            chunks.append(chunk)
        return json.loads(b''.join(chunks))


def pending_rows(result, now):
    if result.get('type') != 'pending_list':
        raise ValueError('无法获取待审核申请')
    return {row['id']: row for row in result['requests']
            if row.get('outcome') == 'pending'
            and isinstance(row.get('created'), int)
            and 0 <= now - row['created'] < 120
            and re.fullmatch(r'[0-9a-f]{32}', row['id'])}


def safe_message(value):
    return ''.join(c if c.isprintable() else ' ' for c in str(value))[:300]


def run_simple(path, web_url, stopping, children):
    print(f'游戏已启动。请将此网址分享给玩家：{web_url or "未配置"}', flush=True)
    print('输入 1 生成一次性授权码（有效期 10 分钟）。申请到达后自动提示。\n当前申请直接输入 y 批准或 n 拒绝。\n其他管理请使用 ./cg 或 ./cg-public；Ctrl+C 结束本次服务。', flush=True)
    if not sys.stdin.isatty():
        print('当前不是交互终端，简易授权操作不可用。', flush=True)
    active = None
    explicit = False
    rows = {}
    next_poll = 0
    failed = False
    while not stopping.wait(.25):
        if any(child.poll() is not None for _, child in children):
            raise RuntimeError('组件已退出；停止本次联合服务')
        if not sys.stdin.isatty():
            continue
        try:
            if time.monotonic() >= next_poll:
                next_poll = time.monotonic() + POLL_SECONDS
                rows = pending_rows(request(path, {'type': 'pending_list'}), int(time.time()))
                if active is not None and active not in rows:
                    active = None
                    explicit = True
                    print("当前申请已失效或已处理。", flush=True)
                if active is None and rows:
                    active = min(rows, key=lambda key: (rows[key]["created"], key))
                    print(f'\n收到新的授权申请。\n留言：{safe_message(rows[active].get("message", ""))}\n批准 (y) / 拒绝 (n)：', flush=True)
                    if explicit:
                        print(f"为避免误操作，请输入 y {active} 或 n {active}。", flush=True)
                failed = False
            if not select.select([sys.stdin], [], [], 0)[0]:
                continue
            line = sys.stdin.readline()
            if not line:
                return
            words = line.strip().split()
            if not words:
                continue
            if words == ['1']:
                result = request(path, {'type': 'code_create', 'lifetime': CODE_LIFETIME, 'note': 'play'})
                if result.get('type') == 'code_created':
                    print('一次性授权码（10 分钟内有效）：' + result['code'], flush=True)
                else:
                    print('授权操作错误。\n如需进一步排查，请使用 ./cg 或 ./cg-public。', flush=True)
            elif words[0] in ('y', 'n') and len(words) <= 2:
                if active is None:
                    print('当前没有待审核申请。', flush=True)
                    continue
                if (explicit or len(words) == 2) and words[1:] != [active]:
                    print(f'请确认当前申请：y {active} 或 n {active}', flush=True)
                    continue
                rows = pending_rows(request(path, {'type': 'pending_list'}), int(time.time()))
                if active not in rows:
                    print('当前申请已失效或已处理，请等待下一条提示。', flush=True)
                    active = None
                    explicit = True
                    next_poll = 0
                    continue
                approve = words[0] == 'y'
                result = request(path, {'type': 'pending_approve' if approve else 'pending_reject', 'id': active})
                expected = 'pending_approved' if approve else 'pending_rejected'
                print(('申请已批准' if approve else '申请已拒绝') if result.get('type') == expected else '操作未完成；申请可能已失效。', flush=True)
                active = None
                explicit = False
                next_poll = 0
            else:
                print('请输入 1、y 或 n。', flush=True)
        except (OSError, ValueError, KeyError, TypeError) as error:
            if not failed:
                print('授权操作错误。请稍后重试。\n如需进一步排查，请使用 ./cg 或 ./cg-public。', flush=True)
            failed = True
