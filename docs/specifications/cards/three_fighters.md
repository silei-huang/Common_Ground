# 三兄弟

- `three_fighters`，当前实现的传说伙伴；中心施放距离上限 60 且受施法者当前半场约束，入场 1.3 秒，基础攻击前摇 0.36 秒。
- 一次效果产生三个独立伙伴实体：中心成员与沿方向前方 15、两侧各 15 的两个成员。各成员生成位置受整个战场边界限制，不再次分别裁剪至半场。三者采用同一等级表与共享生命池，但位置、目标、攻击和碰撞独立。

中心成员当前半径 5、速度 10、射程 40、周期 2 秒、固定部分 0.1 秒；两侧成员半径 8、速度 25、射程 10、周期 2.1 秒、固定部分 0.2 秒。中心和侧成员显示延迟分别为 0.6、0.77、0.97 秒；弹道速度 250、拦截半径 1。

## 共享生命结算

命中某成员后先对该成员应用权威伤害及防御，再将提交后的生命同步给同组成员。范围伤害若同时命中三人，三个合法伤害操作分别扣同一共享池，不能按共享池只扣一次；同级读取和延迟提交仍遵循公共结算。成员独立状态不意味着有三个互不关联的生命总量。

## 机制边界与待确认项

共享生命池只描述生命结算关系，不取消成员各自的目标、碰撞及防御资格。范围命中应先按成员判定，再向共享池提交合法伤害；不能按组身份预先合并命中。

待确认：共享治疗、护盾及单成员即时击败的传播规则，现有伤害规则不足以推定这些交互。

## 当前等级表

| 等级 | `max_hp` | `damage` |
| --- | --- | --- |
| 9 | 1538 | 42 |
| 10 | 1646 | 45 |
| 11 | 1761 | 48 |
| 12 | 1884 | 51 |
| 13 | 2016 | 55 |
| 14 | 2157 | 59 |
| 15 | 2308 | 63 |
| 16 | 2470 | 66 |
| 17 | 2643 | 70 |
| 18 | 2828 | 75 |
| 19 | 3026 | 80 |
| 20 | 3238 | 86 |
| 21 | 3464 | 92 |

[公共结算](../mechanics/settlement.md)及[等级](../mechanics/levels.md)适用。依据：`server/src/cards/three_fighters.rs`、`server/src/cards/troll.rs`、`server/src/battle/scheduler.rs`、`server/config/battle.json`。数值和实际单位行为以本场服务端配置为准。

<!-- BEGIN GENERATED CARD PARAMETERS -->
## 当前默认非等级参数（配置快照）

下表逐项列出当前 `server/config/battle.json` 中该定义的默认数值，供核对配置；配置文件是实际权威来源。字段可由效果实现、公共路径或兼容逻辑消费，列入本表不代表每一项均已单独验证，也不代表原版精确数值。具体单位和生效条件以本页机制说明及对应实现为准；等级数值另见等级表。

| 配置键 | 当前默认值 |
| --- | ---: |
| `radius` | 5 |
| `move_speed` | 10 |
| `attack_range` | 40 |
| `attack_period` | 2 |
| `attack_fixed` | 0.1 |
| `attack_windup` | 0.36 |
| `spawn_windup` | 1.3 |
| `visible_delay` | 0.6 |
| `third_multiplier` | 1 |
| `summon_team_limit` | 1 |
| `formation_forward` | 15 |
| `formation_side` | 15 |
| `leader_speed` | 10 |
| `aide_speed` | 25 |
| `leader_radius` | 5 |
| `aide_radius` | 8 |
| `leader_range` | 40 |
| `aide_range` | 10 |
| `leader_period` | 2 |
| `aide_period` | 2.1 |
| `leader_fixed` | 0.1 |
| `aide_fixed` | 0.2 |
| `projectile_speed` | 250 |
| `intercept_radius` | 1 |
| `aide_visible_1` | 0.77 |
| `aide_visible_2` | 0.97 |
<!-- END GENERATED CARD PARAMETERS -->
