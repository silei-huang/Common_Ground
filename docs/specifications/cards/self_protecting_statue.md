# 墩子

- `self_protecting_statue`，已实现的传说召唤牌；基础费用 6，前摇 0 秒；当前普通召唤距离上限 40、同组队伍上限 6。
- 单位当前配置：半径 6、移动速度 20、攻击范围 20、周期 3.3 秒、攻击前摇 0.2 秒、攻击固定部分 0 秒、入场时间 0 秒。固定时间和前摇不是同一个概念。

## 实体与特性

一次产生两个独立地面 Unit，沿施法方向两侧各偏移 25 并受战场边界裁剪。嘲讽半径 50、持续 4 秒；对范围内合法且不免控的敌人登记强制攻击目标和禁止施法，并中断施法及救援。多嘲讽选择最近目标为当前工作值。嘲讽期间本体保护倍率为 0.01，状态期满后清除。

## 机制边界与待确认项

两个地面单位分别具有生命与行动状态；嘲讽对敌方施加的目标约束与本体保护是不同效果。最近目标仲裁为工作值。

嘲讽重复覆盖、来源提前退场及免控边界尚待确认。

## 当前等级表

| 等级 | `max_hp` | `damage` |
| --- | --- | --- |
| 9 | 377 | 55 |
| 10 | 403 | 59 |
| 11 | 431 | 63 |
| 12 | 461 | 67 |
| 13 | 493 | 72 |
| 14 | 528 | 77 |
| 15 | 565 | 82 |
| 16 | 605 | 88 |
| 17 | 647 | 94 |
| 18 | 692 | 101 |
| 19 | 741 | 108 |
| 20 | 793 | 116 |
| 21 | 849 | 124 |

[等级](../mechanics/levels.md)、[召唤与出牌](../mechanics/casting-and-summons.md)、[控制](../mechanics/movement-control.md)适用。依据：`server/src/cards/self_protecting_statue.rs`、`server/src/cards/troll.rs`、`server/config/battle.json`。当前参数和工作值不应描述为全部原版机制已核验。

<!-- BEGIN GENERATED CARD PARAMETERS -->
## 当前默认非等级参数（配置快照）

下表逐项列出当前 `server/config/battle.json` 中该定义的默认数值，供核对配置；配置文件是实际权威来源。字段可由效果实现、公共路径或兼容逻辑消费，列入本表不代表每一项均已单独验证，也不代表原版精确数值。具体单位和生效条件以本页机制说明及对应实现为准；等级数值另见等级表。

| 配置键 | 当前默认值 |
| --- | ---: |
| `radius` | 6 |
| `move_speed` | 20 |
| `attack_range` | 20 |
| `attack_period` | 3.3 |
| `attack_windup` | 0.2 |
| `attack_fixed` | 0 |
| `spawn_windup` | 0 |
| `visible_delay` | 0 |
| `third_multiplier` | 1 |
| `summon_team_limit` | 6 |
| `formation_offset` | 25 |
| `taunt_radius` | 50 |
| `taunt_duration` | 4 |
| `protection_multiplier` | 0.01 |
<!-- END GENERATED CARD PARAMETERS -->
