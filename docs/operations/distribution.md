# Standalone distribution and release acceptance

## 独立发行包使用指南

从[下载入口](../../README.md#下载)选择匹配平台和架构的发行包，同时下载 SHA256SUMS。macOS 可用 `shasum -a 256 文件名`，Linux 可用 `sha256sum 文件名`，Windows PowerShell 可用 `Get-FileHash -Algorithm SHA256 文件名`，将结果与校验文件中对应文件的摘要比较。校验通过后解压到新目录，进入包含管理入口的 common-ground 目录。

| 操作 | macOS / Linux | Windows PowerShell |
|---|---|---|
| 初始化 | `./cg setup` | `.\cg.cmd setup` |
| 本机启动 | `./cg start --local` | `.\cg.cmd start --local` |
| 公网开服 | `./play` | `.\play.cmd` |
| 查看状态 | `./cg status` | `.\cg.cmd status` |
| 停止 | `./cg stop` | `.\cg.cmd stop` |

独立发行包无需另行安装 Python、Node.js 或 Rust；公网开服仍需自行安装 cloudflared。运行数据和身份应保存在发行包目录之外。更新前停止服务并备份数据，下载新版发行包到新目录，不使用源码 `update` 命令。已有配置不应强制覆盖；遇到不兼容提示时保留原数据并按新版本说明处理。更多操作见[开服指南](../guides/hosting.md)及[命令参考](cli-reference.md)。

## 0.2.0 Alpha 发行限制

Windows 已知未通过的自动化测试及手动验证边界见[测试说明](../development/testing.md#020-alpha-已知测试限制)。本版本不是稳定版。下载资产以 Releases 实际发布内容为准。

自动发行 workflow 默认要求全部平台 acceptance 成功。仅 v0.2.0 获准在验收失败时尝试发行 Alpha，仍须满足发行资产完整性及 SHA-256 校验要求，并标记为 Pre-release。若负责人决定在已知失败下发行 Alpha，必须单独明确授权、核对实际发行包及校验值，并披露未通过项目；不得将失败、跳过或未运行记为通过，也不得据此降低稳定版验收标准。

## Maintainer build and acceptance

Use the same committed source tree on each target. Build tools: Python 3.11,
Rust stable, Node 22, npm, and zstd (or Python zstandard for accept.py).
Install controller requirements and run `npm ci --prefix client` before building.

`python distribution/accept.py --output artifacts/release --full` builds the
locked native runtime, checks the archive checksum, extracts the actual archive
into a Unicode/space path, and runs the unified full, platform and privileged registries.
The output directory must not exist. On Linux x64 provide `--linux-filename`
and `--linux-sha256` from the official 20260623 release; do not guess the digest.
For offline runtime reuse provide `--runtime PATH --runtime-sha256 HASH`;
for wheel reuse provide `--inputs PREVIOUS_OUTPUT/inputs`. Retain wheelhouses
and locks separately for each target. A first build resolves transitive wheels;
subsequent locked builds reuse their exact hashes. This is input repeatability,
not a guarantee of bit-identical binaries across toolchains.

Full acceptance needs browser dependencies, free loopback ports, and on Windows
an elevated test runner for the independent low-user security test. BLOCKED and
NOT RUN are not passes. Historical manual benchmarks are reported separately.
Use `CG_PLAYWRIGHT_MODULE`, `CG_CHROME_PATH` or `CG_BUNDLED_CHROMIUM` and
`PLAYWRIGHT_BROWSERS_PATH` as appropriate. The authorized tag release workflow prepares
Chromium and runs on Linux x64, macOS ARM64 and Windows x64. Verify actual runner
architecture in reports. Do not dispatch or push without release-owner approval.
The existing general CI still triggers on push/pull request.

For the same source checks used by general CI, run
`python tests/run.py --group ci-main --group ci-platform --group browser --jobs 4`
with the browser dependencies available. The isolated report records tool versions,
output encoding, process and native system architecture, platform and whether build artifacts existed at the start; a missing
browser version is recorded as unknown. It also records the source identity and test
outcomes. Windows' independent low-user security check remains a separate privileged
gate and must be run from an elevated session; it is not implied by the source checks.
The Windows platform checks include a redirected CP1252 startup test, so an ambient
UTF-8 setting is not needed to exercise that compatibility boundary.

Distribute only the archive and independently published SHA256SUMS. The internal
manifest detects damage, not malicious replacement of both payload and manifest.
Extract to a new directory; use cg/cg.cmd and the component wrappers. No build
runtime or external Python/Node/Rust is required on the recipient machine.
Keep mutable data outside the extracted package. See deployment.md and
cli-reference.md for command contracts. Review collected third-party notices
before public redistribution; automated collection is not legal clearance.

Full acceptance / stable release gate: clean source commit, matching runtime target, archive checksum,
actual archive deployment, full registry with no FAIL/BLOCKED/NOT RUN acceptance
checks, independent Windows low-user result, native platform reports, and review
of skipped/manual checks. ARM64 VM x64 emulation is supplemental evidence only.
