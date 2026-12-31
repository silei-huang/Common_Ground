# 管理命令参考

`./cg` 是联合管理主入口。首次安装及普通开服见[从零开始开服](../guides/hosting.md)。以下为常用命令，完整参数以各入口的 `--help` 为准（首次 setup 前部分入口需要先准备环境）。

Windows PowerShell 使用对应的 `.cmd` 入口：`.\cg.cmd`、`.\play.cmd`、`.\cg-public.cmd`、`.\cg-server.cmd`、`.\cg-controller.cmd`、`.\cg-web.cmd`。CMD 可省略 `.\`；参数及交互终端内部命令不变。

## 联合管理

| 命令 | 用途 |
|---|---|
| `./cg setup` | 源码：准备依赖、构建、初始化；独立发行包：初始化配置及身份 |
| `./cg start --local` | 使用本机地址启动 |
| `./cg start` | 使用已保存地址启动 |
| `./cg status` | 查询运行状态 |
| `./cg inspect` | 查询配置 |
| `./cg version` | 查询版本及本地构建校验 |
| `./cg stop` | 停止联合服务 |
| `./cg update` | 在所有服务已停止时更新干净的 Git 工作区并构建 |

`./cg configure` 更新公开地址，`./cg --help` 查看参数。使用独立数据目录时各次命令应保持一致。独立发行包不支持 `update`，请停止服务、备份数据并下载新版发行包。源码安装的 `update` 会快进合并当前分支的上游，不会自动选择最新 Release 标签；指定版本或 ZIP 安装应按发行版本重新获取源码。更新前须自行停止所有使用该源码目录的服务，包括使用自定义数据目录启动的实例；当前更新检查不能枚举所有自定义目录。独立组件的 update 也会更新共享源码，只重新构建对应组件；联合使用前应重新构建全部组件。

`./cg version` 输出 JSON；`project` 为发行版本，`components` 为各组件版本及构建信息，`builds_verified: true` 表示本地构建校验通过。该检查不代表远程服务已通过兼容性检查。

## 公网与独立组件

`./play` 为简易公网入口；`./cg-public` 为标准公网入口，均需要 cloudflared。`./cg-server`、`./cg-controller`、`./cg-web` 各支持 setup、update、start、stop、status、version、inspect、configure。具体网络及独立配置见[进阶部署与管理](deployment.md)。

## 授权管理

标准联合终端输入 `help` 查看完整命令。`pending-list` 查看待审批，`approve ID` / `reject ID` 处理指定申请（可按列表提示使用序号）；`request-history` 查看历史。`code-create 600 player` 创建有效期 600 秒的一次性码，`code-list` / `code-cancel ID` 管理码，`auth-list` / `revoke ID` 管理授权。核对当前列表及身份，不将历史序号用于待审批操作。撤销限制新的准入，不自动中断已准入对局。

简易终端 `./play` 或 `./cg-public --simple` 使用 `1`、`y`、`n`，以当前提示为准。不要公开一次性码、授权导出文件、私钥、管理连接文件或会话票据。

## 日志

标准终端输入 `help` 查看交互命令，Ctrl+C 停止服务。需要详细联合日志时使用 `CG_VERBOSE=1 ./cg start`，在终端输入 `logs`。Windows PowerShell 先执行 `$env:CG_VERBOSE = '1'`，再执行 `.\cg.cmd start`；停止后可执行 `Remove-Item Env:CG_VERBOSE`。
