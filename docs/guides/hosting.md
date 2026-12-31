# 从零开始开服

如果你只是想参加朋友的对战，不需要下载项目，请看[玩家参战指南](playing.md)。只有开服者需要完成以下操作。

提供 macOS、Linux 和 Windows 原生运行入口。Windows 已知自动化验收限制见[测试说明](../development/testing.md#020-alpha-已知测试限制)；WSL2 尚未验收。

优先使用 Releases 中与操作系统和处理器架构匹配的正式独立运行发行包（如已提供）。源码安装需要准备开发依赖，首次安装通常需要联网。

以下分别给出 macOS/Linux shell 和 Windows PowerShell 命令。Windows 无需 WSL 或 Git Bash。

## 1. 下载并打开项目

优先从[项目下载入口](../../README.md#下载)获取匹配平台和架构的独立发行包，按[发行指南](../operations/distribution.md)校验并解压到新目录。若尚无匹配发行包，可在 Releases 下载对应版本的 Source code (zip)，按[源码安装说明](../operations/deployment.md#首次安装遇到问题)准备开发依赖。两种方式均不要求安装 Git。和朋友使用同一发行版本。

打开终端（macOS 可在 Spotlight 搜索「终端」，Ubuntu 可在应用菜单搜索 Terminal）。输入 `cd `（末尾有一个空格），将解压后的项目文件夹拖入终端，再按回车。如果不能拖入，输入实际文件夹路径并用引号包住。

Windows 用户可在资源管理器打开解压后的 common-ground 目录，在地址栏输入 `powershell` 并回车；也可在 PowerShell 中执行 `cd "C:\实际路径\common-ground"`（替换实际路径）。

输入 `ls`（Windows 也可用 `Get-ChildItem`），确认能看到 `cg` 和 `play`，Windows 应确认存在 `cg.cmd` 和 `play.cmd`。以下命令均在此目录执行。

## 2. 首次安装

输入：

```sh
./cg setup
```

Windows PowerShell：

```powershell
.\cg.cmd setup
```

独立发行包会初始化本地配置和身份，无需安装开发工具。源码安装则会准备依赖并构建组件；询问是否安装工具时，输入 `y` 同意或 `n` 拒绝，再按回车。等待 setup 成功结束。

源码安装若提示找不到 Python、缺少工具或没有执行权限，请看[首次安装遇到问题](../operations/deployment.md#首次安装遇到问题)，解决后重新执行 `./cg setup`。

## 3. 开服

**邀请朋友一起玩（推荐）：**

```sh
./play
```

Windows PowerShell：

```powershell
.\play.cmd
```

公网开服需要 cloudflared。如果提示未安装，请按[安装说明](../operations/deployment.md#首次安装遇到问题)安装后重试。

等待终端显示游戏网页地址，将地址私下发给朋友。保持终端运行，首次连接可能需要数分钟。

**只在自己的电脑上试用：**

```sh
./cg start --local
```

Windows PowerShell：

```powershell
.\cg.cmd start --local
```

打开终端显示的网页地址。本机地址不能直接发给其他设备。

## 4. 让朋友加入

朋友打开游戏网页后，按[玩家参战指南](playing.md)申请授权。在 `./play` 终端核对申请，按提示输入 `y` 批准或 `n` 拒绝。也可以输入 `1` 生成一次性授权码，私下交给朋友，10 分钟内有效。

本机测试使用的标准终端可输入 `help` 查看授权命令。

## 5. 结束与再次开服

在开服终端按 Ctrl+C 停止。下次回到同一个项目文件夹，直接执行 `./play` 或 `./cg start --local`，不必重新安装。Windows 下次对应执行 `.\play.cmd` 或 `.\cg.cmd start --local`。若需另开终端停止联合服务，执行 `.\cg.cmd stop`（macOS/Linux：`./cg stop`）。公网临时地址会失效，下次开服请发送新的地址。

需要更新版本、排查问题或使用更多管理功能时，请阅读[进阶部署与管理](../operations/deployment.md)及[管理命令参考](../operations/cli-reference.md)。
