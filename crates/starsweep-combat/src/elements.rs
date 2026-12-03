use core::array;

pub const ELEMENTS: [Element; 6] = [
    Element::Thermal,
    Element::Cryo,
    Element::Corrosive,
    Element::Volt,
    Element::Gravity,
    Element::Radiant,
];
pub const ELEMENT_REACTION_COOLDOWN_TICKS: u64 = 72;
pub const STATUS_TICK_INTERVAL: u64 = 6;
const DEFAULT_STATUS_DURATION: u32 = 180;
const MAX_STATUS_DURATION: u32 = 36_000;
const MAX_STATUS_DPS: f64 = 1_000_000_000_000.0;
const MAX_STATUS_STACKS: f64 = 5.0;
pub const MAX_REACTIONS_PER_APPLICATION: usize = 4;

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Element {
    Thermal = 0,
    Cryo = 1,
    Corrosive = 2,
    Volt = 3,
    Gravity = 4,
    Radiant = 5,
}

impl Element {
    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Thermal => "Thermal",
            Self::Cryo => "Cryo",
            Self::Corrosive => "Corrosive",
            Self::Volt => "Volt",
            Self::Gravity => "Gravity",
            Self::Radiant => "Radiant",
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ReactionKind {
    ThermalShatter = 0,
    VolatileMeltdown = 1,
    Superconduct = 2,
    ElectroCorrosion = 3,
    SingularitySpread = 4,
    RadiantOvercharge = 5,
}

impl ReactionKind {
    const fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StatusSlot {
    expires_at_tick: u64,
    next_damage_tick: u64,
    damage_per_second: f64,
    stacks: u8,
}

impl StatusSlot {
    pub fn is_active(self, tick: u64) -> bool {
        self.expires_at_tick > tick
    }

    pub fn expires_at_tick(self) -> u64 {
        self.expires_at_tick
    }

    pub fn next_damage_tick(self) -> u64 {
        self.next_damage_tick
    }

    pub fn damage_per_second(self) -> f64 {
        self.damage_per_second
    }

    pub fn stacks(self) -> u8 {
        self.stacks
    }

    pub fn remaining_ticks(self, tick: u64) -> u64 {
        self.expires_at_tick.saturating_sub(tick)
    }

    fn hash_into(self, write: &mut impl FnMut(u64)) {
        write(self.expires_at_tick);
        write(self.next_damage_tick);
        write(self.damage_per_second.to_bits());
        write(u64::from(self.stacks));
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StatusSnapshot {
    slots: [StatusSlot; 6],
}

impl StatusSnapshot {
    pub fn slot(self, element: Element) -> StatusSlot {
        self.slots[element.index()]
    }

    pub fn is_active(self, element: Element, tick: u64) -> bool {
        self.slot(element).is_active(tick)
    }

    pub fn hash_into(&self, mut write: impl FnMut(u64)) {
        for slot in self.slots {
            slot.hash_into(&mut write);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StatusApplication {
    element: Element,
    duration_ticks: u32,
    damage_per_second: f64,
}

impl StatusApplication {
    pub fn new(element: Element, duration_ticks: u32, damage_per_second: f64) -> Self {
        Self {
            element,
            duration_ticks: duration_ticks.min(MAX_STATUS_DURATION),
            damage_per_second: sanitize_dps(damage_per_second),
        }
    }

    pub fn default_for(element: Element) -> Self {
        let damage_per_second = match element {
            Element::Thermal => 24.0,
            Element::Corrosive => 16.0,
            Element::Cryo | Element::Volt | Element::Gravity | Element::Radiant => 0.0,
        };
        Self::new(element, DEFAULT_STATUS_DURATION, damage_per_second)
    }

    pub fn element(self) -> Element {
        self.element
    }

    pub fn duration_ticks(self) -> u32 {
        self.duration_ticks
    }

    pub fn damage_per_second(self) -> f64 {
        self.damage_per_second
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReactionBatch {
    events: [Option<ReactionEvent>; MAX_REACTIONS_PER_APPLICATION],
    len: u8,
}

impl ReactionBatch {
    pub fn len(self) -> usize {
        usize::from(self.len)
    }

    pub fn is_empty(self) -> bool {
        self.len == 0
    }

    pub fn get(self, index: usize) -> Option<ReactionEvent> {
        self.events.get(index).copied().flatten()
    }

    pub fn iter(&self) -> impl Iterator<Item = &ReactionEvent> {
        self.events[..usize::from(self.len)]
            .iter()
            .filter_map(Option::as_ref)
    }

    fn push(&mut self, event: ReactionEvent) {
        let index = usize::from(self.len);
        if let Some(slot) = self.events.get_mut(index) {
            *slot = Some(event);
            self.len += 1;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReactionEvent {
    pub kind: ReactionKind,
    pub first_element: Element,
    pub second_element: Element,
    pub tick: u64,
    pub duration_ticks: u32,
    pub radius: f32,
    pub instant_damage: f64,
    pub stagger_damage: f64,
    pub shield_damage: f64,
    pub overdrive_charge_basis_points: u16,
    pub piercing_wave_damage: f64,
    status_snapshot: Option<StatusSnapshot>,
}

impl ReactionEvent {
    pub fn status_snapshot(self) -> Option<StatusSnapshot> {
        self.status_snapshot
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ElementalStates {
    slots: [StatusSlot; 6],
    reaction_ready_at: [u64; 6],
    superconduct_until: u64,
    acid_exposed_until: u64,
    acid_damage_multiplier_permille: u16,
    healing_reduced_until: u64,
    healing_reduction_permille: u16,
    last_processed_tick: Option<u64>,
    last_break_tick: Option<u64>,
}

impl ElementalStates {
    pub fn slot(&self, element: Element) -> StatusSlot {
        self.slots[element.index()]
    }

    pub fn is_active(&self, element: Element, tick: u64) -> bool {
        self.slot(element).is_active(tick)
    }

    pub fn snapshot(&self) -> StatusSnapshot {
        StatusSnapshot { slots: self.slots }
    }

    /// Applies the element's default status and tests eligible reactions.
    /// Use `apply_with_hit` in the damage pipeline for their hit-scaled effects.
    pub fn apply(&mut self, target_health: f64, element: Element, tick: u64) -> ReactionBatch {
        self.apply_with_hit(target_health, target_health, 0.0, element, tick)
    }

    /// Applies the element's default status with enough context to materialize
    /// reactions whose output scales with missing HP or the triggering hit.
    pub fn apply_with_hit(
        &mut self,
        target_health: f64,
        target_max_health: f64,
        hit_damage: f64,
        element: Element,
        tick: u64,
    ) -> ReactionBatch {
        self.apply_with_application(
            target_health,
            target_max_health,
            hit_damage,
            StatusApplication::default_for(element),
            tick,
        )
    }

    pub fn apply_with_application(
        &mut self,
        target_health: f64,
        target_max_health: f64,
        hit_damage: f64,
        application: StatusApplication,
        tick: u64,
    ) -> ReactionBatch {
        if application.duration_ticks == 0
            || self.last_processed_tick.is_some_and(|last| tick < last)
        {
            return ReactionBatch::default();
        }

        self.apply_status(application, tick);
        let active = array::from_fn::<_, 6, _>(|index| self.slots[index].is_active(tick));
        let snapshot = self.snapshot();
        let health = sanitize_nonnegative(target_health);
        let max_health = sanitize_nonnegative(target_max_health).max(health);
        let hit_damage = sanitize_nonnegative(hit_damage);
        let mut events = ReactionBatch::default();
        let mut consume_damage_over_time = false;

        for (kind, first, second) in REACTION_PAIRS {
            if !pair_was_just_completed(first, second, application.element, &active) {
                continue;
            }
            let ready_at = self.reaction_ready_at[kind.index()];
            if tick < ready_at {
                continue;
            }

            let missing_health = max_health - health;
            let mut event = ReactionEvent {
                kind,
                first_element: first,
                second_element: second,
                tick,
                duration_ticks: 0,
                radius: 0.0,
                instant_damage: 0.0,
                stagger_damage: 0.0,
                shield_damage: 0.0,
                overdrive_charge_basis_points: 0,
                piercing_wave_damage: 0.0,
                status_snapshot: None,
            };

            match kind {
                ReactionKind::ThermalShatter => {
                    event.instant_damage = missing_health * 0.12;
                    event.stagger_damage = hit_damage * 0.5;
                }
                ReactionKind::VolatileMeltdown => {
                    event.radius = 88.0;
                    event.instant_damage = remaining_dot_damage(snapshot, tick);
                    consume_damage_over_time = true;
                }
                ReactionKind::Superconduct => {
                    event.duration_ticks = 240;
                    self.superconduct_until = tick.saturating_add(u64::from(event.duration_ticks));
                }
                ReactionKind::ElectroCorrosion => {
                    event.duration_ticks = 240;
                    event.shield_damage = hit_damage * 3.0;
                    self.healing_reduced_until =
                        tick.saturating_add(u64::from(event.duration_ticks));
                    self.healing_reduction_permille = self.healing_reduction_permille.max(500);
                }
                ReactionKind::SingularitySpread => {
                    event.radius = 160.0;
                    event.status_snapshot = Some(snapshot);
                }
                ReactionKind::RadiantOvercharge => {
                    event.overdrive_charge_basis_points = 600;
                    event.piercing_wave_damage = hit_damage;
                }
            }

            self.reaction_ready_at[kind.index()] =
                tick.saturating_add(ELEMENT_REACTION_COOLDOWN_TICKS);
            events.push(event);
        }

        if consume_damage_over_time {
            for element in [Element::Thermal, Element::Corrosive] {
                let slot = &mut self.slots[element.index()];
                slot.damage_per_second = 0.0;
                slot.stacks = 0;
            }
        }
        events
    }

    pub fn inherit_statuses(&mut self, snapshot: StatusSnapshot, tick: u64) {
        for element in ELEMENTS {
            let incoming = snapshot.slot(element);
            let remaining = incoming.remaining_ticks(tick);
            if remaining == 0 {
                continue;
            }

            let current = &mut self.slots[element.index()];
            let current_remaining = current.remaining_ticks(tick);
            let duration = remaining.max(current_remaining);
            let potency = if current_remaining == 0 {
                incoming.damage_per_second
            } else {
                current.damage_per_second.max(incoming.damage_per_second)
            };
            let stacks = if current_remaining == 0 {
                incoming.stacks
            } else {
                current.stacks.max(incoming.stacks)
            };
            let next_damage_tick = if current_remaining == 0 {
                incoming
                    .next_damage_tick
                    .max(tick.saturating_add(STATUS_TICK_INTERVAL))
            } else {
                current.next_damage_tick.min(
                    incoming
                        .next_damage_tick
                        .max(tick.saturating_add(STATUS_TICK_INTERVAL)),
                )
            };
            *current = StatusSlot {
                expires_at_tick: tick.saturating_add(duration),
                next_damage_tick,
                damage_per_second: potency,
                stacks,
            };
        }
    }

    /// Returns and advances all periodic status damage due on this world tick.
    pub fn tick(&mut self, tick: u64) -> f64 {
        if !self.can_advance_to(tick) {
            return 0.0;
        }
        self.last_processed_tick = Some(tick);
        let mut damage = 0.0;
        for slot in &mut self.slots {
            if slot.damage_per_second > 0.0
                && slot.next_damage_tick < slot.expires_at_tick
                && tick >= slot.next_damage_tick
            {
                let due = tick.saturating_sub(slot.next_damage_tick) / STATUS_TICK_INTERVAL + 1;
                let before_expiry = slot
                    .expires_at_tick
                    .saturating_sub(1)
                    .saturating_sub(slot.next_damage_tick)
                    / STATUS_TICK_INTERVAL
                    + 1;
                let intervals = due.min(before_expiry);
                damage = finite_add(
                    damage,
                    slot.damage_per_second
                        * (intervals as f64)
                        * (STATUS_TICK_INTERVAL as f64 / 60.0),
                );
                slot.next_damage_tick = slot
                    .next_damage_tick
                    .saturating_add(intervals.saturating_mul(STATUS_TICK_INTERVAL));
            }
            if tick >= slot.expires_at_tick {
                *slot = StatusSlot::default();
            }
        }
        damage
    }

    pub(crate) fn can_advance_to(&self, tick: u64) -> bool {
        self.last_processed_tick
            .is_none_or(|last_processed| tick > last_processed)
    }

    pub(crate) fn note_break(&mut self, tick: u64) {
        self.last_break_tick = Some(tick);
    }

    pub(crate) fn break_started_at(&self, tick: u64) -> bool {
        self.last_break_tick == Some(tick)
    }

    pub fn damage_multiplier(&self, kind: super::DamageKind, tick: u64) -> f64 {
        let mut multiplier = 1.0;
        if tick < self.superconduct_until
            && matches!(
                kind,
                super::DamageKind::Kinetic
                    | super::DamageKind::Radiant
                    | super::DamageKind::MainWeapon
            )
        {
            multiplier *= 1.35;
        }
        if tick < self.acid_exposed_until {
            multiplier *= f64::from(self.acid_damage_multiplier_permille.max(1_000)) / 1_000.0;
        }
        multiplier
    }

    pub fn healing_multiplier(&self, tick: u64) -> f64 {
        if tick < self.healing_reduced_until {
            f64::from(1_000_u16.saturating_sub(self.healing_reduction_permille)) / 1_000.0
        } else {
            1.0
        }
    }

    /// Extends a bounded healing-debuff window and keeps the strongest reduction.
    pub fn reduce_healing(&mut self, until_tick: u64, reduction_permille: u16) {
        if until_tick > self.healing_reduced_until {
            self.healing_reduced_until = until_tick;
        }
        self.healing_reduction_permille = self
            .healing_reduction_permille
            .max(reduction_permille.min(900));
    }

    /// Acid pools expose a target to every damage source for the authored window.
    pub fn expose_to_acid(&mut self, until_tick: u64, damage_multiplier_permille: u16) {
        self.acid_exposed_until = self.acid_exposed_until.max(until_tick);
        self.acid_damage_multiplier_permille = self
            .acid_damage_multiplier_permille
            .max(damage_multiplier_permille.clamp(1_000, 2_000));
    }

    pub fn reaction_ready_at(&self, kind: ReactionKind) -> u64 {
        self.reaction_ready_at[kind.index()]
    }

    pub fn hash_into(&self, mut write: impl FnMut(u64)) {
        for slot in self.slots {
            slot.hash_into(&mut write);
        }
        for ready_at in self.reaction_ready_at {
            write(ready_at);
        }
        write(self.superconduct_until);
        write(self.acid_exposed_until);
        write(u64::from(self.acid_damage_multiplier_permille));
        write(self.healing_reduced_until);
        write(u64::from(self.healing_reduction_permille));
        write(u64::from(self.last_processed_tick.is_some()));
        write(self.last_processed_tick.unwrap_or_default());
        write(u64::from(self.last_break_tick.is_some()));
        write(self.last_break_tick.unwrap_or_default());
    }

    fn apply_status(&mut self, application: StatusApplication, tick: u64) {
        let index = application.element.index();
        let duration = u64::from(application.duration_ticks);
        let expires_at_tick = tick.saturating_add(duration);
        let current = &mut self.slots[index];
        if !current.is_active(tick) {
            *current = StatusSlot {
                expires_at_tick,
                next_damage_tick: tick.saturating_add(STATUS_TICK_INTERVAL),
                damage_per_second: application.damage_per_second,
                stacks: 1,
            };
            return;
        }

        let existing_stack_count = current.stacks.max(1);
        let strongest = (current.damage_per_second / f64::from(existing_stack_count))
            .max(application.damage_per_second);
        let stacks = current
            .stacks
            .saturating_add(1)
            .min(MAX_STATUS_STACKS as u8);
        current.damage_per_second =
            finite_nonnegative(current.damage_per_second + application.damage_per_second)
                .min(strongest * f64::from(stacks))
                .min(MAX_STATUS_DPS);
        current.stacks = stacks;
        current.expires_at_tick = current.expires_at_tick.max(expires_at_tick);
    }
}

const REACTION_PAIRS: [(ReactionKind, Element, Element); 11] = [
    (
        ReactionKind::ThermalShatter,
        Element::Thermal,
        Element::Cryo,
    ),
    (
        ReactionKind::VolatileMeltdown,
        Element::Thermal,
        Element::Corrosive,
    ),
    (ReactionKind::Superconduct, Element::Cryo, Element::Volt),
    (
        ReactionKind::ElectroCorrosion,
        Element::Corrosive,
        Element::Volt,
    ),
    (
        ReactionKind::SingularitySpread,
        Element::Gravity,
        Element::Thermal,
    ),
    (
        ReactionKind::SingularitySpread,
        Element::Gravity,
        Element::Cryo,
    ),
    (
        ReactionKind::SingularitySpread,
        Element::Gravity,
        Element::Corrosive,
    ),
    (
        ReactionKind::SingularitySpread,
        Element::Gravity,
        Element::Volt,
    ),
    (
        ReactionKind::SingularitySpread,
        Element::Gravity,
        Element::Radiant,
    ),
    (
        ReactionKind::RadiantOvercharge,
        Element::Radiant,
        Element::Volt,
    ),
    (
        ReactionKind::RadiantOvercharge,
        Element::Radiant,
        Element::Thermal,
    ),
];

fn pair_was_just_completed(
    first: Element,
    second: Element,
    applied: Element,
    active: &[bool; 6],
) -> bool {
    let partner = if applied == first {
        second
    } else if applied == second {
        first
    } else {
        return false;
    };
    active[partner.index()]
}

fn remaining_dot_damage(snapshot: StatusSnapshot, tick: u64) -> f64 {
    [Element::Thermal, Element::Corrosive]
        .into_iter()
        .map(|element| {
            let slot = snapshot.slot(element);
            if slot.damage_per_second <= 0.0 || slot.next_damage_tick >= slot.expires_at_tick {
                return 0.0;
            }
            let start = slot.next_damage_tick.max(tick);
            let remaining = slot.expires_at_tick.saturating_sub(1).saturating_sub(start);
            let intervals = if start <= slot.expires_at_tick.saturating_sub(1) {
                remaining / STATUS_TICK_INTERVAL + 1
            } else {
                0
            };
            slot.damage_per_second * intervals as f64 * (STATUS_TICK_INTERVAL as f64 / 60.0)
        })
        .fold(0.0, finite_add)
}

fn sanitize_dps(value: f64) -> f64 {
    finite_nonnegative(value).min(MAX_STATUS_DPS)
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

fn finite_nonnegative(value: f64) -> f64 {
    if value.is_nan() || value.is_sign_negative() {
        0.0
    } else if value.is_infinite() {
        f64::MAX
    } else {
        value
    }
}

fn finite_add(left: f64, right: f64) -> f64 {
    finite_nonnegative(left + right)
}

#[cfg(test)]
mod tests {
    use super::{
        Element, ElementalStates, ReactionKind, StatusApplication, ELEMENTS,
        ELEMENT_REACTION_COOLDOWN_TICKS,
    };

    fn apply(states: &mut ElementalStates, element: Element, tick: u64) -> super::ReactionBatch {
        states.apply_with_hit(60.0, 100.0, 20.0, element, tick)
    }

    #[test]
    fn all_six_authored_reactions_have_their_specified_effects() {
        assert_eq!(ELEMENTS.map(Element::index), [0, 1, 2, 3, 4, 5]);
        assert_eq!(Element::Radiant.name(), "Radiant");
        let mut states = ElementalStates::default();
        apply(&mut states, Element::Cryo, 0);
        let shatter = apply(&mut states, Element::Thermal, 1).get(0).unwrap();
        assert_eq!(shatter.kind, ReactionKind::ThermalShatter);
        assert_eq!(shatter.instant_damage, 4.8);
        assert_eq!(shatter.stagger_damage, 10.0);

        let mut states = ElementalStates::default();
        states.apply_with_application(
            50.0,
            100.0,
            8.0,
            StatusApplication::new(Element::Thermal, 120, 30.0),
            0,
        );
        let meltdown = apply(&mut states, Element::Corrosive, 1).get(0).unwrap();
        assert_eq!(meltdown.kind, ReactionKind::VolatileMeltdown);
        assert_eq!(meltdown.radius, 88.0);
        assert!(meltdown.instant_damage > 0.0);
        assert_eq!(states.slot(Element::Thermal).stacks(), 0);
        assert_eq!(states.slot(Element::Corrosive).stacks(), 0);

        let mut states = ElementalStates::default();
        apply(&mut states, Element::Cryo, 0);
        let superconduct = apply(&mut states, Element::Volt, 1).get(0).unwrap();
        assert_eq!(superconduct.kind, ReactionKind::Superconduct);
        assert_eq!(superconduct.duration_ticks, 240);
        assert_eq!(
            states.damage_multiplier(super::super::DamageKind::MainWeapon, 2),
            1.35
        );

        let mut states = ElementalStates::default();
        apply(&mut states, Element::Corrosive, 0);
        let electro = apply(&mut states, Element::Volt, 1).get(0).unwrap();
        assert_eq!(electro.kind, ReactionKind::ElectroCorrosion);
        assert_eq!(electro.shield_damage, 60.0);
        assert_eq!(states.healing_multiplier(2), 0.5);

        let mut states = ElementalStates::default();
        apply(&mut states, Element::Gravity, 0);
        let spread = apply(&mut states, Element::Cryo, 1).get(0).unwrap();
        assert_eq!(spread.kind, ReactionKind::SingularitySpread);
        assert_eq!(spread.radius, 160.0);
        assert!(spread
            .status_snapshot()
            .unwrap()
            .is_active(Element::Gravity, 1));

        let mut states = ElementalStates::default();
        apply(&mut states, Element::Radiant, 0);
        let overcharge = apply(&mut states, Element::Volt, 1).get(0).unwrap();
        assert_eq!(overcharge.kind, ReactionKind::RadiantOvercharge);
        assert_eq!(overcharge.overdrive_charge_basis_points, 600);
        assert_eq!(overcharge.piercing_wave_damage, 20.0);

        let mut states = ElementalStates::default();
        apply(&mut states, Element::Gravity, 0);
        assert_eq!(
            apply(&mut states, Element::Radiant, 1).get(0).unwrap().kind,
            ReactionKind::SingularitySpread
        );
    }

    #[test]
    fn independent_element_slots_overlap_and_expire_at_their_own_ticks() {
        let mut states = ElementalStates::default();
        states.apply_with_application(
            100.0,
            100.0,
            0.0,
            StatusApplication::new(Element::Thermal, 12, 10.0),
            4,
        );
        states.apply_with_application(
            100.0,
            100.0,
            0.0,
            StatusApplication::new(Element::Cryo, 30, 0.0),
            8,
        );
        assert!(states.is_active(Element::Thermal, 15));
        assert!(states.is_active(Element::Cryo, 15));
        assert!(!states.is_active(Element::Thermal, 16));
        assert!(states.is_active(Element::Cryo, 16));
    }

    #[test]
    fn repeated_status_applications_extend_and_stack_with_a_fixed_cap() {
        let mut states = ElementalStates::default();
        let application = StatusApplication::new(Element::Thermal, 30, 10.0);
        states.apply_with_application(100.0, 100.0, 0.0, application, 0);
        states.apply_with_application(100.0, 100.0, 0.0, application, 12);
        states.apply_with_application(100.0, 100.0, 0.0, application, 14);
        let slot = states.slot(Element::Thermal);
        assert_eq!(slot.damage_per_second(), 30.0);
        assert_eq!(slot.stacks(), 3);
        assert_eq!(slot.expires_at_tick(), 44);

        states.apply_with_application(100.0, 100.0, 0.0, application, 16);
        states.apply_with_application(100.0, 100.0, 0.0, application, 18);
        states.apply_with_application(100.0, 100.0, 0.0, application, 20);
        let slot = states.slot(Element::Thermal);
        assert_eq!(slot.stacks(), 5);
        assert_eq!(slot.damage_per_second(), 50.0);
        assert_eq!(
            slot.damage_per_second() / f64::from(slot.stacks()),
            application.damage_per_second()
        );

        states.apply_with_application(100.0, 100.0, 0.0, application, 22);
        let slot = states.slot(Element::Thermal);
        assert_eq!(slot.stacks(), 5);
        assert_eq!(slot.damage_per_second(), 50.0);
    }

    #[test]
    fn periodic_damage_advances_in_six_tick_batches_and_stops_on_expiry() {
        let mut states = ElementalStates::default();
        states.apply_with_application(
            100.0,
            100.0,
            0.0,
            StatusApplication::new(Element::Thermal, 20, 60.0),
            0,
        );
        assert_eq!(states.tick(5), 0.0);
        assert_eq!(states.tick(6), 6.0);
        assert_eq!(states.tick(6), 0.0);
        assert_eq!(states.tick(18), 12.0);
        assert_eq!(states.tick(20), 0.0);
        assert!(!states.is_active(Element::Thermal, 20));
    }

    #[test]
    fn reaction_cooldowns_are_per_kind_and_allow_retrigger_after_seventy_two_ticks() {
        let mut states = ElementalStates::default();
        apply(&mut states, Element::Cryo, 0);
        assert_eq!(apply(&mut states, Element::Thermal, 1).len(), 1);
        assert!(apply(&mut states, Element::Thermal, 2).is_empty());
        assert!(apply(&mut states, Element::Thermal, 72).is_empty());
        assert_eq!(
            apply(&mut states, Element::Thermal, 73)
                .get(0)
                .unwrap()
                .kind,
            ReactionKind::ThermalShatter
        );
        assert_eq!(
            states.reaction_ready_at(ReactionKind::ThermalShatter),
            73 + ELEMENT_REACTION_COOLDOWN_TICKS
        );
        let mut combined = ElementalStates::default();
        for element in [
            Element::Cryo,
            Element::Corrosive,
            Element::Gravity,
            Element::Radiant,
        ] {
            let mut source = ElementalStates::default();
            apply(&mut source, element, 0);
            combined.inherit_statuses(source.snapshot(), 0);
        }
        let reactions = apply(&mut combined, Element::Thermal, 1);
        assert_eq!(reactions.len(), 4);
        assert_eq!(reactions.get(0).unwrap().kind, ReactionKind::ThermalShatter);
        assert_eq!(
            reactions.get(1).unwrap().kind,
            ReactionKind::VolatileMeltdown
        );
        assert_eq!(
            reactions.get(2).unwrap().kind,
            ReactionKind::SingularitySpread
        );
        assert_eq!(
            reactions.get(3).unwrap().kind,
            ReactionKind::RadiantOvercharge
        );

        let mut destination = ElementalStates::default();
        let source = ElementalStates::default();
        destination.inherit_statuses(combined.snapshot(), 20);
        let mut inherited_hash = Vec::new();
        let mut source_hash = Vec::new();
        destination.hash_into(|word| inherited_hash.push(word));
        source.hash_into(|word| source_hash.push(word));
        assert_ne!(inherited_hash, source_hash);
    }

    #[test]
    fn nan_infinite_negative_and_zero_duration_inputs_are_sanitized() {
        let mut states = ElementalStates::default();
        let bad = StatusApplication::new(Element::Volt, 10, f64::NAN);
        states.apply_with_application(100.0, 100.0, 0.0, bad, 0);
        assert_eq!(states.slot(Element::Volt).damage_per_second(), 0.0);
        assert!(states
            .apply_with_application(
                100.0,
                100.0,
                10.0,
                StatusApplication::new(Element::Cryo, 0, f64::INFINITY),
                1
            )
            .is_empty());
        states.apply_with_application(
            100.0,
            100.0,
            0.0,
            StatusApplication::new(Element::Thermal, u32::MAX, f64::INFINITY),
            2,
        );
        assert_eq!(states.slot(Element::Thermal).remaining_ticks(2), 36_000);
        assert_eq!(states.slot(Element::Thermal).damage_per_second(), 1.0e12);
        assert!(states.tick(u64::MAX).is_finite());
        assert_eq!(states.slot(Element::Thermal).damage_per_second(), 0.0);
    }
}
