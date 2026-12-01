use crate::{ElementalStates, ReactionBatch, ReactionKind, StatusApplication};

const CRITICAL_DAMAGE_MULTIPLIER: f64 = 2.0;
const BROKEN_DAMAGE_MULTIPLIER: f64 = 1.65;
const BREAK_WINDOW_TICKS: u16 = 210;

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum DamageKind {
    Kinetic = 0,
    Radiant = 1,
    MainWeapon = 2,
    DamageOverTime = 3,
    TrueDamage = 4,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamagePacket {
    amount: f64,
    stagger_damage: f64,
    kind: DamageKind,
    critical: bool,
    armor_piercing: bool,
    status: Option<StatusApplication>,
}

impl DamagePacket {
    pub fn new(amount: f64, kind: DamageKind) -> Self {
        let amount = sanitize_nonnegative(amount);
        Self {
            amount,
            stagger_damage: amount,
            kind,
            critical: false,
            armor_piercing: false,
            status: None,
        }
    }

    pub fn amount(self) -> f64 {
        self.amount
    }

    pub fn kind(self) -> DamageKind {
        self.kind
    }

    pub fn stagger_damage(self) -> f64 {
        self.stagger_damage
    }

    pub fn is_critical(self) -> bool {
        self.critical
    }

    pub fn is_armor_piercing(self) -> bool {
        self.armor_piercing
    }

    pub fn status(self) -> Option<StatusApplication> {
        self.status
    }

    pub fn with_stagger(mut self, stagger_damage: f64) -> Self {
        self.stagger_damage = sanitize_nonnegative(stagger_damage);
        self
    }

    pub fn with_critical(mut self, critical: bool) -> Self {
        self.critical = critical;
        self
    }

    /// Ignores armor while preserving normal shield absorption.
    pub fn with_armor_piercing(mut self, armor_piercing: bool) -> Self {
        self.armor_piercing = armor_piercing;
        self
    }

    pub fn with_status(mut self, status: StatusApplication) -> Self {
        self.status = Some(status);
        self
    }
}

/// Access to core-owned actor vitals. The trait deliberately excludes identity,
/// movement, and status storage so each simulation owner keeps its own layout.
pub trait CombatVitals {
    fn health(&self) -> f64;
    fn max_health(&self) -> f64;
    fn shield(&self) -> f64;
    fn max_shield(&self) -> f64;
    /// Fraction of HP damage prevented after shields, clamped to `[0, 1]`.
    fn armor(&self) -> f64;
    fn stagger(&self) -> f64;
    fn max_stagger(&self) -> f64;
    fn break_ticks(&self) -> u16;

    fn set_health(&mut self, value: f64);
    fn set_shield(&mut self, value: f64);
    fn set_stagger(&mut self, value: f64);
    fn set_break_ticks(&mut self, value: u16);
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DamageOutcome {
    pub health_damage: f64,
    pub shield_damage: f64,
    pub stagger_damage: f64,
    pub killed: bool,
    pub broke: bool,
    pub critical: bool,
    pub reactions: ReactionBatch,
}

impl DamageOutcome {
    pub fn is_empty(self) -> bool {
        self.health_damage == 0.0
            && self.shield_damage == 0.0
            && self.stagger_damage == 0.0
            && !self.killed
            && !self.broke
            && self.reactions.is_empty()
    }

    fn merge(&mut self, other: Self) {
        self.health_damage = finite_add(self.health_damage, other.health_damage);
        self.shield_damage = finite_add(self.shield_damage, other.shield_damage);
        self.stagger_damage = finite_add(self.stagger_damage, other.stagger_damage);
        self.killed |= other.killed;
        self.broke |= other.broke;
    }
}

/// Resolves a hit against the caller's actor storage, then attaches and resolves
/// the corresponding elemental reaction without allocating.
pub fn resolve_hit<V: CombatVitals>(
    target: &mut V,
    states: &mut ElementalStates,
    hit: DamagePacket,
    tick: u64,
) -> DamageOutcome {
    let mut outcome = apply_packet(target, states, hit, tick);
    if outcome.broke {
        states.note_break(tick);
    }
    if target.health() <= 0.0 {
        return outcome;
    }

    let Some(application) = hit.status else {
        return outcome;
    };
    let reactions = states.apply_with_application(
        target.health(),
        target.max_health(),
        hit.amount,
        application,
        tick,
    );
    outcome.reactions = reactions;

    for event in reactions.iter().copied() {
        if event.instant_damage > 0.0 {
            let mut secondary = DamagePacket::new(event.instant_damage, DamageKind::Kinetic);
            if event.stagger_damage > 0.0 {
                secondary = secondary.with_stagger(event.stagger_damage);
            }
            outcome.merge(apply_packet(target, states, secondary, tick));
        } else if event.stagger_damage > 0.0 {
            outcome.merge(apply_stagger(target, event.stagger_damage));
        }

        if event.kind == ReactionKind::ElectroCorrosion && event.shield_damage > 0.0 {
            outcome.merge(apply_shield_burst(target, event.shield_damage));
        }
    }

    if outcome.broke {
        states.note_break(tick);
    }
    outcome.killed |= target.health() <= 0.0;
    outcome
}

/// Advances one absolute world tick: periodic elemental damage and the break
/// window. Repeated or out-of-order tick calls are ignored deterministically.
pub fn tick_target<V: CombatVitals>(
    target: &mut V,
    states: &mut ElementalStates,
    tick: u64,
) -> DamageOutcome {
    if !states.can_advance_to(tick) {
        return DamageOutcome::default();
    }

    let damage = states.tick(tick);
    let mut outcome = if damage > 0.0 {
        apply_packet(
            target,
            states,
            DamagePacket::new(damage, DamageKind::DamageOverTime).with_stagger(0.0),
            tick,
        )
    } else {
        DamageOutcome::default()
    };

    let break_ticks = target.break_ticks();
    if break_ticks > 0 && !states.break_started_at(tick) {
        target.set_break_ticks(break_ticks - 1);
    }
    outcome.killed |= target.health() <= 0.0 && outcome.health_damage > 0.0;
    outcome
}

fn apply_packet<V: CombatVitals>(
    target: &mut V,
    states: &ElementalStates,
    packet: DamagePacket,
    tick: u64,
) -> DamageOutcome {
    let max_health = sanitize_nonnegative(target.max_health());
    let health = sanitize_nonnegative(target.health()).min(max_health);
    let max_shield = sanitize_nonnegative(target.max_shield());
    let shield = sanitize_nonnegative(target.shield()).min(max_shield);
    target.set_health(health);
    target.set_shield(shield);
    let max_stagger = sanitize_nonnegative(target.max_stagger());
    let current_stagger = sanitize_nonnegative(target.stagger()).min(max_stagger);
    target.set_stagger(current_stagger);
    if health <= 0.0 || (packet.amount <= 0.0 && packet.stagger_damage <= 0.0) {
        return DamageOutcome::default();
    }

    let was_broken = target.break_ticks() > 0;
    let mut multiplier = states.damage_multiplier(packet.kind, tick);
    if packet.critical {
        multiplier = safe_product(multiplier, CRITICAL_DAMAGE_MULTIPLIER);
    }
    if was_broken {
        multiplier = safe_product(multiplier, BROKEN_DAMAGE_MULTIPLIER);
    }
    let amount = safe_product(packet.amount, multiplier);
    let (new_health, new_shield, health_damage, shield_damage) = apply_vitals_damage(
        health,
        shield,
        sanitize_nonnegative(target.armor()).min(1.0),
        amount,
        packet.kind,
        packet.armor_piercing,
    );
    target.set_health(new_health);
    target.set_shield(new_shield);

    let stagger_amount = safe_product(packet.stagger_damage, multiplier);
    let (new_stagger, broke, new_break_ticks, stagger_damage) = update_stagger(
        current_stagger,
        max_stagger,
        target.break_ticks(),
        stagger_amount,
    );
    target.set_stagger(new_stagger);
    if broke {
        target.set_break_ticks(new_break_ticks);
    }

    DamageOutcome {
        health_damage,
        shield_damage,
        stagger_damage,
        killed: health > 0.0 && new_health <= 0.0,
        broke,
        critical: packet.critical,
        reactions: ReactionBatch::default(),
    }
}

fn apply_vitals_damage(
    health: f64,
    shield: f64,
    armor_reduction: f64,
    amount: f64,
    kind: DamageKind,
    armor_piercing: bool,
) -> (f64, f64, f64, f64) {
    if kind == DamageKind::TrueDamage {
        let health_damage = health.min(amount);
        return (health - health_damage, shield, health_damage, 0.0);
    }

    let shield_damage = shield.min(amount);
    let remainder = amount - shield_damage;
    let effective_armor = if armor_piercing { 0.0 } else { armor_reduction };
    let health_damage = health.min(remainder * (1.0 - effective_armor));
    (
        health - health_damage,
        shield - shield_damage,
        health_damage,
        shield_damage,
    )
}

fn update_stagger(
    stagger: f64,
    max_stagger: f64,
    break_ticks: u16,
    stagger_damage: f64,
) -> (f64, bool, u16, f64) {
    if break_ticks > 0 || max_stagger <= 0.0 || stagger_damage <= 0.0 {
        return (stagger, false, break_ticks, 0.0);
    }
    let next = finite_add(stagger, stagger_damage);
    if next >= max_stagger {
        (0.0, true, BREAK_WINDOW_TICKS, max_stagger - stagger)
    } else {
        (next, false, break_ticks, next - stagger)
    }
}

fn apply_stagger<V: CombatVitals>(target: &mut V, amount: f64) -> DamageOutcome {
    let max_stagger = sanitize_nonnegative(target.max_stagger());
    let stagger = sanitize_nonnegative(target.stagger()).min(max_stagger);
    let (new_stagger, broke, break_ticks, applied_stagger) =
        update_stagger(stagger, max_stagger, target.break_ticks(), amount);
    target.set_stagger(new_stagger);
    if broke {
        target.set_break_ticks(break_ticks);
    }
    DamageOutcome {
        stagger_damage: applied_stagger,
        broke,
        ..DamageOutcome::default()
    }
}

fn apply_shield_burst<V: CombatVitals>(target: &mut V, amount: f64) -> DamageOutcome {
    if target.health() <= 0.0 {
        return DamageOutcome::default();
    }
    let shield =
        sanitize_nonnegative(target.shield()).min(sanitize_nonnegative(target.max_shield()));
    let shield_damage = shield.min(sanitize_nonnegative(amount));
    target.set_shield(shield - shield_damage);
    DamageOutcome {
        shield_damage,
        ..DamageOutcome::default()
    }
}

fn sanitize_nonnegative(value: f64) -> f64 {
    if value.is_nan() || value.is_sign_negative() {
        0.0
    } else if value.is_infinite() {
        f64::MAX
    } else {
        value
    }
}

fn safe_product(left: f64, right: f64) -> f64 {
    sanitize_nonnegative(left * right)
}

fn finite_add(left: f64, right: f64) -> f64 {
    sanitize_nonnegative(left + right)
}

#[cfg(test)]
mod tests {
    use super::{resolve_hit, tick_target, CombatVitals, DamageKind, DamagePacket};
    use crate::{Element, ElementalStates, ReactionKind, StatusApplication};

    #[derive(Clone, Copy, Debug)]
    struct Actor {
        hp: f64,
        max_hp: f64,
        shield: f64,
        max_shield: f64,
        armor: f64,
        stagger: f64,
        max_stagger: f64,
        break_ticks: u16,
    }

    impl Actor {
        fn new() -> Self {
            Self {
                hp: 100.0,
                max_hp: 100.0,
                shield: 20.0,
                max_shield: 20.0,
                armor: 0.05,
                stagger: 0.0,
                max_stagger: 50.0,
                break_ticks: 0,
            }
        }
    }

    impl CombatVitals for Actor {
        fn health(&self) -> f64 {
            self.hp
        }
        fn max_health(&self) -> f64 {
            self.max_hp
        }
        fn shield(&self) -> f64 {
            self.shield
        }
        fn max_shield(&self) -> f64 {
            self.max_shield
        }
        fn armor(&self) -> f64 {
            self.armor
        }
        fn stagger(&self) -> f64 {
            self.stagger
        }
        fn max_stagger(&self) -> f64 {
            self.max_stagger
        }
        fn break_ticks(&self) -> u16 {
            self.break_ticks
        }
        fn set_health(&mut self, value: f64) {
            self.hp = value;
        }
        fn set_shield(&mut self, value: f64) {
            self.shield = value;
        }
        fn set_stagger(&mut self, value: f64) {
            self.stagger = value;
        }
        fn set_break_ticks(&mut self, value: u16) {
            self.break_ticks = value;
        }
    }

    #[test]
    fn shield_then_fractional_armor_then_health_is_the_unified_hit_order() {
        let mut actor = Actor::new();
        let result = resolve_hit(
            &mut actor,
            &mut ElementalStates::default(),
            DamagePacket::new(30.0, DamageKind::Kinetic),
            0,
        );
        assert_eq!(result.shield_damage, 20.0);
        assert_eq!(result.health_damage, 9.5);
        assert_eq!(actor.hp, 90.5);
        assert_eq!(actor.shield, 0.0);
    }

    #[test]
    fn half_armor_mitigates_hp_damage_and_piercing_still_uses_shields() {
        let mut actor = Actor::new();
        actor.armor = 0.5;
        let hit = DamagePacket::new(30.0, DamageKind::Kinetic);
        assert!(!hit.is_armor_piercing());
        let result = resolve_hit(&mut actor, &mut ElementalStates::default(), hit, 0);
        assert_eq!(result.shield_damage, 20.0);
        assert_eq!(result.health_damage, 5.0);
        assert_eq!(actor.hp, 95.0);

        let mut actor = Actor::new();
        actor.armor = 0.5;
        let hit = DamagePacket::new(30.0, DamageKind::Kinetic).with_armor_piercing(true);
        assert!(hit.is_armor_piercing());
        let result = resolve_hit(&mut actor, &mut ElementalStates::default(), hit, 0);
        assert_eq!(result.shield_damage, 20.0);
        assert_eq!(result.health_damage, 10.0);
        assert_eq!(actor.hp, 90.0);

        let mut actor = Actor::new();
        actor.shield = 0.0;
        actor.armor = 2.0;
        let result = resolve_hit(
            &mut actor,
            &mut ElementalStates::default(),
            DamagePacket::new(10.0, DamageKind::Kinetic),
            0,
        );
        assert_eq!(result.health_damage, 0.0);
        assert_eq!(actor.hp, 100.0);
    }

    #[test]
    fn critical_hits_double_damage_and_stagger_before_the_single_pipeline() {
        let mut actor = Actor::new();
        actor.shield = 0.0;
        actor.armor = 0.0;
        let result = resolve_hit(
            &mut actor,
            &mut ElementalStates::default(),
            DamagePacket::new(10.0, DamageKind::Kinetic)
                .with_stagger(8.0)
                .with_critical(true),
            0,
        );
        assert_eq!(result.health_damage, 20.0);
        assert_eq!(result.stagger_damage, 16.0);
        assert!(result.critical);
    }

    #[test]
    fn true_damage_bypasses_shield_and_armor_but_remains_hp_bounded() {
        let mut actor = Actor::new();
        let result = resolve_hit(
            &mut actor,
            &mut ElementalStates::default(),
            DamagePacket::new(500.0, DamageKind::TrueDamage),
            0,
        );
        assert_eq!(result.health_damage, 100.0);
        assert_eq!(result.shield_damage, 0.0);
        assert_eq!(actor.shield, 20.0);
        assert!(result.killed);
    }

    #[test]
    fn stagger_break_starts_a_three_hundred_and_fifty_millisecond_window() {
        let mut actor = Actor::new();
        actor.shield = 0.0;
        actor.armor = 0.0;
        let mut states = ElementalStates::default();
        let result = resolve_hit(
            &mut actor,
            &mut states,
            DamagePacket::new(1.0, DamageKind::Kinetic).with_stagger(50.0),
            10,
        );
        assert!(result.broke);
        assert_eq!(actor.stagger, 0.0);
        assert_eq!(actor.break_ticks, 210);
        tick_target(&mut actor, &mut states, 10);
        assert_eq!(actor.break_ticks, 210);
        tick_target(&mut actor, &mut states, 11);
        assert_eq!(actor.break_ticks, 209);
    }

    #[test]
    fn break_window_boosts_incoming_damage_and_ticks_down_once_per_world_tick() {
        let mut actor = Actor::new();
        actor.shield = 0.0;
        actor.break_ticks = 2;
        actor.armor = 0.0;
        let hit = DamagePacket::new(10.0, DamageKind::Kinetic).with_stagger(10.0);
        let first = resolve_hit(&mut actor, &mut ElementalStates::default(), hit, 5);
        assert_eq!(first.health_damage, 16.5);
        assert_eq!(actor.stagger, 0.0);

        let mut states = ElementalStates::default();
        assert!(tick_target(&mut actor, &mut states, 6).is_empty());
        assert_eq!(actor.break_ticks, 1);
        tick_target(&mut actor, &mut states, 6);
        assert_eq!(actor.break_ticks, 1);
        tick_target(&mut actor, &mut states, 7);
        assert_eq!(actor.break_ticks, 0);
    }

    #[test]
    fn a_reaction_pipeline_applies_shatter_damage_and_returns_the_event() {
        let mut actor = Actor::new();
        actor.hp = 50.0;
        actor.shield = 0.0;
        actor.armor = 0.0;
        let mut states = ElementalStates::default();
        states.apply(actor.hp, Element::Cryo, 0);
        let hit = DamagePacket::new(10.0, DamageKind::Kinetic).with_status(StatusApplication::new(
            Element::Thermal,
            120,
            0.0,
        ));
        let result = resolve_hit(&mut actor, &mut states, hit, 1);
        assert_eq!(
            result.reactions.get(0).unwrap().kind,
            ReactionKind::ThermalShatter
        );
        assert_eq!(result.health_damage, 17.2);
        assert_eq!(actor.hp, 32.8);
    }

    #[test]
    fn electro_corrosion_bursts_only_the_remaining_shield() {
        let mut actor = Actor::new();
        actor.shield = 7.0;
        actor.armor = 0.0;
        let mut states = ElementalStates::default();
        states.apply(actor.hp, Element::Corrosive, 0);
        let hit = DamagePacket::new(1.0, DamageKind::Kinetic).with_status(StatusApplication::new(
            Element::Volt,
            120,
            0.0,
        ));
        let result = resolve_hit(&mut actor, &mut states, hit, 1);
        assert_eq!(result.reactions.get(0).unwrap().shield_damage, 3.0);
        assert_eq!(result.shield_damage, 4.0);
        assert_eq!(actor.shield, 3.0);
        assert_eq!(actor.hp, 100.0);
    }

    #[test]
    fn superconduct_amplifies_kinetic_radiant_and_main_but_not_dot() {
        let mut actor = Actor::new();
        actor.shield = 0.0;
        actor.armor = 0.0;
        let mut states = ElementalStates::default();
        states.apply(actor.hp, Element::Cryo, 0);
        states.apply(actor.hp, Element::Volt, 1);
        let main = resolve_hit(
            &mut actor,
            &mut states,
            DamagePacket::new(10.0, DamageKind::MainWeapon),
            2,
        );
        let dot = resolve_hit(
            &mut actor,
            &mut states,
            DamagePacket::new(10.0, DamageKind::DamageOverTime),
            2,
        );
        assert_eq!(main.health_damage, 13.5);
        assert_eq!(dot.health_damage, 10.0);
    }

    #[test]
    fn periodic_element_damage_flows_through_shield_armor_and_hashable_tick_state() {
        let mut actor = Actor::new();
        let mut states = ElementalStates::default();
        states.apply_with_application(
            100.0,
            100.0,
            0.0,
            StatusApplication::new(Element::Thermal, 24, 60.0),
            0,
        );
        assert_eq!(tick_target(&mut actor, &mut states, 6).shield_damage, 6.0);
        assert_eq!(tick_target(&mut actor, &mut states, 12).shield_damage, 6.0);
        assert_eq!(actor.shield, 8.0);
        let mut hashes = Vec::new();
        states.hash_into(|word| hashes.push(word));
        assert!(!hashes.is_empty());
    }

    #[test]
    fn non_finite_inputs_cannot_pollute_vitals_or_outcomes() {
        let mut actor = Actor::new();
        let mut states = ElementalStates::default();
        let result = resolve_hit(
            &mut actor,
            &mut states,
            DamagePacket::new(f64::NAN, DamageKind::Kinetic),
            0,
        );
        assert!(result.is_empty());
        resolve_hit(
            &mut actor,
            &mut states,
            DamagePacket::new(f64::INFINITY, DamageKind::TrueDamage),
            1,
        );
        assert_eq!(actor.hp, 0.0);
        assert!(actor.hp.is_finite());
    }
}
