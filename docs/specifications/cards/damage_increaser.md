# 增伤者

- `damage_increaser`，已实现的传说伙伴。当前单位半径 5、移动速度 15、普攻范围 50、周期 3.2 秒、前摇 0.3 秒，入场 0.8 秒、显示延迟 0.6 秒，普攻弹体速度 250、拦截半径 1。

## 入场、出牌队列与专属变形

入场延迟结束时，对当时合法、可见且非伙伴的敌方单位发起一次群体变形；该次入场变形不计入后续八次成功变形次数。所属玩家实际接受的普通出牌进入伙伴自己的待执行队列，独立效果调用不会无条件作为新的普通出牌。伙伴满足行动与间隔条件时消耗一项排队动作，当前动作锁 0.6 秒、成功施放间隔 2 秒；受禁止攻击或施法等控制可中断动作。

普通动作从当前候选中选择目标，发射速度 180 的专属变形效果；累计八次后，下一次成功动作对合法候选群体变形并在伙伴位置创建专属单位，随后重置计数。没有候选时不能简单计作成功。专属变形使用公共可打断易伤状态，但额外倍率配置为 1.5，等级上限为 `damage_cap`，与普通变形牌的倍率不同。

生成单位使用 `statue_hp`、`statue_damage`，当前半径 6、速度 15、射程 20、周期 3.05 秒、固定部分 0.4 秒、前摇 0.3 秒、入场 4.3 秒；生命、攻击与控制仍使用公共 Unit 路径。

## 机制边界与待确认项

普通出牌进入队列、伙伴执行动作、成功变形计数是不同事件。入场群体变形不计入八次累计；第八次成功与其后的群体动作不能合并为同一触发。专属单位的生命和攻击使用独立等级字段。

待确认：队列在受控期间的保留及消费规则、成功变形的精确计数时点、专属单位数量限制。

## 当前等级表

| 等级 | `max_hp` | `damage` | `damage_cap` | `statue_hp` | `statue_damage` |
| --- | --- | --- | --- | --- | --- |
| 9 | 413 | 27 | 73 | 583 | 68 |
| 10 | 442 | 29 | 78 | 624 | 73 |
| 11 | 473 | 31 | 83 | 668 | 78 |
| 12 | 506 | 33 | 89 | 715 | 83 |
| 13 | 541 | 35 | 95 | 765 | 89 |
| 14 | 579 | 38 | 102 | 819 | 96 |
| 15 | 619 | 41 | 108 | 876 | 103 |
| 16 | 662 | 44 | 116 | 937 | 110 |
| 17 | 708 | 47 | 124 | 1003 | 118 |
| 18 | 758 | 50 | 133 | 1073 | 126 |
| 19 | 811 | 54 | 142 | 1148 | 135 |
| 20 | 868 | 58 | 152 | 1228 | 144 |
| 21 | 929 | 62 | 163 | 1314 | 154 |

[等级](../mechanics/levels.md)、[结算](../mechanics/settlement.md)适用。依据：`server/src/cards/damage_increaser.rs`、`server/src/cards/bouncing_control.rs`、`server/src/cards/troll.rs`、`server/config/battle.json`。上述记录当前代码及已裁定规则，不代表实际设备表现和全部交互都已验收。

<!-- BEGIN GENERATED CARD PARAMETERS -->
## 当前默认非等级参数（配置快照）

下表逐项列出当前 `server/config/battle.json` 中该定义的默认数值，供核对配置；配置文件是实际权威来源。字段可由效果实现、公共路径或兼容逻辑消费，列入本表不代表每一项均已单独验证，也不代表原版精确数值。具体单位和生效条件以本页机制说明及对应实现为准；等级数值另见等级表。

| 配置键 | 当前默认值 |
| --- | ---: |
| `radius` | 5 |
| `move_speed` | 15 |
| `attack_range` | 50 |
| `attack_period` | 3.2 |
| `attack_fixed` | 0 |
| `attack_windup` | 0.3 |
| `spawn_windup` | 0.8 |
| `visible_delay` | 0.6 |
| `third_multiplier` | 1 |
| `summon_team_limit` | 1 |
| `projectile_speed` | 250 |
| `intercept_radius` | 1 |
| `entry_delay` | 0.8 |
| `action_duration` | 0.6 |
| `cast_interval` | 2 |
| `polymorph_speed` | 180 |
| `duration` | 3.5 |
| `wizard_factor` | 0.6 |
| `slow` | 0.5 |
| `bonus_multiplier` | 1.5 |
| `statue_radius` | 6 |
| `statue_speed` | 15 |
| `statue_range` | 20 |
| `statue_period` | 3.05 |
| `statue_fixed` | 0.4 |
| `statue_windup` | 0.3 |
| `statue_spawn_windup` | 4.3 |
<!-- END GENERATED CARD PARAMETERS -->
