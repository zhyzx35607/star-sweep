use starsweep_content::VirusId;

use super::{AbilityKind, AbilityTrigger, ProjectilePattern, VirusAbilityProfile};

pub(super) const PROFILES: [VirusAbilityProfile; 7] = [
    VirusAbilityProfile {
        species: VirusId::Track,
        kind: AbilityKind::PredictiveVolley,
        trigger: AbilityTrigger::PlayerNear,
        pattern: ProjectilePattern::Aimed,
        cooldown_ticks: 180,
        telegraph_ticks: 66,
        active_ticks: 1,
        recovery_ticks: 18,
        radius: 140.0,
        projectile_speed: 8.8,
        damage: 4.5,
        projectile_count: 1,
        pulse_interval_ticks: 1,
        strength: 1.0,
        summon_cap: 0,
    },
    VirusAbilityProfile {
        species: VirusId::Shield,
        kind: AbilityKind::PhaseShield,
        trigger: AbilityTrigger::Periodic,
        pattern: ProjectilePattern::Cross,
        cooldown_ticks: 240,
        telegraph_ticks: 18,
        active_ticks: 150,
        recovery_ticks: 150,
        radius: 90.0,
        projectile_speed: 6.0,
        damage: 4.0,
        projectile_count: 3,
        pulse_interval_ticks: 30,
        strength: 2.5,
        summon_cap: 0,
    },
    VirusAbilityProfile {
        species: VirusId::Ghost,
        kind: AbilityKind::QuantumShift,
        trigger: AbilityTrigger::PlayerNear,
        pattern: ProjectilePattern::Spiral,
        cooldown_ticks: 240,
        telegraph_ticks: 18,
        active_ticks: 72,
        recovery_ticks: 60,
        radius: 72.0,
        projectile_speed: 310.0,
        damage: 5.5,
        projectile_count: 6,
        pulse_interval_ticks: 12,
        strength: 1.0,
        summon_cap: 0,
    },
    VirusAbilityProfile {
        species: VirusId::Devourer,
        kind: AbilityKind::DevourerBite,
        trigger: AbilityTrigger::Periodic,
        pattern: ProjectilePattern::DelayedArc,
        cooldown_ticks: 210,
        telegraph_ticks: 33,
        active_ticks: 24,
        recovery_ticks: 60,
        radius: 132.0,
        projectile_speed: 6.5,
        damage: 8.0,
        projectile_count: 1,
        pulse_interval_ticks: 24,
        strength: 1.0,
        summon_cap: 0,
    },
    VirusAbilityProfile {
        species: VirusId::Healer,
        kind: AbilityKind::NaniteRepair,
        trigger: AbilityTrigger::Periodic,
        pattern: ProjectilePattern::Radial,
        cooldown_ticks: 240,
        telegraph_ticks: 54,
        active_ticks: 54,
        recovery_ticks: 132,
        radius: 96.0,
        projectile_speed: 5.8,
        damage: 1.5,
        projectile_count: 1,
        pulse_interval_ticks: 18,
        strength: 0.70,
        summon_cap: 0,
    },
    VirusAbilityProfile {
        species: VirusId::Split,
        kind: AbilityKind::DeathInfection,
        trigger: AbilityTrigger::Periodic,
        pattern: ProjectilePattern::Radial,
        cooldown_ticks: 180,
        telegraph_ticks: 30,
        active_ticks: 36,
        recovery_ticks: 90,
        radius: 88.0,
        projectile_speed: 6.0,
        damage: 2.5,
        projectile_count: 2,
        pulse_interval_ticks: 18,
        strength: 1.0,
        summon_cap: 2,
    },
    VirusAbilityProfile {
        species: VirusId::Summoner,
        kind: AbilityKind::SummonGate,
        trigger: AbilityTrigger::Periodic,
        pattern: ProjectilePattern::Radial,
        cooldown_ticks: 300,
        telegraph_ticks: 48,
        active_ticks: 12,
        recovery_ticks: 240,
        radius: 90.0,
        projectile_speed: 5.4,
        damage: 3.0,
        projectile_count: 2,
        pulse_interval_ticks: 12,
        strength: 1.0,
        summon_cap: 2,
    },
];

#[cfg(test)]
mod tests {
    use super::PROFILES;
    use super::{AbilityKind, AbilityTrigger, ProjectilePattern};
    use starsweep_content::{virus_spec, VirusId};

    #[test]
    fn species_profiles_follow_their_campaign_unlock_order() {
        let expected_species = [
            VirusId::Track,
            VirusId::Shield,
            VirusId::Ghost,
            VirusId::Devourer,
            VirusId::Healer,
            VirusId::Split,
            VirusId::Summoner,
        ];
        let expected_kinds = [
            AbilityKind::PredictiveVolley,
            AbilityKind::PhaseShield,
            AbilityKind::QuantumShift,
            AbilityKind::DevourerBite,
            AbilityKind::NaniteRepair,
            AbilityKind::DeathInfection,
            AbilityKind::SummonGate,
        ];
        let expected_unlock_levels = [70, 75, 80, 85, 90, 95, 100];

        for index in 0..PROFILES.len() {
            let profile = &PROFILES[index];
            let content = virus_spec(expected_species[index]).expect("species has unlock data");

            assert_eq!(profile.species, expected_species[index]);
            assert_eq!(profile.kind, expected_kinds[index]);
            assert_eq!(content.unlock_level, expected_unlock_levels[index]);
            assert!(index == 0 || PROFILES[index - 1].species < profile.species);
            assert!(profile.cooldown_ticks > 0);
            assert!(profile.telegraph_ticks > 0);
            assert!(profile.active_ticks > 0);
            assert!(profile.recovery_ticks > 0);
            assert!(profile.radius > 0.0);
            assert!(profile.projectile_speed > 0.0);
            assert!(profile.damage > 0.0);
            assert!(profile.projectile_count > 0);
            assert!(profile.pulse_interval_ticks > 0);
            assert!(profile.strength > 0.0);
            assert!(profile.summon_cap <= 2);
        }
    }

    #[test]
    fn tracking_and_phase_shield_expose_telegraphed_counterplay() {
        let tracking = &PROFILES[0];
        assert_eq!(tracking.trigger, AbilityTrigger::PlayerNear);
        assert_eq!(tracking.pattern, ProjectilePattern::Aimed);
        assert_eq!(tracking.radius, 140.0);
        assert_eq!(tracking.telegraph_ticks, 66);

        let shield = &PROFILES[1];
        assert_eq!(shield.pattern, ProjectilePattern::Cross);
        assert_eq!(shield.projectile_count, 3);
        assert_eq!(shield.strength, 2.5);
        assert_eq!(shield.recovery_ticks, 150);
    }

    #[test]
    fn ghost_dash_and_devourer_warning_obey_hard_limits() {
        let ghost = &PROFILES[2];
        assert_eq!(ghost.active_ticks, 72);
        assert_eq!(ghost.recovery_ticks, 60);

        let devourer = &PROFILES[3];
        assert_eq!(devourer.telegraph_ticks, 33);
        assert_eq!(devourer.radius, 132.0);
        assert_eq!(devourer.trigger, AbilityTrigger::Periodic);
        assert_eq!(devourer.summon_cap, 0);
    }

    #[test]
    fn healer_infection_and_summon_profiles_are_bounded() {
        let healer = &PROFILES[4];
        assert_eq!(healer.telegraph_ticks, 54);
        assert_eq!(healer.strength, 0.70);

        let split = &PROFILES[5];
        assert_eq!(split.kind, AbilityKind::DeathInfection);
        assert_eq!(split.trigger, AbilityTrigger::Periodic);
        assert_eq!(split.summon_cap, 2);

        let summoner = &PROFILES[6];
        assert_eq!(summoner.telegraph_ticks, 48);
        assert_eq!(summoner.summon_cap, 2);
    }
}
