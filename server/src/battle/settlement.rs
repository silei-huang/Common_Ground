use super::*;

impl Battle {
    pub(super) fn apply_sudden_death(&mut self) {
        let end = self.elapsed + self.dt;
        while end + 1e-9
            >= self.config.sudden_death_first
                + self.sudden_death_count as f64 * self.config.sudden_death_interval
        {
            self.sudden_death_count += 1;
            // Compute every participant's operation from the same pre-event view.
            let ratio = self.config.sudden_death_initial_ratio
                + (self.sudden_death_count - 1) as f64 * self.config.sudden_death_ratio_step;
            let proposals: Vec<_> = self
                .active
                .iter()
                .filter_map(|(&id, state)| {
                    state.as_any().downcast_ref::<PlayerState>().map(|p| {
                        (
                            id,
                            p.player_id,
                            p.unit.dynamic.health,
                            (p.unit.base.max_health * ratio).round(),
                            p.dead,
                        )
                    })
                })
                .collect();
            if self.mode == BattleMode::Duo {
                if proposals.len() != 4 {
                    break;
                }
                for (id, _, health, damage, dead) in proposals {
                    if !dead && health > 0. {
                        if let Some(player) = self
                            .active
                            .get_mut(&id)
                            .and_then(|state| state.as_any_mut().downcast_mut::<PlayerState>())
                        {
                            player.unit.sudden_death_damage(damage);
                            let actual = (health - player.unit.dynamic.health).max(0.);
                            if actual > 0. {
                                let seconds = self
                                    .config
                                    .card_definitions
                                    .get("hiding_fog")
                                    .and_then(|d| d.parameters.get("reveal_seconds"))
                                    .copied()
                                    .unwrap_or(2.);
                                player.unit.modifiers.reveal_mist(seconds);
                            }
                            let position = player.unit.dynamic.position;
                            self.record_number("damage", position, actual);
                        }
                    }
                }
                continue;
            }
            if proposals.len() != 2 {
                break;
            }
            let before = [
                (proposals[0].1, proposals[0].2),
                (proposals[1].1, proposals[1].2),
            ];
            // Commit only after all proposals and pre-event health are captured.
            for (id, _, health, damage, dead) in proposals {
                if !dead && health > 0.0 {
                    if let Some(player) = self
                        .active
                        .get_mut(&id)
                        .and_then(|state| state.as_any_mut().downcast_mut::<PlayerState>())
                    {
                        player.unit.sudden_death_damage(damage);
                        let actual = (health - player.unit.dynamic.health).max(0.0);
                        if actual > 0. {
                            let seconds = self
                                .config
                                .card_definitions
                                .get("hiding_fog")
                                .and_then(|d| d.parameters.get("reveal_seconds"))
                                .copied()
                                .unwrap_or(2.);
                            player.unit.modifiers.reveal_mist(seconds);
                        }
                        let position = player.unit.dynamic.position;
                        self.record_number("damage", position, actual);
                    }
                }
            }
            self.sudden_death_pre_health = if before.iter().all(|(_, hp)| *hp > 0.0) {
                Some(before)
            } else {
                None
            };
            if before[0].1 > 0.0 && before[0].1 == before[1].1 {
                let players: Vec<_> = self
                    .active
                    .values()
                    .filter_map(|state| state.as_any().downcast_ref::<PlayerState>())
                    .collect();
                if players.len() == 2 && players.iter().all(|p| p.unit.dynamic.health <= 0.0) {
                    self.equal_lethal_home = players
                        .iter()
                        .find(|p| p.unit.team == Team::A)
                        .map(|p| p.player_id);
                }
            }
            if self
                .active
                .values()
                .filter_map(|s| s.as_any().downcast_ref::<PlayerState>())
                .any(|p| p.unit.dynamic.health <= 0.0)
            {
                break;
            }
        }
    }
    pub(super) fn resolve_result(&mut self) {
        let players: Vec<_> = self
            .active
            .values()
            .filter_map(|s| s.as_any().downcast_ref::<PlayerState>())
            .collect();
        if self.mode == BattleMode::Duo {
            if players.len() != 4 {
                return;
            }
            let down_a = players
                .iter()
                .filter(|p| p.unit.team == Team::A)
                .all(|p| p.dead);
            let down_b = players
                .iter()
                .filter(|p| p.unit.team == Team::B)
                .all(|p| p.dead);
            self.result = match (down_a, down_b) {
                (false, false) => None,
                (true, false) => Some(BattleResult::TeamWinner { team: Team::B }),
                (false, true) | (true, true) => Some(BattleResult::TeamWinner { team: Team::A }),
            };
            return;
        }
        if players.len() != 2 {
            return;
        }
        self.result = match (players[0].dead, players[1].dead) {
            (false, false) => None,
            (false, true) => Some(BattleResult::Winner {
                player_id: players[0].player_id,
            }),
            (true, false) => Some(BattleResult::Winner {
                player_id: players[1].player_id,
            }),
            (true, true) if self.equal_lethal_home.is_some() => Some(BattleResult::Winner {
                player_id: self.equal_lethal_home.unwrap(),
            }),
            (true, true) => Some(match self.sudden_death_pre_health {
                Some([a, b]) if a.1 > b.1 => BattleResult::Winner { player_id: a.0 },
                Some([a, b]) if b.1 > a.1 => BattleResult::Winner { player_id: b.0 },
                _ => BattleResult::Draw,
            }),
        };
    }
    pub(super) fn finish(&mut self, id: StateId) {
        if let Some(factor) = self
            .active
            .get(&id)
            .and_then(|s| s.unit())
            .map(|u| u.effective().damage_dealt_multiplier)
        {
            for (source, snapshot) in self.effect_source_damage.values_mut() {
                if *source == id {
                    *snapshot = factor;
                }
            }
        }
        self.effect_source_damage.remove(&id);
        self.effects_started.remove(&id);
        self.credited_owners.remove(&id);
        if let Some(state) = self.active.remove(&id) {
            for other in self.active.values_mut() {
                if let Some(player) = other.as_any_mut().downcast_mut::<PlayerState>() {
                    player.data.apparition_providers.remove(&id);
                    if player.data.apparition_providers.is_empty() {
                        player.data.provider_apparition_pending = false;
                    }
                    if player
                        .data
                        .temporary_apparition
                        .is_some_and(|(owner, _)| owner == id)
                    {
                        player.data.temporary_apparition = None;
                    }
                    player
                        .data
                        .cost_modifiers
                        .retain(|(source, _), _| *source != id);
                }
                if let Some(unit) = other.unit_mut() {
                    unit.modifiers.remove_source(id);
                }
            }
            let spawned = state.on_end(&BattleView {
                active: &self.active,
                dt: self.dt,
                events: &self.events,
                tick: self.tick,
                grade: UNIT_GRADE,
                bounds: self.config.battlefield_bounds(),
                config: &self.config,
            });
            for state in spawned {
                self.enqueue(state);
            }
        }
    }
}
