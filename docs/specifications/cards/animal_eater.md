# 艾薇

- `animal_eater`，已实现史诗伙伴，选择敌方目标，选取半径 14；单位半径 5、移动速度 25、普通攻击范围 50、周期 1.57 秒、固定部分 0.25 秒、前摇 0.3 秒、入场和可见延迟 0.55 秒。普通攻击弹道速度 250、拦截半径 1。

## 入场效果与目标资格

以实际来源和目标构造伙伴生成位置：当前沿目标方向至少偏移 10，或取目标距离的 0.2 倍，并受战场边界裁剪。入场效果状态独立于普通攻击；首段之前伙伴死亡、失去施法能力或目标失效会终止相应流程。

玩家与分身按巫师类路径处理：在入场延迟后按 0.5 倍等级伤害结算最多三次，间隔 0.8 秒。其他合法目标先按 2 倍等级伤害处理，再于配置延迟 0.1 秒后提交即时击败；不能仅因为目标是结构或辅助实体就扩大排除范围，但仍须符合公开目标资格与公共结算。无可用目标信息的客户端不应伪装为可确定的目标结果。

## 机制边界与待确认项

入场效果先按目标类别分流，再分别执行多段伤害或伤害加即时击败；即时击败不是普通伤害倍率的另一种写法。首段前的取消条件不能直接推广至已经提交的后续段。

待确认：两类目标的首段精确时点、首段之后伙伴受控或死亡的处理，以及目标资格在延迟击败前是否重新检查。

## 当前等级表

| 等级 | `max_hp` | `damage` |
| --- | --- | --- |
| 6 | 308 | 28 |
| 7 | 330 | 30 |
| 8 | 353 | 32 |
| 9 | 378 | 34 |
| 10 | 404 | 36 |
| 11 | 432 | 39 |
| 12 | 462 | 42 |
| 13 | 494 | 45 |
| 14 | 529 | 48 |
| 15 | 566 | 51 |
| 16 | 606 | 55 |
| 17 | 648 | 59 |
| 18 | 693 | 63 |
| 19 | 742 | 67 |
| 20 | 794 | 72 |
| 21 | 850 | 77 |

[等级](../mechanics/levels.md)、[召唤和结算](../mechanics/casting-and-summons.md)适用。依据：`server/src/cards/animal_eater.rs`、`server/src/cards/troll.rs`、`server/src/battle/inputs.rs`、`server/config/battle.json`。本说明记录实际代码及已确认资格，不代表所有对局情形已经实机验证。

<!-- BEGIN GENERATED CARD PARAMETERS -->
## 当前默认非等级参数（配置快照）

下表逐项列出当前 `server/config/battle.json` 中该定义的默认数值，供核对配置；配置文件是实际权威来源。字段可由效果实现、公共路径或兼容逻辑消费，列入本表不代表每一项均已单独验证，也不代表原版精确数值。具体单位和生效条件以本页机制说明及对应实现为准；等级数值另见等级表。

| 配置键 | 当前默认值 |
| --- | ---: |
| `hostile_companion` | 1 |
| `selection_radius` | 14 |
| `radius` | 5 |
| `move_speed` | 25 |
| `attack_range` | 50 |
| `attack_period` | 1.57 |
| `attack_fixed` | 0.25 |
| `attack_windup` | 0.3 |
| `spawn_windup` | 0.55 |
| `visible_delay` | 0.55 |
| `third_multiplier` | 1 |
| `summon_team_limit` | 1 |
| `projectile_speed` | 250 |
| `intercept_radius` | 1 |
| `spawn_min` | 10 |
| `spawn_ratio` | 0.2 |
| `first_unit_delay` | 0.3 |
| `first_wizard_delay` | 1.3 |
| `wizard_interval` | 0.8 |
| `defeat_delay` | 0.1 |
| `wizard_damage_multiplier` | 0.5 |
| `unit_damage_multiplier` | 2 |
<!-- END GENERATED CARD PARAMETERS -->
