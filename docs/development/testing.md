# 开发测试与浏览器依赖

本页说明当前仓库的测试入口。执行测试应使用自己的隔离数据目录和测试凭据，不使用其他人的私钥、授权包或正在运行的服务；浏览器尺寸模拟不等于真实设备验收。

## 基础工具和回归

安装 Rust/Cargo、Python 3（含 venv/pip）、C 编译器、Node.js 和 npm。Python 依赖由 `controller/requirements.txt` 列出，客户端依赖由 `client/package-lock.json` 固定。测试代码使用 Node 的 `--experimental-strip-types` 执行 TypeScript；应使用支持该选项的 Node 版本。当前 CI 使用 Node 22、Python 3.11 和 Rust stable，在 macOS、Ubuntu 与 Windows 上运行。

```sh
python3 -m venv controller/.venv
controller/.venv/bin/pip install -r controller/requirements.txt
npm --prefix client ci
cargo build --locked --manifest-path server/Cargo.toml
controller/.venv/bin/python tests/run.py
```

统一入口为 `python tests/run.py`（使用已安装项目依赖的本机 Python）。无测试选择参数时默认选择 `source-full`，使用 4 个 worker；仅执行当前操作系统适用的测试，其他平台项目标记 SKIP。独占测试仍串行。`--jobs 1` 可改为串行，`--id TEST_ID` 或 `--group GROUP` 可选择专项，`--list`、`--inventory`、`--help` 仅查询。`source-full` 不包含独立发行部署验收及管理员权限专项测试；Windows 管理员权限专项可通过 `--group privileged` 显式执行；人工测试及缺失依赖不能视为通过。

Windows PowerShell 对应环境准备：

```powershell
py -3.11 -m venv controller/.venv
.\controller\.venv\Scripts\python.exe -m pip install -r controller/requirements.txt
npm --prefix client ci
cargo build --locked --manifest-path server/Cargo.toml
.\controller\.venv\Scripts\python.exe tests/run.py
```

## 0.2.0 Alpha 已知测试限制

Windows 的 `browser.self.authorization.code-server` 尚未通过。此前失败发生在测试故意制造首次战斗连接失败、重新准备开战后的双浏览器输入就绪等待阶段。专项实验中，串行原始 10 秒等待、串行 60 秒等待、串行调整 Chromium 后台调度参数并恢复 10 秒等待三组均为 0/3 通过；最后一组的详细失败位置尚未确认。参见 [A/B 实验](https://github.com/silei-huang/Common_Ground/actions/runs/53048095143) 和 [C 实验](https://github.com/silei-huang/Common_Ground/actions/runs/53051866809)。诊断任务成功完成不代表被测用例通过。

Windows 实机正常本机对战流程已有手动验证，但不覆盖上述故障恢复路径，也不替代完整发行验收。根因未确认；保留原测试及失败状态，0.2.0 不作为稳定版。

## 可选浏览器检查

浏览器脚本通过 `tests/browser-dependency.mjs` 加载 `playwright-core`。它是测试工具，当前不包含在客户端生产依赖中。可在仓库外创建工具目录并指定模块路径；以下为 Unix shell 示例，`TOOL_DIR` 应指向自己的目录：

```sh
TOOL_DIR="${TMPDIR:-/tmp}/cg-browser-tools"
npm install --prefix "$TOOL_DIR" playwright-core
export CG_PLAYWRIGHT_MODULE="$TOOL_DIR/node_modules/playwright-core/index.mjs"
# 可选：指定自己的 Chrome 或 Chromium 可执行文件。
# export CG_CHROME_PATH="/path/to/chrome"
node --experimental-strip-types tests/client/charging-pig-browser.mjs
```

不设置 `CG_CHROME_PATH` 时脚本使用 Playwright 的 `chrome` channel，要求本机安装可被该 channel 发现的 Chrome；使用自定义 Chromium 时需显式提供其可执行文件。需要 Python 的浏览器集成默认使用 `controller/.venv/bin/python`，也可用 `CG_TEST_PYTHON` 指定已安装项目 Python 依赖的解释器。Windows 使用原生 Python 环境及对应的虚拟环境路径，也可通过 `CG_TEST_PYTHON` 显式指定解释器。

网络、浏览器及服务测试会启动临时本地进程和监听端口，应检查各脚本的环境要求与清理逻辑，不对正在使用的真实服务或授权目录运行破坏性操作。

Windows PowerShell 浏览器工具配置示例：

```powershell
$TOOL_DIR = Join-Path $env:TEMP 'cg-browser-tools'
npm install --prefix "$TOOL_DIR" playwright-core
$env:CG_PLAYWRIGHT_MODULE = Join-Path $TOOL_DIR 'node_modules/playwright-core/index.mjs'
$env:CG_TEST_PYTHON = (Resolve-Path 'controller/.venv/Scripts/python.exe').Path
node --experimental-strip-types tests/client/charging-pig-browser.mjs
```

## 部署与授权回归

完成组件构建后，在无冲突的测试环境运行。以下还包括 CI 中独立执行的版本一致性和控制端单元测试：

```sh
python3 management/bump_version.py "$(cat VERSION)" --check
controller/.venv/bin/python tests/managed/controller-unit.py
controller/.venv/bin/python -m unittest discover -s tests/deployment -p 'management_lifecycle_*.py' -v
controller/.venv/bin/python -m unittest discover -s tests/deployment -p 'authorization_*.py' -v
controller/.venv/bin/python tests/authorization/cors.py
```

Windows PowerShell 对应命令：

```powershell
$PY = '.\controller\.venv\Scripts\python.exe'
& $PY management/bump_version.py (Get-Content VERSION -Raw).Trim() --check
& $PY tests/managed/controller-unit.py
& $PY -m unittest discover -s tests/deployment -p 'management_lifecycle_*.py' -v
& $PY -m unittest discover -s tests/deployment -p 'authorization_*.py' -v
& $PY tests/authorization/cors.py
$env:CG_AUTH_BROWSER = '1'
```

需要浏览器授权恢复检查时设置 `CG_AUTH_BROWSER=1` 和上述 `CG_PLAYWRIGHT_MODULE`；CI 使用 `CG_BUNDLED_CHROMIUM=1` 及 Playwright 安装的 Chromium。CI 的公网测试使用模拟隧道，不代表真实公网验收。实际 CI 步骤见 `.github/workflows/ci.yml`。
