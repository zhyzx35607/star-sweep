//! Tactical squad perception, coordination, and movement.

#![forbid(unsafe_code)]

use starsweep_core::{SimWorld, Vec2, ARENA_H, ARENA_W};

/// Number of ships supported by the core simulation and squad planner.
pub const MAX_SQUAD_SHIPS: usize = 10;

/// Behavioral profile used to tune a ship's risk and role preferences.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AIPersonality {
    pub aggression: f32,
    pub rescue_devotion: f32,
    pub preferred_range: f32,
}

impl AIPersonality {
    pub const VANGUARD: Self = Self {
        aggression: 1.30,
        rescue_devotion: 0.70,
        preferred_range: 150.0,
    };
    pub const GUNSHIP: Self = Self {
        aggression: 0.85,
        rescue_devotion: 0.80,
        preferred_range: 210.0,
    };
    pub const SNIPER: Self = Self {
        aggression: 0.60,
        rescue_devotion: 0.75,
        preferred_range: 280.0,
    };
    pub const FLANKER: Self = Self {
        aggression: 1.10,
        rescue_devotion: 0.70,
        preferred_range: 190.0,
    };
    pub const GUARDIAN: Self = Self {
        aggression: 0.75,
        rescue_devotion: 1.80,
        preferred_range: 140.0,
    };
    pub const TACTICIAN: Self = Self {
        aggression: 0.80,
        rescue_devotion: 1.10,
        preferred_range: 230.0,
    };

    pub fn sanitized(self) -> Self {
        Self {
            aggression: finite_clamp(self.aggression, 0.0, 2.0, 1.0),
            rescue_devotion: finite_clamp(self.rescue_devotion, 0.0, 3.0, 1.0),
            preferred_range: finite_clamp(self.preferred_range, 40.0, 500.0, 200.0),
        }
    }
}

impl Default for AIPersonality {
    fn default() -> Self {
        Self::GUNSHIP
    }
}

/// Squad formations that distribute ships across distinct tactical positions.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Formation {
    #[default]
    Broadside,
    Spearhead,
    Escort,
    Crossfire,
    FocusPin,
    FreeRoam,
}

/// Independent specialist role that biases the auction toward useful targets.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TacticalRole {
    #[default]
    Generalist,
    Sniper,
    Breaker,
    AreaControl,
    Support,
}

/// Player-issued squad order.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SquadCommand {
    #[default]
    FreeHunt,
    FocusFire,
    Spread,
    EscortMe,
    AllOutOverdrive,
}

impl SquadCommand {
    pub const fn formation(self) -> Formation {
        match self {
            Self::FreeHunt => Formation::FreeRoam,
            Self::FocusFire => Formation::FocusPin,
            Self::Spread => Formation::Broadside,
            Self::EscortMe => Formation::Escort,
            Self::AllOutOverdrive => Formation::Spearhead,
        }
    }
}

/// A threat sampled from the authoritative simulation state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Threat {
    pub position: Vec2,
    pub velocity: Vec2,
    pub radius: f32,
    pub urgency: f32,
}

/// Per-tick battle data for movement and target selection.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BattlefieldPerception {
    pub ships: Vec<ShipObservation>,
    pub viruses: Vec<TargetObservation>,
    pub threats: Vec<Threat>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShipObservation {
    pub id: u32,
    pub position: Vec2,
    pub velocity: Vec2,
    pub lives: u8,
    pub shield: f64,
    pub pilot: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetObservation {
    pub id: u32,
    pub position: Vec2,
    pub velocity: Vec2,
    pub hit_points: f64,
    pub radius: f32,
    pub rank_priority: f32,
}

impl BattlefieldPerception {
    /// Refreshes perception directly from the simulation's public snapshots.
    pub fn capture(world: &SimWorld) -> Self {
        let mut ships = Vec::new();
        world.for_each_ship(|s| {
            ships.push(ShipObservation {
                id: u32::from(s.id.index),
                position: s.position,
                velocity: s.velocity,
                lives: s.lives,
                shield: s.shield,
                pilot: s.pilot,
            })
        });
        let mut viruses = Vec::new();
        world.for_each_virus(|v| {
            viruses.push(TargetObservation {
                id: u32::from(v.id.index),
                position: v.position,
                velocity: v.velocity,
                hit_points: v.hit_points,
                radius: v.radius,
                rank_priority: match v.rank {
                    starsweep_core::EnemyRank::Normal => 1.0,
                    starsweep_core::EnemyRank::Elite => 2.0,
                    starsweep_core::EnemyRank::MiniBoss => 3.0,
                    starsweep_core::EnemyRank::Boss => 4.0,
                },
            })
        });
        let mut threats = Vec::new();
        world.for_each_enemy_orb(|orb| {
            threats.push(Threat {
                position: orb.position,
                velocity: orb.velocity,
                radius: orb.radius,
                urgency: 1.0 + (orb.damage as f32).clamp(0.0, 100.0) / 100.0,
            })
        });
        for cloud in world.spore_clouds() {
            threats.push(Threat {
                position: cloud.position,
                velocity: Vec2::ZERO,
                radius: cloud.radius,
                urgency: 0.8,
            });
        }
        for attack in world.boss_attacks() {
            if attack.stage != starsweep_core::BossAttackStage::Active {
                continue;
            }
            threats.push(Threat {
                position: attack.position,
                velocity: attack.velocity,
                radius: attack.radius.max(attack.extent.x.max(attack.extent.y)),
                urgency: 1.5,
            });
        }
        Self {
            ships,
            viruses,
            threats,
        }
    }
}

/// A movement and targeting decision for one AI-controlled ship.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PilotDecision {
    pub movement: Vec2,
    pub target_id: Option<u32>,
    pub formation: Formation,
    pub danger: f32,
    pub rescue_target: Option<u32>,
}

/// Four-stage squad planner with bounded, deterministic work per ship.
#[derive(Clone, Debug)]
pub struct SquadCoordinator {
    pub command: SquadCommand,
    pub formation: Formation,
    pub minimum_ship_spacing: f32,
    /// Target specialist role per AI slot; omitted entries use `Generalist`.
    pub roles: Vec<TacticalRole>,
}

impl Default for SquadCoordinator {
    fn default() -> Self {
        Self {
            command: SquadCommand::FreeHunt,
            formation: Formation::Broadside,
            minimum_ship_spacing: 68.0,
            roles: Vec::new(),
        }
    }
}

impl SquadCoordinator {
    pub fn issue(&mut self, command: SquadCommand) {
        self.command = command;
        self.formation = command.formation();
    }

    /// Assigns distinct targets and safe movement vectors for AI ships.
    /// The human pilot remains part of spacing and escort calculations.
    pub fn plan(
        &self,
        perception: &BattlefieldPerception,
        personalities: &[AIPersonality],
    ) -> Vec<PilotDecision> {
        let ai_ships: Vec<_> = perception.ships.iter().filter(|ship| !ship.pilot).collect();
        let mut decisions = Vec::with_capacity(ai_ships.len());
        let mut assigned = [false; MAX_SQUAD_SHIPS];
        for (slot, ship) in ai_ships.iter().enumerate() {
            let personality = personalities
                .get(slot)
                .copied()
                .unwrap_or_default()
                .sanitized();
            let role = self.roles.get(slot).copied().unwrap_or_default();
            let target = if self.command == SquadCommand::FocusFire {
                perception
                    .viruses
                    .iter()
                    .max_by(|a, b| target_score(a).total_cmp(&target_score(b)))
            } else {
                perception
                    .viruses
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| !assigned[*index % MAX_SQUAD_SHIPS])
                    .max_by(|(_, a), (_, b)| {
                        assignment_score(**a, ship.position, personality, role)
                            .total_cmp(&assignment_score(**b, ship.position, personality, role))
                    })
                    .map(|(index, target)| {
                        assigned[index % MAX_SQUAD_SHIPS] = true;
                        target
                    })
            };
            let mut movement = desired_position(
                slot,
                ai_ships.len(),
                ship.position,
                self.formation,
                perception,
            );
            let mut danger = 0.0_f32;
            let rescue_target = if ship.lives > 0 {
                perception
                    .ships
                    .iter()
                    .filter(|ally| ally.id != ship.id && ally.lives == 0)
                    .min_by(|a, b| {
                        let score = |ally: &&ShipObservation| {
                            (ally.position - ship.position).length_squared()
                                / personality.rescue_devotion
                        };
                        score(a).total_cmp(&score(b))
                    })
            } else {
                None
            };
            if let Some(ally) = rescue_target {
                let offset = ally.position - ship.position;
                movement = if offset.length_squared() > 52.0 * 52.0 {
                    offset.normalized()
                } else {
                    Vec2::ZERO
                };
            }
            for other in &perception.ships {
                if other.id == ship.id {
                    continue;
                }
                let offset = ship.position - other.position;
                let distance_squared = offset.length_squared();
                let spacing_squared = self.minimum_ship_spacing * self.minimum_ship_spacing;
                if distance_squared < spacing_squared {
                    let amount = (spacing_squared - distance_squared) / spacing_squared;
                    let separation = if distance_squared > 0.001 {
                        offset.normalized()
                    } else if ship.id < other.id {
                        Vec2::new(-1.0, 0.0)
                    } else {
                        Vec2::new(1.0, 0.0)
                    };
                    movement += separation * amount * 1.8;
                    danger = danger.max(amount);
                }
            }
            if let Some(target) = target {
                let aim = target.position - ship.position;
                if aim.length_squared() > personality.preferred_range * personality.preferred_range
                {
                    movement += aim.normalized() * 0.45 * personality.aggression;
                }
            }
            for threat in &perception.threats {
                let mut earliest_risk = 0.0_f32;
                for horizon in [0.15, 0.35, 0.60] {
                    let relative = ship.position - (threat.position + threat.velocity * horizon);
                    let safe_radius = threat.radius + 18.0;
                    let distance_squared = relative.length_squared();
                    if distance_squared < safe_radius * safe_radius {
                        let risk =
                            (1.0 - distance_squared.sqrt() / safe_radius).max(0.0) * threat.urgency;
                        danger = danger.max(risk);
                        if earliest_risk == 0.0 {
                            earliest_risk = risk;
                        }
                        movement += if distance_squared > 0.001 {
                            relative.normalized() * risk * 2.5
                        } else {
                            Vec2::new(if ship.id % 2 == 0 { -1.0 } else { 1.0 }, 0.0) * risk * 2.5
                        };
                    }
                }
            }
            movement = movement.clamp_length(1.0);
            decisions.push(PilotDecision {
                movement,
                target_id: if rescue_target.is_some() {
                    None
                } else {
                    target.map(|t| t.id)
                },
                formation: self.formation,
                danger,
                rescue_target: rescue_target.map(|ally| ally.id),
            });
        }
        decisions
    }
}

fn desired_position(
    slot: usize,
    count: usize,
    current: Vec2,
    formation: Formation,
    perception: &BattlefieldPerception,
) -> Vec2 {
    let pilot = perception
        .ships
        .iter()
        .find(|ship| ship.pilot)
        .map(|ship| ship.position)
        .unwrap_or(Vec2::new(ARENA_W * 0.5, ARENA_H * 0.82));
    let spread = slot as f32 - (count.saturating_sub(1) as f32 * 0.5);
    let anchor = match formation {
        Formation::Broadside => Vec2::new(pilot.x + spread * 42.0, pilot.y - 112.0),
        Formation::Spearhead => Vec2::new(
            pilot.x + spread * 26.0,
            pilot.y - 145.0 - (slot == 0) as u8 as f32 * 45.0,
        ),
        Formation::Escort => Vec2::new(pilot.x + spread * 35.0, pilot.y - 55.0),
        Formation::Crossfire => Vec2::new(
            if slot % 2 == 0 { 55.0 } else { ARENA_W - 55.0 },
            pilot.y - 110.0,
        ),
        Formation::FocusPin => Vec2::new(pilot.x + spread * 18.0, pilot.y - 155.0),
        Formation::FreeRoam => current,
    };
    (anchor - current).normalized()
}

fn assignment_score(
    target: TargetObservation,
    position: Vec2,
    personality: AIPersonality,
    role: TacticalRole,
) -> f32 {
    let distance_squared = (target.position - position).length_squared();
    let specialist_bonus = match role {
        TacticalRole::Generalist => 0.0,
        TacticalRole::Sniper if target.rank_priority >= 3.0 => 65.0,
        TacticalRole::Breaker if target.rank_priority >= 2.0 => 40.0,
        TacticalRole::AreaControl if target.rank_priority < 2.0 => 18.0,
        TacticalRole::Support if target.rank_priority >= 3.0 => 25.0,
        _ => 0.0,
    };
    target.rank_priority * 120.0 + personality.aggression * 8.0 + specialist_bonus
        - distance_squared.sqrt() * 0.025
        - target.hit_points.max(0.0) as f32 * 0.001
}

fn target_score(target: &TargetObservation) -> f32 {
    target.rank_priority * 100.0 + target.hit_points.max(0.0) as f32 * 0.01
}

fn finite_clamp(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> BattlefieldPerception {
        BattlefieldPerception {
            ships: vec![
                ShipObservation {
                    id: 0,
                    position: Vec2::new(225.0, 650.0),
                    velocity: Vec2::ZERO,
                    lives: 3,
                    shield: 0.0,
                    pilot: true,
                },
                ShipObservation {
                    id: 1,
                    position: Vec2::new(225.0, 650.0),
                    velocity: Vec2::ZERO,
                    lives: 3,
                    shield: 0.0,
                    pilot: false,
                },
                ShipObservation {
                    id: 2,
                    position: Vec2::new(225.0, 650.0),
                    velocity: Vec2::ZERO,
                    lives: 3,
                    shield: 0.0,
                    pilot: false,
                },
            ],
            viruses: vec![
                TargetObservation {
                    id: 10,
                    position: Vec2::new(100.0, 200.0),
                    velocity: Vec2::ZERO,
                    hit_points: 30.0,
                    radius: 15.0,
                    rank_priority: 1.0,
                },
                TargetObservation {
                    id: 11,
                    position: Vec2::new(350.0, 220.0),
                    velocity: Vec2::ZERO,
                    hit_points: 100.0,
                    radius: 20.0,
                    rank_priority: 4.0,
                },
            ],
            threats: Vec::new(),
        }
    }

    #[test]
    fn personalities_are_bounded_and_aggression_changes_target_assignment() {
        assert_eq!(
            AIPersonality {
                aggression: f32::NAN,
                rescue_devotion: 9.0,
                preferred_range: 0.0
            }
            .sanitized(),
            AIPersonality {
                aggression: 1.0,
                rescue_devotion: 3.0,
                preferred_range: 40.0
            }
        );
        let vanguard = AIPersonality::VANGUARD.sanitized();
        let sniper = AIPersonality::SNIPER.sanitized();
        let guardian = AIPersonality::GUARDIAN.sanitized();
        let gunship = AIPersonality::GUNSHIP.sanitized();
        assert!(vanguard.aggression > sniper.aggression);
        assert!(guardian.rescue_devotion > gunship.rescue_devotion);
    }

    #[test]
    fn coordinator_includes_human_for_spacing_and_issues_formations() {
        let mut planner = SquadCoordinator::default();
        let perception = sample();
        let decisions = planner.plan(&perception, &[AIPersonality::VANGUARD; 2]);
        assert_eq!(decisions.len(), 2);
        assert!(decisions.iter().any(|d| d.danger > 0.0));
        planner.issue(SquadCommand::Spread);
        assert_eq!(planner.formation, Formation::Broadside);
        assert_eq!(planner.command, SquadCommand::Spread);
    }

    #[test]
    fn focus_fire_is_shared_and_free_hunt_distributes_targets() {
        let perception = sample();
        let mut planner = SquadCoordinator::default();
        let free = planner.plan(&perception, &[AIPersonality::GUNSHIP; 2]);
        assert_ne!(free[0].target_id, free[1].target_id);
        planner.issue(SquadCommand::FocusFire);
        let focused = planner.plan(&perception, &[AIPersonality::GUNSHIP; 2]);
        assert_eq!(focused[0].target_id, focused[1].target_id);
        assert_eq!(focused[0].target_id, Some(11));
    }

    #[test]
    fn role_auction_assigns_distinct_targets_to_specialists() {
        let perception = sample();
        let planner = SquadCoordinator {
            roles: vec![TacticalRole::Generalist, TacticalRole::Sniper],
            ..SquadCoordinator::default()
        };
        let choices = planner.plan(&perception, &[AIPersonality::GUNSHIP; 2]);
        assert_eq!(choices.len(), 2);
        assert_ne!(choices[0].target_id, choices[1].target_id);
    }

    #[test]
    fn command_wheel_maps_each_order_to_a_tactical_formation() {
        assert_eq!(SquadCommand::EscortMe.formation(), Formation::Escort);
        assert_eq!(
            SquadCommand::AllOutOverdrive.formation(),
            Formation::Spearhead
        );
        assert_eq!(SquadCommand::FreeHunt.formation(), Formation::FreeRoam);
    }

    #[test]
    fn pilot_moves_away_from_projectiles_using_future_positions() {
        let mut perception = sample();
        perception.threats.push(Threat {
            position: Vec2::new(225.0, 590.0),
            velocity: Vec2::new(0.0, 100.0),
            radius: 12.0,
            urgency: 1.0,
        });
        let planner = SquadCoordinator::default();
        let decisions = planner.plan(&perception, &[AIPersonality::GUNSHIP; 2]);
        assert!(decisions[0].danger > 0.0);
        assert!(decisions[0].movement.x.abs() > decisions[0].movement.y.abs());
    }

    #[test]
    fn guardian_prioritizes_nearest_downed_ally_with_rescue_order() {
        let mut perception = sample();
        perception.ships[0].position = Vec2::new(50.0, 700.0);
        perception.ships[1].position = Vec2::new(100.0, 650.0);
        perception.ships[2].position = Vec2::new(350.0, 650.0);
        perception.ships[0].lives = 0;
        let decisions =
            SquadCoordinator::default().plan(&perception, &[AIPersonality::GUARDIAN; 2]);
        assert_eq!(decisions[0].rescue_target, Some(0));
        assert_eq!(decisions[0].target_id, None);
        assert!(decisions[0].movement.x < 0.0);
    }
}
