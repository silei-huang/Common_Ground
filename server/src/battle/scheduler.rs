use super::*;

impl Battle {
    fn commit_grade_outcomes(
        &mut self,
        grade: Grade,
        outcomes: Vec<(StateId, Outcome)>,
        knockdown_returns: &BTreeMap<StateId, Point>,
    ) -> (
        Vec<(StateId, Option<crate::cards::CastContext>, TargetOperation)>,
        Vec<StateId>,
    ) {
        let mut operations = Vec::new();
        let mut finished = Vec::new();
        for (id, outcome) in outcomes {
            for mut visual in outcome.visuals {
                visual.id = self.next_visual_id;
                self.next_visual_id = self
                    .next_visual_id
                    .checked_add(1)
                    .expect("visual id exhausted");
                visual.tick = self.tick;
                self.visual_effects.push((self.elapsed, visual));
            }
            if self.visual_effects.len() > 4096 {
                self.visual_effects
                    .drain(..self.visual_effects.len() - 4096);
            }
            if outcome
                .events
                .iter()
                .any(|event| matches!(event, crate::cards::CardEvent::EffectExecuted(_)))
            {
                self.effects_started.insert(id);
            }
            self.events
                .extend(outcome.events.into_iter().map(|event| EventRecord {
                    tick: self.tick,
                    grade: Some(grade),
                    event,
                }));
            if let Some(update) = outcome.own_update {
                if let Some(state) = self.active.get_mut(&id) {
                    if grade == UNIT_GRADE
                        && !state.is_dead()
                        && state.unit().is_some_and(|u| u.dynamic.health <= 0.0)
                    {
                        if let Some(player) = state.as_any_mut().downcast_mut::<PlayerState>() {
                            player.data.stop_move(&self.config);
                            player.target = player.unit.dynamic.position;
                            if self.mode == BattleMode::Duo {
                                if let Some(origin) = knockdown_returns.get(&id) {
                                    player.unit.dynamic.position = *origin;
                                    player.unit.height = Height::Ground;
                                    player.target = *origin;
                                }
                                // Costs, rotation and echo already committed at acceptance.
                                player.data.casting = None;
                                player.data.queued_casts.clear();
                                player.rescue_target = None;
                                player.knockdowns = player.knockdowns.saturating_add(1);
                                player.rescue_progress = 0.;
                            }
                        }
                    }
                    let update = if self.collision_pending.contains_key(&id) {
                        state.collision_committed_update(update)
                    } else {
                        update
                    };
                    state.apply_update(update);
                }
            }
            let effect_context = self
                .active
                .get(&id)
                .and_then(|state| state.effect_context())
                .cloned();
            for effect in outcome.operations {
                operations.push((id, effect_context.clone(), effect));
            }
            let producer = self.active.get(&id);
            let context = producer
                .and_then(|state| {
                    if state.unit().is_none() && state.five_cost_animal_strengthener_unit_batch() {
                        state.effect_context().cloned()
                    } else if state.player_identity().is_some() {
                        outcome.spawn.iter().find_map(|child| {
                            child.unit().and_then(|_| child.effect_context()).cloned()
                        })
                    } else {
                        None
                    }
                })
                .filter(|ctx| ctx.invocation == crate::cards::Invocation::PlayerCard);
            self.enqueue_five_cost_animal_strengthener_summons(outcome.spawn, context);
            if outcome.finish {
                finished.push(id);
            }
        }
        (operations, finished)
    }

    fn arbitrate_forced_controls(&self, grade: Grade) -> BTreeSet<StateId> {
        let mut winners: BTreeMap<StateId, StateId> = BTreeMap::new();
        let mut losers = BTreeSet::new();
        let control_view = BattleView {
            active: &self.active,
            events: &self.events,
            tick: self.tick,
            dt: self.dt,
            grade,
            bounds: self.config.battlefield_bounds(),
            config: &self.config,
        };
        for (&id, state) in &self.active {
            if state.grade() != grade {
                continue;
            }
            let Some(control) = state.as_any().downcast_ref::<crate::movement::ForcedMove>() else {
                continue;
            };
            if control.reject_pending(&control_view) {
                losers.insert(id);
                continue;
            }
            let Some(target_state) = self.active.get(&control.target()) else {
                losers.insert(id);
                continue;
            };
            if !target_state.permits_skill_displacement() {
                losers.insert(id);
                continue;
            }
            let Some(target) = target_state.unit() else {
                losers.insert(id);
                continue;
            };
            if target.dynamic.health <= 0. || target.effective().control_immune {
                losers.insert(id);
                continue;
            }
            if let Some(&old) = winners.get(&control.target()) {
                let current = self.active[&old]
                    .as_any()
                    .downcast_ref::<crate::movement::ForcedMove>()
                    .unwrap();
                if control.newer_than(current) {
                    winners.insert(control.target(), id);
                    losers.insert(old);
                } else {
                    losers.insert(id);
                }
            } else {
                winners.insert(control.target(), id);
            }
        }
        losers
    }
    fn apply_grade_echo_amounts(
        &self,
        operations: &mut [(StateId, Option<crate::cards::CastContext>, TargetOperation)],
        basic_attack_emitters: &BTreeSet<StateId>,
    ) {
        // Compute echo amounts before deterministic ordering and kill attribution.
        // Same-grade effects still read only the grade's shared snapshot.
        for (emitter, context, effect) in operations {
            // An attached summon can retain its originating card context, but
            // its independent Unit attacks are not that spell's damage.
            if !basic_attack_emitters.contains(emitter)
                && self
                    .active
                    .get(emitter)
                    .is_some_and(|state| state.unit().is_none())
                && context
                    .as_ref()
                    .is_some_and(|ctx| ctx.red_damage_eligible())
            {
                if let Modification::Damage { amount, .. } = &mut effect.operation {
                    *amount = (*amount * self.config.three_colored.damage_multiplier).round();
                }
            }
            if context.as_ref().is_some_and(|ctx| ctx.cheap_spell_caster_boosted()) {
                match &mut effect.operation {
                    Modification::Damage { amount, .. } => *amount = echo_amount(*amount, 140),
                    Modification::Heal { amount, .. } => *amount = echo_amount(*amount, 117),
                    _ => {}
                }
            }
        }
    }

    pub(super) fn schedule(&mut self) {
        // Capture before Grade evaluation so an effect finishing on this Tick
        // cannot erase its already-active knockdown return position.
        let knockdown_returns: BTreeMap<_, _> = if self.mode == BattleMode::Duo {
            self.active
                .values()
                .filter_map(|s| s.knockdown_return())
                .collect()
        } else {
            BTreeMap::new()
        };
        let grades: BTreeSet<_> = self.active.values().map(|s| s.grade()).collect();
        let mut deferred_modifier_removals: Vec<(Grade, StateId, StateId, u32)> = Vec::new();
        for grade in grades.into_iter().rev() {
            // A single forced controller owns a target. New valid controls supersede
            // old ones; concurrent peers use their stable semantic source and path.
            let losers = self.arbitrate_forced_controls(grade);
            if grade == UNIT_GRADE && self.result.is_none() {
                self.apply_sudden_death();
            }
            let before: Vec<_> = self
                .active
                .iter()
                .filter_map(|(&id, state)| {
                    state
                        .as_any()
                        .downcast_ref::<PlayerState>()
                        .map(|p| (id, p.player_id, p.unit.team, p.unit.dynamic.health))
                })
                .collect();
            let mut damaged = BTreeSet::new();
            let mut player_health_changed = false;
            let immunity_before: BTreeMap<_, _> = self
                .active
                .iter()
                .filter_map(|(&id, state)| {
                    state
                        .unit()
                        .map(|unit| (id, unit.effective().control_immune))
                })
                .collect();
            let cold_owners: BTreeSet<_> = self
                .active
                .values()
                .filter_map(|s| s.cold_immunity_owner())
                .collect();
            let cold_immunity_before: BTreeSet<_> = self
                .active
                .iter()
                .filter_map(|(&id, state)| {
                    state.unit().and_then(|unit| {
                        (unit.modifiers.cold_immune() || cold_owners.contains(&id)).then_some(id)
                    })
                })
                .collect();
            let view = BattleView {
                active: &self.active,
                dt: self.dt,
                events: &self.events,
                tick: self.tick,
                grade,
                bounds: self.config.battlefield_bounds(),
                config: &self.config,
            };
            if grade == UNIT_GRADE && self.dt > 0.0 && !self.collision_bodies.is_empty() {
                // Higher grades can add or clear controls. Recompute autonomous
                // intentions against the committed view while retaining the same
                // original body-position snapshot and player intent for this Tick.
                let forced: BTreeSet<_> = view
                    .iter()
                    .filter_map(|(_, state)| state.collision_override_target(&view))
                    .collect();
                let barriers: Vec<_> = view
                    .iter()
                    .filter_map(|(_, s)| s.barrier().map(|(p, t, r, _)| (p, t, r)))
                    .collect();
                let mut bodies = self.collision_bodies.clone();
                bodies.retain_mut(|body| {
                    let id = StateId(body.id);
                    let Some(state) = view.get(id) else {
                        return false;
                    };
                    let Some(unit) = state.unit() else {
                        return auxiliary_collision_body(id, state).is_some_and(|current| {
                            body.desired = Point { x: 0., y: 0. };
                            current.position == body.position
                        });
                    };
                    if forced.contains(&id) || state.is_dead() || unit.dynamic.health <= 0.0 {
                        return false;
                    }
                    if state.player_identity().is_none() {
                        if unit.dynamic.position != body.position {
                            return false;
                        }
                        body.desired = if state
                            .effective_collision_profile(self.config.collision)
                            .is_some_and(|p| p.special_stationary)
                        {
                            Point { x: 0., y: 0. }
                        } else {
                            state.autonomous_displacement(id, &view) * (1.0 / self.dt)
                        };
                    } else {
                        let expected = constrain_barrier_movement(
                            body.position,
                            self.config
                                .battlefield_bounds()
                                .clamp(body.position + body.desired * self.dt),
                            body.radius,
                            unit.team,
                            unit.height,
                            &barriers,
                        );
                        if unit.dynamic.position.distance(expected) > 1e-9 {
                            return false;
                        }
                    }
                    true
                });
                let velocities =
                    crate::collision::velocities(&bodies, self.dt, self.config.collision);
                self.collision_pending.clear();
                for (body, velocity) in bodies.iter().zip(velocities) {
                    let id = StateId(body.id);
                    let bounds = if self.mode == BattleMode::Duo {
                        view.get(id)
                            .and_then(|state| state.player_identity().and_then(|_| state.unit()))
                            .map_or_else(
                                || self.config.battlefield_bounds(),
                                |unit| self.config.movement_bounds(unit.team),
                            )
                    } else {
                        self.config.battlefield_bounds()
                    };
                    let end = bounds.clamp(body.position + velocity * self.dt);
                    let end = view
                        .get(id)
                        .and_then(|state| state.unit())
                        .map_or(end, |unit| {
                            constrain_barrier_movement(
                                body.position,
                                end,
                                body.radius,
                                unit.team,
                                unit.height,
                                &barriers,
                            )
                        });
                    let start = if view
                        .get(id)
                        .is_some_and(|state| state.player_identity().is_some())
                    {
                        view.get(id)
                            .and_then(|state| state.unit())
                            .map_or(body.position, |unit| {
                                constrain_barrier_movement(
                                    body.position,
                                    self.config
                                        .battlefield_bounds()
                                        .clamp(body.position + body.desired * self.dt),
                                    body.radius,
                                    unit.team,
                                    unit.height,
                                    &barriers,
                                )
                            })
                    } else {
                        body.position
                    };
                    self.collision_pending.insert(id, (start, end));
                }
            }
            let outcomes: Vec<_> = view
                .iter()
                .filter(|(_, s)| s.grade() == grade)
                .map(|(id, state)| {
                    let outcome = if losers.contains(&id) {
                        Outcome {
                            finish: true,
                            ..Outcome::default()
                        }
                    } else if grade == UNIT_GRADE
                        && state.unit().is_some_and(|u| u.dynamic.health <= 0.0)
                    {
                        if state.is_dead() {
                            Outcome::default()
                        } else {
                            let mut outcome = state.death_outcome(id);
                            if let Some(unit) = state.unit() {
                                outcome.events.push(crate::cards::CardEvent::UnitDefeated {
                                    target: id,
                                    position: unit.dynamic.position,
                                });
                            }
                            outcome
                        }
                    } else if state.is_dead()
                        || (self.result.is_some() && state.player_identity().is_some())
                    {
                        Outcome::default()
                    } else {
                        state.step(id, &view)
                    };
                    let mut outcome = outcome;
                    if !self.effects_started.contains(&id)
                        && state.effect_is_executing(&view)
                        && !state.is_dead()
                        && !(grade == UNIT_GRADE
                            && state.unit().is_some_and(|unit| unit.dynamic.health <= 0.0))
                    {
                        if let Some(context) = state.effect_context() {
                            outcome
                                .events
                                .push(crate::cards::CardEvent::EffectExecuted(context.clone()));
                        }
                    }
                    (id, outcome)
                })
                .collect();
            let outcomes = crate::projectile::resolve(outcomes, &view);
            let incoming_multipliers: BTreeMap<_, _> = outcomes
                .iter()
                .flat_map(|(_, outcome)| {
                    outcome.operations.iter().filter_map(|op| {
                        matches!(op.operation, Modification::Damage { .. }).then_some(op.target)
                    })
                })
                .filter_map(|id| {
                    self.active.get(&id).map(|state| {
                        (
                            id,
                            (
                                state.incoming_damage_multiplier(false),
                                state.incoming_damage_multiplier(true),
                            ),
                        )
                    })
                })
                .collect();
            let basic_attack_emitters: BTreeSet<_> = outcomes
                .iter()
                .filter_map(|(id, outcome)| {
                    (outcome
                        .operations
                        .iter()
                        .any(|op| matches!(op.operation, Modification::Damage { .. }))
                        && self
                            .active
                            .get(id)
                            .is_some_and(|state| state.is_basic_attack_effect()))
                    .then_some(*id)
                })
                .collect();
            let player_damage_sources: BTreeSet<_> = self
                .active
                .iter()
                .filter_map(|(&id, state)| {
                    (state.player_identity().is_some()
                        || state.unit().is_some_and(|unit| {
                            matches!(unit.kind, UnitKind::Player | UnitKind::Clone)
                        }))
                    .then_some(id)
                })
                .collect();
            let controls_before: BTreeSet<_> = outcomes
                .iter()
                .flat_map(|(source, outcome)| {
                    outcome
                        .operations
                        .iter()
                        .filter_map(|op| match op.operation {
                            Modification::Register {
                                id, control: true, ..
                            } => self
                                .active
                                .get(&op.target)
                                .and_then(|s| s.unit())
                                .filter(|u| u.modifiers.has_control(*source, id))
                                .map(|_| (op.target, *source, id)),
                            _ => None,
                        })
                })
                .collect();
            let (mut operations, finished) =
                self.commit_grade_outcomes(grade, outcomes, &knockdown_returns);
            if grade == UNIT_GRADE {
                for (&id, &(start, end)) in &self.collision_pending {
                    if finished.contains(&id) {
                        continue;
                    }
                    if let Some(state) = self.active.get_mut(&id) {
                        if !state.is_dead() {
                            if let Some(unit) = state.unit_mut() {
                                // Higher-grade forced movement retains precedence.
                                if unit.dynamic.health > 0.0 && unit.dynamic.position == start {
                                    unit.dynamic.position = end;
                                }
                            }
                        }
                    }
                }
            }
            self.apply_grade_echo_amounts(&mut operations, &basic_attack_emitters);
            // Independent damage and health costs settle before healing; status changes
            // settle afterwards so this grade uses its shared pre-grade modifiers.
            // Temporary simultaneous-damage ordering uses amount and cast identity,
            // not the scheduler's StateId. Each operation remains independent.
            sort_grade_operations(&mut operations);
            // Exact simultaneous ties without a distinguishing cast identity have
            // no unique killer. Keep each damage event but do not award a kill.
            let mut identical = BTreeMap::new();
            let mut executions: BTreeMap<StateId, BTreeSet<StateId>> = BTreeMap::new();
            for (emitter, context, effect) in &operations {
                if let Modification::Damage { amount, .. } = effect.operation {
                    let key = (
                        effect.target,
                        amount.to_bits(),
                        context
                            .as_ref()
                            .map(|c| (c.owner, c.played_kind.clone(), c.instance_id)),
                    );
                    identical
                        .entry(key)
                        .or_insert_with(BTreeSet::new)
                        .insert(*emitter);
                }
                if matches!(effect.operation, Modification::InstantDefeat { .. }) {
                    executions
                        .entry(effect.target)
                        .or_default()
                        .insert(*emitter);
                }
            }
            // Freeze barrier geometry at the Grade boundary; same-grade damage sees
            // the same protective set even when multiple hits deplete a dome.
            let barriers: Vec<_> = self
                .active
                .iter()
                .filter_map(|(&id, s)| s.barrier().map(|v| (id, v)))
                .collect();
            let unit_geometry: BTreeMap<_, _> = self
                .active
                .iter()
                .filter_map(|(&id, s)| {
                    s.unit()
                        .map(|u| (id, (u.dynamic.position, u.team)))
                        .or_else(|| s.auxiliary_target().map(|u| (id, (u.position, u.team))))
                })
                .collect();
            let mut denied_breakable_sources = BTreeSet::new();
            for (id, effect_context, mut effect) in operations {
                let credit_eligible = match &effect.operation {
                    Modification::Damage { amount, .. } => identical
                        .get(&(
                            effect.target,
                            amount.to_bits(),
                            effect_context
                                .as_ref()
                                .map(|c| (c.owner, c.played_kind.clone(), c.instance_id)),
                        ))
                        .is_some_and(|emitters| emitters.len() == 1),
                    Modification::InstantDefeat { .. } => executions
                        .get(&effect.target)
                        .is_some_and(|emitters| emitters.len() == 1),
                    _ => false,
                };
                let mut feedback = None;
                let mut own_shield_hit = false;
                if let Modification::Damage { amount, source } = &mut effect.operation {
                    if let Some(&(target_position, target_team)) = unit_geometry.get(&effect.target)
                    {
                        let emitter = self.active.get(&id);
                        let moving = emitter.and_then(|s| s.moving_visual());
                        let source_geometry = source.and_then(|s| unit_geometry.get(&s).copied());
                        let attacking_team = effect_context
                            .as_ref()
                            .map(|c| c.team)
                            .or_else(|| moving.map(|v| v.1))
                            .or(source_geometry.map(|v| v.1));
                        let attacking_position = effect_context
                            .as_ref()
                            .and_then(|c| c.origin)
                            .or(source_geometry.map(|v| v.0));
                        if let Some((barrier_id, _)) =
                            barriers.iter().find(|(_, (center, team, radius, _))| {
                                *team == target_team
                                    && attacking_team.is_some_and(|t| t != *team)
                                    && center.distance(target_position) <= *radius
                                    && attacking_position
                                        .is_none_or(|p| center.distance(p) > *radius)
                            })
                        {
                            effect.target = *barrier_id;
                            if let Some(ctx) = effect_context.as_ref() {
                                if let Some(base) = ctx.runtime.redirected_barrier_damage {
                                    *amount = base;
                                    if ctx.cheap_spell_caster_boosted() {
                                        *amount = echo_amount(*amount, 140);
                                    }
                                }
                            }
                        }
                    }
                }
                // Apply target-specific defenses after barrier redirection: a
                // protected unit's defenses do not reduce damage to the dome.
                if let Modification::Damage { amount, source } = &mut effect.operation {
                    if !self
                        .active
                        .get(&id)
                        .is_some_and(|s| s.as_any().is::<crate::projectile::Projectile>())
                    {
                        let factor = source
                            .and_then(|source| self.active.get(&source))
                            .and_then(|state| state.unit())
                            .map(|unit| unit.effective().damage_dealt_multiplier)
                            .or_else(|| {
                                self.effect_source_damage.get(&id).and_then(
                                    |(snapshot_source, factor)| {
                                        (Some(*snapshot_source) == *source).then_some(*factor)
                                    },
                                )
                            })
                            .unwrap_or(1.);
                        if factor != 1. {
                            *amount = (*amount * factor).min(f64::MAX).round();
                        }
                    }
                    if effect_context.as_ref().is_some_and(|ctx| {
                        ctx.invocation == crate::cards::Invocation::PlayerCard
                            && ctx.runtime.teleporter
                            && self.active.get(&effect.target).is_some_and(|s| {
                                s.player_identity().is_some()
                                    && s.unit().is_some_and(|unit| unit.team != ctx.team)
                            })
                    }) {
                        *amount = (*amount * self.config.teleporter.spell_multiplier).round();
                    }
                    if let Some(&(other, basic)) = incoming_multipliers.get(&effect.target) {
                        *amount *= if basic_attack_emitters.contains(&id) {
                            basic
                        } else {
                            other
                        };
                    }
                }
                let owned_damage = if matches!(
                    &effect.operation,
                    Modification::Damage { .. } | Modification::InstantDefeat { .. }
                ) {
                    let source = match &effect.operation {
                        Modification::Damage { source, .. }
                        | Modification::InstantDefeat { source } => *source,
                        _ => None,
                    };
                    let owner = source
                        .and_then(|source| {
                            self.active
                                .get(&source)
                                .and_then(|state| {
                                    state.player_identity().or_else(|| {
                                        state.effect_context().map(|context| context.owner)
                                    })
                                })
                                .or_else(|| self.credited_owners.get(&source).copied())
                        })
                        .or_else(|| effect_context.as_ref().map(|context| context.owner))
                        .or_else(|| self.credited_owners.get(&id).copied());
                    let target = self.active.get(&effect.target).and_then(|s| {
                        s.unit()
                            .map(|u| (u.team, u.kind))
                            .or_else(|| s.auxiliary_target().map(|u| (u.team, u.kind)))
                    });
                    let source_effect = source
                        .and_then(|source| self.active.get(&source))
                        .and_then(|state| state.effect_context())
                        .map(|context| context.effect_id.clone())
                        .or_else(|| {
                            effect_context
                                .as_ref()
                                .map(|context| context.effect_id.clone())
                        });
                    owner
                        .zip(target)
                        .map(|(owner, target)| (owner, target, source_effect))
                } else {
                    None
                };
                if let Some(target) = self.active.get_mut(&effect.target) {
                    let auxiliary_position = target.auxiliary_target().map(|body| body.position);
                    // A downed duo player is not a valid ordinary battle target,
                    // including operations emitted by effects that locked earlier.
                    if self.mode == BattleMode::Duo
                        && target.player_identity().is_some()
                        && target.is_dead()
                        && !(matches!(
                            &effect.operation,
                            Modification::ReplaceHand { .. }
                                | Modification::InsertPreview { .. }
                                | Modification::NotifyCardEvent { .. }
                                | Modification::DiscountHand { .. }
                                | Modification::AddMoves { .. }
                                | Modification::AddMana { .. }
                                | Modification::AwardKillingMelonLayer
                        ) && effect_context
                            .as_ref()
                            .is_some_and(|ctx| target.player_identity() == Some(ctx.owner)))
                    {
                        continue;
                    }
                    if target.grade() < grade {
                        match effect.operation {
                            Modification::GrantRonBishop { damage, speed } => {
                                if damage.is_finite()
                                    && damage > 0.
                                    && speed.is_finite()
                                    && speed >= 1.
                                {
                                    if let Some(unit) = target.unit_mut() {
                                        unit.modifiers.five_cost_animal_strengthener_bishops.push_back((damage, 3, speed));
                                    }
                                }
                            }
                            Modification::ConsumeRonBishop => {
                                if let Some(unit) = target.unit_mut() {
                                    unit.modifiers.consume_five_cost_animal_strengthener_bishop();
                                }
                            }
                            Modification::RegisterBirdFlock { count, reduction } => {
                                if count > 0
                                    && reduction.is_finite()
                                    && (0. ..=1.).contains(&reduction)
                                {
                                    if let Some(unit) = target.unit_mut() {
                                        unit.modifiers.bird_flocks.insert(id, (count, reduction));
                                    }
                                }
                            }
                            Modification::RemoveBirdFlock => {
                                if let Some(unit) = target.unit_mut() {
                                    unit.modifiers.bird_flocks.remove(&id);
                                }
                            }
                            Modification::IncreaseMaxHealth { amount } => {
                                if amount.is_finite() && amount > 0. {
                                    if let Some(unit) = target.unit_mut() {
                                        let max = unit.base.max_health + amount;
                                        if max.is_finite() {
                                            unit.base.max_health = max;
                                            unit.dynamic.health =
                                                (unit.dynamic.health + amount).min(max);
                                        }
                                    }
                                }
                            }
                            Modification::HealerAttackCommitted => {
                                if let Some(player) =
                                    target.as_any_mut().downcast_mut::<PlayerState>()
                                {
                                    if player.data.echo.as_deref() == Some("healer") {
                                        player.attack.healer_commits =
                                            player.attack.healer_commits.saturating_add(1);
                                    }
                                }
                            }
                            Modification::AddCrystalGroup(group) => {
                                if let Some(unit) = target.unit_mut() {
                                    unit.modifiers.crystal_groups.push(group);
                                }
                            }
                            Modification::IncreaseLinkedDamageStacks => {
                                if let Some(unit) = target.unit_mut() {
                                    unit.modifiers.increment_linked_damage_stacks();
                                }
                            }
                            Modification::AwardKillingMelonLayer => {
                                target.award_killing_melon_layer();
                            }
                            Modification::GrantTemporaryApparition { range }
                                if range.is_finite() && range > 0. =>
                            {
                                if let Some(player) =
                                    target.as_any_mut().downcast_mut::<PlayerState>()
                                {
                                    player.data.temporary_apparition = Some((id, range));
                                }
                            }
                            Modification::RemoveTemporaryApparition => {
                                if let Some(player) =
                                    target.as_any_mut().downcast_mut::<PlayerState>()
                                {
                                    if player
                                        .data
                                        .temporary_apparition
                                        .is_some_and(|(owner, _)| owner == id)
                                    {
                                        player.data.temporary_apparition = None;
                                    }
                                }
                            }
                            Modification::BeginApparitionBonus => {
                                if let Some(player) =
                                    target.as_any_mut().downcast_mut::<PlayerState>()
                                {
                                    if player.data.echo.as_deref() == Some("teleporter") {
                                        player.data.teleporter_bonus_remaining =
                                            self.config.teleporter.bonus_duration;
                                    }
                                }
                            }
                            Modification::RegisterApparitionProvider {
                                provider,
                                minimum_moves,
                            } => {
                                if let Some(player) =
                                    target.as_any_mut().downcast_mut::<PlayerState>()
                                {
                                    player.data.apparition_providers.insert(provider);
                                    let needed =
                                        minimum_moves.saturating_sub(player.data.move_cards);
                                    player.data.add_moves(needed, &self.config);
                                }
                            }
                            Modification::InstantDefeat { source } => {
                                if let Some(unit) = target.unit_mut() {
                                    let before = unit.dynamic.health;
                                    let effective = unit.effective();
                                    if before > 0. && effective.damage_taken_multiplier > 0. {
                                        unit.dynamic.health = if effective.prevent_lethal {
                                            1_f64.min(before)
                                        } else {
                                            0.
                                        };
                                    }
                                    self.events.push(EventRecord {
                                        tick: self.tick,
                                        grade: Some(grade),
                                        event: crate::cards::CardEvent::DamageResolved {
                                            emitter: id,
                                            source,
                                            target: effect.target,
                                            before,
                                            after: unit.dynamic.health,
                                            credit_eligible,
                                        },
                                    });
                                    feedback = Some((
                                        "damage",
                                        unit.dynamic.position,
                                        (before - unit.dynamic.health).max(0.),
                                    ));
                                } else if target.damage_auxiliary(f64::MAX, source) {
                                    self.events.push(EventRecord {
                                        tick: self.tick,
                                        grade: Some(grade),
                                        event: crate::cards::CardEvent::AuxiliaryTargetDefeated {
                                            emitter: id,
                                            source,
                                            target: effect.target,
                                            position: auxiliary_position
                                                .expect("damageable auxiliary target has geometry"),
                                        },
                                    });
                                } else if let Some((position, amount)) =
                                    target.damage_barrier(f64::MAX)
                                {
                                    feedback = Some(("damage", position, amount));
                                }
                            }
                            Modification::NotifySteal { name } => {
                                if let Some(player) =
                                    target.as_any_mut().downcast_mut::<PlayerState>()
                                {
                                    player.data.next_steal_notice += 1;
                                    player
                                        .data
                                        .steal_notices
                                        .push_back((player.data.next_steal_notice, name));
                                    while player.data.steal_notices.len() > 64 {
                                        player.data.steal_notices.pop_front();
                                    }
                                }
                            }
                            Modification::NotifyCardEvent { text } => {
                                if let Some(player) =
                                    target.as_any_mut().downcast_mut::<PlayerState>()
                                {
                                    player.data.next_card_notice =
                                        player.data.next_card_notice.saturating_add(1);
                                    player.data.card_notices.push_back((
                                        player.data.next_card_notice,
                                        text,
                                        self.tick,
                                    ));
                                    while player.data.card_notices.len() > 64 {
                                        player.data.card_notices.pop_front();
                                    }
                                }
                            }
                            Modification::ReplaceHand { mut cards } => {
                                if let Some(player) =
                                    target.as_any_mut().downcast_mut::<PlayerState>()
                                {
                                    for card in &mut cards {
                                        player.data.next_generated_id = player
                                            .data
                                            .next_generated_id
                                            .checked_add(1)
                                            .expect("card ids exhausted");
                                        card.id = player.data.next_generated_id;
                                    }
                                    let old: Vec<_> = player
                                        .data
                                        .deck
                                        .drain(..player.data.deck.len().min(4))
                                        .collect();
                                    cards.extend(old);
                                    cards.append(&mut player.data.deck);
                                    player.data.deck = cards;
                                }
                            }
                            Modification::InsertPreview { mut card } => {
                                if let Some(player) =
                                    target.as_any_mut().downcast_mut::<PlayerState>()
                                {
                                    player.data.next_generated_id = player
                                        .data
                                        .next_generated_id
                                        .checked_add(1)
                                        .expect("card ids exhausted");
                                    card.id = player.data.next_generated_id;
                                    let index = player.data.deck.len().min(4);
                                    player.data.deck.insert(index, card);
                                }
                            }
                            Modification::GrantShield { amount } => {
                                if let Some(unit) = target.unit_mut() {
                                    unit.modifiers.grant_shield(id, amount);
                                }
                            }
                            Modification::FiveCostAnimalStrengthenerCastleHealth { amount }
                                if amount.is_finite() && amount >= 0.0 =>
                            {
                                if let Some(unit) = target.unit_mut() {
                                    unit.dynamic.health =
                                        (unit.dynamic.health + amount).min(unit.base.max_health);
                                }
                            }
                            Modification::DecayShield { percent } => {
                                if let Some(unit) = target.unit_mut() {
                                    unit.modifiers.decay_shield(id, percent);
                                }
                            }
                            Modification::HealthCost { amount }
                                if amount.is_finite() && amount >= 0.0 =>
                            {
                                if let Some(unit) = target.unit_mut() {
                                    let before = unit.dynamic.health;
                                    unit.dynamic.health -= amount;
                                    if unit.dynamic.health < before {
                                        let seconds = self
                                            .config
                                            .card_definitions
                                            .get("hiding_fog")
                                            .and_then(|d| d.parameters.get("reveal_seconds"))
                                            .copied()
                                            .unwrap_or(2.);
                                        unit.modifiers.reveal_mist(seconds);
                                    }
                                    self.events.push(EventRecord {
                                        tick: self.tick,
                                        grade: Some(grade),
                                        event: crate::cards::CardEvent::DamageResolved {
                                            emitter: id,
                                            source: None,
                                            target: effect.target,
                                            before,
                                            after: unit.dynamic.health,
                                            credit_eligible,
                                        },
                                    });
                                    feedback = Some((
                                        "damage",
                                        unit.dynamic.position,
                                        (before - unit.dynamic.health).max(0.0),
                                    ));
                                }
                            }
                            Modification::Damage { amount, source }
                                if amount.is_finite() && amount >= 0.0 =>
                            {
                                if let Some(unit) = target.unit_mut() {
                                    let before = unit.dynamic.health;
                                    let shield_before = unit.modifiers.shield_total();
                                    let exempt = basic_attack_emitters.contains(&id)
                                        && source
                                            .is_some_and(|s| player_damage_sources.contains(&s));
                                    let amount = if amount > 0.
                                        && before > 0.
                                        && unit.effective().damage_taken_multiplier > 0.
                                        && !exempt
                                    {
                                        if let Some((cap, multiplier, scale)) =
                                            unit.modifiers.consume_breakable_vulnerability()
                                        {
                                            let extra = (amount * multiplier).min(cap);
                                            let extra = if scale == 1. {
                                                extra
                                            } else {
                                                (extra * scale).round()
                                            };
                                            if amount > f64::MAX - extra {
                                                f64::MAX
                                            } else {
                                                amount + extra
                                            }
                                        } else {
                                            amount
                                        }
                                    } else {
                                        amount
                                    };
                                    let amount = if amount > 0.
                                        && before > 0.
                                        && unit.effective().damage_taken_multiplier > 0.
                                    {
                                        amount * unit.modifiers.consume_bird_guard().unwrap_or(1.)
                                    } else {
                                        amount
                                    };
                                    let boosted = effect_context
                                        .as_ref()
                                        .is_some_and(|ctx| ctx.cheap_spell_caster_boosted());
                                    let shield_factor = effect_context.as_ref().map_or(
                                        1.,
                                        crate::cards::CastContext::shield_damage_factor,
                                    );
                                    if shield_factor > 1. {
                                        unit.damage_against_shields(amount, shield_factor, boosted);
                                    } else if boosted {
                                        unit.damage_echo(amount);
                                    } else {
                                        unit.damage(amount);
                                    }
                                    if unit.dynamic.health < before
                                        || unit.modifiers.shield_total() < shield_before
                                    {
                                        own_shield_hit =
                                            unit.modifiers.shield_total() < shield_before;
                                        let seconds = self
                                            .config
                                            .card_definitions
                                            .get("hiding_fog")
                                            .and_then(|d| d.parameters.get("reveal_seconds"))
                                            .copied()
                                            .unwrap_or(2.);
                                        unit.modifiers.reveal_mist(seconds);
                                    }
                                    if own_shield_hit {
                                        self.events.push(EventRecord {
                                            tick: self.tick,
                                            grade: Some(grade),
                                            event: crate::cards::CardEvent::ShieldAbsorbed {
                                                emitter: id,
                                                target: effect.target,
                                            },
                                        });
                                    }
                                    self.events.push(EventRecord {
                                        tick: self.tick,
                                        grade: Some(grade),
                                        event: crate::cards::CardEvent::DamageResolved {
                                            emitter: id,
                                            source,
                                            target: effect.target,
                                            before,
                                            after: unit.dynamic.health,
                                            credit_eligible,
                                        },
                                    });
                                    feedback = Some((
                                        "damage",
                                        unit.dynamic.position,
                                        (before - unit.dynamic.health).max(0.0),
                                    ));
                                    if let Some(context) = &effect_context {
                                        self.events.push(EventRecord {
                                            tick: self.tick,
                                            grade: Some(grade),
                                            event: crate::cards::CardEvent::BattleOperation {
                                                context: context.clone(),
                                                target: effect.target,
                                                operation: "damage",
                                            },
                                        });
                                    }
                                } else if target.damage_auxiliary(amount, source) {
                                    self.events.push(EventRecord {
                                        tick: self.tick,
                                        grade: Some(grade),
                                        event: crate::cards::CardEvent::AuxiliaryTargetDefeated {
                                            emitter: id,
                                            source,
                                            target: effect.target,
                                            position: auxiliary_position
                                                .expect("damageable auxiliary target has geometry"),
                                        },
                                    });
                                } else if let Some((position, actual)) = target.damage_barrier(
                                    amount
                                        * effect_context.as_ref().map_or(
                                            1.,
                                            crate::cards::CastContext::shield_damage_factor,
                                        ),
                                ) {
                                    feedback = Some(("damage", position, actual));
                                }
                            }
                            Modification::Heal { amount, source: _ }
                                if amount.is_finite() && amount >= 0.0 =>
                            {
                                if !target.is_dead() {
                                    if let Some(unit) = target.unit_mut() {
                                        let factor = if self.config.late_healing_enabled
                                            && self.elapsed + self.dt
                                                >= self.config.late_healing_start
                                        {
                                            self.config.late_healing_multiplier
                                        } else {
                                            1.0
                                        };
                                        let before = unit.dynamic.health;
                                        let boosted = effect_context
                                            .as_ref()
                                            .is_some_and(|ctx| ctx.cheap_spell_caster_boosted());
                                        if boosted {
                                            unit.heal_echo(amount * factor);
                                        } else {
                                            unit.heal(amount * factor);
                                        }
                                        feedback = Some((
                                            "heal",
                                            unit.dynamic.position,
                                            (unit.dynamic.health - before).max(0.0),
                                        ));
                                        if let Some(context) = &effect_context {
                                            self.events.push(EventRecord {
                                                tick: self.tick,
                                                grade: Some(grade),
                                                event: crate::cards::CardEvent::BattleOperation {
                                                    context: context.clone(),
                                                    target: effect.target,
                                                    operation: "heal",
                                                },
                                            });
                                        }
                                    }
                                }
                            }
                            Modification::Register {
                                id: modifier_id,
                                value,
                                control,
                            } => {
                                if let Some(unit) = target.unit_mut() {
                                    if matches!(value, Modifier::BreakableVulnerability { group, .. }
                                        if unit.modifiers.has_breakable_vulnerability_group(group))
                                        && !unit.modifiers.has_control(id, modifier_id)
                                    {
                                        denied_breakable_sources.insert((effect.target, id));
                                        continue;
                                    }
                                    if denied_breakable_sources.contains(&(effect.target, id)) {
                                        continue;
                                    }
                                    unit.modifiers.register_with_immunity(
                                        id,
                                        modifier_id,
                                        value,
                                        control,
                                        immunity_before
                                            .get(&effect.target)
                                            .copied()
                                            .unwrap_or(false),
                                        cold_immunity_before.contains(&effect.target),
                                        controls_before.contains(&(effect.target, id, modifier_id)),
                                    );
                                }
                            }
                            Modification::RemoveModifier { id: modifier_id } => {
                                if let Some(unit) = target.unit_mut() {
                                    unit.modifiers.remove(id, modifier_id);
                                }
                            }
                            Modification::RemoveModifierAfterGrade {
                                id: modifier_id,
                                grade: after_grade,
                            } => {
                                deferred_modifier_removals.push((
                                    after_grade,
                                    id,
                                    effect.target,
                                    modifier_id,
                                ));
                            }
                            Modification::RegisterCostModifier {
                                id: modifier_id,
                                modifier,
                            } => {
                                if let Some(player) =
                                    target.as_any_mut().downcast_mut::<PlayerState>()
                                {
                                    player
                                        .data
                                        .cost_modifiers
                                        .insert((id, modifier_id), modifier);
                                }
                            }
                            Modification::RemoveCostModifier { id: modifier_id } => {
                                if let Some(player) =
                                    target.as_any_mut().downcast_mut::<PlayerState>()
                                {
                                    player.data.cost_modifiers.remove(&(id, modifier_id));
                                }
                            }
                            Modification::DiscountHand { amount }
                                if amount.is_finite() && amount > 0. =>
                            {
                                if let Some(player) =
                                    target.as_any_mut().downcast_mut::<PlayerState>()
                                {
                                    for card in player.data.deck.iter_mut().take(4) {
                                        if player::definition(&card.kind, &self.config)
                                            .is_some_and(|d| d.category == "spell")
                                        {
                                            *card
                                                .parameters
                                                .entry("hand_discount".into())
                                                .or_insert(0.) += amount;
                                        }
                                    }
                                }
                            }
                            Modification::AddMoves { amount } => {
                                if let Some(player) =
                                    target.as_any_mut().downcast_mut::<PlayerState>()
                                {
                                    player.data.add_moves(amount, &self.config);
                                }
                            }
                            Modification::AddMana { amount } => {
                                if let Some(player) =
                                    target.as_any_mut().downcast_mut::<PlayerState>()
                                {
                                    let before = player.data.mana;
                                    player.data.add_mana(amount, &self.config);
                                    feedback = Some((
                                        "mana",
                                        player.unit.dynamic.position,
                                        (player.data.mana - before).max(0.0),
                                    ));
                                }
                            }
                            Modification::AddManaNominalFeedback { amount }
                                if amount.is_finite() && amount > 0.0 =>
                            {
                                if let Some(player) =
                                    target.as_any_mut().downcast_mut::<PlayerState>()
                                {
                                    player.data.add_mana(amount, &self.config);
                                    feedback = Some(("mana", player.unit.dynamic.position, amount));
                                }
                            }
                            Modification::ForcePosition {
                                from,
                                to,
                                progress,
                                bounds,
                                stop_at_boundary,
                            } => {
                                if target.permits_skill_displacement()
                                    && [from.x, from.y, to.x, to.y, progress]
                                        .iter()
                                        .all(|v| v.is_finite())
                                    && (0.0..=1.0).contains(&progress)
                                {
                                    if let Some(unit) = target.unit_mut() {
                                        if !immunity_before
                                            .get(&effect.target)
                                            .copied()
                                            .unwrap_or(false)
                                            && unit.dynamic.health > 0.0
                                        {
                                            let rectangle = if bounds
                                                == crate::movement::ForceBounds::OwnHalf
                                            {
                                                self.config.movement_bounds(unit.team)
                                            } else {
                                                Rect {
                                                    min: Point { x: 0., y: 0. },
                                                    max: Point {
                                                        x: self.config.width,
                                                        y: self.config.height,
                                                    },
                                                }
                                            };
                                            let delta = to - from;
                                            let mut limit: f64 = 1.;
                                            for (start, movement, min, max) in [
                                                (from.x, delta.x, rectangle.min.x, rectangle.max.x),
                                                (from.y, delta.y, rectangle.min.y, rectangle.max.y),
                                            ] {
                                                if movement > 0. {
                                                    limit = limit.min((max - start) / movement);
                                                }
                                                if movement < 0. {
                                                    limit = limit.min((min - start) / movement);
                                                }
                                            }
                                            unit.dynamic.position = if stop_at_boundary {
                                                rectangle.clamp(
                                                    from + delta
                                                        * progress.min(limit.clamp(0., 1.)),
                                                )
                                            } else {
                                                rectangle.clamp(
                                                    from + (rectangle.clamp(to) - from) * progress,
                                                )
                                            };
                                        }
                                    }
                                }
                            }
                            Modification::InterruptRescue => {
                                if !immunity_before
                                    .get(&effect.target)
                                    .copied()
                                    .unwrap_or(false)
                                {
                                    if let Some(player) =
                                        target.as_any_mut().downcast_mut::<PlayerState>()
                                    {
                                        player.rescue_target = None;
                                    }
                                }
                            }
                            Modification::InterruptKnockback => {
                                if !immunity_before
                                    .get(&effect.target)
                                    .copied()
                                    .unwrap_or(false)
                                {
                                    if let Some(player) =
                                        target.as_any_mut().downcast_mut::<PlayerState>()
                                    {
                                        if player.data.casting.as_ref().is_some_and(|cast| {
                                            cast.definition.knockback_interruptible
                                        }) {
                                            player.data.casting = None;
                                        }
                                    }
                                }
                            }
                            Modification::InterruptCast => {
                                if let Some(player) =
                                    target.as_any_mut().downcast_mut::<PlayerState>()
                                {
                                    player.data.casting = None;
                                }
                            }
                            Modification::TerminateMove => {
                                if let Some(player) =
                                    target.as_any_mut().downcast_mut::<PlayerState>()
                                {
                                    player.data.stop_move(&self.config);
                                    player.target = player.unit.dynamic.position;
                                }
                            }
                            Modification::CleanseMobility => {
                                if let Some(unit) = target.unit_mut() {
                                    unit.modifiers.cleanse_mobility();
                                }
                            }
                            Modification::CleanseCold => {
                                if let Some(unit) = target.unit_mut() {
                                    unit.modifiers.cleanse_cold();
                                }
                            }
                            Modification::SetHeight(height) => {
                                if let Some(unit) = target.unit_mut() {
                                    unit.height = height;
                                }
                            }
                            Modification::SetBattlePosition(position)
                                if position.x.is_finite() && position.y.is_finite() =>
                            {
                                if let Some(unit) = target.unit_mut() {
                                    if unit.dynamic.health > 0. {
                                        unit.dynamic.position =
                                            self.config.battlefield_bounds().clamp(position);
                                    }
                                }
                            }
                            Modification::InstantDisplacement {
                                to,
                                own_half,
                                propagate_owner_move,
                            } if to.x.is_finite() && to.y.is_finite() => {
                                let owner = target.player_identity();
                                if let Some(unit) = target.unit_mut() {
                                    if unit.dynamic.health > 0. {
                                        let bounds = if own_half && unit.kind == UnitKind::Player {
                                            self.config.movement_bounds(unit.team)
                                        } else {
                                            self.config.battlefield_bounds()
                                        };
                                        let end = bounds.clamp(to);
                                        let displacement = end - unit.dynamic.position;
                                        unit.dynamic.position = end;
                                        if displacement.length() > 1e-12 {
                                            unit.dynamic.facing =
                                                displacement.y.atan2(displacement.x);
                                            if propagate_owner_move {
                                                if let Some(owner) = owner {
                                                    self.events.push(EventRecord { tick:self.tick,grade:Some(grade),event:crate::cards::CardEvent::PlayerTeleportCommitted {owner,delta:displacement} });
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            Modification::Clear => {
                                self.finish(effect.target);
                            }
                            _ => {}
                        }
                    }
                }
                // Health changes are committed once against the struck member's
                // defenses, then copied to its pool peers before the next operation.
                // All State computations have already read the same grade snapshot.
                let shared_health = self.active.get(&effect.target).and_then(|state| {
                    Some((state.shared_health_group()?, state.unit()?.dynamic.health))
                });
                if let Some((group, health)) = shared_health {
                    for (&member, state) in &mut self.active {
                        if member != effect.target && state.shared_health_group() == Some(group) {
                            if let Some(unit) = state.unit_mut() {
                                unit.dynamic.health = health;
                            }
                        }
                    }
                }
                if let Some((kind, position, amount)) = feedback {
                    if kind == "damage" && (amount > 0. || own_shield_hit) {
                        if let Some((owner, (target_team, target_kind), source_effect)) =
                            owned_damage
                        {
                            self.events.push(EventRecord {
                                tick: self.tick,
                                grade: Some(grade),
                                event: crate::cards::CardEvent::OwnedDamage {
                                    owner,
                                    target: effect.target,
                                    target_team,
                                    target_kind,
                                    health_loss: amount,
                                    source_effect,
                                },
                            });
                        }
                    }
                    if amount > 0.0 && before.iter().any(|p| p.0 == effect.target) {
                        player_health_changed = true;
                        if kind == "damage" {
                            damaged.insert(effect.target);
                        }
                    }
                    self.record_number(kind, position, amount);
                }
            }
            for id in finished {
                self.finish(id);
            }
            // Validate newly proposed control States against the committed grade.
            let pending_view = BattleView {
                active: &self.active,
                dt: self.dt,
                events: &self.events,
                tick: self.tick,
                grade,
                bounds: self.config.battlefield_bounds(),
                config: &self.config,
            };
            self.pending
                .retain(|_, state| !state.reject_pending(&pending_view));
            self.credited_owners
                .retain(|id, _| self.active.contains_key(id) || self.pending.contains_key(id));
            deferred_modifier_removals.retain(|(after_grade, source, target, modifier_id)| {
                if grade <= *after_grade {
                    if let Some(unit) = self.active.get_mut(target).and_then(|s| s.unit_mut()) {
                        unit.modifiers.remove(*source, *modifier_id);
                    }
                    false
                } else {
                    true
                }
            });
            if player_health_changed {
                self.equal_lethal_home = if before.len() == 2
                    && before[0].3 > 0.0
                    && before[0].3 == before[1].3
                    && before.iter().all(|p| {
                        damaged.contains(&p.0)
                            && self
                                .active
                                .get(&p.0)
                                .and_then(|s| s.unit())
                                .is_some_and(|u| u.dynamic.health <= 0.0)
                    }) {
                    before.iter().find(|p| p.2 == Team::A).map(|p| p.1)
                } else {
                    None
                };
            }
        }
        // Also flush if no lower-grade State existed in this Tick.
        for (_, source, target, modifier_id) in deferred_modifier_removals {
            if let Some(unit) = self.active.get_mut(&target).and_then(|s| s.unit_mut()) {
                unit.modifiers.remove(source, modifier_id);
            }
        }
    }
}

fn sort_grade_operations(
    operations: &mut [(StateId, Option<crate::cards::CastContext>, TargetOperation)],
) {
    operations.sort_by(|(_, a_context, a), (_, b_context, b)| {
        let phase = |op: &Modification| match op {
            // Castle health is part of the summon allocation, before ordinary
            // damage and healing arriving on the same tick.
            Modification::FiveCostAnimalStrengthenerCastleHealth { .. } => -1,
            Modification::Damage { .. }
            | Modification::InstantDefeat { .. }
            | Modification::HealthCost { .. } => 0,
            Modification::Heal { .. } => 1,
            Modification::RemoveModifier { .. } | Modification::RemoveCostModifier { .. } => 2,
            Modification::Register { .. } | Modification::RegisterCostModifier { .. } => 3,
            Modification::CleanseMobility => 4,
            _ => 5,
        };
        let amount = |op: &Modification| match op {
            Modification::Damage { amount, .. }
            | Modification::HealthCost { amount }
            | Modification::FiveCostAnimalStrengthenerCastleHealth { amount }
            | Modification::Heal { amount, .. } => *amount,
            _ => 0.,
        };
        phase(&a.operation)
            .cmp(&phase(&b.operation))
            .then_with(|| {
                if phase(&a.operation) < 2 {
                    amount(&a.operation).total_cmp(&amount(&b.operation))
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .then_with(|| {
                let kind = |op: &Modification| match op {
                    Modification::HealthCost { .. } => 0,
                    Modification::Damage { .. } => 1,
                    _ => 2,
                };
                kind(&a.operation).cmp(&kind(&b.operation))
            })
            .then_with(|| {
                if phase(&a.operation) < 2 {
                    a_context
                        .as_ref()
                        .map(|c| (c.owner, c.played_kind.as_str(), c.instance_id))
                        .cmp(
                            &b_context
                                .as_ref()
                                .map(|c| (c.owner, c.played_kind.as_str(), c.instance_id)),
                        )
                } else {
                    std::cmp::Ordering::Equal
                }
            })
    });
}
