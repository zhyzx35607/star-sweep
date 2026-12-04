use starsweep_content::VirusId;

use crate::Vec2;

mod species_01_07;
mod species_08_14;
mod species_15_21;

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum AbilityKind {
    ClusterResonance,
    TailwindDash,
    Shockwave,
    GravityWell,
    LarvaHatch,
    TwinArc,
    SporeCloud,
    BloodSiphon,
    BerserkCharge,
    NovaCountdown,
    LaneCharge,
    MagnetPulse,
    PrismGuard,
    FrostPulse,
    PredictiveVolley,
    PhaseShield,
    QuantumShift,
    DevourerBite,
    NaniteRepair,
    DeathInfection,
    SummonGate,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum ProjectilePattern {
    Aimed,
    Fan,
    Radial,
    Spiral,
    Cross,
    DelayedArc,
    Beam,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum AbilityTrigger {
    Periodic,
    BelowHalfHealth,
    PlayerNear,
    Never,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct VirusAbilityProfile {
    pub(crate) species: VirusId,
    pub(crate) kind: AbilityKind,
    pub(crate) trigger: AbilityTrigger,
    pub(crate) pattern: ProjectilePattern,
    pub(crate) cooldown_ticks: u16,
    pub(crate) telegraph_ticks: u16,
    pub(crate) active_ticks: u16,
    pub(crate) recovery_ticks: u16,
    pub(crate) radius: f32,
    pub(crate) projectile_speed: f32,
    pub(crate) damage: f64,
    pub(crate) projectile_count: u8,
    pub(crate) pulse_interval_ticks: u16,
    pub(crate) strength: f32,
    pub(crate) summon_cap: u8,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct VirusAbilityInput {
    pub(crate) tick: u64,
    pub(crate) position: Vec2,
    pub(crate) health_fraction: f32,
    pub(crate) player_positions: [Vec2; 10],
    pub(crate) living_players: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct VirusAbilityOutput {
    pub(crate) phase: u8,
    pub(crate) telegraph_progress: f32,
    pub(crate) active_progress: f32,
    pub(crate) fire_projectiles: bool,
    pub(crate) apply_effect: bool,
    pub(crate) finish_cycle: bool,
    pub(crate) finish_active: bool,
    pub(crate) start_active: bool,
    pub(crate) teleport: bool,
    pub(crate) target_position: Vec2,
    pub(crate) dash_velocity: Vec2,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct VirusAbilityState {
    pub(crate) phase: AbilityPhaseState,
    pub(crate) timer_ticks: u16,
    pub(crate) cycles: u32,
    pub(crate) last_tick: Option<u64>,
    pub(crate) dash_velocity: Vec2,
    pub(crate) target_position: Vec2,
    pub(crate) charges: u8,
    pub(crate) dead_detonation_ticks: u16,
    pub(crate) death_armed: bool,
    pub(crate) split_level: u8,
    pub(crate) offspring_count: u8,
    pub(crate) enraged_until_tick: u64,
    pub(crate) vulnerable_until_tick: u64,
    pub(crate) frozen_until_tick: u64,
    pub(crate) next_split_at_tick: u64,
    pub(crate) resonance_source: Option<crate::EntityId>,
}

impl VirusAbilityState {
    pub(crate) fn hash_into(&self, mut write: impl FnMut(u64)) {
        write(self.phase as u64);
        write(u64::from(self.timer_ticks));
        write(u64::from(self.cycles));
        write(self.last_tick.unwrap_or(u64::MAX));
        write(u64::from(self.dash_velocity.x.to_bits()));
        write(u64::from(self.dash_velocity.y.to_bits()));
        write(u64::from(self.target_position.x.to_bits()));
        write(u64::from(self.target_position.y.to_bits()));
        write(u64::from(self.charges));
        write(u64::from(self.dead_detonation_ticks));
        write(u64::from(self.death_armed));
        write(u64::from(self.split_level));
        write(u64::from(self.offspring_count));
        write(self.enraged_until_tick);
        write(self.vulnerable_until_tick);
        write(self.frozen_until_tick);
        write(self.next_split_at_tick);
        if let Some(source) = self.resonance_source {
            write(1);
            write((u64::from(source.generation) << 16) | u64::from(source.index));
        } else {
            write(0);
            write(0);
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AbilityPhaseState {
    #[default]
    Idle,
    Telegraph,
    Active,
    Recovery,
    Cooldown,
}

pub(crate) const PROFILES: [VirusAbilityProfile; 21] = [
    species_01_07::PROFILES[0],
    species_01_07::PROFILES[1],
    species_01_07::PROFILES[2],
    species_01_07::PROFILES[3],
    species_01_07::PROFILES[4],
    species_01_07::PROFILES[5],
    species_01_07::PROFILES[6],
    species_08_14::PROFILES[0],
    species_08_14::PROFILES[1],
    species_08_14::PROFILES[2],
    species_08_14::PROFILES[3],
    species_08_14::PROFILES[4],
    species_08_14::PROFILES[5],
    species_08_14::PROFILES[6],
    species_15_21::PROFILES[0],
    species_15_21::PROFILES[1],
    species_15_21::PROFILES[2],
    species_15_21::PROFILES[3],
    species_15_21::PROFILES[4],
    species_15_21::PROFILES[5],
    species_15_21::PROFILES[6],
];

pub(crate) fn profile_for(species: VirusId) -> &'static VirusAbilityProfile {
    &PROFILES[species_index(species)]
}

pub(crate) const fn species_index(species: VirusId) -> usize {
    match species {
        VirusId::Normal => 0,
        VirusId::Fast => 1,
        VirusId::Mid => 2,
        VirusId::Slow => 3,
        VirusId::Tadpole => 4,
        VirusId::Fan => 5,
        VirusId::Spore => 6,
        VirusId::Vampire => 7,
        VirusId::Berserk => 8,
        VirusId::Explode => 9,
        VirusId::Charger => 10,
        VirusId::Magnet => 11,
        VirusId::Reflector => 12,
        VirusId::Frost => 13,
        VirusId::Track => 14,
        VirusId::Shield => 15,
        VirusId::Ghost => 16,
        VirusId::Devourer => 17,
        VirusId::Healer => 18,
        VirusId::Split => 19,
        VirusId::Summoner => 20,
    }
}

pub(crate) fn step_ability(
    profile: &VirusAbilityProfile,
    state: &mut VirusAbilityState,
    input: VirusAbilityInput,
) -> VirusAbilityOutput {
    if state
        .last_tick
        .is_some_and(|last_tick| input.tick <= last_tick)
    {
        return VirusAbilityOutput {
            phase: state.phase as u8,
            target_position: state.target_position,
            dash_velocity: state.dash_velocity,
            ..VirusAbilityOutput::default()
        };
    }
    state.last_tick = Some(input.tick);

    let is_idle = state.phase == AbilityPhaseState::Idle;
    let retargeting_lane_charge = state.phase == AbilityPhaseState::Telegraph
        && profile.kind == AbilityKind::LaneCharge
        && state.timer_ticks > 15;
    let target_needed = retargeting_lane_charge
        || (is_idle
            && match profile.trigger {
                AbilityTrigger::Periodic => true,
                AbilityTrigger::BelowHalfHealth => input.health_fraction <= 0.5,
                AbilityTrigger::PlayerNear => input.living_players > 0,
                AbilityTrigger::Never => false,
            });
    let target = if target_needed {
        nearest_player(input)
    } else {
        state.target_position
    };
    let triggered = is_idle
        && match profile.trigger {
            AbilityTrigger::Periodic => true,
            AbilityTrigger::BelowHalfHealth => input.health_fraction <= 0.5,
            AbilityTrigger::PlayerNear => {
                input.living_players > 0
                    && (target - input.position).length_squared() <= profile.radius * profile.radius
            }
            AbilityTrigger::Never => false,
        };

    match state.phase {
        AbilityPhaseState::Idle => {
            if !triggered {
                return VirusAbilityOutput::default();
            }
            state.target_position = target;
            if matches!(
                profile.kind,
                AbilityKind::TailwindDash
                    | AbilityKind::LaneCharge
                    | AbilityKind::QuantumShift
                    | AbilityKind::BerserkCharge
            ) {
                state.dash_velocity =
                    (target - input.position).normalized() * profile.projectile_speed;
            }
            state.phase = if profile.telegraph_ticks > 0 {
                AbilityPhaseState::Telegraph
            } else {
                AbilityPhaseState::Active
            };
            state.timer_ticks = profile.telegraph_ticks;
            if profile.kind == AbilityKind::NovaCountdown {
                state.death_armed = true;
                state.dead_detonation_ticks = 54;
            }
            if profile.kind == AbilityKind::SummonGate {
                state.charges = state.charges.saturating_add(1).min(4);
            }
            VirusAbilityOutput {
                phase: state.phase as u8,
                telegraph_progress: 1.0,
                target_position: state.target_position,
                dash_velocity: state.dash_velocity,
                ..VirusAbilityOutput::default()
            }
        }
        AbilityPhaseState::Telegraph => {
            if profile.kind == AbilityKind::LaneCharge && state.timer_ticks > 15 {
                state.target_position = target;
                state.dash_velocity =
                    (target - input.position).normalized() * profile.projectile_speed;
            }
            state.timer_ticks = state.timer_ticks.saturating_sub(1);
            let elapsed = profile.telegraph_ticks.saturating_sub(state.timer_ticks);
            let started = state.timer_ticks == 0;
            let teleport = started && profile.kind == AbilityKind::QuantumShift;
            let output = VirusAbilityOutput {
                phase: AbilityPhaseState::Telegraph as u8,
                telegraph_progress: if profile.telegraph_ticks == 0 {
                    1.0
                } else {
                    f32::from(elapsed) / f32::from(profile.telegraph_ticks)
                },
                target_position: state.target_position,
                dash_velocity: state.dash_velocity,
                start_active: started,
                teleport,
                ..VirusAbilityOutput::default()
            };
            if state.timer_ticks == 0 {
                state.phase = AbilityPhaseState::Active;
                state.timer_ticks = profile.active_ticks;
            }
            output
        }
        AbilityPhaseState::Active => {
            let elapsed = profile.active_ticks.saturating_sub(state.timer_ticks);
            let interval = profile.pulse_interval_ticks.max(1);
            let pulse = elapsed % interval == 0;
            state.timer_ticks = state.timer_ticks.saturating_sub(1);
            let ended = state.timer_ticks == 0;
            if ended {
                state.phase = AbilityPhaseState::Recovery;
                state.timer_ticks = profile.recovery_ticks;
            }
            VirusAbilityOutput {
                phase: AbilityPhaseState::Active as u8,
                active_progress: if profile.active_ticks == 0 {
                    1.0
                } else {
                    f32::from(elapsed) / f32::from(profile.active_ticks)
                },
                fire_projectiles: pulse && profile.kind != AbilityKind::ClusterResonance,
                apply_effect: pulse || ended,
                finish_active: ended,
                target_position: state.target_position,
                dash_velocity: state.dash_velocity,
                ..VirusAbilityOutput::default()
            }
        }
        AbilityPhaseState::Recovery => {
            state.timer_ticks = state.timer_ticks.saturating_sub(1);
            let finish_cycle = state.timer_ticks == 0;
            if finish_cycle {
                state.cycles = state.cycles.wrapping_add(1);
                state.phase = AbilityPhaseState::Cooldown;
                state.timer_ticks = profile.cooldown_ticks;
            }
            VirusAbilityOutput {
                phase: AbilityPhaseState::Recovery as u8,
                finish_cycle,
                target_position: state.target_position,
                dash_velocity: state.dash_velocity,
                ..VirusAbilityOutput::default()
            }
        }
        AbilityPhaseState::Cooldown => {
            state.timer_ticks = state.timer_ticks.saturating_sub(1);
            if state.timer_ticks == 0 {
                state.phase = AbilityPhaseState::Idle;
            }
            VirusAbilityOutput {
                phase: AbilityPhaseState::Cooldown as u8,
                target_position: state.target_position,
                dash_velocity: state.dash_velocity,
                ..VirusAbilityOutput::default()
            }
        }
    }
}

fn nearest_player(input: VirusAbilityInput) -> Vec2 {
    if input.living_players == 0 {
        return input.position;
    }
    let mut nearest = input.player_positions[0];
    let mut nearest_distance = (nearest - input.position).length_squared();
    for player in input
        .player_positions
        .iter()
        .take(usize::from(input.living_players))
        .skip(1)
    {
        let distance = (*player - input.position).length_squared();
        if distance < nearest_distance {
            nearest = *player;
            nearest_distance = distance;
        }
    }
    nearest
}

#[cfg(test)]
mod tests {
    use super::{
        profile_for, step_ability, AbilityPhaseState, VirusAbilityInput, VirusAbilityState,
    };
    use crate::Vec2;
    use starsweep_content::VirusId;

    #[test]
    fn every_virus_uses_one_unique_profile_in_the_content_unlock_order() {
        for (index, species) in VirusId::ALL.iter().copied().enumerate() {
            let profile = profile_for(species);
            assert_eq!(profile.species, species, "profile {index}");
            assert_eq!(profile.kind as usize, index, "ability {index}");
            assert!(profile.cooldown_ticks > 0);
            assert!(profile.telegraph_ticks > 0);
            assert!(profile.active_ticks > 0);
            assert!(profile.radius > 0.0);
            assert!(profile.projectile_speed > 0.0);
            assert!(profile.damage > 0.0);
            assert!(profile.projectile_count > 0);
            assert!(profile.pulse_interval_ticks > 0);
            assert!(profile.strength > 0.0);
        }
    }

    #[test]
    fn boss_special_abilities_have_explicit_projectile_and_summon_caps() {
        for species in [VirusId::Fan, VirusId::Explode, VirusId::Summoner] {
            let profile = profile_for(species);
            assert!(profile.projectile_count <= 16);
            assert!(profile.summon_cap <= 2);
        }
    }

    #[test]
    fn periodic_active_and_recovery_phases_keep_the_acquired_target_without_reselecting_players() {
        let profile = profile_for(VirusId::Normal);
        let mut state = VirusAbilityState::default();
        let mut input = VirusAbilityInput {
            tick: 1,
            position: Vec2::new(100.0, 100.0),
            health_fraction: 1.0,
            player_positions: [Vec2::new(100.0, 200.0); 10],
            living_players: 2,
        };
        let started = step_ability(profile, &mut state, input);
        assert_eq!(state.target_position, Vec2::new(100.0, 200.0));
        assert_eq!(started.phase, AbilityPhaseState::Telegraph as u8);

        input.tick = 2;
        input.player_positions[0] = Vec2::new(400.0, 200.0);
        let output = step_ability(profile, &mut state, input);
        assert_eq!(state.target_position, Vec2::new(100.0, 200.0));
        assert_eq!(output.target_position, Vec2::new(100.0, 200.0));
    }

    #[test]
    fn telegraph_precedes_active_pulse_and_cooldown_is_a_real_state() {
        let profile = profile_for(VirusId::Fast);
        let mut state = VirusAbilityState::default();
        let input = VirusAbilityInput {
            tick: 0,
            position: Vec2::new(120.0, 100.0),
            health_fraction: 1.0,
            player_positions: [Vec2::new(120.0, 180.0); 10],
            living_players: 1,
        };
        assert_eq!(
            step_ability(profile, &mut state, input).phase,
            AbilityPhaseState::Telegraph as u8
        );
        assert_eq!(state.phase, AbilityPhaseState::Telegraph);
        for tick in 1..=profile.telegraph_ticks {
            let output = step_ability(
                profile,
                &mut state,
                VirusAbilityInput {
                    tick: u64::from(tick),
                    ..input
                },
            );
            assert!(!output.fire_projectiles);
        }
        assert_eq!(state.phase, AbilityPhaseState::Active);
        let mut fired = false;
        for tick in (profile.telegraph_ticks + 1)..=(profile.telegraph_ticks + profile.active_ticks)
        {
            fired |= step_ability(
                profile,
                &mut state,
                VirusAbilityInput {
                    tick: u64::from(tick),
                    ..input
                },
            )
            .fire_projectiles;
        }
        assert!(fired);
        assert_eq!(state.phase, AbilityPhaseState::Recovery);
    }

    #[test]
    fn wounded_trigger_does_not_activate_until_hp_is_at_or_below_half() {
        let profile = profile_for(VirusId::Berserk);
        let mut state = VirusAbilityState::default();
        let input = VirusAbilityInput {
            tick: 1,
            position: Vec2::new(90.0, 90.0),
            health_fraction: 0.75,
            player_positions: [Vec2::new(100.0, 200.0); 10],
            living_players: 1,
        };
        assert_eq!(step_ability(profile, &mut state, input).phase, 0);
        let output = step_ability(
            profile,
            &mut state,
            VirusAbilityInput {
                tick: 2,
                health_fraction: 0.5,
                ..input
            },
        );
        assert_eq!(output.phase, AbilityPhaseState::Telegraph as u8);
    }
}
