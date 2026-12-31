# Common Ground

Common Ground 是一个独立、非官方的非商业实时卡牌对战模拟项目。目前处于 **0.2.0 Alpha** 实验阶段。

项目支持单排、双排、卡组编辑、多人房间、在线授权和自行开服。部分卡牌、伙伴及回响已接入，机制精度和稳定性仍在完善。了解已完成的研发工作和后续方向，请阅读[开发路线图](docs/roadmap.md)。


## 下载

Common Ground 0.2.0 Alpha 计划提供以下平台的独立运行发行包：

| 平台 | 架构 | 下载 |
| --- | --- | --- |
| Windows | x86-64 | [ZIP](https://github.com/silei-huang/Common_Ground/releases/download/v0.2.0/windows-2022-common-ground.zip) |
| macOS | Apple Silicon (ARM64) | [TAR.GZ](https://github.com/silei-huang/Common_Ground/releases/download/v0.2.0/macos-15-common-ground.tar.gz) |
| Linux | x86-64 | [TAR.GZ](https://github.com/silei-huang/Common_Ground/releases/download/v0.2.0/ubuntu-24.04-common-ground.tar.gz) |

[SHA-256 校验文件](https://github.com/silei-huang/Common_Ground/releases/download/v0.2.0/SHA256SUMS) ·
[全部发行版本](https://github.com/silei-huang/Common_Ground/releases)

下载文件以 Releases 中实际发布的资产为准。0.2.0 为 Alpha，不是稳定版；已知 Windows 验收限制见下文。

将发行包解压到新目录。独立发行包包含应用运行环境，无需另行安装 Python、Node.js 或 Rust。

校验及部署说明见[发行指南](docs/operations/distribution.md)。


## 如何使用

**`./cg` 是项目的主要管理入口**，负责联合安装、启动、停止、更新和状态检查。普通玩家不需要安装项目，只需打开开服者提供的游戏网页。

首次开服请阅读[从零开始开服](docs/guides/hosting.md)，其中包含独立发行包及源码安装两种方式。已经进入项目目录并准备好环境后：

```sh
./cg setup
./cg start --local
```

Windows PowerShell 中对应命令为 `.\cg.cmd setup` 和 `.\cg.cmd start --local`。独立发行包的 setup 仅初始化配置；源码安装还需要准备依赖及构建。

如果希望邀请其他设备上的朋友，安装 cloudflared 后使用 `./play`（Windows：`.\play.cmd`）简易公网开服入口。`./cg-public` 提供详细公网管理；`./cg-server`、`./cg-controller`、`./cg-web` 用于独立组件管理。完整命令见[管理命令参考](docs/operations/cli-reference.md)。

Windows 已实际验证本机安装、启动、授权、正常对战及返回主界面，但 Windows 自动化测试 `browser.self.authorization.code-server` 尚未通过，涉及首次战斗连接失败后的恢复及输入就绪检查。根因尚未确认。0.2.0 不宣称完整跨平台验收通过。WSL2 尚未验收。请使用相同发行版本。详见[测试状态](docs/development/testing.md#020-alpha-已知测试限制)。

## 开发测试

准备本机开发依赖后，执行 `python tests/run.py` 即可运行当前平台的源码全量测试（默认 4 worker）。专项参数及环境要求见[开发测试指南](docs/development/testing.md)。

## 文档入口

- [玩家参战指南](docs/guides/playing.md)：授权、卡组及房间。
- [从零开始开服](docs/guides/hosting.md)：下载、安装及邀请朋友。
- [进阶部署与管理](docs/operations/deployment.md)：网络、独立组件及授权管理。
- [开发入门](docs/development/getting-started.md)：构建、调试及测试入口。
- [机制规格索引](docs/specifications/index.md)：公共机制、卡牌与回响研究。
- [完整文档索引](docs/README.md)：架构、协议及其他技术资料。

## 许可与声明

项目公开源码，并支持独立运行发行包。可用平台及下载文件以正式 Releases 为准。原创代码采用 [PolyForm Noncommercial License 1.0.0](LICENSE)，具体限制以许可证正文为准。参见[版权声明](COPYRIGHT)及[第三方依赖声明](THIRD_PARTY_NOTICES.md)。项目与原游戏权利人不存在已声明的授权或合作关系，项目许可不授予第三方商标、素材或其他知识产权。项目按现状提供，不承诺维护或适用性。

独立运行发行包及发行验收： [发行指南](docs/operations/distribution.md).
