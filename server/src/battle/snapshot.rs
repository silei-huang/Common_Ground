#[derive(Clone, Serialize)]
pub struct PlayerSnapshot {
    #[serde(skip)]
    team: Team,
    #[serde(rename = "team", skip_serializing_if = "Option::is_none")]
    duo_team: Option<Team>,
    #[serde(skip_serializing_if = "Option::is_none")]
    downed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    knockdowns: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rescue_progress: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rescuing: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rescue_available: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    protection_remaining: Option<f64>,
    id: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    crystal_count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    control_immune_carrot_count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    placement_radius: Option<f64>,
    position: Point,
    target: Point,
    speed: f64,
    facing: f64,
    hit_radius: f64,
    health: f64,
    max_health: f64,
    shield: f64,
    effects: EffectiveAttributes,
    height: &'static str,
    lift_progress: Option<f64>,
}
#[derive(Clone, Serialize)]
pub(crate) struct ProjectileVisual {
    pub(crate) id: u64,
    position: Point,
    team: &'static str,
    visual: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    placement_radius: Option<f64>,
}
#[derive(Clone, Serialize)]
struct UnitVisual {
    id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    crystal_count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    control_immune_carrot_count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    owner: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    placement_radius: Option<f64>,
    name: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    heal_target: Option<bool>,
    position: Point,
    #[serde(skip_serializing_if = "Option::is_none")]
    height: Option<&'static str>,
    team: &'static str,
    hit_radius: f64,
    health: f64,
    max_health: f64,
    shield: f64,
    facing: f64,
    copy_cooldown: Option<f64>,
    copying: bool,
    invisible: bool,
    healing_reduced: bool,
    lift_progress: Option<f64>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum BattleResult {
    Winner { player_id: usize },
    TeamWinner { team: Team },
    Draw,
}
/// Presentation-only event; never participates in battle resolution.
#[derive(Clone, Serialize)]
pub struct VisualEffect {
    pub id: u64,
    pub kind: &'static str,
    pub origin: Point,
    pub direction: Point,
    pub width: f64,
    pub tick: u64,
    pub amount: f64,
}
#[derive(Clone, Serialize)]
pub struct AreaVisual {
    /// Optional authoritative world-space sector half-angle in radians.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub half_angle: Option<f64>,
    pub center: Point,
    pub radius: f64,
    pub progress: f64,
    pub visual: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_health: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Point>,
}
#[derive(Clone, Serialize)]
pub struct CastVisual {
    #[serde(skip)]
    pub(crate) team: Team,
    #[serde(skip)]
    pub(crate) invisible: bool,
    pub(crate) origin: Point,
    pub(crate) direction: Point,
    pub(crate) width: f64,
}
#[derive(Clone, Serialize)]
struct TeammateSnapshot {
    player_id: usize,
    #[serde(flatten)]
    state: PrivateSnapshot,
}
#[derive(Clone, Serialize)]
pub struct Snapshot {
    r#type: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rescue_duration: Option<f64>,
    pub(crate) tick: u64,
    elapsed: f64,
    mana_accelerated: bool,
    result: Option<BattleResult>,
    width: f64,
    height: f64,
    players: Vec<PlayerSnapshot>,
    units: Vec<UnitVisual>,
    pub(crate) projectiles: Vec<ProjectileVisual>,
    visual_effects: Vec<VisualEffect>,
    cast_visuals: Vec<CastVisual>,
    area_visuals: Vec<AreaVisual>,
    #[serde(skip)]
    private_players: Vec<(usize, PrivateSnapshot)>,
    pub(crate) private: Option<PrivateSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    teammate: Option<TeammateSnapshot>,
}
impl Snapshot {
    pub(crate) fn finished(&self) -> bool {
        self.result.is_some()
    }
    pub(crate) fn result(&self) -> Option<BattleResult> {
        self.result
    }
    pub fn for_player(&self, id: usize) -> Self {
        let mut out = self.clone();
        out.teammate = None;
        out.private = out
            .private_players
            .iter()
            .find(|(pid, _)| *pid == id)
            .map(|(_, v)| v.clone());
        if let Some(team) = out.players.iter().find(|p| p.id == id).map(|p| p.team) {
            if out.mode == Some("duo") {
                if let Some(ally) = out.players.iter().find(|p| p.id != id && p.team == team) {
                    out.teammate = out
                        .private_players
                        .iter()
                        .find(|(pid, _)| *pid == ally.id)
                        .map(|(_, p)| {
                            let mut state = p.clone();
                            state.steal_notices.clear();
                            state.card_notices.clear();
                            // The teammate HUD is read-only; placement geometry is
                            // private to the player who can issue the placement.
                            for card in state.hand.iter_mut()
                                .chain(state.preview.iter_mut())
                                .chain(state.companion.iter_mut())
                            {
                                card.placement = None;
                            }
                            TeammateSnapshot {
                                player_id: ally.id,
                                state,
                            }
                        });
                }
            }
            out.players
                .retain(|p| p.team == team || !p.effects.invisible);
            for player in &mut out.players {
                if player.team != team {
                    player.rescue_progress = None;
                    player.rescuing = None;
                    player.rescue_available = None;
                }
            }
            let own = if team == Team::A { "a" } else { "b" };
            out.units.retain(|u| u.team == own || !u.invisible);
            out.cast_visuals.retain(|v| v.team == team || !v.invisible);
        } else {
            out.players.clear();
            out.units.clear();
        }
        out.private_players.clear();
        out
    }
}
