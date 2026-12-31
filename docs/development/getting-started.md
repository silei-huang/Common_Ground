# 开发环境与入门

本页面向在自己计算机上开发的贡献者。联合启动运行独立的战斗服务、控制服务、网关及网页；单独启动战斗服务和开发网页适合局部调试，不等同于完整授权、房间及开战流程。权威模拟位于 Rust 服务器，浏览器只负责输入、显示和本地预览。

## 环境和构建

需要 Rust/Cargo、Python 3、C 编译器、Node.js 和 npm。具体 Python 依赖由 `controller/requirements.txt` 指定，客户端锁文件位于 `client/package-lock.json`；测试工具的版本及可选浏览器依赖见[测试说明](testing.md)。以下是 Unix shell 示例。Windows 用户应使用对应的原生命令入口；已知测试限制见[测试说明](testing.md)：

```sh
DATA_DIR="$HOME/common-ground-development"
./cg setup --data-dir "$DATA_DIR"
```

Windows PowerShell：

```powershell
$DATA_DIR = "$HOME\common-ground-development"
.\cg.cmd setup --data-dir "$DATA_DIR"
```

`setup` 准备 Python 虚拟环境和组件构建；`cg` 脚本使用该环境，网页联合服务使用客户端生产构建。独立测试数据和凭据不需要项目负责人的真实密钥。

## 隔离数据目录

以下 `DATA_DIR` 应是由自己选择、尚未初始化的路径；设置过程生成本地身份与授权管理资料，不要将它们加入版本控制或发布。默认不传参数时使用 `~/.common-ground`，因此使用隔离目录有助于避免碰触已有环境。目录需在后续命令中保持一致。

```sh
./cg start --local --data-dir "$DATA_DIR"
```

Windows PowerShell：

```powershell
.\cg.cmd start --local --data-dir "$DATA_DIR"
```

启动后观察输出确认各组件就绪及网页客户端访问地址，在浏览器进入页面，按界面提示完成本地授权及房间操作。联合终端中的 `help` 列出管理命令；审批、撤销等操作必须由持有本地管理权限的人完成。启动进程保持运行；另开终端后，先进入同一项目目录，并重新设置相同的 `DATA_DIR`（shell 变量不会自动传到另一个终端），再执行：

```sh
DATA_DIR="$HOME/common-ground-development"
./cg status --data-dir "$DATA_DIR"
./cg stop --data-dir "$DATA_DIR"
```

Windows PowerShell：

```powershell
$DATA_DIR = "$HOME\common-ground-development"
.\cg.cmd status --data-dir "$DATA_DIR"
.\cg.cmd stop --data-dir "$DATA_DIR"
```

端口或地址冲突时，完成环境准备后，`./cg --help` 列出管理入口的端口选项；管理端口也是独立监听入口。不要通过删除现有账本或重建身份来排除普通端口故障。已有有效数据需要保留，`setup` 对已存在目录有保护检查，不是覆盖迁移工具。公网地址和管理入口的隔离参见[部署说明](../operations/deployment.md)；不要把本地测试配置视为公网安全配置。

## 联合终端管理

审批、授权码及撤销命令见[管理命令参考](../operations/cli-reference.md)。测试使用隔离凭据，不公开私钥或会话材料。

## 局部开发和验证

战斗开发可分别执行 `cargo run --manifest-path server/Cargo.toml` 与 `npm --prefix client run dev`，但它们不提供完整的联合房间流程。客户端修改后按其构建或热更新入口验证，卡牌修改需要核对服务端配置、效果注册、实际 State 和必要测试；相关入口见[战斗与网络架构](../architecture/system.md)和[卡牌规格索引](../specifications/index.md)。

测试入口、隔离注意事项与可选浏览器工具见[测试说明](testing.md)。模拟浏览器或模拟手机尺寸不代表真实设备验收。

标准联合启动器查找 `server/target/debug/common-ground-server`（Windows 为 `common-ground-server.exe`）；构建时使用默认 Cargo target 目录和 debug profile。Unix Socket 路径受系统长度限制，macOS 上数据目录过深时应使用较短的私有目录。
