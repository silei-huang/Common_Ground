use super::*;

impl Battle {
    pub fn advance(&mut self, commands: Vec<Command>, dt: f64) {
        self.advance_inputs(commands.into_iter().map(Input::Move).collect(), dt);
    }
    pub fn advance_inputs(&mut self, commands: Vec<Input>, dt: f64) {
        self.collision_pending.clear();
        self.collision_bodies.clear();
        for state in self.active.values_mut() {
            if let Some(unit) = state.unit_mut() {
                unit.modifiers.advance_mist_reveal(dt);
            }
            if let Some(player) = state.as_any_mut().downcast_mut::<PlayerState>() {
                if player.protection_remaining > 0. && dt.is_finite() && dt > 0. {
                    player.protection_remaining = (player.protection_remaining - dt).max(0.);
                    if player.protection_remaining <= 1e-9 {
                        player.protection_remaining = 0.;
                        player.unit.modifiers.remove(StateId(0), 0);
                        player.unit.modifiers.remove(StateId(0), 1);
                    }
                }
            }
        }
        if self.result.is_some() {
            for input in &commands {
                let player_id = match input {
                    Input::Cast { player, .. }
                    | Input::CastSelf { player, .. }
                    | Input::Companion { player, .. }
                    | Input::AutoCard { player, .. }
                    | Input::AutoCompanion { player, .. }
                    | Input::Rescue { player, .. } => *player,
                    Input::Move(_) | Input::MoveWithSource { .. } => continue,
                };
                if let Some(player) = self
                    .active
                    .values_mut()
                    .filter_map(|s| s.as_any_mut().downcast_mut::<PlayerState>())
                    .find(|p| p.player_id == player_id)
                {
                    player.data.cast_rejection_counts[4] += 1;
                }
            }
            // Local test policy: reject new commands, retain the result, but advance
            // already-created States and time. Terminal result rules are deferred.
            self.visual_effects
                .retain(|(at, _)| self.elapsed - *at <= self.visual_retention);
            self.events
                .retain(|e| e.tick.saturating_add(1) >= self.tick);
            self.active.append(&mut self.pending);
            self.dt = dt;
            if dt.is_finite() && dt > 0.0 {
                let view = BattleView {
                    active: &self.active,
                    dt,
                    events: &self.events,
                    tick: self.tick,
                    grade: UNIT_GRADE,
                    bounds: self.config.battlefield_bounds(),
                    config: &self.config,
                };
                let forced: BTreeSet<_> = view
                    .iter()
                    .filter_map(|(_, state)| state.collision_override_target(&view))
                    .collect();
                self.collision_bodies = view
                    .iter()
                    .filter_map(|(id, state)| {
                        if let Some(body) = auxiliary_collision_body(id, state) {
                            return Some(body);
                        }
                        let unit = state.unit()?;
                        let profile = state.effective_collision_profile(self.config.collision)?;
                        if forced.contains(&id) || state.is_dead() || unit.dynamic.health <= 0.0 {
                            return None;
                        }
                        let desired =
                            if state.player_identity().is_some() || profile.special_stationary {
                                Point { x: 0., y: 0. }
                            } else {
                                state.autonomous_displacement(id, &view) * (1. / dt)
                            };
                        Some(crate::collision::Body {
                            id: id.0,
                            position: unit.dynamic.position,
                            desired,
                            radius: profile.radius,
                            layer: unit.height,
                            separates: profile.separates && !profile.special_stationary,
                            accepts_displacement: profile.accepts_displacement
                                && !profile.special_stationary,
                        })
                    })
                    .collect();
            }
            self.schedule();
            self.elapsed += dt;
            self.tick += 1;
            return;
        }
        self.sudden_death_pre_health = None;
        self.equal_lethal_home = None;
        self.visual_effects
            .retain(|(at, _)| self.elapsed - *at <= self.visual_retention);
        self.events
            .retain(|e| e.tick.saturating_add(1) >= self.tick);
        self.active.append(&mut self.pending);
        self.dt = dt;
        let mut generated = Vec::new();
        let mut ordered = Vec::new();
        for player in self
            .active
            .values_mut()
            .filter_map(|s| s.as_any_mut().downcast_mut::<PlayerState>())
        {
            if player.dead {
                player.data.queued_casts.clear();
            } else if player.data.casting.is_none() && player.data.soft_action_remaining <= 1e-9 {
                if let Some(queued) = player.data.queued_casts.pop_front() {
                    ordered.push((
                        match queued {
                            player::QueuedCast::Move(target, source) => match source {
                                Some(source) => Input::MoveWithSource {
                                    command: Command {
                                        player: player.player_id,
                                        target,
                                    },
                                    source,
                                },
                                None => Input::Move(Command {
                                    player: player.player_id,
                                    target,
                                }),
                            },
                            player::QueuedCast::Card(card_id, target) => Input::Cast {
                                player: player.player_id,
                                card_id,
                                target,
                            },
                            player::QueuedCast::SelfCard(card_id, target) => Input::CastSelf {
                                player: player.player_id,
                                card_id,
                                target,
                            },
                            player::QueuedCast::Companion(card_id, target) => Input::Companion {
                                player: player.player_id,
                                card_id,
                                target,
                            },
                            player::QueuedCast::AutoCard(card_id) => Input::AutoCard {
                                player: player.player_id,
                                card_id,
                            },
                            player::QueuedCast::AutoCompanion(card_id) => Input::AutoCompanion {
                                player: player.player_id,
                                card_id,
                            },
                        },
                        true,
                    ));
                }
            }
        }
        ordered.extend(commands.into_iter().map(|input| (input, false)));
        let locked_sources: BTreeSet<_> = self
            .active
            .values()
            .chain(self.pending.values())
            .filter_map(|s| s.action_lock_owner())
            .collect();
        for (input, from_queue) in ordered {
            let (input, move_source) = match input {
                Input::MoveWithSource { command, source } => (Input::Move(command), Some(source)),
                other => (other, None),
            };
            let auto_card = matches!(input, Input::AutoCard { .. });
            let auto_companion = matches!(input, Input::AutoCompanion { .. });
            let mut auto_target_unit = None;
            let self_targeted = matches!(input, Input::CastSelf { .. });
            let input = match input {
                Input::AutoCard { player, card_id } | Input::AutoCompanion { player, card_id } => {
                    let Some((id, owner)) = self.active.iter().find_map(|(&id, state)| {
                        state
                            .as_any()
                            .downcast_ref::<PlayerState>()
                            .filter(|p| p.player_id == player)
                            .map(|p| (id, p))
                    }) else {
                        continue;
                    };
                    let definition = if auto_companion {
                        owner
                            .data
                            .companions
                            .first()
                            .filter(|c| c.id == card_id)
                            .and_then(|c| player::definition(&c.kind, &self.config))
                    } else {
                        owner
                            .data
                            .deck
                            .iter()
                            .take(4)
                            .find(|c| c.id == card_id)
                            .and_then(|c| owner.data.resolve_card(c, &self.config))
                            .map(|c| c.definition)
                    };
                    let Some(definition) = definition else {
                        continue;
                    };
                    let Some(strategy) = crate::auto_target::definition_strategy(&definition)
                    else {
                        continue;
                    };
                    let view = BattleView {
                        active: &self.active,
                        dt: self.dt,
                        events: &self.events,
                        tick: self.tick,
                        grade: Grade(2),
                        bounds: self.config.battlefield_bounds(),
                        config: &self.config,
                    };
                    let Some(selection) = crate::auto_target::resolve(
                        &view,
                        id,
                        owner.unit.team,
                        strategy,
                        &definition,
                    ) else {
                        continue;
                    };
                    let target = match selection {
                        crate::auto_target::Selection::Position(p) => p,
                        crate::auto_target::Selection::Unit(id, p) => {
                            auto_target_unit = Some(id);
                            p
                        }
                        crate::auto_target::Selection::PositionIndependent => {
                            owner.unit.dynamic.position
                        }
                    };
                    if auto_companion {
                        Input::Companion {
                            player,
                            card_id,
                            target,
                        }
                    } else {
                        Input::Cast {
                            player,
                            card_id,
                            target,
                        }
                    }
                }
                Input::CastSelf {
                    player,
                    card_id,
                    target,
                } => {
                    let position = self
                        .active
                        .values()
                        .filter_map(|s| s.as_any().downcast_ref::<PlayerState>())
                        .find(|p| p.player_id == player)
                        .map_or(target, |p| p.unit.dynamic.position);
                    Input::Cast {
                        player,
                        card_id,
                        target: position,
                    }
                }
                other => other,
            };
            let player_id = match &input {
                Input::Move(c) => c.player,
                Input::MoveWithSource { .. } => unreachable!("move source normalized"),
                Input::Cast { player, .. }
                | Input::CastSelf { player, .. }
                | Input::Companion { player, .. }
                | Input::AutoCard { player, .. }
                | Input::AutoCompanion { player, .. }
                | Input::Rescue { player, .. } => *player,
            };
            let rescue_eligible = if let Input::Rescue { target_player, .. } = &input {
                let rescuer = self
                    .active
                    .values()
                    .filter_map(|s| s.as_any().downcast_ref::<PlayerState>())
                    .find(|p| p.player_id == player_id);
                let target = self
                    .active
                    .values()
                    .filter_map(|s| s.as_any().downcast_ref::<PlayerState>())
                    .find(|p| p.player_id == *target_player);
                self.mode == BattleMode::Duo
                    && rescuer.zip(target).is_some_and(|(a, b)| {
                        a.player_id != b.player_id
                            && a.unit.team == b.unit.team
                            && b.dead
                            && b.knockdowns <= 2
                    })
            } else {
                false
            };
            let friendly_target = if let Input::Cast {
                card_id, target, ..
            } = &input
            {
                self.active
                    .values()
                    .filter_map(|s| s.as_any().downcast_ref::<PlayerState>())
                    .find(|p| p.player_id == player_id)
                    .and_then(|p| {
                        let card = p.data.deck.iter().take(4).find(|c| c.id == *card_id)?;
                        let definition = p.data.resolve_card(card, &self.config)?.definition;
                        let range = definition.friendly_target_range?;
                        let selection_radius =
                            definition.parameters.get("selection_radius").copied();
                        let selection_target =
                            if p.unit.effective().reverse_targets && !self_targeted {
                                p.unit.dynamic.position * 2. - *target
                            } else {
                                *target
                            };
                        let selection_point = if selection_radius.is_some() {
                            crate::geometry::constrain_cast(
                                p.unit.dynamic.position,
                                selection_target,
                                range,
                                self.config.battlefield_bounds(),
                            )
                        } else {
                            self.config.battlefield_bounds().clamp(selection_target)
                        };
                        let selected = if self_targeted {
                            self.active.iter().find_map(|(&id, state)| {
                                (state.player_identity() == Some(player_id)
                                    && !state.is_dead()
                                    && state.unit().is_some_and(|u| u.dynamic.health > 0.))
                                .then_some(id)
                            })
                        } else {
                            let view = BattleView {
                                active: &self.active,
                                dt: self.dt,
                                events: &self.events,
                                tick: self.tick,
                                grade: Grade(2),
                                bounds: self.config.battlefield_bounds(),
                                config: &self.config,
                            };
                            crate::targeting::nearest_unit_in_circle(
                                &view,
                                selection_point,
                                selection_radius.unwrap_or(0.),
                                |id, state, u| {
                                    (p.unit.effective().reverse_targets
                                        || auto_target_unit.is_none_or(|target| target == id))
                                        && u.team == p.unit.team
                                        && !state.is_dead()
                                        && u.dynamic.health > 0.
                                        && (selection_radius.is_some()
                                            || p.unit.dynamic.position.distance(u.dynamic.position)
                                                - p.unit.hit_radius
                                                - u.hit_radius
                                                <= range)
                                },
                            )
                        };
                        Some(selected)
                    })
            } else {
                None
            };
            // Hostile channels use the same clamped aim-circle query as healing;
            // the selected unit remains locked for the resulting channel.
            let hostile_target = if let Input::Cast {
                card_id, target, ..
            } = &input
            {
                self.active
                    .values()
                    .filter_map(|s| s.as_any().downcast_ref::<PlayerState>())
                    .find(|p| p.player_id == player_id)
                    .and_then(|p| {
                        let card = p.data.deck.iter().take(4).find(|c| c.id == *card_id)?;
                        let definition = p.data.resolve_card(card, &self.config)?.definition;
                        if definition.parameters.get("hostile_channel") != Some(&1.) {
                            return None;
                        }
                        let range = *definition.parameters.get("selection_range")?;
                        let radius = *definition.parameters.get("selection_radius")?;
                        let requested = if p.unit.effective().reverse_targets {
                            p.unit.dynamic.position * 2. - *target
                        } else {
                            *target
                        };
                        let center = crate::geometry::constrain_cast(
                            p.unit.dynamic.position,
                            requested,
                            range,
                            self.config.battlefield_bounds(),
                        );
                        let view = BattleView {
                            active: &self.active,
                            dt: self.dt,
                            events: &self.events,
                            tick: self.tick,
                            grade: Grade(2),
                            bounds: self.config.battlefield_bounds(),
                            config: &self.config,
                        };
                        Some(crate::targeting::nearest_unit_in_circle(
                            &view,
                            center,
                            radius,
                            |id, state, unit| {
                                unit.team != p.unit.team
                                    && !state.is_dead()
                                    && unit.dynamic.health > 0.
                                    && !view.protected_from(
                                        id,
                                        p.unit.team,
                                        p.unit.dynamic.position,
                                    )
                            },
                        ))
                    })
            } else {
                None
            };
            // Some companions require an enemy lock before consuming the card.
            // Resolve from the same immutable pre-input view used by other target queries.
            let companion_hostile_target = if let Input::Companion {
                card_id, target, ..
            } = &input
            {
                self.active
                    .values()
                    .filter_map(|s| s.as_any().downcast_ref::<PlayerState>())
                    .find(|p| p.player_id == player_id)
                    .and_then(|p| {
                        let card = p.data.companions.first().filter(|c| c.id == *card_id)?;
                        let definition = player::definition(&card.kind, &self.config)?;
                        if definition.parameters.get("hostile_companion") != Some(&1.) {
                            return None;
                        }
                        let radius = *definition.parameters.get("selection_radius")?;
                        let point = if p.unit.effective().reverse_targets {
                            p.unit.dynamic.position * 2. - *target
                        } else {
                            *target
                        };
                        let point = self.config.battlefield_bounds().clamp(point);
                        let view = BattleView {
                            active: &self.active,
                            dt: self.dt,
                            events: &self.events,
                            tick: self.tick,
                            grade: Grade(2),
                            bounds: self.config.battlefield_bounds(),
                            config: &self.config,
                        };
                        Some(
                            view.iter()
                                .filter_map(|(id, state)| {
                                    let (team, position, hit_radius, eligible) = if let Some(unit) =
                                        state.combat_target()
                                    {
                                        (
                                            unit.team,
                                            unit.dynamic.position,
                                            unit.hit_radius,
                                            unit.dynamic.health > 0. && !unit.effective().invisible,
                                        )
                                    } else {
                                        let body = state.auxiliary_target()?;
                                        (body.team, body.position, body.radius, true)
                                    };
                                    let distance = point.distance(position);
                                    (auto_target_unit.is_none_or(|target| target == id)
                                        && team != p.unit.team
                                        && !state.is_dead()
                                        && eligible
                                        && distance <= radius + hit_radius
                                        && !view.protected_from(
                                            id,
                                            p.unit.team,
                                            p.unit.dynamic.position,
                                        ))
                                    .then_some((id, position, distance))
                                })
                                .min_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)))
                                .map(|(id, position, _)| (id, position)),
                        )
                    })
            } else {
                None
            };
            let occupied: Vec<_> = if matches!(input, Input::Companion { .. }) {
                self.active
                    .values()
                    .filter_map(|state| placement_occupant(state.as_ref(), self.config.collision))
                    .collect()
            } else {
                Vec::new()
            };
            // Count already active, pending and earlier same-tick summon intents
            // before accepting a new card, so both teammates share one limit.
            let summon_limit_reached = match &input {
                Input::Cast { card_id, .. } | Input::CastSelf { card_id, .. } => self
                    .active
                    .values()
                    .filter_map(|s| s.as_any().downcast_ref::<PlayerState>())
                    .find(|p| p.player_id == player_id)
                    .and_then(|p| {
                        let card = p.data.deck.iter().take(4).find(|c| c.id == *card_id)?;
                        let def = p.data.resolve_card(card, &self.config)?.definition;
                        let limit = *def.parameters.get("summon_team_limit")?;
                        if (def.category != "summon"
                            && def.parameters.get("summon_limit_owner") != Some(&1.))
                            || !limit.is_finite()
                            || limit < 1.
                            || limit.fract() != 0.
                        {
                            return None;
                        }
                        let count: usize = self
                            .active
                            .values()
                            .chain(self.pending.values())
                            .chain(generated.iter())
                            .map(|state| {
                                self.summon_reservation_for(
                                    &def,
                                    p.unit.team,
                                    p.player_id,
                                    state.as_ref(),
                                )
                            })
                            .sum();
                        Some(count >= limit as usize)
                    })
                    .unwrap_or(false),
                _ => false,
            };
            if summon_limit_reached {
                continue;
            }
            // Definition-scoped owner uniqueness is checked before payment and
            // includes earlier accepted inputs from this tick.
            let owner_unique_conflict = match &input {
                Input::Cast { card_id, .. } | Input::CastSelf { card_id, .. } => self
                    .active
                    .values()
                    .filter_map(|s| s.as_any().downcast_ref::<PlayerState>())
                    .find(|p| p.player_id == player_id)
                    .and_then(|p| {
                        let card = p.data.deck.iter().take(4).find(|c| c.id == *card_id)?;
                        let def = p.data.resolve_card(card, &self.config)?.definition;
                        if def.parameters.get("owner_unique") != Some(&1.) {
                            return None;
                        }
                        Some(
                            self.active
                                .values()
                                .chain(self.pending.values())
                                .chain(generated.iter())
                                .any(|s| {
                                    !s.is_dead()
                                        && s.effect_context().is_some_and(|c| {
                                            c.kind == def.kind && c.owner == player_id
                                        })
                                        && s.unit().is_none_or(|u| u.dynamic.health > 0.)
                                }),
                        )
                    })
                    .unwrap_or(false),
                _ => false,
            };
            if owner_unique_conflict {
                continue;
            }
            if let Some((source, player)) = self
                .active
                .iter_mut()
                .filter_map(|(&id, s)| {
                    s.as_any_mut()
                        .downcast_mut::<PlayerState>()
                        .map(|p| (id, p))
                })
                .find(|(_, p)| p.player_id == player_id)
            {
                if player.dead {
                    if !matches!(input, Input::Move(_)) {
                        player.data.cast_rejection_counts[4] += 1;
                    }
                    continue;
                }
                if locked_sources.contains(&source) {
                    if !matches!(input, Input::Move(_)) {
                        player.data.cast_rejection_counts[3] += 1;
                    }
                    continue;
                }
                if player.data.soft_action_remaining > 1e-9 {
                    if move_source == Some(MoveSource::CardAim) {
                        continue;
                    }
                    let queued = match input {
                        Input::Move(command) => {
                            Some(player::QueuedCast::Move(command.target, move_source))
                        }
                        Input::Cast {
                            card_id, target, ..
                        } => Some(if auto_card {
                            player::QueuedCast::AutoCard(card_id)
                        } else {
                            player::QueuedCast::Card(card_id, target)
                        }),
                        Input::CastSelf {
                            card_id, target, ..
                        } => Some(if auto_card {
                            player::QueuedCast::AutoCard(card_id)
                        } else {
                            player::QueuedCast::SelfCard(card_id, target)
                        }),
                        Input::Companion {
                            card_id, target, ..
                        } => Some(if auto_companion {
                            player::QueuedCast::AutoCompanion(card_id)
                        } else {
                            player::QueuedCast::Companion(card_id, target)
                        }),
                        _ => None,
                    };
                    if let Some(queued) = queued {
                        if player.data.queued_casts.len() < self.config.cast_queue_limit {
                            if from_queue {
                                player.data.queued_casts.push_front(queued);
                            } else {
                                player.data.queued_casts.push_back(queued);
                            }
                        } else {
                            player.data.cast_queue_rejections =
                                player.data.cast_queue_rejections.saturating_add(1);
                            player.data.cast_rejection_counts[6] += 1;
                        }
                    }
                    continue;
                }
                match input {
                    Input::AutoCard { .. }
                    | Input::AutoCompanion { .. }
                    | Input::MoveWithSource { .. } => {
                        unreachable!("auto input is resolved before dispatch")
                    }
                    Input::Rescue { target_player, .. } => {
                        if rescue_eligible
                            && player.rescue_target.is_none()
                            && player.data.casting.is_none()
                            && !player.unit.effective().block_rescue
                            && player.unit.dynamic.health > 0.
                        {
                            player.rescue_target = Some(target_player);
                        }
                    }
                    Input::Move(mut command) => {
                        if move_source == Some(MoveSource::HudTap) {
                            self.events.push(EventRecord {
                                tick: self.tick,
                                grade: None,
                                event: crate::cards::CardEvent::PlayerMoveIntent {
                                    owner: player.player_id,
                                    delta: Point { x: 0., y: 0. },
                                    source: MoveSource::HudTap,
                                    teleport: false,
                                },
                            });
                            continue;
                        }
                        if player.unit.effective().reverse_targets {
                            command.target = player.unit.dynamic.position * 2. - command.target;
                        }
                        if move_source == Some(MoveSource::CardAim) {
                            if command.target.x.is_finite()
                                && command.target.y.is_finite()
                                && !player.unit.effective().block_move
                                && player.data.move_cards > self.config.move_cards_min
                                && player
                                    .data
                                    .casting
                                    .as_ref()
                                    .is_none_or(|cast| cast.definition.allow_new_move)
                            {
                                let target = self
                                    .config
                                    .movement_bounds(player.unit.team)
                                    .clamp(command.target);
                                let delta = target - player.unit.dynamic.position;
                                if delta.length() > player.unit.hit_radius {
                                    self.events.push(EventRecord {
                                        tick: self.tick,
                                        grade: None,
                                        event: crate::cards::CardEvent::PlayerMoveIntent {
                                            owner: player.player_id,
                                            delta,
                                            source: MoveSource::CardAim,
                                            teleport: false,
                                        },
                                    });
                                }
                            }
                            continue;
                        }
                        if let Some(range) = player.data.apparition_range(&self.config) {
                            if !command.target.x.is_finite()
                                || !command.target.y.is_finite()
                                || player.unit.effective().block_move
                            {
                                continue;
                            }
                            let destination = crate::geometry::constrain_cast(
                                player.unit.dynamic.position,
                                command.target,
                                range,
                                self.config.movement_bounds(player.unit.team),
                            );
                            if destination.distance(player.unit.dynamic.position) <= 1e-12 {
                                continue;
                            }
                            let pending = u32::from(
                                player.data.movement.as_ref().is_some_and(|w| !w.charged),
                            );
                            if player
                                .data
                                .move_cards
                                .saturating_sub(self.config.move_cards_min)
                                <= pending
                            {
                                continue;
                            }
                            player.data.stop_move(&self.config);
                            if !player.data.spend_move_with_apparition(&self.config, true) {
                                continue;
                            }
                            player.data.temporary_apparition = None;
                            player.target = destination;
                            if let Some(origin) = move_source {
                                self.events.push(EventRecord {
                                    tick: self.tick,
                                    grade: None,
                                    event: crate::cards::CardEvent::PlayerMoveIntent {
                                        owner: player.player_id,
                                        delta: destination - player.unit.dynamic.position,
                                        source: origin,
                                        teleport: true,
                                    },
                                });
                            }
                            generated.push(Box::new(crate::movement::InstantMove {
                                target: source,
                                destination,
                            }));
                            continue;
                        }
                        if player
                            .data
                            .casting
                            .as_ref()
                            .is_some_and(|c| !c.definition.allow_new_move)
                        {
                            continue;
                        }
                        if !command.target.x.is_finite() || !command.target.y.is_finite() {
                            continue;
                        }
                        let target = self
                            .config
                            .movement_bounds(player.unit.team)
                            .clamp(command.target);
                        // A click inside the player's actual body is not a new
                        // movement and does not terminate an existing window.
                        if player.unit.dynamic.position.distance(target) <= player.unit.hit_radius {
                            continue;
                        }
                        if player.data.movement.is_some() && target == player.target {
                            continue;
                        }
                        let new_window = player.data.movement.as_ref().is_none_or(|w| w.charged);
                        if new_window {
                            if player.data.move_cards <= self.config.move_cards_min {
                                continue;
                            }
                            player.data.movement = Some(MoveWindow {
                                elapsed: 0.0,
                                charged: false,
                            });
                        }
                        player.target = target;
                        if let Some(origin) = move_source {
                            self.events.push(EventRecord {
                                tick: self.tick,
                                grade: None,
                                event: crate::cards::CardEvent::PlayerMoveIntent {
                                    owner: player.player_id,
                                    delta: target - player.unit.dynamic.position,
                                    source: origin,
                                    teleport: false,
                                },
                            });
                        }
                        self.events.push(EventRecord {
                            tick: self.tick,
                            grade: None,
                            event: crate::cards::CardEvent::PlayerMoveAccepted {
                                owner: player.player_id,
                                delta: target - player.unit.dynamic.position,
                            },
                        });
                    }
                    Input::Cast {
                        card_id, target, ..
                    }
                    | Input::CastSelf {
                        card_id, target, ..
                    } => {
                        if !target.x.is_finite()
                            || !target.y.is_finite()
                            || !(0.0..=self.config.width).contains(&target.x)
                            || !(0.0..=self.config.height).contains(&target.y)
                        {
                            player.data.cast_rejection_counts[1] += 1;
                            continue;
                        }
                        if player.unit.effective().block_cast {
                            player.data.cast_rejection_counts[4] += 1;
                            continue;
                        }
                        if !from_queue && !player.data.queued_casts.is_empty() {
                            if player.data.queued_casts.len() < self.config.cast_queue_limit {
                                player.data.queued_casts.push_back(if auto_card {
                                    player::QueuedCast::AutoCard(card_id)
                                } else if self_targeted {
                                    player::QueuedCast::SelfCard(card_id, target)
                                } else {
                                    player::QueuedCast::Card(card_id, target)
                                });
                            } else {
                                player.data.cast_queue_rejections =
                                    player.data.cast_queue_rejections.saturating_add(1);
                                player.data.cast_rejection_counts[6] += 1;
                            }
                            continue;
                        }
                        if let Some(cast) = &player.data.casting {
                            if (from_queue || cast.definition.queues_during_windup())
                                && player.data.queued_casts.len() >= self.config.cast_queue_limit
                            {
                                player.data.cast_queue_rejections =
                                    player.data.cast_queue_rejections.saturating_add(1);
                                player.data.cast_rejection_counts[6] += 1;
                            } else if from_queue || cast.definition.queues_during_windup() {
                                if from_queue {
                                    player.data.queued_casts.push_front(if auto_card {
                                        player::QueuedCast::AutoCard(card_id)
                                    } else if self_targeted {
                                        player::QueuedCast::SelfCard(card_id, target)
                                    } else {
                                        player::QueuedCast::Card(card_id, target)
                                    });
                                } else {
                                    player.data.queued_casts.push_back(if auto_card {
                                        player::QueuedCast::AutoCard(card_id)
                                    } else if self_targeted {
                                        player::QueuedCast::SelfCard(card_id, target)
                                    } else {
                                        player::QueuedCast::Card(card_id, target)
                                    });
                                }
                            }
                            if !(from_queue || cast.definition.queues_during_windup()) {
                                player.data.cast_rejection_counts[3] += 1;
                            }
                            continue;
                        }
                        let Some(index) = player
                            .data
                            .deck
                            .iter()
                            .take(4)
                            .position(|c| c.id == card_id)
                        else {
                            player.data.cast_rejection_counts[2] += 1;
                            continue;
                        };
                        let card = player.data.deck[index].clone();
                        let Some(resolved) = player.data.resolve_card(&card, &self.config) else {
                            let reason =
                                if card.kind == "spell_copy" && player.data.last_spell.is_none() {
                                    2
                                } else {
                                    5
                                };
                            player.data.cast_rejection_counts[reason] += 1;
                            continue;
                        };
                        let definition = resolved.definition;
                        if self_targeted && definition.friendly_target_range.is_none() {
                            player.data.cast_rejection_counts[1] += 1;
                            continue;
                        }
                        let reversed = player.unit.effective().reverse_targets
                            && !self_targeted
                            && definition.target_mode == "point";
                        let target = if reversed {
                            player.unit.dynamic.position * 2. - target
                        } else {
                            target
                        };
                        // Placement spells and summons clamp their requested anchor.
                        let target = if definition.effect_id == "big_shield"
                            || definition.parameters.get("clamp_target_range") == Some(&1.)
                            || (definition.category == "summon"
                                && definition.max_cast_distance.is_some())
                        {
                            let mut bounds = self.config.battlefield_bounds();
                            if definition.current_half_only {
                                let middle = self.config.width / 2.;
                                if player.unit.dynamic.position.x <= middle {
                                    bounds.max.x = middle;
                                } else {
                                    bounds.min.x = middle;
                                }
                            }
                            if let Some(range) =
                                definition.target_range.or(definition.max_cast_distance)
                            {
                                crate::geometry::constrain_cast(
                                    player.unit.dynamic.position,
                                    target,
                                    range,
                                    bounds,
                                )
                            } else {
                                bounds.clamp(target)
                            }
                        } else if reversed {
                            self.config.battlefield_bounds().clamp(target)
                        } else {
                            target
                        };
                        if definition.current_half_only {
                            let middle = self.config.width / 2.;
                            if (player.unit.dynamic.position.x <= middle && target.x > middle)
                                || (player.unit.dynamic.position.x > middle && target.x < middle)
                            {
                                player.data.cast_rejection_counts[1] += 1;
                                continue;
                            }
                        }
                        if definition.friendly_target_range.is_some()
                            && friendly_target.flatten().is_none()
                        {
                            player.data.cast_rejection_counts[1] += 1;
                            continue;
                        }
                        if definition.parameters.get("hostile_channel") == Some(&1.)
                            && hostile_target.flatten().is_none()
                        {
                            player.data.cast_rejection_counts[1] += 1;
                            continue;
                        }
                        if definition.forbid_mounted && player.unit.effective().mounted {
                            player.data.cast_rejection_counts[4] += 1;
                            continue;
                        }
                        if definition.target_range.is_some_and(|range| {
                            player.unit.dynamic.position.distance(target) > range + 1e-9
                        }) {
                            player.data.cast_rejection_counts[1] += 1;
                            continue;
                        }
                        if card.echo_bonus().is_none()
                            || !matches!(definition.category.as_str(), "spell" | "summon")
                            || !definition.supports_effect_level(resolved.level)
                            || !crate::cards::supports(&definition.effect_id)
                        {
                            player.data.cast_rejection_counts[5] += 1;
                            continue;
                        }
                        if !player.data.can_spend_mana(resolved.cost, &self.config) {
                            player.data.cast_rejection_counts[0] += 1;
                            continue;
                        }
                        let direction = target - player.unit.dynamic.position;
                        let facing = if direction.length() > 0.0 {
                            direction.y.atan2(direction.x)
                        } else {
                            player.unit.dynamic.facing
                        };
                        let context = crate::cards::CastContext {
                            runtime: {
                                let mut runtime = crate::cards::CastRuntime {
                                    multi_ice_accept_tick: (definition.effect_id == "multi_ice")
                                        .then_some(self.tick),
                                    player_mana_before: Some(player.data.mana),
                                    player_moves_before: Some(player.data.move_cards),
                                    ..Default::default()
                                };
                                if player.data.red_synergy
                                    && card.flags.get("one_shot") != Some(&true)
                                    && card.kind != "spell_copy"
                                    && definition.category == "spell"
                                    && (card.flags.get("red_upgraded") == Some(&true)
                                        || player.data.red_pending)
                                {
                                    runtime.red_damage = true;
                                }
                                if player.data.echo.as_deref() == Some("big_animal_strengthener")
                                    && player.data.big_animal_strengthener_card == Some(card.id)
                                    && card.kind == definition.kind
                                    && definition.category == "summon"
                                {
                                    runtime.big_animal_strengthener_original = true;
                                }
                                if player.data.echo.as_deref() == Some("cheap_spell_caster")
                                    && definition.category == "spell"
                                    && definition.base_cost <= 3.0
                                {
                                    runtime.cheap_spell_caster_echo = true;
                                }
                                if player.data.echo.as_deref() == Some("teleporter")
                                    && player.data.teleporter_bonus_remaining > 0.
                                    && definition.category == "spell"
                                {
                                    runtime.teleporter = true;
                                }
                                if definition.category == "summon"
                                    && player.data.echo.as_deref()
                                        == Some("five_cost_animal_strengthener")
                                {
                                    for (index, piece) in
                                        player.data.five_cost_animal_strengthener.lit.iter().take(3).enumerate()
                                    {
                                        runtime.five_cost_animal_strengthener_pieces[index] = Some(*piece);
                                    }
                                }
                                runtime
                            },
                            kind: definition.kind.clone(),
                            played_kind: card.kind.clone(),
                            instance_id: Some(card.id),
                            target_unit: friendly_target.flatten().or(hostile_target.flatten()),
                            effect_id: definition.effect_id.clone(),
                            values: {
                                let mut values = definition.parameters.clone();
                                if let Some(level) = definition.effect_level_values(resolved.level)
                                {
                                    values.extend(level.clone());
                                }
                                if let Some(overrides) = self
                                    .config
                                    .card_level_overrides(&definition.kind, resolved.level)
                                {
                                    values.extend(overrides.clone());
                                }
                                // Configuration cannot grant internal execution metadata.
                                for key in [
                                    "__red_effect_child",
                                    "__red_damage",
                                    "__multi_ice_accept_tick",
                                    "__cheap_spell_caster_echo",
                                    "__big_animal_strengthener_original",
                                    "__teleporter_echo",
                                    "__player_mana_before",
                                    "__player_moves_before",
                                    "__five_cost_animal_strengthener_piece0",
                                    "__five_cost_animal_strengthener_piece1",
                                    "__five_cost_animal_strengthener_piece2",
                                ] {
                                    values.remove(key);
                                }
                                values
                            },
                            level: resolved.level,
                            source,
                            owner: player.player_id,
                            team: player.unit.team,
                            target,
                            origin: Some(player.unit.dynamic.position),
                            facing,
                            invocation: crate::cards::Invocation::PlayerCard,
                            cost: resolved.cost,
                        }
                        .separate_runtime();
                        let Some(prepared_effect) = crate::cards::execute(context.clone()) else {
                            player.data.cast_rejection_counts[5] += 1;
                            continue;
                        };
                        let five_cost_animal_strengthener_has_summon_unit =
                            prepared_effect.unit().is_some() || prepared_effect.five_cost_animal_strengthener_unit_batch();
                        if definition.category == "summon"
                            && five_cost_animal_strengthener_has_summon_unit
                            && player.data.echo.as_deref() == Some("five_cost_animal_strengthener")
                            && !player.data.five_cost_animal_strengthener.lit.is_empty()
                            && self
                                .config
                                .five_cost_animal_strengthener
                                .values_at(resolved.level)
                                .is_none()
                        {
                            player.data.cast_rejection_counts[5] += 1;
                            continue;
                        }
                        if card.kind == definition.kind {
                            if let (Some(&increment), Some(limit)) = (
                                definition.parameters.get("self_cost_increment"),
                                definition
                                    .effect_level_values(resolved.level)
                                    .and_then(|v| v.get("uses").copied()),
                            ) {
                                let uses = card
                                    .parameters
                                    .get("successful_uses")
                                    .copied()
                                    .unwrap_or(0.);
                                if !uses.is_finite()
                                    || uses < 0.
                                    || uses.fract() != 0.
                                    || !(uses + 1.).is_finite()
                                    || (uses + 1. < limit && !(card.cost + increment).is_finite())
                                {
                                    player.data.cast_rejection_counts[5] += 1;
                                    continue;
                                }
                            }
                        }
                        let mana_before_payment = player.data.mana;
                        if !player.data.spend_mana(resolved.cost, &self.config) {
                            continue;
                        }
                        if context.red_upgraded()
                            && player.data.red_pending
                            && card.flags.get("red_upgraded") != Some(&true)
                        {
                            player.data.deck[index]
                                .flags
                                .insert("red_upgraded".into(), true);
                            player.data.red_pending = false;
                        }
                        if definition.category == "spell"
                            && player.data.echo.as_deref() == Some("five_cost_animal_strengthener")
                        {
                            player.data.five_cost_animal_strengthener_charge_spell(
                                mana_before_payment - player.data.mana,
                                &self.config.five_cost_animal_strengthener,
                            );
                        }
                        if definition.category == "summon"
                            && five_cost_animal_strengthener_has_summon_unit
                            && player.data.echo.as_deref() == Some("five_cost_animal_strengthener")
                            && !player.data.five_cost_animal_strengthener.lit.is_empty()
                        {
                            player.data.five_cost_animal_strengthener.consume_batch(
                                &mut player.data.echo_rng,
                                &self.config.five_cost_animal_strengthener,
                            );
                        }
                        player.rescue_target = None;
                        player.data.deck[index].parameters.remove("hand_discount");
                        player.data.deck[index].parameters.remove("book_discount");
                        player.data.deck[index].parameters.remove("echo_discount");
                        player.data.deck[index].parameters.remove("echo_bonus");
                        player.data.deck[index]
                            .flags
                            .remove("expensive_spell_caster");
                        player.data.rotate(index);
                        if definition.category == "spell" {
                            player.data.accepted_spell_hand_discounts(&self.config);
                        }
                        let book_discount = match card.kind.as_str() {
                            "one_book" => Some(("three_books", 2.)),
                            "three_books" => Some(("one_book", 1.)),
                            _ => None,
                        };
                        if let Some((kind, amount)) = book_discount {
                            for held in player
                                .data
                                .deck
                                .iter_mut()
                                .take(4)
                                .filter(|held| held.kind == kind)
                            {
                                *held.parameters.entry("book_discount".into()).or_insert(0.) +=
                                    amount;
                            }
                        }
                        if card.flags.get("one_shot") == Some(&true) {
                            if let Some(pos) = player.data.deck.iter().position(|c| c.id == card.id)
                            {
                                player.data.deck.remove(pos);
                            }
                        }
                        if card.kind == definition.kind {
                            if let (Some(&increment), Some(limit)) = (
                                definition.parameters.get("self_cost_increment"),
                                definition
                                    .effect_level_values(resolved.level)
                                    .and_then(|v| v.get("uses").copied()),
                            ) {
                                if let Some(pos) =
                                    player.data.deck.iter().position(|c| c.id == card.id)
                                {
                                    let used = player.data.deck[pos]
                                        .parameters
                                        .entry("successful_uses".into())
                                        .or_insert(0.);
                                    *used += 1.;
                                    if *used >= limit {
                                        player.data.deck.remove(pos);
                                    } else {
                                        player.data.deck[pos].cost += increment;
                                    }
                                }
                            }
                        }
                        if definition.category == "spell" && card.kind != "spell_copy" {
                            player.data.last_spell = Some(player::SpellRecord {
                                kind: card.kind.clone(),
                                level: card.level,
                                base_cost: definition.base_cost,
                                echo_bonus: card.echo_bonus().unwrap_or(0),
                            });
                        }
                        if definition.category == "spell" {
                            player.data.accepted_spell_for_echo(&self.config);
                        }
                        player.unit.dynamic.facing = facing;
                        if definition.stop_move {
                            player.data.stop_move(&self.config);
                            player.target = player.unit.dynamic.position;
                        }
                        self.events.push(EventRecord {
                            tick: self.tick,
                            grade: None,
                            event: crate::cards::CardEvent::PlayerCardAccepted(
                                context.clone(),
                                definition.windup,
                            ),
                        });
                        if definition.windup > 0.0 {
                            if definition.runs_during_windup() {
                                generated.push(prepared_effect);
                            }
                            player.data.casting = Some(Casting {
                                card,
                                context,
                                remaining: definition.windup,
                                definition,
                                target,
                            });
                        } else {
                            generated.push(prepared_effect);
                        }
                    }
                    Input::Companion {
                        card_id, target, ..
                    } => {
                        if !target.x.is_finite() || !target.y.is_finite() {
                            player.data.cast_rejection_counts[1] += 1;
                            continue;
                        }
                        if player.unit.effective().block_cast {
                            player.data.cast_rejection_counts[4] += 1;
                            continue;
                        }
                        if !from_queue && !player.data.queued_casts.is_empty() {
                            if player.data.queued_casts.len() < self.config.cast_queue_limit {
                                player.data.queued_casts.push_back(if auto_companion {
                                    player::QueuedCast::AutoCompanion(card_id)
                                } else {
                                    player::QueuedCast::Companion(card_id, target)
                                });
                            } else {
                                player.data.cast_queue_rejections =
                                    player.data.cast_queue_rejections.saturating_add(1);
                                player.data.cast_rejection_counts[6] += 1;
                            }
                            continue;
                        }
                        if let Some(cast) = &player.data.casting {
                            if (from_queue || cast.definition.queues_during_windup())
                                && player.data.queued_casts.len() >= self.config.cast_queue_limit
                            {
                                player.data.cast_queue_rejections =
                                    player.data.cast_queue_rejections.saturating_add(1);
                                player.data.cast_rejection_counts[6] += 1;
                            } else if from_queue || cast.definition.queues_during_windup() {
                                if from_queue {
                                    player.data.queued_casts.push_front(if auto_companion {
                                        player::QueuedCast::AutoCompanion(card_id)
                                    } else {
                                        player::QueuedCast::Companion(card_id, target)
                                    });
                                } else {
                                    player.data.queued_casts.push_back(if auto_companion {
                                        player::QueuedCast::AutoCompanion(card_id)
                                    } else {
                                        player::QueuedCast::Companion(card_id, target)
                                    });
                                }
                            }
                            if !(from_queue || cast.definition.queues_during_windup()) {
                                player.data.cast_rejection_counts[3] += 1;
                            }
                            continue;
                        }
                        let Some(companion) = player.data.companions.first().cloned() else {
                            player.data.cast_rejection_counts[2] += 1;
                            continue;
                        };
                        let Some(definition) = player::definition(&companion.kind, &self.config)
                        else {
                            player.data.cast_rejection_counts[5] += 1;
                            continue;
                        };
                        let reversed = player.unit.effective().reverse_targets
                            && definition.target_mode == "point";
                        let target = if reversed {
                            player.unit.dynamic.position * 2. - target
                        } else {
                            target
                        };
                        let level = companion.level(&self.config);
                        if definition.category != "companion"
                            || !definition.supports_effect_level(level)
                            || !crate::cards::supports(&definition.effect_id)
                        {
                            player.data.cast_rejection_counts[5] += 1;
                            continue;
                        }
                        if definition.parameters.get("hostile_companion") == Some(&1.)
                            && companion_hostile_target.flatten().is_none()
                        {
                            player.data.cast_rejection_counts[1] += 1;
                            continue;
                        }
                        let target = if let Some(radius) = definition.max_cast_distance {
                            let bounds = if definition.current_half_only {
                                self.config.movement_bounds(player.unit.team)
                            } else {
                                self.config.battlefield_bounds()
                            };
                            crate::geometry::constrain_cast(
                                player.unit.dynamic.position,
                                target,
                                radius,
                                bounds,
                            )
                        } else if reversed {
                            self.config.battlefield_bounds().clamp(target)
                        } else {
                            if !(0.0..=self.config.width).contains(&target.x)
                                || !(0.0..=self.config.height).contains(&target.y)
                            {
                                player.data.cast_rejection_counts[1] += 1;
                                continue;
                            }
                            target
                        };
                        if definition.current_half_only {
                            let bounds = self.config.movement_bounds(player.unit.team);
                            if target.x < bounds.min.x || target.x > bounds.max.x {
                                player.data.cast_rejection_counts[1] += 1;
                                continue;
                            }
                        }
                        let target = companion_hostile_target
                            .flatten()
                            .map_or(target, |(_, position)| position);
                        let context = crate::cards::CastContext {
                            runtime: crate::cards::CastRuntime::default(),
                            kind: companion.kind,
                            played_kind: String::new(),
                            instance_id: Some(companion.id),
                            target_unit: companion_hostile_target.flatten().map(|(id, _)| id),
                            effect_id: definition.effect_id.clone(),
                            values: {
                                let mut values = definition.parameters.clone();
                                if let Some(level) = definition.effect_level_values(level) {
                                    values.extend(level.clone());
                                }
                                if let Some(overrides) =
                                    self.config.card_level_overrides(&definition.kind, level)
                                {
                                    values.extend(overrides.clone());
                                }
                                if player.data.echo.as_deref() == Some("six_companion_carrier") {
                                    if let Some(hp) = values.get_mut("max_hp") {
                                        *hp = (*hp
                                            * self
                                                .config
                                                .six_companion_carrier
                                                .companion_health_multiplier)
                                            .round();
                                    }
                                }
                                values
                            },
                            level,
                            source,
                            owner: player.player_id,
                            team: player.unit.team,
                            target,
                            origin: Some(player.unit.dynamic.position),
                            facing: player.unit.dynamic.facing,
                            invocation: crate::cards::Invocation::PlayerCompanion,
                            cost: 0.0,
                        }
                        .separate_runtime();
                        let Some(prepared_effect) = crate::cards::execute(context.clone()) else {
                            player.data.cast_rejection_counts[5] += 1;
                            continue;
                        };
                        if prepared_effect
                            .effective_collision_profile(self.config.collision)
                            .is_some_and(|profile| {
                                !crate::collision::placement_allowed(
                                    target,
                                    profile.radius,
                                    &occupied,
                                )
                            })
                        {
                            player.data.cast_rejection_counts[1] += 1;
                            continue;
                        }
                        if !player.data.use_companion(card_id, &self.config) {
                            player.data.cast_rejection_counts[2] += 1;
                            continue;
                        }
                        if player.data.red_synergy {
                            player.data.red_pending = true;
                        }
                        player.rescue_target = None;
                        self.events.push(EventRecord {
                            tick: self.tick,
                            grade: None,
                            event: crate::cards::CardEvent::PlayerCompanionAccepted(
                                context.clone(),
                            ),
                        });
                        generated.push(prepared_effect);
                    }
                }
            }
        }
        for state in generated {
            let context = state
                .unit()
                .and_then(|_| state.effect_context())
                .filter(|ctx| ctx.invocation == crate::cards::Invocation::PlayerCard)
                .cloned();
            self.enqueue_five_cost_animal_strengthener_summons(vec![state], context);
        }
        let player_intents = self.prepare_player_movement(dt);
        self.schedule();
        self.settle_player_movement(player_intents);
        if self.mode == BattleMode::Duo {
            self.advance_rescues(dt);
        }
        self.resolve_result();
        self.elapsed += dt;
        self.tick += 1;
    }
    fn prepare_player_movement(&mut self, dt: f64) -> BTreeMap<StateId, (Point, Option<f64>)> {
        // Collect player intents without changing positions; all bodies use this same snapshot.
        let mut player_intents = BTreeMap::new();
        for (state_id, state) in &mut self.active {
            let Some(player) = state.as_any_mut().downcast_mut::<PlayerState>() else {
                continue;
            };
            let state_id = *state_id;

            let effective = player.unit.effective();
            if !player.dead || self.mode == BattleMode::Duo {
                player.data.update_resources(
                    dt,
                    self.elapsed,
                    effective.cost_regen_multiplier,
                    &self.config,
                );
            }
            if player.dead {
                continue;
            }
            if let Some(window) = &mut player.data.movement {
                if !window.charged {
                    window.elapsed += dt;
                }
            }
            if player
                .data
                .movement
                .as_ref()
                .is_some_and(|w| !w.charged && w.elapsed + 1e-9 >= self.config.move_window)
            {
                player.data.settle_move(&self.config);
            }
            if let Some(intent) = player.desired_movement(dt) {
                player_intents.insert(state_id, intent);
            }
        }
        if dt > 0.0 && dt.is_finite() {
            let view = BattleView {
                active: &self.active,
                dt,
                events: &self.events,
                tick: self.tick,
                grade: UNIT_GRADE,
                bounds: self.config.battlefield_bounds(),
                config: &self.config,
            };
            let forced: BTreeSet<_> = view
                .iter()
                .filter_map(|(_, state)| state.collision_override_target(&view))
                .collect();
            let bodies: Vec<_> = view
                .iter()
                .filter_map(|(id, state)| {
                    if let Some(body) = auxiliary_collision_body(id, state) {
                        return Some(body);
                    }
                    let unit = state.unit()?;
                    let profile = state.effective_collision_profile(self.config.collision)?;
                    if forced.contains(&id) || state.is_dead() || unit.dynamic.health <= 0.0 {
                        return None;
                    }
                    let displacement = if profile.special_stationary {
                        Point { x: 0., y: 0. }
                    } else {
                        player_intents
                            .get(&id)
                            .map(|(d, _)| *d)
                            .unwrap_or_else(|| state.autonomous_displacement(id, &view))
                    };
                    Some(crate::collision::Body {
                        id: id.0,
                        position: unit.dynamic.position,
                        desired: displacement * (1.0 / dt),
                        radius: profile.radius,
                        layer: unit.height,
                        separates: profile.separates && !profile.special_stationary,
                        accepts_displacement: profile.accepts_displacement
                            && !profile.special_stationary,
                    })
                })
                .collect();
            let barriers: Vec<_> = view
                .iter()
                .filter_map(|(_, s)| s.barrier().map(|(p, t, r, _)| (p, t, r)))
                .collect();
            self.collision_bodies = bodies.clone();
            // The player's existing MoveState remains before Grade processing.
            // Collision displacements for every body are committed together later.
            for body in &bodies {
                let id = StateId(body.id);
                let Some(state) = self.active.get_mut(&id) else {
                    continue;
                };
                if state.player_identity().is_some() {
                    let casting = state
                        .as_any()
                        .downcast_ref::<PlayerState>()
                        .is_some_and(|player| player.data.casting.is_some());
                    if let Some(unit) = state.unit_mut() {
                        let end = self
                            .config
                            .battlefield_bounds()
                            .clamp(body.position + body.desired * dt);
                        unit.dynamic.position = constrain_barrier_movement(
                            body.position,
                            end,
                            body.radius,
                            unit.team,
                            unit.height,
                            &barriers,
                        );
                        if !casting {
                            if let Some((_, Some(facing))) = player_intents.get(&id) {
                                unit.dynamic.facing = *facing;
                            }
                        }
                    }
                }
            }
        }
        player_intents
    }
    fn settle_player_movement(&mut self, player_intents: BTreeMap<StateId, (Point, Option<f64>)>) {
        for (id, _) in player_intents {
            if let Some(player) = self
                .active
                .get_mut(&id)
                .and_then(|s| s.as_any_mut().downcast_mut::<PlayerState>())
            {
                let arrived = player.unit.dynamic.position.distance(player.target) < 1e-9;
                if arrived
                    || player
                        .data
                        .movement
                        .as_ref()
                        .is_some_and(|w| !w.charged && w.elapsed + 1e-9 >= self.config.move_window)
                {
                    player.data.settle_move(&self.config);
                }
                if arrived {
                    player.data.movement = None;
                }
            }
        }
    }
}
