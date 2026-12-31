# 进阶部署与管理

普通开服先阅读[从零开始开服](../guides/hosting.md)，仅参战请阅读[玩家参战指南](../guides/playing.md)。本文面向部署者，涵盖联合管理、独立组件和网络边界。项目尚处实验阶段，不保证生产环境适用性。

## Windows 原生操作

Windows 使用 PowerShell，在项目根目录执行以下命令；CMD 中可省略 `.\` 前缀。本文其余 Unix 示例中的入口均有对应 `.cmd` 文件：

| Unix | Windows PowerShell |
|---|---|
| `./cg` | `.\cg.cmd` |
| `./play` | `.\play.cmd` |
| `./cg-public` | `.\cg-public.cmd` |
| `./cg-server` | `.\cg-server.cmd` |
| `./cg-controller` | `.\cg-controller.cmd` |
| `./cg-web` | `.\cg-web.cmd` |

Windows 默认数据目录为用户主目录下的 `.common-ground`（PowerShell：`$HOME\.common-ground`）。含空格的路径用引号包住。无需执行 `chmod`、Homebrew 或 apt-get 命令。

源码安装请先安装 Python 3.11、Rust/Cargo（MSVC 工具链及 Visual Studio C++ Build Tools）、Node.js 22/npm，并确认 `py -3 --version` 或 `python --version`、`cargo --version`、`node --version` 和 `npm --version` 可用。独立发行包无需这些开发工具。公网开服可按 Cloudflare 官方说明安装 cloudflared，确认 `cloudflared --version` 可用后执行 `.\play.cmd`；也可通过 `--cloudflared` 指定实际程序路径。

常用排查：

```powershell
.\cg.cmd status
.\cg.cmd inspect
.\cg.cmd version
$env:CG_VERBOSE = '1'
.\cg.cmd start
# 停止后清除本次环境变量
Remove-Item Env:CG_VERBOSE
```

自定义公网入口示例中的域名仍须替换，Windows 将 `./cg` 改为 `.\cg.cmd`，其余参数不变。独立控制端的 `--server-link` 使用实际 Windows 文件路径。

## 首次安装遇到问题

独立发行包无需安装开发工具，使用方法见[发行指南](distribution.md)。以下工具要求仅适用于源码安装。

源码首次安装需要 Python（含 venv/pip）、Rust/Cargo、C 编译器和 Node.js/npm。当前 CI 使用 Python 3.11 和 Node.js 22。先确认 `python3 --version` 可运行；macOS 可使用 [Python 官方安装包](https://www.python.org/downloads/macos/)，Ubuntu 可执行 `sudo apt-get update` 和 `sudo apt-get install python3 python3-venv python3-pip`。输入系统密码时终端通常不会显示字符。

macOS/Linux 源码安装的 `./cg setup` 会检查必需工具并按提示安装；自动安装依赖已有 Homebrew 或 apt-get。Windows 请先按上节准备工具，再执行 `.\cg.cmd setup`。macOS 缺少 Homebrew 时参考 [Homebrew 安装说明](https://brew.sh/)，C 编译器可通过 `xcode-select --install` 安装。拒绝必需工具会停止安装。Git 和 cloudflared 为可选工具，不应仅凭 setup 成功判断它们已经安装。

ZIP 解压后若提示 Permission denied，在项目目录执行 `chmod +x cg cg-public play cg-server cg-controller cg-web`，再重试。

公网开服前安装 cloudflared：macOS 已有 Homebrew 时执行 `brew install cloudflared`，其他情况参考 [cloudflared 安装说明](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/downloads/)。执行 `cloudflared --version` 确认安装成功。仅本机测试不需要 cloudflared。

也可通过 Git 下载源码：`git clone https://github.com/silei-huang/Common_Ground.git`，再执行 `cd Common_Ground`。默认获取当前分支，不一定是正式发行版本；仓库 Code → Download ZIP 同样如此。指定版本优先使用对应 Release 的源码 ZIP。

更新前停止所有服务并备份运行数据及身份（默认 `~/.common-ground`）。独立发行包应下载新版匹配平台的发行包并解压到新目录，保留已备份的数据及身份，按新版本说明初始化或复用兼容配置；不得使用 `update` 更新发行包。源码 ZIP 安装可下载新版到新目录，再执行 `./cg setup`；Git 安装的更新条件见[管理命令参考](cli-reference.md)。更新后重新开服并发送新地址。若 `./play` 启动失败，可停止后改用 `./cg-public` 查看详细信息，不要同时运行两个入口。

## 联合服务与端口

默认数据目录 `~/.common-ground`；联合命令可通过 `--data-dir` 指定其他目录，后续命令必须使用同一目录。备份运行数据及身份材料，勿提交到 Git。默认监听本机，实际端口以 `./cg inspect` 和 `./cg status` 为准。

| 服务 | 新实例默认端口 | 公网入口 |
|---|---:|---|
| 服务器 | 9601 | 否 |
| 战斗网关 | 9602 | `/battle` WebSocket |
| 管理网关 | 9603 | 否 |
| 控制端 | 9604 | 否 |
| 控制端网关 | 9605 | HTTP(S) |
| 网页客户端 | 9606 | HTTP(S) |

首次初始化可使用 `--server-port`、`--server-gateway-port`、`--management-gateway-port`、`--controller-port`、`--controller-gateway-port`、`--web-port`。未指定管理端口时新实例采用战斗网关 + 1；已有实例保留实际配置。端口不得冲突。`configure` 只更新公开地址，不修改监听端口。

完整命令见[管理命令参考](cli-reference.md)。

源码联合启动使用默认 Cargo debug 构建目录，不要设置其他 `CARGO_TARGET_DIR`。独立发行包使用内置服务器二进制文件；macOS 上数据目录过深可能触及 Unix Socket 路径限制。

## 授权管理

普通玩家通过网页申请授权或兑换一次性授权码。联合管理终端负责审批及撤销，操作命令见[管理命令参考](cli-reference.md)。控制端和服务器的授权状态不应通过手工编辑账本同步；撤销不会自动中断已准入的对局。

## 自动公网入口

`./cg-public` 使用已安装的 cloudflared，依次建立控制端网关、战斗网关、网页客户端三条 Quick Tunnel，再配置并启动联合服务。`./play` 是其简易管理入口。支持 `--cloudflared` 指定程序路径、`--data-dir` 指定数据目录；端口选项用于新初始化。`--tunnel-timeout` 默认 45 秒（每次尝试），`--public-timeout` 默认 180 秒（DNS 与公网入口验证共享等待上限）。具体参数见 `./cg-public --help`。

隧道注册、本地服务就绪、DNS 生效和公网请求验证是不同阶段。工具有限重试，不因短暂 DNS 不可达重新申请全部域名。退出或失败仅清理本次拥有的进程；临时地址停止后失效。标准入口显示日志目录，分享日志前检查敏感内容。真实 Mac 公网联机已有验证，但不保证跨境、所有设备或任意隧道服务均可用。

## 自定义公网入口

由部署者配置可信 TLS 代理或隧道，按实际端口转发：

| 外部地址示例 | 本机目标 |
|---|---|
| `https://web.example` | `http://127.0.0.1:9606` |
| `https://controller.example` | `http://127.0.0.1:9605` |
| `wss://battle.example/battle` | `http://127.0.0.1:9602/battle`（保留 WebSocket Upgrade） |

不得公开内部服务器、控制端或管理网关。公开战斗监听不接受管理路由。代理应配置可信证书、访问控制、WebSocket 长连接及所需 Origin 策略；CORS 不等于身份认证。HTTPS 网页客户端使用 HTTPS 控制端和 WSS 战斗，手机普通局域网 HTTP 不应依赖 WebCrypto。

以下域名是占位符。新目录使用 setup，已有目录停止服务后使用 configure，二选一：

```sh
./cg setup --controller-url https://controller.example --battle-url wss://battle.example/battle --web-url https://web.example
# 已初始化时改用：
./cg configure --controller-url https://controller.example --battle-url wss://battle.example/battle --web-url https://web.example
./cg start
```

控制端和网页客户端 URL 不含凭据、路径（根路径除外）、查询或片段；战斗 URL 必须指向 `/battle`。configure 原子更新地址组，不提供网页客户端 URL 时清除旧值。联合配置不会改写独立控制端的原始配置、身份或账本。旧授权可能绑定旧战斗地址，不能通过跳过验证迁移；在新入口重新申请。浏览器存储按 Origin 隔离。公网地址变化本身不需要重新构建网页客户端；战斗配置变化则需要核对客户端与服务器的配置摘要。

## 独立组件（高级）

联合部署是普通用户推荐路径。`./cg-server`、`./cg-controller`、`./cg-web` 各有 setup、update、start、stop、status、version、inspect、configure。独立部署不等同于联合配置；跨机完整验收仍有限。

服务器管理者运行 `./cg-server setup`，通过受保护渠道将生成的 `controller-link.private.json` 交给控制端管理者。后者使用 `./cg-controller setup --server-link /path/to/controller-link.private.json`。网页客户端使用 `./cg-web setup`，再用 `./cg-web configure --controller-url https://controller.example` 设置浏览器可达地址。各自执行 start，保持各进程运行。示例路径和域名必须替换。服务器和控制端可指定 `--data-dir`；独立网页客户端使用自己的默认配置目录，不接受该参数。

跨机管理连接需要明确配置服务器的 `--management-gateway-host`、`--management-gateway-port`、`--allow-remote-management`，以及实际可达的 `--management-url` 和受控网络、可信 WSS。独立服务器的公开战斗地址用 `--battle-url` 配置；不能从公开战斗地址推导管理地址。不要将管理端口作为公开 Quick Tunnel。具体选项以各入口 `--help` 为准。

旧身份迁移及离线文件授权属于高级维护，不是普通玩家流程。保留原账本、密钥和配置，先停止相关服务，再核对 `cg-server` / `cg-controller` 的 migrate、authorize 等入口；不要以重新初始化或手改账本替代迁移。授权设计见[授权与准入](../architecture/authorization-current.md)。

## 排查

先检查 `./cg status`、`./cg inspect` 和 `./cg version`。详细联合日志可用 `CG_VERBOSE=1 ./cg start`，在标准终端输入 `logs`。遇到端口占用、锁或权限问题，先确认进程和文件归属，不删除未知 socket 或他人的运行数据。公网问题区分本地服务、DNS、TLS 和入口请求；不要关闭安全校验。部署后实际验证授权、房间、对战和恢复，浏览器模拟不能替代真实设备验收。

## 软件版本

发行版本使用 `X.Y.Z`（首次发行 `0.1.0`），Alpha 为独立成熟度标记。服务器、控制端、网页客户端各自记录软件版本；当前统一升级。`./cg version` 显示各组件版本和构建验证状态。构建记录可附带 `+g<commit>`，表示构建时的 Git HEAD，不保证工作区无未提交修改；无 Git 时仅显示软件版本。兼容性检查比较软件版本，不比较 Git 后缀，配置哈希仍独立检查。

维护者可执行 `python3 management/bump_version.py X.Y.Z` 同步版本来源及锁文件，然后重新构建全部组件。该命令不提交或创建标签。远程房间准备阶段检查网页客户端与控制端软件版本，控制端查询服务器信息时检查服务器软件版本；这不是所有网络入口的通用握手。
