# 苍蝇

- `biting_flies`，已实现的普通召唤牌；基础费用 3，前摇 0 秒；当前普通召唤距离上限 50、同组队伍上限 24。
- 单位当前配置：半径 5、移动速度 30、攻击范围 12、周期 2.3 秒、攻击前摇 0.2 秒、攻击固定部分 1.25 秒、入场时间 1 秒。固定时间和前摇不是同一个概念。

## 实体与特性

一次产生三个独立空中 Unit，按目标位置、朝向、后移 10 和侧移 15 的阵型构造，受战场边界裁剪；后两个显示延迟按 0.25 秒递增。当前对非普通攻击伤害采用 0.45 倍受伤倍率，普通攻击不使用此倍率。索敌、攻击及死亡各自通过公共机制执行。

## 当前等级表

| 等级 | `max_hp` | `damage` |
| --- | --- | --- |
| 1 | 38 | 13 |
| 2 | 41 | 14 |
| 3 | 44 | 14 |
| 4 | 47 | 15 |
| 5 | 50 | 16 |
| 6 | 54 | 17 |
| 7 | 58 | 18 |
| 8 | 62 | 20 |
| 9 | 66 | 22 |
| 10 | 70 | 23 |
| 11 | 75 | 25 |
| 12 | 81 | 26 |
| 13 | 86 | 28 |
| 14 | 93 | 30 |
| 15 | 99 | 33 |
| 16 | 106 | 35 |
| 17 | 114 | 38 |
| 18 | 122 | 40 |
| 19 | 130 | 43 |
| 20 | 139 | 46 |
| 21 | 149 | 50 |

[等级](../mechanics/levels.md)、[召唤与出牌](../mechanics/casting-and-summons.md)、[控制](../mechanics/movement-control.md)适用。依据：`server/src/cards/biting_flies.rs`、`server/src/cards/troll.rs`、`server/config/battle.json`。当前参数和工作值不应描述为全部原版机制已核验。

## 机制证据与待确认边界

- 三个独立空中单位及非普攻伤害减免为现有工程规格。
- 阵型朝向的具体定义、伤害分类边界及入场期间受击资格未独立确认。
- 未确认项不由当前代码行为自动补定；实现偏差不改变已确认规则。

<!-- BEGIN GENERATED CARD PARAMETERS -->
## 当前默认非等级参数（配置快照）

下表逐项列出当前 `server/config/battle.json` 中该定义的默认数值，供核对配置；配置文件是实际权威来源。字段可由效果实现、公共路径或兼容逻辑消费，列入本表不代表每一项均已单独验证，也不代表原版精确数值。具体单位和生效条件以本页机制说明及对应实现为准；等级数值另见等级表。

| 配置键 | 当前默认值 |
| --- | ---: |
| `radius` | 5 |
| `move_speed` | 30 |
| `attack_range` | 12 |
| `attack_period` | 2.3 |
| `attack_windup` | 0.2 |
| `attack_fixed` | 1.25 |
| `spawn_windup` | 1 |
| `visible_delay` | 0.5 |
| `visible_stagger` | 0.25 |
| `third_multiplier` | 1 |
| `summon_team_limit` | 24 |
| `formation_back` | 10 |
| `formation_side` | 15 |
| `non_attack_multiplier` | 0.45 |
<!-- END GENERATED CARD PARAMETERS -->
