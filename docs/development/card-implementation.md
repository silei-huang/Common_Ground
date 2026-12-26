# 卡牌与回响实现指南

本文描述现行代码的接入点，不把尚无证据的卡牌规格补全为已实现规则。准备具体改动前，应先阅读[独立规格索引](../specifications/index.md)和相关公共机制；未研究、未实施、推定与实测是不同状态。历史任务材料不覆盖现行规格。

## 定义与实例

`server/config/battle.json` 的 `card_definitions` 维护每场使用的定义，包括稳定 `kind`、效果 `effect_id`、类别、目标／预览、费用、前摇、参数和等级表。`server/src/player.rs` 的 `CardDefinition`、`CardInstance` 和动态解析将定义、实例与实际有效效果区分。两个定义可共享实现，却仍保留各自范围及等级参数；不能通过效果 ID 反推任意一个定义。外部配置可改变数值，客户端预置资料并不取代服务器权威。

保留现有单一牌序及其轮转，不为新的显示方式创建并行权威手牌。任何新实例都应在私有快照按当前字典机制可靠登记；复制、一次性牌与正常实例的生命周期不能按显示名称推断。

## 外部配置的最小验证

`tests/battle/configured-card-fixture-integration.mjs` 展示如何从现有战斗配置构造隔离测试数据，通过 `CG_BATTLE_CONFIG` 指定临时配置，并为测试牌组登记一个 `configured_test` 定义。该定义使用内部 `virtual` 效果、3 费、圆形预览半径 7 和两条精确等级表项；测试通过实际连接检查等级、费用、预览与普通出牌轮转。这是配置及接入示例，不是有独立战斗效果的正式卡牌，不能将它视为正式实现模板的完整效果逻辑。正式新增效果还须提供自己的实现、参数校验和必要测试。

## 实现、注册和上下文

效果实现通常位于 `server/src/cards/` 的独立模块，通过 `server/src/cards/mod.rs` 的注册表提供参数验证、效果构造、可选影子缩放字段及必要的召唤预览几何。`CastContext` 区分实际打出的定义、有效定义、实例、效果、实际来源、拥有者、阵营、目标、等级与调用来源。正常出牌负责合法性、扣费及轮转；独立效果调用复用效果入口，但不是第二次普通出牌。

以 `State` 从对应 `BattleView` 读取允许观察的状态，以 `Outcome`、类型化操作和事件提交变化；同 Grade 先共同读取再统一提交。不得通过直接修改多个目标来绕过公共伤害、治疗、控制或死亡结算。空间、时间、碰撞与攻击优先复用公共机制；只在已有需求和确认规格要求时增加新能力。详见[公共结算](../specifications/mechanics/settlement.md)、[出牌与召唤](../specifications/mechanics/casting-and-summons.md)及[移动和控制](../specifications/mechanics/movement-control.md)。

可自动释放的正式定义必须有可解析的目标策略；解析和合法性检查位于 `server/src/auto_target.rs` 与 `server/src/battle/config.rs`。动态复制按当前有效定义继承策略，实际施法者由上下文提供。注册关系、无策略的内部效果和失败路径均应经过配置检查，不能把静默不出牌当作合法回退。

## 回响接入

回响不是普通卡牌效果注册表中的一种卡牌。新增回响时，应检查 `server/src/battle.rs` 中的 `PlayerLoadout::validate`、`controller/main.py` 中的 `loadout_bytes` 和 `client/src/echo-identity.ts` 中的身份列表，保持允许的身份一致；客户端选择项位于 `client/src/deck-editor.ts`。现行实现允许不选择回响。

回响参数类型及默认配置入口见 `server/src/battle/config.rs` 和 `server/config/battle.json`。具体行为按事件来源接入现有玩家、攻击或战斗结算路径，例如 `server/src/player.rs`、`server/src/attack.rs` 和 `server/src/battle.rs`；需要私有状态显示时检查 `server/src/battle/snapshot_build.rs`。不要假定所有回响共享一个独立注册表。参照 `server/src/battle/tests/` 中已有回响测试，验证触发、状态变化及必要的客户端显示。

## 配置、客户端与测试

各独立规格中带生成标记的“当前默认非等级参数”表用于查阅现有默认配置，不代替正文对生效条件、单位及证据的说明。运行 `python3 docs/tools/card-parameter-tables.py` 可检查已标记表格与 `battle.json` 是否一致；配置变更后可用 `--write` 只更新现有标记之间的表格，再人工复核机制解释和来源。新规格若有非等级参数而没有生成区段，检查会报错；需先建立成对标记。该工具不会验证字段是否被消费、不会检验原版参数，也不会更新等级表。

保留已有精确等级表项与数值来源；实际等级、非连续属性和允许表外推算的字段遵循[等级规则](../specifications/mechanics/levels.md)。缺少测量数据时记为未知，不以相似卡推算。

客户端通过 `client/src/card-dictionary.ts` 还原私有实例，用 `client/src/preview.ts`、`client/src/summon-preview.ts`、`client/src/interaction.ts` 复用目标与拖动入口；效果显示和短事件由 `client/src/render.ts` 与 `client/src/visual-effects.ts` 处理。服务器配置与客户端默认不同的时候，必须依赖协商提供的有效数据；不能用静态客户端数值冒充本场配置或泄漏对方隐藏信息。

针对新引入的独立行为、实际缺陷和公共契约增添真实战斗路径测试。复用已有公共机制且确实走同一路径的行为，不必按每个来源复制相同矩阵。网络或视觉变更还需验证双方可见性、慢连接及相应客户端入口；尺寸模拟不是设备验收。环境、定向和统一回归入口见[测试说明](testing.md)。
