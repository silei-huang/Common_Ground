# 开发测试与浏览器依赖

本页说明当前仓库的测试入口。执行测试应使用自己的隔离数据目录和测试凭据，不使用其他人的私钥、授权包或正在运行的服务；浏览器尺寸模拟不等于真实设备验收。

## 基础工具和回归

安装 Rust/Cargo、Python 3（含 venv/pip）、C 编译器、Node.js 和 npm。Python 依赖由 `controller/requirements.txt` 列出，客户端依赖由 `client/package-lock.json` 固定。测试代码使用 Node 的 `--experimental-strip-types` 执行 TypeScript；应使用支持该选项的 Node 版本。当前 CI 使用 Node 22、Python 3.11 和 Rust stable，在 macOS 与 Ubuntu 上运行。

```sh
python3 -m venv controller/.venv
controller/.venv/bin/pip install -r controller/requirements.txt
npm --prefix client ci
cargo build --locked --manifest-path server/Cargo.toml
python3 tests/run-local-regression.py
```

统一回归运行 Rust 测试、客户端构建与脚本测试，并分别列出已知基线失败和意外失败；`rate-options` 在历史基线中有失败记录，应以本次输出为准，不能把已知失败计为通过。该入口不替代完整浏览器集成或人工验证。单项测试可按脚本实际需要选择 `node --experimental-strip-types tests/...`；网络测试通常需要预先构建服务端。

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

不设置 `CG_CHROME_PATH` 时脚本使用 Playwright 的 `chrome` channel，要求本机安装可被该 channel 发现的 Chrome；使用自定义 Chromium 时需显式提供其可执行文件。需要 Python 的浏览器集成默认使用 `controller/.venv/bin/python`，也可用 `CG_TEST_PYTHON` 指定已安装项目 Python 依赖的解释器。此默认路径使用 Unix 虚拟环境布局；Windows 原生路径和启动尚未在本项目验收。

网络、浏览器及服务测试会启动临时本地进程和监听端口，应检查各脚本的环境要求与清理逻辑，不对正在使用的真实服务或授权目录运行破坏性操作。

## 部署与授权回归

完成组件构建后，在无冲突的测试环境运行。以下还包括 CI 中独立执行的版本一致性和控制端单元测试：

```sh
python3 management/bump_version.py "$(cat VERSION)" --check
controller/.venv/bin/python tests/managed/controller-unit.py
python3 -m unittest discover -s tests/deployment -p 'g[23]_*.py' -v
controller/.venv/bin/python -m unittest discover -s tests/deployment -p 'g4_*.py' -v
controller/.venv/bin/python tests/authorization/cors.py
```

需要浏览器授权恢复检查时设置 `CG_AUTH_BROWSER=1` 和上述 `CG_PLAYWRIGHT_MODULE`；CI 使用 `CG_BUNDLED_CHROMIUM=1` 及 Playwright 安装的 Chromium。CI 的公网测试使用模拟隧道，不代表真实公网验收。实际 CI 步骤见 `.github/workflows/ci.yml`。
