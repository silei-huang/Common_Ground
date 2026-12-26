use super::*;

impl Battle {
    pub fn snapshot(&self) -> Snapshot {
        let mut control_immune_carrots: BTreeMap<StateId, u32> = BTreeMap::new();
        for state in self.active.values() {
            if let Some(attached) = state
                .as_any()
                .downcast_ref::<crate::cards::control_immune_carrot::ControlImmuneCarrot>()
            {
                *control_immune_carrots.entry(attached.attached_target()).or_default() += 1;
            }
        }
        let action_locked: BTreeSet<_> = self
            .active
            .values()
            .chain(self.pending.values())
            .filter_map(|s| s.action_lock_owner())
            .collect();
        let lifts: BTreeMap<StateId, f64> = self
            .active
            .values()
            .filter_map(|s| {
                let movement = s.as_any().downcast_ref::<crate::movement::ForcedMove>()?;
                Some((movement.target(), movement.lift_progress()?))
            })
            .collect();
        let players = self
            .active
            .iter()
            .filter_map(|(id, state)| {
                state.as_any().downcast_ref::<PlayerState>().map(|p| {
                    (
                        id,
                        p,
                        state.effective_collision_profile(self.config.collision),
                    )
                })
            })
            .map(|(id, p, profile)| PlayerSnapshot {
                team: p.unit.team,
                duo_team: (self.mode == BattleMode::Duo).then_some(p.unit.team),
                downed: (self.mode == BattleMode::Duo).then_some(p.dead),
                knockdowns: (self.mode == BattleMode::Duo).then_some(p.knockdowns),
                rescue_progress: (self.mode == BattleMode::Duo && p.dead && p.knockdowns <= 2)
                    .then_some(p.rescue_progress),
                rescuing: if self.mode == BattleMode::Duo {
                    p.rescue_target
                } else {
                    None
                },
                rescue_available: (self.mode == BattleMode::Duo).then_some(
                    !p.dead
                        && p.unit.dynamic.health > 0.
                        && p.rescue_target.is_none()
                        && p.data.casting.is_none()
                        && !p.unit.effective().block_rescue
                        && !action_locked.contains(id)
                        && self.result.is_none(),
                ),
                protection_remaining: (self.mode == BattleMode::Duo && p.protection_remaining > 0.)
                    .then_some(p.protection_remaining),
                id: p.player_id,
                control_immune_carrot_count: control_immune_carrots.get(id).copied(),
                crystal_count: (!p.unit.modifiers.crystal_groups.is_empty()).then(|| {
                    p.unit
                        .modifiers
                        .crystal_groups
                        .iter()
                        .fold(0u32, |n, group| n.saturating_add(group.count))
                }),
                placement_radius: if !p.is_dead() && p.unit.dynamic.health > 0.0 {
                    profile.and_then(|p| p.placement_radius)
                } else {
                    None
                },
                position: p.unit.dynamic.position,
                target: p.target,
                speed: p.unit.base.move_speed,
                facing: p.unit.dynamic.facing,
                hit_radius: p.unit.hit_radius,
                health: p.unit.dynamic.health,
                max_health: p.unit.base.max_health,
                shield: p.unit.modifiers.shield_total(),
                effects: p.unit.effective(),
                height: if p.unit.height == Height::Air {
                    "air"
                } else {
                    "ground"
                },
                lift_progress: lifts.get(id).copied(),
            })
            .collect();
        Snapshot {
            r#type: "snapshot",
            mode: (self.mode == BattleMode::Duo).then_some("duo"),
            rescue_duration: (self.mode == BattleMode::Duo)
                .then_some(self.config.duo.rescue_seconds),
            tick: self.tick,
            elapsed: self.elapsed,
            mana_accelerated: self.elapsed >= self.config.late_1v1_seconds,
            result: self.result,
            width: self.config.width,
            height: self.config.height,
            players,
            units: self
                .active
                .iter()
                .filter_map(|(id, state)| {
                    let name = state.unit_visual_name()?;
                    let u = state.combat_target()?;
                    Some(UnitVisual {
                        id: id.0,
                        control_immune_carrot_count: control_immune_carrots.get(id).copied(),
                        crystal_count: (!u.modifiers.crystal_groups.is_empty()).then(|| {
                            u.modifiers
                                .crystal_groups
                                .iter()
                                .fold(0u32, |n, group| n.saturating_add(group.count))
                        }),
                        owner: state.effect_context().map(|ctx| ctx.owner),
                        placement_radius: if !state.is_dead() && u.dynamic.health > 0.0 {
                            state
                                .effective_collision_profile(self.config.collision)
                                .and_then(|p| p.placement_radius)
                        } else {
                            None
                        },
                        name,
                        level: state.effect_context().map(|ctx| ctx.level),
                        heal_target: state.unit().is_none().then_some(false),
                        position: u.dynamic.position,
                        height: (u.height == Height::Air).then_some("air"),
                        team: if u.team == Team::A { "a" } else { "b" },
                        hit_radius: u.hit_radius,
                        health: u.dynamic.health,
                        max_health: u.base.max_health,
                        shield: u.modifiers.shield_total(),
                        facing: u.dynamic.facing,
                        copy_cooldown: state.unit_visual_status().map(|s| s.0),
                        copying: state.unit_visual_status().is_some_and(|s| s.1),
                        invisible: u.effective().invisible,
                        healing_reduced: u.effective().healing_taken_multiplier < 1.0,
                        lift_progress: lifts.get(id).copied(),
                    })
                })
                .collect(),
            projectiles: self
                .active
                .iter()
                .filter_map(|(id, state)| {
                    state
                        .moving_visual()
                        .map(|(position, team, visual)| ProjectileVisual {
                            id: id.0,
                            position,
                            team: match team {
                                Team::A => "a",
                                Team::B => "b",
                            },
                            visual,
                            placement_radius: placement_occupant(
                                state.as_ref(),
                                self.config.collision,
                            )
                            .map(|(_, radius)| radius),
                        })
                })
                .collect(),
            visual_effects: self.visual_effects.iter().map(|(_, e)| e.clone()).collect(),
            area_visuals: {
                let view = BattleView {
                    active: &self.active,
                    dt: self.dt,
                    events: &self.events,
                    tick: self.tick,
                    grade: Grade(2),
                    bounds: self.config.battlefield_bounds(),
                    config: &self.config,
                };
                self.active
                    .values()
                    .filter_map(|s| s.area_visual(&view))
                    .collect()
            },
            cast_visuals: self
                .active
                .values()
                .filter_map(|state| {
                    let player = state.as_any().downcast_ref::<PlayerState>()?;
                    if self.result.is_some() || player.dead || player.unit.dynamic.health <= 0.0 {
                        return None;
                    }
                    let cast = player.data.casting.as_ref()?;
                    if !cast.definition.runs_during_windup()
                        || cast.definition.preview_type != "strip"
                    {
                        return None;
                    }
                    let origin = player.unit.dynamic.position;
                    let direction = Point {
                        x: player.unit.dynamic.facing.cos(),
                        y: player.unit.dynamic.facing.sin(),
                    };
                    Some(CastVisual {
                        team: player.unit.team,
                        invisible: player.unit.effective().invisible,
                        origin,
                        direction,
                        width: cast.definition.preview_width?,
                    })
                })
                .chain({
                    let view = BattleView {
                        active: &self.active,
                        dt: self.dt,
                        events: &self.events,
                        tick: self.tick,
                        grade: Grade(2),
                        bounds: self.config.battlefield_bounds(),
                        config: &self.config,
                    };
                    self.active
                        .values()
                        .filter_map(|state| state.cast_visual(&view))
                        .collect::<Vec<_>>()
                })
                .collect(),
            private_players: self
                .active
                .values()
                .filter_map(|s| s.as_any().downcast_ref::<PlayerState>())
                .map(|p| {
                    let mut snapshot = p.data.snapshot(&self.config);
                    if p.data.echo.as_deref() == Some("card_order_strengthener") {
                        snapshot.card_order_strengthener_sequence = self
                            .active
                            .values()
                            .filter_map(|s| {
                                s.as_any()
                                    .downcast_ref::<crate::cards::card_order_strengthener::CardOrderStrengthener>()
                            })
                            .find(|echo| echo.owner() == p.player_id)
                            .map(|echo| echo.sequence().to_vec());
                    }
                    if p.data.echo.as_deref() == Some("dark_caster_commander") {
                        snapshot.dark_caster_commander_corruption = self
                            .active
                            .values()
                            .filter_map(|s| s.as_any().downcast_ref::<crate::cards::dark_caster_commander::DarkCasterCommander>())
                            .find(|b| b.owner() == p.player_id)
                            .map(|b| b.value());
                        snapshot.dark_caster_commander_max = Some(self.config.dark_caster_commander.threshold);
                    }
                    if p.data.echo.as_deref() == Some("healer") {
                        snapshot.healer_attacks =
                            Some(p.attack.healer_commits.min(9_007_199_254_740_991));
                    }
                    if p.unit.effective().mounted {
                        for card in &mut snapshot.hand {
                            let kind = card.effect_kind.as_deref().unwrap_or(&card.kind);
                            if player::definition(kind, &self.config)
                                .is_some_and(|d| d.forbid_mounted)
                            {
                                card.available = false;
                            }
                        }
                    }
                    if self.result.is_some() || p.dead || p.unit.effective().block_cast {
                        for card in &mut snapshot.hand {
                            card.available = false;
                        }
                        if let Some(card) = &mut snapshot.companion {
                            card.available = false;
                        }
                    }
                    (p.player_id, snapshot)
                })
                .collect(),
            private: None,
            teammate: None,
        }
    }
}
