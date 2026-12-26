# 战斗核心架构

战斗是服务端权威模拟的边界。房间、授权、网络连接和画面绘制不属于战斗核心。每场对局拥有独立状态、输入队列和结果；托管实例的生命周期见[运行架构](system.md)及[托管会话](../../protocol/managed-session.md)。

## 状态与调度

`server/src/battle.rs` 定义战斗、State、BattleView 和 Outcome。State 表示单位、弹道、持续区域或其他独立过程；持有 Unit 的 State 管理其公共单位数据，玩家专属资源由 PlayerState 持有。状态之间通过对局内标识关联，不持有跨生命周期的可变引用。普通新 State 进入待激活集合，在后续 Tick 激活；结束、清除、死亡和后继生成具有不同语义。

权威模拟使用 60 Hz。`battle/inputs.rs` 按队列顺序处理操作；同 Tick 后续操作必须看到此前已接受操作的费用和牌序变化。主动移动意图基于共同位置准备，在 Grade 调度前更新位置；碰撞修正在最低 Grade 批量提交。随后处理移动窗口、救援和结果等阶段。完整顺序及例外见[公共结算](../specifications/mechanics/settlement.md)。

`battle/scheduler.rs` 按 Grade 从高至低调度。同 Grade 基于共同前态生成 Outcome，统一提交后才供下一 Grade 读取；不能依赖容器遍历顺序读取未提交修改。伤害、治疗、移除、登记、生成及事件各有提交规则。死亡检查使用此前已提交的生命状态；独立效果不因来源死亡自动取消。普通 Projectile 入队时捕获来源伤害倍率，其他延迟效果使用现行来源倍率及回退机制。具体冲突顺序是工程契约，不等于原版全部实测。

## 机制模块

| 职责 | 主要源码入口 | 详细规格 |
| --- | --- | --- |
| 输入、出牌与效果调用 | `battle/inputs.rs`、`cards/`、`player/` | [施法与召唤](../specifications/mechanics/casting-and-summons.md) |
| 资源与牌序 | `player/` | [资源](../specifications/mechanics/resources.md) |
| 移动、碰撞及控制 | `movement.rs`、`collision.rs`、`battle/scheduler.rs` | [移动与控制](../specifications/mechanics/movement-control.md) |
| 几何与目标 | `geometry.rs`、`targeting.rs`、`auto_target.rs` | [几何](../specifications/mechanics/geometry.md)、[自动选点](../specifications/mechanics/auto-target.md) |
| 普攻及弹道 | `attack.rs`、`projectile.rs` | [普攻](../specifications/mechanics/basic-attacks.md) |
| 属性、伤害、治疗及结构 | `attributes.rs`、`battle/scheduler.rs` | [生命与属性](../specifications/mechanics/health-and-modifiers.md) |
| 双排与救援 | `battle/rescue.rs`、`battle/settlement.rs` | [多人规则](../specifications/mechanics/multiplayer.md) |
| 快照 | `battle/snapshot.rs`、`battle/snapshot_build.rs` | [网络](network.md) |

正常出牌与独立效果调用分离；后者不自动扣费、轮转或生成一次新的普通出牌事件。卡牌数值和专属规则集中在[规格索引](../specifications/index.md)及[配置说明](configuration.md)，避免在架构文档重复维护历史参数。

## 特殊实体与结果边界

护罩是独立结构，可通过只读战斗目标视图参与攻击查询，不因此成为可治疗、可增益的普通 Unit。传送残影也不是普通有 HP 的 Unit；多冰或毒击败残影不生成对应雪人标记或子代蜘蛛。该残影规则对不同来源统一实现，其中部分来源的原版行为仍属机制推定。相关回归见 `server/src/battle/tests/multi_ice_tests.rs` 与 `loadout_tests.rs`。

托管战斗发布结果后停止推进权威 Tick，保留最终快照供连接读取；本地战斗核心测试入口允许继续推进既有 State 和时间，但拒绝新输入并保留结果。不能将测试入口行为推广至托管对局。

## 扩展与验证

新增效果应遵守公共调度、来源、目标资格及生命周期契约，按[卡牌开发指南](../development/card-implementation.md)接入。配置工作值、已确认规则和未验证原版行为须分开记录。历史阶段设计可通过 Git 历史追溯，不作为现行实现说明。
