# Common Ground

Common Ground 是一个独立、非官方的非商业实时卡牌对战模拟项目。目前处于 **0.1.0 Alpha** 实验阶段。

项目支持单排、双排、卡组编辑、多人房间、在线授权和自行开服。部分卡牌、伙伴及回响已接入，机制精度和稳定性仍在完善。了解已完成的研发工作和后续方向，请阅读[开发路线图](docs/roadmap.md)。

## 如何使用

**`./cg` 是项目的主要管理入口**，负责联合安装、启动、停止、更新和状态检查。普通玩家不需要安装项目，只需打开开服者提供的游戏网页。

首次开服请阅读[从零开始开服](docs/guides/hosting.md)，其中包含下载源码、准备环境及终端操作。已经进入项目目录并准备好环境后：

```sh
./cg setup
./cg start --local
```

如果希望邀请其他设备上的朋友，安装 cloudflared 后使用 `./play` 简易公网开服入口。`./cg-public` 提供详细公网管理；`./cg-server`、`./cg-controller`、`./cg-web` 用于独立组件管理。完整命令见[管理命令参考](docs/operations/cli-reference.md)。

目前已在 macOS 和 Ubuntu 上进行构建及管理测试；Windows 原生及 WSL2 尚未验收。请使用相同发行版本。

## 文档入口

- [玩家参战指南](docs/guides/playing.md)：授权、卡组及房间。
- [从零开始开服](docs/guides/hosting.md)：下载、安装及邀请朋友。
- [进阶部署与管理](docs/operations/deployment.md)：网络、独立组件及授权管理。
- [开发入门](docs/development/getting-started.md)：构建、调试及测试入口。
- [机制规格索引](docs/specifications/index.md)：公共机制、卡牌与回响研究。
- [完整文档索引](docs/README.md)：架构、协议及其他技术资料。

## 许可与声明

项目公开源码，不提供预编译依赖或安装包。原创代码采用 [PolyForm Noncommercial License 1.0.0](LICENSE)，具体限制以许可证正文为准。参见[版权声明](COPYRIGHT)及[第三方依赖声明](THIRD_PARTY_NOTICES.md)。项目与原游戏权利人不存在已声明的授权或合作关系，项目许可不授予第三方商标、素材或其他知识产权。项目按现状提供，不承诺维护或适用性。
