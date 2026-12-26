//! Per-connection card registration for compact snapshots. No battle ownership.
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub struct CardWire {
    templates: BTreeMap<u64, Value>,
    acknowledged: BTreeSet<u64>,
    sent: BTreeMap<u64, Vec<u64>>,
    effect_dictionary: bool,
    effects: BTreeMap<String, Value>,
    acknowledged_effects: BTreeSet<String>,
    sent_effects: BTreeMap<u64, Vec<String>>,
    placements: BTreeMap<String, u64>,
    acknowledged_placements: BTreeSet<u64>,
    sent_placements: BTreeMap<u64, Vec<u64>>,
    shared: bool,
    definitions: BTreeMap<String, Value>,
    mana_min: f64,
}

#[cfg(test)]
#[path = "card_wire/tests/tests.rs"]
mod tests;
impl CardWire {
    pub fn new(definitions: BTreeMap<String, Value>, mana_min: f64) -> Self {
        Self {
            definitions,
            mana_min,
            ..Self::default()
        }
    }
    pub fn set_shared(&mut self, enabled: bool) {
        self.shared = enabled;
    }
    pub fn set_effect_dictionary(&mut self, enabled: bool) {
        self.effect_dictionary = enabled;
    }

    pub fn encode(
        &mut self,
        snapshot: &mut Value,
        seq: u64,
        player: usize,
        base_costs: &BTreeMap<u64, f64>,
    ) -> Result<(), &'static str> {
        let ended = !snapshot.get("result").unwrap_or(&Value::Null).is_null();
        let owner = snapshot
            .get("players")
            .and_then(Value::as_array)
            .and_then(|v| {
                v.iter()
                    .find(|v| v.get("id").and_then(Value::as_u64) == Some(player as u64))
            })
            .ok_or("owner")?;
        let blocked = ended
            || owner["health"].as_f64().unwrap_or(0.) <= 0.
            || owner["effects"]["block_cast"].as_bool().unwrap_or(true);
        let private = snapshot
            .get_mut("private")
            .and_then(Value::as_object_mut)
            .ok_or("private")?;
        let hand = private
            .get("hand")
            .and_then(Value::as_array)
            .ok_or("hand")?
            .clone();
        let preview = private.get("preview").cloned().ok_or("preview")?;
        let companion = private.get("companion").cloned().ok_or("companion")?;
        let mut regs = Vec::new();
        let mut reg_ids = Vec::new();
        let mut overrides = Map::new();
        let mut effect_regs = Vec::new();
        let mut effect_ids = BTreeSet::new();
        let mut placement_ids = BTreeSet::new();
        let mut placement_regs = Vec::new();
        let mut mask = 0u64;
        let mana = private["mana"].as_f64().ok_or("mana")?;
        let casting = private["casting"].as_bool().ok_or("casting")?;
        let ready = private["companion_ready"]
            .as_bool()
            .ok_or("companion_ready")?;
        for (index, card) in hand
            .iter()
            .chain(std::iter::once(&preview))
            .chain(std::iter::once(&companion))
            .enumerate()
        {
            if card.is_null() {
                continue;
            }
            let id = card.get("id").and_then(Value::as_u64).ok_or("id")?;
            let obj = card.as_object().ok_or("card")?;
            let placement_ref =
                if let Some(geometry) = obj.get("placement").filter(|v| !v.is_null()) {
                    let key = serde_json::to_string(geometry).map_err(|_| "placement")?;
                    let id = if let Some(id) = self.placements.get(&key) {
                        *id
                    } else {
                        if self.placements.len() >= 8192 {
                            return Err("placement dictionary capacity");
                        }
                        let id = self.placements.len() as u64 + 1;
                        self.placements.insert(key, id);
                        id
                    };
                    if !self.acknowledged_placements.contains(&id) && placement_ids.insert(id) {
                        placement_regs.push(json!({"id": id, "geometry": geometry}));
                    }
                    Some(id)
                } else {
                    None
                };
            let actual = obj
                .get("available")
                .and_then(Value::as_bool)
                .ok_or("available")?;
            let cost = obj.get("cost").and_then(Value::as_f64).ok_or("cost")?;
            let valid = obj.get("kind").and_then(Value::as_str) != Some("spell_copy")
                || !obj.get("effect_kind").unwrap_or(&Value::Null).is_null();
            let tolerance = 32. * f64::EPSILON * mana.abs().max(cost.abs()).max(1.);
            let mut predicted = valid && !casting && mana - self.mana_min + tolerance >= cost;
            if index < hand.len() || index == hand.len() + 1 {
                predicted &= !blocked;
            }
            if index == hand.len() + 1 {
                predicted &= ready;
            }
            if predicted != actual {
                mask |= 1 << index;
            }
            if !self.templates.contains_key(&id) && self.templates.len() >= 8192 {
                return Err("card dictionary capacity");
            }
            let template = self.templates.entry(id).or_insert_with(|| {
                let mut base = card.clone();
                base.as_object_mut().unwrap().remove("available");
                base.as_object_mut().unwrap().remove("placement");
                if let Some(id) = placement_ref {
                    base["placement_ref"] = json!(id);
                }
                if let Some(cost) = base_costs.get(&id) {
                    base["cost"] = json!(cost);
                }
                base
            });
            if !self.acknowledged.contains(&id) {
                let mut registration = template.clone();
                if self.shared {
                    if let Some(def) = template
                        .get("kind")
                        .and_then(Value::as_str)
                        .and_then(|kind| self.definitions.get(kind))
                        .and_then(Value::as_object)
                    {
                        let obj = registration.as_object_mut().ok_or("registration")?;
                        if obj.get("cost") == def.get("base_cost") {
                            obj.remove("cost");
                        }
                        for key in [
                            "display_name",
                            "quality",
                            "category",
                            "target_mode",
                            "max_cast_distance",
                            "friendly_target_range",
                            "preview_type",
                            "preview_radius",
                            "preview_width",
                        ] {
                            let fallback = Value::Null;
                            let expected = if key == "max_cast_distance"
                                && def.get("category").and_then(Value::as_str) != Some("companion")
                            {
                                &fallback
                            } else {
                                def.get(key).unwrap_or(&fallback)
                            };
                            if obj.get(key) == Some(expected) {
                                obj.remove(key);
                            }
                        }
                    }
                }
                regs.push(registration);
                reg_ids.push(id);
            }
            let baseline = template.as_object().ok_or("template")?;
            let mut changed = Map::new();
            for (key, value) in obj {
                if key != "available"
                    && key != "id"
                    && key != "placement"
                    && baseline.get(key) != Some(value)
                {
                    changed.insert(key.clone(), value.clone());
                }
            }
            if baseline.get("placement_ref").and_then(Value::as_u64) != placement_ref {
                changed.insert("placement_ref".into(), json!(placement_ref));
            }
            // Flashback keeps its instance identity; only its current effective
            // effect is referenced. Metadata is registered with the same ACK
            // semantics as instance templates and never inferred from an ID.
            if self.effect_dictionary
                && obj.get("kind").and_then(Value::as_str) == Some("spell_copy")
            {
                if let Some(kind) = obj.get("effect_kind").and_then(Value::as_str) {
                    let fields = [
                        "display_name",
                        "target_mode",
                        "max_cast_distance",
                        "cast_half_only",
                        "friendly_target_range",
                        "preview_type",
                        "preview_radius",
                        "preview_width",
                        "spell_copier_copyable",
                    ];
                    let mut metadata = Map::new();
                    for key in fields {
                        if let Some(value) = obj.get(key) {
                            metadata.insert(key.into(), value.clone());
                        }
                    }
                    let metadata = Value::Object(metadata);
                    if self.effects.len() < 8192 || self.effects.contains_key(kind) {
                        let saved = self
                            .effects
                            .entry(kind.to_string())
                            .or_insert_with(|| metadata.clone());
                        if *saved == metadata {
                            if !self.acknowledged_effects.contains(kind)
                                && effect_ids.insert(kind.to_string())
                            {
                                effect_regs.push(json!({"kind": kind, "metadata": saved}));
                            }
                            for key in fields {
                                changed.remove(key);
                            }
                            changed.insert("effect_ref".into(), json!(kind));
                        }
                    }
                }
            }
            if !changed.is_empty() {
                overrides.insert(id.to_string(), Value::Object(changed));
            }
        }
        private.insert(
            "hand".into(),
            Value::Array(hand.iter().map(|c| c["id"].clone()).collect()),
        );
        private.insert(
            "preview".into(),
            if preview.is_null() {
                Value::Null
            } else {
                preview["id"].clone()
            },
        );
        private.insert(
            "companion".into(),
            if companion.is_null() {
                Value::Null
            } else {
                companion["id"].clone()
            },
        );
        private.insert("card_format".into(), json!("ids-v1"));
        if self.shared {
            private.insert("card_shared".into(), json!(true));
        }
        if mask != 0 {
            private.insert("card_exceptions".into(), json!(mask));
        }
        if !regs.is_empty() || self.acknowledged.is_empty() {
            private.insert("card_mana_min".into(), json!(self.mana_min));
            private.insert("card_owner".into(), json!(player));
        }
        if !regs.is_empty() {
            private.insert("card_registrations".into(), json!(regs));
            self.sent.insert(seq, reg_ids);
        }
        if !effect_regs.is_empty() {
            private.insert("card_effect_registrations".into(), json!(effect_regs));
            self.sent_effects
                .insert(seq, effect_ids.into_iter().collect());
        }
        if !placement_regs.is_empty() {
            private.insert("placement_registrations".into(), json!(placement_regs));
            self.sent_placements
                .insert(seq, placement_ids.into_iter().collect());
        }
        if !overrides.is_empty() {
            private.insert("card_overrides".into(), Value::Object(overrides));
        }
        Ok(())
    }
    pub fn acknowledge(&mut self, seq: u64) {
        let keys: Vec<_> = self.sent.range(..=seq).map(|(k, _)| *k).collect();
        for key in keys {
            if let Some(ids) = self.sent.remove(&key) {
                self.acknowledged.extend(ids);
            }
        }
        let keys: Vec<_> = self.sent_effects.range(..=seq).map(|(k, _)| *k).collect();
        for key in keys {
            if let Some(ids) = self.sent_effects.remove(&key) {
                self.acknowledged_effects.extend(ids);
            }
        }
        let keys: Vec<_> = self
            .sent_placements
            .range(..=seq)
            .map(|(k, _)| *k)
            .collect();
        for key in keys {
            if let Some(ids) = self.sent_placements.remove(&key) {
                self.acknowledged_placements.extend(ids);
            }
        }
    }
}
