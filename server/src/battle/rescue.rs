use super::*;

impl Battle {
    /// Post-grade settlement: damage/death and interrupts from this Tick have
    /// already committed, so an incapacitated rescuer cannot complete rescue.
    pub(super) fn advance_rescues(&mut self, dt: f64) {
        if !dt.is_finite() || dt <= 0. {
            return;
        }
        let proposals: Vec<_> = self
            .active
            .iter()
            .filter_map(|(&id, s)| {
                let p = s.as_any().downcast_ref::<PlayerState>()?;
                (p.rescue_target.is_some()
                    && !p.dead
                    && p.unit.dynamic.health > 0.
                    && !p.unit.effective().block_rescue)
                    .then_some((id, p.rescue_target?, p.unit.team))
            })
            .collect();
        let mut completed = Vec::new();
        for (rescuer, target_player, team) in proposals {
            let target = self.active.iter().find_map(|(&id, s)| {
                s.as_any()
                    .downcast_ref::<PlayerState>()
                    .filter(|p| {
                        p.player_id == target_player
                            && p.unit.team == team
                            && p.dead
                            && (1..=2).contains(&p.knockdowns)
                    })
                    .map(|_| id)
            });
            let Some(target) = target else {
                completed.push(rescuer);
                continue;
            };
            let player = self
                .active
                .get_mut(&target)
                .unwrap()
                .as_any_mut()
                .downcast_mut::<PlayerState>()
                .unwrap();
            player.rescue_progress =
                (player.rescue_progress + dt).min(self.config.duo.rescue_seconds);
            if player.rescue_progress + 1e-9 >= self.config.duo.rescue_seconds {
                let ratio = if player.knockdowns == 1 { 0.30 } else { 0.20 };
                player.unit.dynamic.health = (player.unit.base.max_health * ratio).floor();
                player.unit.modifiers = Modifiers::default();
                player
                    .unit
                    .modifiers
                    .register(StateId(0), 0, Modifier::DamageTaken(0.), false);
                player
                    .unit
                    .modifiers
                    .register(StateId(0), 1, Modifier::ControlImmune, false);
                player.protection_remaining = self.config.duo.revive_protection_seconds;
                player.unit.height = Height::Ground;
                player.data.add_mana(5., &self.config);
                player.dead = false;
                player.rescue_progress = 0.;
                player.target = player.unit.dynamic.position;
                completed.push(rescuer);
            }
        }
        for (id, state) in self.active.iter_mut() {
            if let Some(p) = state.as_any_mut().downcast_mut::<PlayerState>() {
                if completed.contains(id)
                    || (p.rescue_target.is_some()
                        && (p.dead
                            || p.unit.dynamic.health <= 0.
                            || p.unit.effective().block_rescue))
                {
                    p.rescue_target = None;
                }
            }
        }
    }
}
