use starsweep_boss::patterns::PatternEmitter;
use starsweep_boss::scheduler::{
    BossInstance, CancellationReason, SkillCandidate, SkillClass, MAX_ACTIVE_BOSSES,
    MAX_SKILL_CANDIDATES,
};
use starsweep_boss::{
    BossAbility, BossCommand, BossEvent, BossFrame, BossPhase, BossRuntime, BossSummonRank,
    PatternKind,
};
use starsweep_combat::{
    fusion_for, fusion_spec, tick_weapon, AreaKind, FieldKind, FusionEffect, FusionId, WeaponEvent,
    WeaponFrame, WeaponState, WeaponTarget, WEAPON_POWER_MAX, WEAPON_RATE_MAX,
};
use starsweep_combat::{
    DamageKind, DamagePacket, Element, GrazeContact, GrazeRing, MainRateMilestone, ReactionKind,
    ShipCombat, StatusApplication, GRAZE_RING_EXTRA_RADIUS,
};
use starsweep_director::{
    DirectorEvent, DirectorFrame, DirectorState, RunMode, SpawnDirector, SpawnKind, SpawnRequest,
    TickEvents,
};
use starsweep_grid::{Aabb, SpatialHashGrid, CELL_SIZE, GRID_COLS, GRID_ROWS};
use starsweep_math::GameRng;

use crate::collision::{circle_contact_time, swept_bounds, ProjectileVirusGrid};
use crate::entities::{ShipPool, ShipSpec, VirusPool, VirusSpec, MAX_SHIPS, MAX_VIRUSES};
use crate::events::{FxBuffer, FxEvent, FxKind};
use crate::hash::StateHasher;
use crate::ordnance::{
    EnemyOrbPool, EnemyOrbSpec, ProjectilePool, ProjectileSpec, MAX_PROJECTILES,
};
use crate::virus_behavior::{
    profile_for, species_index, step_ability, AbilityKind, AbilityPhaseState, ProjectilePattern,
    VirusAbilityInput, VirusAbilityOutput, VirusAbilityProfile,
};
use crate::{
    EnemyRank, EntityId, FrameInput, SpawnError, Vec2, VirusView, ARENA_H, ARENA_W, DT,
    MAX_ENEMY_ORBS,
};
use starsweep_content::{
    boss_spec, virus_spec, weapon_spec, BossId, FormationId, VirusId, VirusRole, WeaponId,
};

#[cfg(feature = "bench-profile")]
static BENCH_PROFILE_NS: [std::sync::atomic::AtomicU64; 8] = [
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
];

#[cfg(feature = "bench-profile")]
static BENCH_PROJECTILE_PROFILE: [std::sync::atomic::AtomicU64; 9] = [
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
];

#[path = "boss_encounter.rs"]
pub(crate) mod boss_encounter;
use boss_encounter::BossEncounters;

fn virus_element(species: VirusId) -> Option<Element> {
    match species {
        VirusId::Spore | VirusId::Berserk | VirusId::Explode => Some(Element::Thermal),
        VirusId::Slow | VirusId::Frost => Some(Element::Cryo),
        VirusId::Vampire => Some(Element::Corrosive),
        VirusId::Magnet | VirusId::Summoner => Some(Element::Volt),
        VirusId::Ghost | VirusId::Shield => Some(Element::Radiant),
        _ => None,
    }
}

fn director_threat_weight(role: VirusRole) -> u8 {
    match role {
        VirusRole::Baseline => 1,
        VirusRole::Assault => 2,
        VirusRole::Control
        | VirusRole::Breeder
        | VirusRole::Hazard
        | VirusRole::Support
        | VirusRole::Phase => 3,
    }
}

fn boss_spec_for_virus(species: VirusId) -> Option<BossId> {
    starsweep_content::BOSS_SPECS
        .iter()
        .find(|spec| spec.virus == species)
        .map(|spec| spec.id)
}

fn boss_instance_owner(instance: BossInstance) -> EntityId {
    EntityId {
        index: instance.instance_id as u16,
        generation: (instance.instance_id >> 16) as u16,
    }
}

fn combine_move_speed_permille(passive: u16, temporary: u16) -> u16 {
    let combined = u32::from(passive) * u32::from(temporary) / 1_000;
    combined.min(u32::from(u16::MAX)) as u16
}

fn effect_variant(effect: starsweep_boss::PartEffect) -> u8 {
    match effect {
        starsweep_boss::PartEffect::ReduceSpeed { .. } => 0,
        starsweep_boss::PartEffect::DisablePattern { .. } => 1,
        starsweep_boss::PartEffect::DisableHealing => 2,
        starsweep_boss::PartEffect::DisableSummons => 3,
        starsweep_boss::PartEffect::OpenWeakPoint { .. } => 4,
        starsweep_boss::PartEffect::ReduceHazardRadius { .. } => 5,
    }
}

/// Conservative bounds for a circle moving along a segment. Coordinates are
/// promoted before expansion so the broadphase cannot round a tangent contact
/// inward; overlapping boxes still go through the exact swept-circle test.
#[derive(Clone, Copy)]
struct SweptCircleAabb {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

impl SweptCircleAabb {
    fn new(start: Vec2, end: Vec2, radius: f32, extra_radius: f32) -> Self {
        let padding = f64::from(radius.max(0.0)) + f64::from(extra_radius.max(0.0));
        let start_x = f64::from(start.x);
        let start_y = f64::from(start.y);
        let end_x = f64::from(end.x);
        let end_y = f64::from(end.y);
        Self {
            min_x: start_x.min(end_x) - padding,
            min_y: start_y.min(end_y) - padding,
            max_x: start_x.max(end_x) + padding,
            max_y: start_y.max(end_y) + padding,
        }
    }

    fn overlaps(self, other: Self) -> bool {
        self.min_x <= other.max_x
            && self.max_x >= other.min_x
            && self.min_y <= other.max_y
            && self.max_y >= other.min_y
    }

    fn union(self, other: Self) -> Self {
        Self {
            min_x: self.min_x.min(other.min_x),
            min_y: self.min_y.min(other.min_y),
            max_x: self.max_x.max(other.max_x),
            max_y: self.max_y.max(other.max_y),
        }
    }
}

fn segments_intersect(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
    fn cross(left: Vec2, right: Vec2) -> f32 {
        left.x * right.y - left.y * right.x
    }
    let ab = b - a;
    let cd = d - c;
    let denominator = cross(ab, cd);
    if denominator.abs() <= 1.0e-6 {
        return false;
    }
    let ac = c - a;
    let along_ab = cross(ac, cd) / denominator;
    let along_cd = cross(ac, ab) / denominator;
    (0.0..=1.0).contains(&along_ab) && (0.0..=1.0).contains(&along_cd)
}

fn hash_weapon_event(hash: &mut StateHasher, event: WeaponEvent) {
    hash.bytes(&[event.weapon() as u8]);
    match event {
        WeaponEvent::Projectile {
            owner,
            position,
            velocity,
            radius,
            damage,
            element,
            penetration,
            wall_bounces,
            homing_turn_permille,
            lifespan_ticks,
            ricochet_split_every,
            ricochet_child_damage_permille,
            momentum_refraction,
            impact_cluster,
            lightning_on_kill,
            ..
        } => {
            hash.bytes(&[
                0,
                owner,
                penetration,
                ricochet_split_every,
                element.map_or(u8::MAX, |e| e as u8),
            ]);
            hash.point(position);
            hash.point(velocity);
            hash.scalar(radius);
            hash.real(damage);
            hash.bytes(&homing_turn_permille.to_le_bytes());
            hash.word(u64::from(wall_bounces.unwrap_or(u16::MAX)));
            hash.word(u64::from(lifespan_ticks.unwrap_or(u32::MAX)));
            hash.bytes(&ricochet_child_damage_permille.to_le_bytes());
            hash.bytes(&[
                u8::from(momentum_refraction),
                u8::from(impact_cluster),
                u8::from(lightning_on_kill),
            ]);
        }
        WeaponEvent::Beam {
            owner,
            start,
            end,
            width,
            damage,
            element,
            penetration,
            ..
        } => {
            hash.bytes(&[1, owner, penetration, element.map_or(u8::MAX, |e| e as u8)]);
            hash.point(start);
            hash.point(end);
            hash.scalar(width);
            hash.real(damage);
        }
        WeaponEvent::Area {
            owner,
            kind,
            center,
            aim,
            radius,
            damage,
            element,
            duration_ticks,
            stagger,
            ..
        } => {
            hash.bytes(&[2, owner, kind as u8, element.map_or(u8::MAX, |e| e as u8)]);
            hash.point(center);
            hash.point(aim);
            hash.scalar(radius);
            hash.real(damage);
            hash.bytes(&duration_ticks.to_le_bytes());
            hash.real(stagger);
        }
        WeaponEvent::DelayedArea {
            owner,
            delay_ticks,
            kind,
            center,
            aim,
            radius,
            damage,
            element,
            duration_ticks,
            stagger,
            ..
        } => {
            hash.bytes(&[7, owner, kind as u8, element.map_or(u8::MAX, |e| e as u8)]);
            hash.bytes(&delay_ticks.to_le_bytes());
            hash.point(center);
            hash.point(aim);
            hash.scalar(radius);
            hash.real(damage);
            hash.bytes(&duration_ticks.to_le_bytes());
            hash.real(stagger);
        }
        WeaponEvent::Field {
            owner,
            kind,
            start,
            end,
            radius,
            duration_ticks,
            magnitude_permille,
            element,
            ..
        } => {
            hash.bytes(&[3, owner, kind as u8, element.map_or(u8::MAX, |e| e as u8)]);
            hash.point(start);
            hash.point(end);
            hash.scalar(radius);
            hash.bytes(&duration_ticks.to_le_bytes());
            hash.bytes(&magnitude_permille.to_le_bytes());
        }
        WeaponEvent::Shield {
            owner,
            center,
            radius,
            block_charges,
            damage,
            element,
            ..
        } => {
            hash.bytes(&[
                4,
                owner,
                block_charges,
                element.map_or(u8::MAX, |e| e as u8),
            ]);
            hash.point(center);
            hash.scalar(radius);
            hash.real(damage);
        }
        WeaponEvent::Nuke {
            owner,
            target,
            radius,
            damage,
            stagger,
            squad_slot,
            ..
        } => {
            hash.bytes(&[5, owner, squad_slot]);
            hash.point(target);
            hash.scalar(radius);
            hash.real(damage);
            hash.real(stagger);
        }
        WeaponEvent::Fusion {
            id,
            owner,
            center,
            target,
            damage,
            radius,
            duration_ticks,
        } => {
            hash.bytes(&[6, owner, id as u8]);
            hash.point(center);
            hash.point(target);
            hash.real(damage);
            hash.scalar(radius);
            hash.bytes(&duration_ticks.to_le_bytes());
        }
    }
}

fn roguelike_weapon_class(weapon: WeaponId) -> starsweep_roguelike::WeaponClass {
    use starsweep_roguelike::WeaponClass;
    match weapon {
        WeaponId::W01Ricochet => WeaponClass::Ricochet,
        WeaponId::W02Flame
        | WeaponId::W04HomingMissile
        | WeaponId::W09Acid
        | WeaponId::W13Swarm => WeaponClass::Explosive,
        WeaponId::W03Laser | WeaponId::W16ChainLightning | WeaponId::W17Blade => {
            WeaponClass::Energy
        }
        WeaponId::W05Drones | WeaponId::W06Vanguard | WeaponId::W11Inferno => {
            WeaponClass::Precision
        }
        WeaponId::W07BoostLine
        | WeaponId::W08Saw
        | WeaponId::W10TimeField
        | WeaponId::W12Bubble
        | WeaponId::W14BlackHole
        | WeaponId::W15HolyWard
        | WeaponId::W18Nuke => WeaponClass::Kinetic,
    }
}

fn apply_hook_to_weapon_event(
    event: &mut WeaponEvent,
    hook: starsweep_roguelike::HookOutcome,
    critical: bool,
) {
    use starsweep_roguelike::{MAX_CRIT_DAMAGE_PERMILLE, MAX_DAMAGE_PERMILLE};
    let damage_multiplier =
        f64::from(hook.damage_permille.clamp(100, MAX_DAMAGE_PERMILLE)) / 1_000.0;
    let critical_multiplier = if critical {
        f64::from(hook.crit_damage_permille.min(MAX_CRIT_DAMAGE_PERMILLE)) / 1_000.0
    } else {
        1.0
    };
    let damage_multiplier = damage_multiplier * critical_multiplier;
    match event {
        WeaponEvent::Projectile {
            damage,
            penetration,
            ..
        } => {
            *damage *= damage_multiplier;
            *penetration = penetration.saturating_add(hook.pierce);
        }
        WeaponEvent::Beam {
            damage,
            width,
            penetration,
            ..
        } => {
            *damage *= damage_multiplier;
            *width *= f32::from(hook.area_radius_permille) / 1_000.0;
            *penetration = penetration.saturating_add(hook.pierce);
        }
        WeaponEvent::Area {
            damage,
            radius,
            stagger,
            ..
        } => {
            *damage *= damage_multiplier;
            *stagger *= damage_multiplier;
            *radius *= f32::from(hook.area_radius_permille) / 1_000.0;
        }
        WeaponEvent::DelayedArea {
            damage,
            radius,
            stagger,
            ..
        } => {
            *damage *= damage_multiplier;
            *stagger *= damage_multiplier;
            *radius *= f32::from(hook.area_radius_permille) / 1_000.0;
        }
        WeaponEvent::Field {
            radius,
            duration_ticks,
            magnitude_permille,
            ..
        } => {
            *radius *= f32::from(hook.area_radius_permille) / 1_000.0;
            *duration_ticks =
                ((u32::from(*duration_ticks) * u32::from(hook.status_duration_permille)) / 1_000)
                    .min(u32::from(u16::MAX)) as u16;
            *magnitude_permille =
                ((u32::from(*magnitude_permille) * u32::from(hook.damage_permille)) / 1_000)
                    .min(4_000) as u16;
        }
        WeaponEvent::Shield { damage, radius, .. } => {
            *damage *= damage_multiplier;
            *radius *= f32::from(hook.area_radius_permille) / 1_000.0;
        }
        WeaponEvent::Nuke {
            damage,
            radius,
            stagger,
            ..
        } => {
            *damage *= damage_multiplier;
            *stagger *= damage_multiplier;
            *radius *= f32::from(hook.area_radius_permille) / 1_000.0;
        }
        WeaponEvent::Fusion { damage, radius, .. } => {
            *damage *= damage_multiplier;
            *radius *= f32::from(hook.area_radius_permille) / 1_000.0;
        }
    }
}

fn crit_chance_with_combat_bonuses(
    base_chance_permille: u16,
    combo_bonus_basis_points: u16,
    overdrive_multiplier_basis_points: u16,
) -> u16 {
    let combo_bonus_permille = u32::from(combo_bonus_basis_points) / 10;
    let chance_with_combo = u32::from(base_chance_permille).saturating_add(combo_bonus_permille);
    let chance_with_overdrive =
        chance_with_combo.saturating_mul(u32::from(overdrive_multiplier_basis_points)) / 10_000;
    chance_with_overdrive.min(1_000) as u16
}

const HIT_COOLDOWN_TICKS: u32 = 6;
const SHIP_INVINCIBLE_TICKS: u16 = 90;
const MAX_DEATH_SPELLS: usize = 128;
const MAX_ACTIVE_WEAPON_EFFECTS: usize = 128;
const TIME_FIELD_SHATTER_DAMAGE_SCALE: f64 = 0.35;
const BOOST_REFRACTION_CHILD_DAMAGE_RATIO: f64 = 0.4;
const MAX_SPORE_CLOUDS: usize = 48;
const RESONANCE_CELLS: usize = GRID_COLS * GRID_ROWS;
const SHIELD_ARC_DIRECTIONS: [Vec2; 16] = [
    Vec2::new(1.0, 0.0),
    Vec2::new(0.923_879_5, 0.382_683_43),
    Vec2::new(0.707_106_77, 0.707_106_77),
    Vec2::new(0.382_683_43, 0.923_879_5),
    Vec2::new(0.0, 1.0),
    Vec2::new(-0.382_683_43, 0.923_879_5),
    Vec2::new(-0.707_106_77, 0.707_106_77),
    Vec2::new(-0.923_879_5, 0.382_683_43),
    Vec2::new(-1.0, 0.0),
    Vec2::new(-0.923_879_5, -0.382_683_43),
    Vec2::new(-0.707_106_77, -0.707_106_77),
    Vec2::new(-0.382_683_43, -0.923_879_5),
    Vec2::new(0.0, -1.0),
    Vec2::new(0.382_683_43, -0.923_879_5),
    Vec2::new(0.707_106_77, -0.707_106_77),
    Vec2::new(0.923_879_5, -0.382_683_43),
];

#[derive(Clone, Copy, Debug)]
enum ProjectileTarget {
    Body(EntityId),
    BossPart { boss: EntityId, part: u8 },
}

impl ProjectileTarget {
    fn entity_id(self) -> EntityId {
        match self {
            Self::Body(id) => id,
            Self::BossPart { boss, .. } => boss,
        }
    }

    fn stamp_index(self, part_slot: usize) -> usize {
        usize::from(self.entity_id().index) * (MAX_BOSS_PARTS + 1) + part_slot
    }
}

#[derive(Clone, Copy)]
struct ProjectileContactCandidate {
    time: f32,
    order: u16,
    target: ProjectileTarget,
}

const MAX_BOSS_PARTS: usize = 4;
const MAX_CONTACT_CANDIDATES: usize = MAX_VIRUSES + MAX_ACTIVE_BOSSES * MAX_BOSS_PARTS;
const CONTACT_STAMP_SLOTS: usize = MAX_VIRUSES * (MAX_BOSS_PARTS + 1);

struct ProjectileContactCollector<'a> {
    candidates: &'a mut [Option<ProjectileContactCandidate>; MAX_CONTACT_CANDIDATES],
    candidate_stamps: &'a mut [u32; CONTACT_STAMP_SLOTS],
    current_stamp: u32,
    count: usize,
}

impl<'a> ProjectileContactCollector<'a> {
    fn new(
        candidates: &'a mut [Option<ProjectileContactCandidate>; MAX_CONTACT_CANDIDATES],
        candidate_stamps: &'a mut [u32; CONTACT_STAMP_SLOTS],
        current_stamp: u32,
    ) -> Self {
        Self {
            candidates,
            candidate_stamps,
            current_stamp,
            count: 0,
        }
    }

    /// Insert a target that the caller has already confirmed is unseen.
    ///
    /// Contact collection checks `contains` before doing the narrow phase, so
    /// every successful path to this method is unique for this projectile.
    /// Keeping the duplicate handling out of this hot insertion path avoids a
    /// second stamp-table read per contact without changing ordering.
    fn record_unseen(&mut self, target: ProjectileTarget, part_slot: usize, time: f32) {
        let stamp_index = target.stamp_index(part_slot);
        debug_assert_ne!(self.candidate_stamps[stamp_index], self.current_stamp);

        let candidate_index = self.count;
        self.candidate_stamps[stamp_index] = self.current_stamp;
        self.candidates[candidate_index] = Some(ProjectileContactCandidate {
            time,
            order: candidate_index as u16,
            target,
        });
        self.count += 1;
    }

    fn contains(&self, target: ProjectileTarget, part_slot: usize) -> bool {
        self.candidate_stamps[target.stamp_index(part_slot)] == self.current_stamp
    }

    fn count(&self) -> usize {
        self.count
    }
}

fn projectile_contact_precedes(
    left: ProjectileContactCandidate,
    right: ProjectileContactCandidate,
) -> bool {
    left.time
        .total_cmp(&right.time)
        .then_with(|| left.order.cmp(&right.order))
        .is_lt()
}

fn sift_projectile_contact_heap_down(
    heap: &mut [Option<ProjectileContactCandidate>],
    heap_len: usize,
    mut root: usize,
) {
    loop {
        let left = root * 2 + 1;
        if left >= heap_len {
            break;
        }
        let right = left + 1;
        let child = if right < heap_len
            && projectile_contact_precedes(
                heap[right].expect("candidate heap prefix is populated"),
                heap[left].expect("candidate heap prefix is populated"),
            ) {
            right
        } else {
            left
        };
        if !projectile_contact_precedes(
            heap[child].expect("candidate heap prefix is populated"),
            heap[root].expect("candidate heap prefix is populated"),
        ) {
            break;
        }
        heap.swap(root, child);
        root = child;
    }
}

fn heapify_projectile_contacts(heap: &mut [Option<ProjectileContactCandidate>], heap_len: usize) {
    for root in (0..heap_len / 2).rev() {
        sift_projectile_contact_heap_down(heap, heap_len, root);
    }
}

fn pop_projectile_contact(
    heap: &mut [Option<ProjectileContactCandidate>],
    heap_len: &mut usize,
) -> Option<ProjectileContactCandidate> {
    if *heap_len == 0 {
        return None;
    }
    let minimum = heap[0].take();
    *heap_len -= 1;
    if *heap_len > 0 {
        heap[0] = heap[*heap_len].take();
        sift_projectile_contact_heap_down(heap, *heap_len, 0);
    }
    minimum
}

#[derive(Clone, Copy)]
struct ActiveWeaponEffect {
    event: WeaponEvent,
    expires_at: u64,
    next_damage_at: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct TimeFieldTargetDamage {
    generation: u16,
    damage: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct NukeDamageBudget {
    owner: Option<EntityId>,
    remaining_health_damage: f64,
}

#[derive(Clone, Copy)]
struct WeaponArea {
    owner: u8,
    kind: AreaKind,
    center: Vec2,
    aim: Vec2,
    radius: f32,
    damage: f64,
    element: Option<Element>,
    stagger: f64,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DeathSpellKind {
    Explosion,
    Infection,
    Implosion,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct DeathSpell {
    kind: DeathSpellKind,
    position: Vec2,
    ticks_left: u16,
    radius: f32,
    damage: f64,
    split_level: u8,
    offspring_count: u8,
    owner_slot: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SporeCloudView {
    pub position: Vec2,
    pub radius: f32,
    pub expires_at_tick: u64,
    pub owner: EntityId,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SporeCloud {
    view: SporeCloudView,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TickResult {
    pub tick: u64,
    pub simulated: bool,
    pub defeated: bool,
    pub living_ships: usize,
    pub living_viruses: usize,
    pub live_projectiles: usize,
    pub live_enemy_orbs: usize,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CombatBuffKind {
    Power,
    Rate,
    PowerAndRate,
}

#[derive(Clone)]
pub struct SimWorld {
    tick: u64,
    seed: u32,
    game_rng: GameRng,
    ships: ShipPool,
    viruses: VirusPool,
    projectiles: ProjectilePool,
    enemy_orbs: EnemyOrbPool,
    virus_grid: SpatialHashGrid<MAX_VIRUSES>,
    projectile_virus_grid: ProjectileVirusGrid,
    ricochet_grid: SpatialHashGrid<MAX_PROJECTILES>,
    max_virus_motion: f32,
    virus_bounds_min: Vec2,
    virus_bounds_max: Vec2,
    fx: FxBuffer,
    ship_combat: Box<[ShipCombat]>,
    weapon_ids: Box<[[Option<WeaponId>; 2]; MAX_SHIPS]>,
    weapon_states: Box<[[WeaponState; 2]; MAX_SHIPS]>,
    weapon_evolved: Box<[[bool; 2]; MAX_SHIPS]>,
    weapon_fusions: Box<[Option<FusionId>; MAX_SHIPS]>,
    active_weapon_effects: Box<[Option<ActiveWeaponEffect>; MAX_ACTIVE_WEAPON_EFFECTS]>,
    time_field_target_damage: Box<[TimeFieldTargetDamage]>,
    projectile_contact_candidates:
        Box<[Option<ProjectileContactCandidate>; MAX_CONTACT_CANDIDATES]>,
    projectile_contact_stamps: Box<[u32; CONTACT_STAMP_SLOTS]>,
    projectile_contact_stamp: u32,
    boost_gate_generation: Box<[u16; MAX_PROJECTILES]>,
    boost_gate_expiry: Box<[u64; MAX_PROJECTILES]>,
    boost_gate_mask: Box<[u8; MAX_PROJECTILES]>,
    boost_gate_owner: Box<[u8; MAX_PROJECTILES]>,
    weapon_ward_charges: Box<[u8; MAX_SHIPS]>,
    swarm_mark_until: Box<[u64; MAX_VIRUSES]>,
    hunter_mark_until: Box<[u64; MAX_VIRUSES]>,
    tesla_hit_until: Box<[u64; MAX_VIRUSES]>,
    nuke_launched: bool,
    nuke_damage_budgets: Box<[NukeDamageBudget; MAX_VIRUSES]>,
    nuke_active_until: u64,
    roguelike_build: starsweep_roguelike::RoguelikeBuild,
    draft_offers: Option<[starsweep_roguelike::CardId; starsweep_roguelike::DRAFT_CHOICE_COUNT]>,
    graze_counts: Box<[u64]>,
    eliminations: u64,
    shots_fired: u64,
    credits: u64,
    score: u64,
    rerolls: u16,
    roguelike_move_speed_permille: Box<[u16; MAX_SHIPS]>,
    roguelike_move_speed_until: Box<[u64; MAX_SHIPS]>,
    death_spells: Box<[Option<DeathSpell>; MAX_DEATH_SPELLS]>,
    resonance_ready_at: Box<[u64; RESONANCE_CELLS]>,
    spore_clouds: Box<[Option<SporeCloud>; MAX_SPORE_CLOUDS]>,
    active_spore_clouds: usize,
    spore_cloud_grid: SpatialHashGrid<MAX_SPORE_CLOUDS>,
    spore_cloud_grid_max_radius: f32,
    director: Option<SpawnDirector>,
    run_mode: Option<RunMode>,
    director_events: Option<TickEvents>,
    bosses: BossEncounters,
}

impl SimWorld {
    pub fn new(seed: u32) -> Self {
        Self::with_fx(seed, true)
    }

    pub fn with_fx(seed: u32, fx_enabled: bool) -> Self {
        Self {
            tick: 0,
            seed,
            game_rng: GameRng::new(seed),
            ships: ShipPool::new(),
            viruses: VirusPool::new(),
            projectiles: ProjectilePool::new(),
            enemy_orbs: EnemyOrbPool::new(),
            virus_grid: SpatialHashGrid::new(),
            projectile_virus_grid: ProjectileVirusGrid::new(),
            ricochet_grid: SpatialHashGrid::new(),
            max_virus_motion: 0.0,
            virus_bounds_min: Vec2::ZERO,
            virus_bounds_max: Vec2::ZERO,
            fx: FxBuffer::new(fx_enabled),
            ship_combat: vec![ShipCombat::default(); MAX_SHIPS].into_boxed_slice(),
            weapon_ids: Box::new([[None; 2]; MAX_SHIPS]),
            weapon_states: Box::new([[WeaponState::default(); 2]; MAX_SHIPS]),
            weapon_evolved: Box::new([[false; 2]; MAX_SHIPS]),
            weapon_fusions: Box::new([None; MAX_SHIPS]),
            active_weapon_effects: Box::new([None; MAX_ACTIVE_WEAPON_EFFECTS]),
            time_field_target_damage: vec![
                TimeFieldTargetDamage::default();
                MAX_ACTIVE_WEAPON_EFFECTS * MAX_VIRUSES
            ]
            .into_boxed_slice(),
            projectile_contact_candidates: Box::new([None; MAX_CONTACT_CANDIDATES]),
            projectile_contact_stamps: Box::new([0; CONTACT_STAMP_SLOTS]),
            projectile_contact_stamp: 0,
            boost_gate_generation: Box::new([u16::MAX; MAX_PROJECTILES]),
            boost_gate_expiry: Box::new([0; MAX_PROJECTILES]),
            boost_gate_mask: Box::new([0; MAX_PROJECTILES]),
            boost_gate_owner: Box::new([u8::MAX; MAX_PROJECTILES]),
            weapon_ward_charges: Box::new([0; MAX_SHIPS]),
            swarm_mark_until: Box::new([0; MAX_VIRUSES]),
            hunter_mark_until: Box::new([0; MAX_VIRUSES]),
            tesla_hit_until: Box::new([0; MAX_VIRUSES]),
            nuke_launched: false,
            nuke_damage_budgets: Box::new([NukeDamageBudget::default(); MAX_VIRUSES]),
            nuke_active_until: 0,
            roguelike_build: starsweep_roguelike::RoguelikeBuild::campaign(u64::from(seed)),
            draft_offers: None,
            graze_counts: vec![0; MAX_SHIPS].into_boxed_slice(),
            eliminations: 0,
            shots_fired: 0,
            credits: 0,
            score: 0,
            rerolls: 0,
            roguelike_move_speed_permille: Box::new([1_000; MAX_SHIPS]),
            roguelike_move_speed_until: Box::new([0; MAX_SHIPS]),
            death_spells: Box::new([None; MAX_DEATH_SPELLS]),
            resonance_ready_at: Box::new([0; RESONANCE_CELLS]),
            spore_clouds: Box::new([None; MAX_SPORE_CLOUDS]),
            active_spore_clouds: 0,
            spore_cloud_grid: SpatialHashGrid::new(),
            spore_cloud_grid_max_radius: 0.0,
            director: None,
            run_mode: None,
            director_events: None,
            bosses: BossEncounters::new(),
        }
    }

    /// Creates a campaign/endless/director-backed world while keeping the same simulation core.
    #[must_use]
    pub fn with_run_mode(seed: u32, mode: RunMode) -> Option<Self> {
        if !mode.is_valid() {
            return None;
        }
        let roguelike_build = match mode {
            RunMode::Endless { .. } => {
                starsweep_roguelike::RoguelikeBuild::endless(u64::from(seed))
            }
            _ => starsweep_roguelike::RoguelikeBuild::campaign(u64::from(seed)),
        };
        let level = match mode {
            RunMode::Campaign { level } => u16::try_from(level).ok()?,
            RunMode::Endless { tier, .. } => {
                let level = 301_u32.checked_add(tier.saturating_sub(1).checked_mul(25)?)?;
                u16::try_from(level).ok()?
            }
            RunMode::DailyChallenge { date_seed } => (date_seed % 300 + 1) as u16,
            RunMode::BossRush { .. } => 300,
        };
        let run_seed = match mode {
            RunMode::DailyChallenge { date_seed } => (u64::from(seed) ^ date_seed) as u32,
            RunMode::BossRush { difficulty } => seed ^ u32::from(difficulty).rotate_left(19),
            _ => seed,
        };
        let mut world = Self::new(run_seed);
        let director_seed = match mode {
            RunMode::DailyChallenge { date_seed } => date_seed,
            _ => u64::from(run_seed),
        };
        world.director = Some(SpawnDirector::with_seed(level, director_seed));
        world.run_mode = Some(mode);
        world.roguelike_build = roguelike_build;
        Some(world)
    }

    #[must_use]
    pub const fn run_mode(&self) -> Option<RunMode> {
        self.run_mode
    }

    #[must_use]
    pub fn director_state(&self) -> Option<DirectorState> {
        self.director.as_ref().map(SpawnDirector::snapshot)
    }

    #[must_use]
    pub fn director_events(&self) -> Option<&TickEvents> {
        self.director_events.as_ref()
    }

    pub const fn tick(&self) -> u64 {
        self.tick
    }

    pub fn seed(&self) -> u32 {
        self.seed
    }

    pub fn spawn_ship(&mut self, spec: ShipSpec) -> Result<EntityId, SpawnError> {
        let id = self.ships.spawn(spec)?;
        self.ship_combat[id.index()] = ShipCombat::default();
        self.graze_counts[id.index()] = 0;
        Ok(id)
    }

    pub fn spawn_virus(&mut self, spec: VirusSpec) -> Result<EntityId, SpawnError> {
        self.spawn_virus_with_script(spec, None)
    }

    fn spawn_boss(&mut self, boss: BossId, mut spec: VirusSpec) -> Result<EntityId, SpawnError> {
        let Some(definition) = boss_spec(boss) else {
            return Err(SpawnError::Invalid);
        };
        if definition.virus != spec.kind {
            return Err(SpawnError::Invalid);
        }
        spec.rank = EnemyRank::Boss;
        self.spawn_virus_with_script(spec, Some(boss))
    }

    /// Spawns an authored Boss with its phase script attached.
    /// Studio uses this to introduce a configured Boss lineup sequentially
    /// after each preceding Boss reaches its finisher.
    pub fn spawn_scripted_boss(
        &mut self,
        boss: BossId,
        spec: VirusSpec,
    ) -> Result<EntityId, SpawnError> {
        self.spawn_boss(boss, spec)
    }

    pub(crate) fn set_sandbox_boss_health(
        &mut self,
        id: EntityId,
        hit_points: f64,
        max_hit_points: f64,
    ) -> bool {
        if !self.viruses.slots.contains(id)
            || !self.bosses.has_index(id.index())
            || !hit_points.is_finite()
            || !max_hit_points.is_finite()
            || max_hit_points <= 0.0
            || hit_points <= 0.0
            || hit_points > max_hit_points
        {
            return false;
        }
        let index = id.index();
        self.viruses.hit_points[index] = hit_points;
        self.viruses.max_hit_points[index] = max_hit_points;
        true
    }

    fn spawn_virus_with_script(
        &mut self,
        spec: VirusSpec,
        boss: Option<BossId>,
    ) -> Result<EntityId, SpawnError> {
        if boss.is_some_and(|_| spec.rank != EnemyRank::Boss) {
            return Err(SpawnError::Invalid);
        }
        let id = self.viruses.spawn(spec)?;
        self.swarm_mark_until[id.index()] = 0;
        self.hunter_mark_until[id.index()] = 0;
        self.tesla_hit_until[id.index()] = 0;
        if let Some(duration) = spec.lifespan_ticks {
            self.viruses.expires_at[id.index()] =
                Some(self.tick.saturating_add(u64::from(duration)));
        }
        if let Some(boss) = boss {
            if !self.bosses.register(id, boss) {
                self.viruses.slots.remove(id);
                return Err(SpawnError::Capacity);
            }
        }
        Ok(id)
    }

    fn retire_scripted_boss(&mut self, id: EntityId) {
        self.bosses.retire(id);
    }

    /// Boss HP reaching zero starts the authored finisher; the SoA row remains
    /// alive until the cinematic clock reaches its deterministic terminal tick.
    fn defer_boss_finisher(&mut self, id: EntityId, source_ship: u8) -> bool {
        if !self.viruses.slots.contains(id)
            || self.viruses.rank[id.index()] != EnemyRank::Boss
            || !self.bosses.has_index(id.index())
        {
            return false;
        }
        let in_finisher = self.bosses.runtime(id.index()).is_some_and(|runtime| {
            matches!(
                runtime.phase(),
                starsweep_boss::BossPhase::Finisher | starsweep_boss::BossPhase::Finished
            )
        });
        if in_finisher {
            return false;
        }
        self.viruses.hit_points[id.index()] = 0.0;
        self.bosses.set_finisher_owner(id, source_ship);
        true
    }

    fn spawn_virus_child(
        &mut self,
        spec: VirusSpec,
        parent: EntityId,
    ) -> Result<EntityId, SpawnError> {
        let id = self.viruses.spawn_with_parent(spec, Some(parent))?;
        self.swarm_mark_until[id.index()] = 0;
        self.hunter_mark_until[id.index()] = 0;
        let lifetime = self.viruses.expires_at[id.index()];
        self.viruses.expires_at[id.index()] =
            lifetime.map(|duration| self.tick.saturating_add(duration));
        if self.viruses.summon_gate[id.index()] {
            self.viruses.summon_armed_at[id.index()] = Some(self.tick.saturating_add(48));
        }
        self.viruses.ability[parent.index()].offspring_count = self.viruses.ability[parent.index()]
            .offspring_count
            .saturating_add(1);
        Ok(id)
    }

    fn remove_virus(&mut self, id: EntityId) -> bool {
        if !self.viruses.slots.contains(id) {
            return false;
        }
        self.spread_acid_pool_on_death(id);
        self.swarm_mark_until[id.index()] = 0;
        self.hunter_mark_until[id.index()] = 0;
        if self.viruses.rank[id.index()] == EnemyRank::Boss {
            self.retire_scripted_boss(id);
        }
        if self.viruses.kind[id.index()] == Some(VirusId::Normal) {
            for &slot in self.viruses.slots.indices() {
                let target = usize::from(slot);
                if self.viruses.ability[target].resonance_source == Some(id) {
                    self.viruses.ability[target].resonance_source = None;
                    self.viruses.ability[target].enraged_until_tick = 0;
                    self.viruses.ability[target].target_position = Vec2::ZERO;
                    self.viruses.damage_multiplier[target] = 1.0;
                    self.viruses.velocity[target] = self.viruses.base_velocity[target];
                }
            }
        }
        let parent = self.viruses.summon_parent[id.index()];
        if !self.viruses.slots.remove(id) {
            return false;
        }
        if let Some(parent) = parent.filter(|parent| self.viruses.slots.contains(*parent)) {
            let child_count = &mut self.viruses.ability[parent.index()].offspring_count;
            *child_count = child_count.saturating_sub(1);
        }
        true
    }

    fn spread_acid_pool_on_death(&mut self, id: EntityId) {
        let index = id.index();
        if !self.viruses.statuses[index].is_active(Element::Corrosive, self.tick) {
            return;
        }
        let position = self.viruses.current[index];
        let mut source = None;
        for active in self.active_weapon_effects.iter().flatten() {
            let WeaponEvent::Area {
                weapon: WeaponId::W09Acid,
                owner,
                kind: AreaKind::AcidPool,
                center,
                radius,
                damage,
                ..
            } = active.event
            else {
                continue;
            };
            let reach = radius + self.viruses.radius[index];
            if (position - center).length_squared() <= reach * reach {
                source = Some((owner, radius, damage, active.expires_at));
                break;
            }
        }
        let Some((owner, radius, damage, expires_at)) = source else {
            return;
        };
        let remaining = expires_at
            .saturating_sub(self.tick)
            .min(u64::from(u16::MAX));
        if remaining == 0 {
            return;
        }
        self.add_weapon_effect(WeaponEvent::Area {
            weapon: WeaponId::W09Acid,
            owner,
            kind: AreaKind::AcidPool,
            center: position,
            aim: Vec2::new(0.0, -1.0),
            radius: (radius * 0.6).clamp(24.0, 90.0),
            damage: damage * 0.65,
            element: Some(Element::Corrosive),
            duration_ticks: remaining.max(1) as u16,
            stagger: damage * 0.25,
        });
    }

    pub fn spawn_projectile(&mut self, spec: ProjectileSpec) -> Result<EntityId, SpawnError> {
        self.projectiles.spawn(spec, self.tick)
    }

    /// Visits active friendly projectiles using compact copied presentation data.
    pub fn for_each_projectile(&self, mut visit: impl FnMut(crate::ProjectileView)) {
        for &slot in self.projectiles.slots.indices() {
            let index = usize::from(slot);
            let shot = self.projectiles.shots[index];
            visit(crate::ProjectileView {
                previous_position: self.projectiles.previous[index],
                position: self.projectiles.current[index],
                velocity: self.projectiles.velocity[index],
                radius: self.projectiles.radius[index],
                owner: shot.owner,
                weapon_id: (shot.weapon_id != u8::MAX).then_some(shot.weapon_id),
                element: shot.element,
            });
        }
    }

    pub fn spawn_enemy_orb(&mut self, spec: EnemyOrbSpec) -> Result<EntityId, SpawnError> {
        self.enemy_orbs.spawn(spec, self.tick)
    }

    /// Visits active enemy projectiles for tactical perception.
    pub fn for_each_enemy_orb(&self, mut visit: impl FnMut(crate::EnemyOrbSpec)) {
        for &slot in self.enemy_orbs.slots.indices() {
            let index = usize::from(slot);
            visit(crate::EnemyOrbSpec {
                position: self.enemy_orbs.current[index],
                velocity: self.enemy_orbs.velocity[index],
                radius: self.enemy_orbs.radius[index],
                lifespan: None,
                damage: self.enemy_orbs.damage[index],
            });
        }
    }

    /// Returns the generation-safe entity handle at a live ship slot index.
    pub fn ship_id_at(&self, index: usize) -> Option<EntityId> {
        self.ships.slots.id_at(index)
    }

    /// Returns the generation-safe entity handle at a live virus slot index.
    pub fn virus_id_at(&self, index: usize) -> Option<EntityId> {
        self.viruses.slots.id_at(index)
    }

    pub fn ship(&self, id: EntityId) -> Option<crate::Ship> {
        self.ships.ship(id)
    }

    /// Visits every live ship without allocating an intermediate snapshot.
    pub fn for_each_ship(&self, mut visit: impl FnMut(crate::Ship)) {
        for &index in self.ships.slots.indices() {
            let id = self
                .ships
                .slots
                .id_at(usize::from(index))
                .expect("live ship slot has an ID");
            if let Some(ship) = self.ships.ship(id) {
                visit(ship);
            }
        }
    }

    pub fn virus(&self, id: EntityId) -> Option<VirusView> {
        self.viruses.view(id)
    }

    /// Visits every live virus without allocating an intermediate snapshot.
    pub fn for_each_virus(&self, mut visit: impl FnMut(VirusView)) {
        for &index in self.viruses.slots.indices() {
            let id = self
                .viruses
                .slots
                .id_at(usize::from(index))
                .expect("live virus slot has an ID");
            if let Some(virus) = self.viruses.view(id) {
                visit(virus);
            }
        }
    }

    /// Returns the live cinematic HUD snapshot for a registered Boss entity.
    #[must_use]
    pub fn boss_hud(&self, id: EntityId) -> Option<boss_encounter::BossHud> {
        if !self.bosses.has_index(id.index()) || self.bosses.owner(id.index()) != Some(id) {
            return None;
        }
        self.bosses.hud(
            id.index(),
            self.viruses.current[id.index()],
            self.viruses.radius[id.index()],
        )
    }

    /// Returns deterministic telegraph/active geometry for HUD and WebGL2 views.
    pub fn boss_attacks(&self) -> impl Iterator<Item = crate::BossAttackView> + '_ {
        self.bosses.attack_pool().views(self.tick)
    }

    /// Selects the two authored weapon slots for a ship and validates an
    /// optional cross-weapon fusion against the exact ordered pair.
    pub fn configure_weapon_loadout(
        &mut self,
        ship: EntityId,
        primary: WeaponId,
        support: Option<WeaponId>,
        evolved: [bool; 2],
    ) -> bool {
        if !self.ships.slots.contains(ship)
            || support == Some(primary)
            || support.is_some() && self.current_level() < 30
            || u32::from(weapon_spec(primary).unlock_level) > self.current_level()
            || support.is_some_and(|weapon| {
                u32::from(weapon_spec(weapon).unlock_level) > self.current_level()
            })
        {
            return false;
        }
        let fusion = support.and_then(|second| fusion_for(primary, second));
        self.weapon_ids[ship.index()] = [Some(primary), support];
        self.weapon_states[ship.index()] = [WeaponState::default(); 2];
        self.weapon_evolved[ship.index()] = evolved;
        self.weapon_fusions[ship.index()] = fusion;
        self.weapon_ward_charges[ship.index()] = 0;
        true
    }

    fn current_level(&self) -> u32 {
        if let Some(director) = self.director.as_ref() {
            return u32::from(director.level());
        }
        match self.run_mode {
            Some(RunMode::Campaign { level }) => level,
            Some(RunMode::Endless { tier, .. }) => {
                301_u32.saturating_add(tier.saturating_sub(1).saturating_mul(25))
            }
            Some(RunMode::DailyChallenge { date_seed }) => (date_seed % 300 + 1) as u32,
            Some(RunMode::BossRush { .. }) | None => 300,
        }
    }

    #[must_use]
    pub fn weapon_loadout(&self, ship: EntityId) -> Option<[Option<WeaponId>; 2]> {
        self.ships
            .slots
            .contains(ship)
            .then(|| self.weapon_ids[ship.index()])
    }

    /// Returns the authoritative active Boost Line fields and their expiry ticks.
    pub fn active_boost_line_fields(&self) -> impl Iterator<Item = (WeaponEvent, u64)> + '_ {
        self.active_weapon_effects
            .iter()
            .flatten()
            .filter_map(|active| {
                let WeaponEvent::Field {
                    weapon: WeaponId::W07BoostLine,
                    kind: FieldKind::BoostLine,
                    ..
                } = active.event
                else {
                    return None;
                };
                (active.expires_at > self.tick).then_some((active.event, active.expires_at))
            })
    }

    /// Returns the remaining cooldown ticks for each authored weapon slot.
    #[must_use]
    pub fn weapon_cooldowns(&self, ship: EntityId) -> Option<[u16; 2]> {
        self.ships
            .slots
            .contains(ship)
            .then(|| self.weapon_states[ship.index()].map(|state| state.cooldown_ticks))
    }

    pub fn upgrade_weapon_power(&mut self, ship: EntityId, amount: u16) -> Option<u16> {
        if !self.ships.slots.contains(ship) || amount == 0 {
            return None;
        }
        let level = &mut self.ships.wing_power_level[ship.index()];
        *level = level.saturating_add(amount).min(WEAPON_POWER_MAX);
        Some(*level)
    }

    pub fn upgrade_weapon_rate(&mut self, ship: EntityId, amount: u8) -> Option<u8> {
        if !self.ships.slots.contains(ship) || amount == 0 {
            return None;
        }
        let level = &mut self.ships.wing_rate_level[ship.index()];
        *level = level.saturating_add(amount).min(WEAPON_RATE_MAX);
        Some(*level)
    }

    pub fn equip_campaign_relic(
        &mut self,
        slot: usize,
        relic: starsweep_roguelike::RelicId,
    ) -> Result<(), starsweep_roguelike::BuildError> {
        self.roguelike_build.equip_campaign_relic(slot, relic)
    }

    pub fn unlock_campaign_relic_slots(
        &mut self,
        requested_capacity: u8,
    ) -> Result<u8, starsweep_roguelike::BuildError> {
        self.roguelike_build
            .unlock_campaign_relic_slots(requested_capacity)
    }

    pub fn acquire_endless_relic(
        &mut self,
        relic: starsweep_roguelike::RelicId,
        stacks: u8,
    ) -> Result<u8, starsweep_roguelike::BuildError> {
        self.roguelike_build.acquire_relic(relic, stacks)
    }

    #[must_use]
    pub fn next_roguelike_draft(
        &mut self,
    ) -> [starsweep_roguelike::CardId; starsweep_roguelike::DRAFT_CHOICE_COUNT] {
        let offers = self.roguelike_build.next_draft();
        self.draft_offers = Some(offers);
        offers
    }

    #[must_use]
    pub const fn roguelike_draft_offers(
        &self,
    ) -> Option<[starsweep_roguelike::CardId; starsweep_roguelike::DRAFT_CHOICE_COUNT]> {
        self.draft_offers
    }

    pub fn choose_roguelike_card(&mut self, card: starsweep_roguelike::CardId) -> u8 {
        if !self
            .draft_offers
            .is_some_and(|offers| offers.contains(&card))
        {
            return 0;
        }
        self.draft_offers = None;
        self.roguelike_build.acquire_card(card, 1)
    }

    /// Applies the shared timed combat pickup modifiers to primary and support
    /// weapons. Power/rate drops now scale the entire selected arsenal.
    pub fn apply_combat_buff(
        &mut self,
        ship: EntityId,
        kind: CombatBuffKind,
        power_permille: u16,
        rate_permille: u16,
        duration_ticks: u16,
    ) -> bool {
        if !self.ships.slots.contains(ship) || duration_ticks == 0 {
            return false;
        }
        let index = ship.index();
        let until = self.tick.saturating_add(u64::from(duration_ticks));
        if self.tick >= self.ships.weapon_buff_until[index] {
            self.ships.weapon_power_buff_permille[index] = 1_000;
            self.ships.weapon_rate_buff_permille[index] = 1_000;
        }
        match kind {
            CombatBuffKind::Power => {
                self.ships.weapon_power_buff_permille[index] = power_permille.clamp(1_000, 3_000);
            }
            CombatBuffKind::Rate => {
                self.ships.weapon_rate_buff_permille[index] = rate_permille.clamp(1_000, 3_000);
            }
            CombatBuffKind::PowerAndRate => {
                self.ships.weapon_power_buff_permille[index] = power_permille.clamp(1_000, 3_000);
                self.ships.weapon_rate_buff_permille[index] = rate_permille.clamp(1_000, 3_000);
            }
        }
        self.ships.weapon_buff_until[index] = until;
        let pickup = self
            .roguelike_build
            .apply(starsweep_roguelike::HookContext {
                event: starsweep_roguelike::HookEvent::Pickup,
                weapon: starsweep_roguelike::WeaponClass::Any,
                player_health_permille: ((self.ships.hit_points[index]
                    / self.ships.max_hit_points[index].max(1.0))
                .clamp(0.0, 1.0)
                    * 1_000.0) as u16,
                ..starsweep_roguelike::HookContext::default()
            });
        self.apply_roguelike_resources(index, pickup);
        true
    }

    /// Returns the active pickup attraction multiplier for a ship. Pickup
    /// entities use this value when checking collection range.
    #[must_use]
    pub fn pickup_radius_permille(&self, ship: EntityId) -> Option<u16> {
        if !self.ships.slots.contains(ship) {
            return None;
        }
        Some(
            self.roguelike_build
                .apply(starsweep_roguelike::HookContext {
                    event: starsweep_roguelike::HookEvent::Pickup,
                    weapon: starsweep_roguelike::WeaponClass::Any,
                    ..starsweep_roguelike::HookContext::default()
                })
                .pickup_radius_permille,
        )
    }

    fn tick_weapon_buff_durations(&mut self) {
        for &slot in self.ships.slots.indices() {
            let index = usize::from(slot);
            if self.tick >= self.ships.weapon_buff_until[index] {
                self.ships.weapon_power_buff_permille[index] = 1_000;
                self.ships.weapon_rate_buff_permille[index] = 1_000;
            }
            if self.tick >= self.roguelike_move_speed_until[index] {
                self.roguelike_move_speed_permille[index] = 1_000;
                self.roguelike_move_speed_until[index] = 0;
            }
        }
    }

    pub fn fx_events(&self) -> &[FxEvent] {
        self.fx.as_slice()
    }

    pub fn spore_clouds(&self) -> impl Iterator<Item = SporeCloudView> + '_ {
        self.spore_clouds.iter().flatten().map(|cloud| cloud.view)
    }

    pub fn overdrive_charge(&self, ship: EntityId) -> Option<f64> {
        self.ships.slots.contains(ship).then(|| {
            f64::from(
                self.ship_combat[ship.index()]
                    .overdrive()
                    .charge_basis_points(),
            ) / 10_000.0
        })
    }

    /// Returns whether any live ship is inside its authoritative overdrive window.
    #[must_use]
    pub fn any_overdrive_active(&self) -> bool {
        self.ships.slots.indices().iter().any(|&slot| {
            self.ship_combat[usize::from(slot)]
                .overdrive()
                .is_active(self.tick)
        })
    }

    #[must_use]
    pub fn combo_rank(&self, ship: EntityId) -> Option<u8> {
        self.ships
            .slots
            .contains(ship)
            .then(|| self.ship_combat[ship.index()].combo().rank(self.tick) as u8)
    }

    /// Returns the active combo score for a live ship.
    #[must_use]
    pub fn combo_score(&self, ship: EntityId) -> Option<u32> {
        self.ships
            .slots
            .contains(ship)
            .then(|| self.ship_combat[ship.index()].combo().score())
    }

    pub fn grazes(&self, ship: EntityId) -> Option<u64> {
        self.ships
            .slots
            .contains(ship)
            .then(|| self.graze_counts[ship.index()])
    }

    pub const fn eliminations(&self) -> u64 {
        self.eliminations
    }

    pub const fn shots_fired(&self) -> u64 {
        self.shots_fired
    }

    #[must_use]
    pub const fn credits(&self) -> u64 {
        self.credits
    }

    #[must_use]
    pub const fn score(&self) -> u64 {
        self.score
    }

    #[must_use]
    pub const fn rerolls(&self) -> u16 {
        self.rerolls
    }

    pub fn step(&mut self, input: FrameInput) -> TickResult {
        if input.paused {
            return self.result(false);
        }

        #[cfg(feature = "bench-profile")]
        let mut profile_start = std::time::Instant::now();
        #[cfg(feature = "bench-profile")]
        macro_rules! record_bench_phase {
            ($phase:expr) => {{
                BENCH_PROFILE_NS[$phase].fetch_add(
                    profile_start.elapsed().as_nanos() as u64,
                    std::sync::atomic::Ordering::Relaxed,
                );
                profile_start = std::time::Instant::now();
            }};
        }

        self.fx.clear();
        if self.nuke_active_until != 0 && self.tick == self.nuke_active_until {
            self.nuke_damage_budgets.fill(NukeDamageBudget::default());
        }
        self.activate_overdrives(&input);
        let move_speed_permille = if self.roguelike_build.is_empty() {
            // The common campaign opening has no relic/card hooks. Skip ten
            // empty hook evaluations and only visit live ships for temporary
            // pickup modifiers; the defaults already represent every vacant
            // slot and the absent passive multiplier (1,000 permille).
            let mut modifiers = [1_000; MAX_SHIPS];
            for &slot in self.ships.slots.indices() {
                let index = usize::from(slot);
                if self.tick < self.roguelike_move_speed_until[index] {
                    modifiers[index] = self.roguelike_move_speed_permille[index];
                }
            }
            modifiers
        } else {
            core::array::from_fn(|index| {
                let player_health_permille = if self.ships.slots.id_at(index).is_some() {
                    (self.ships.hit_points[index] / self.ships.max_hit_points[index].max(1.0)
                        * 1_000.0)
                        .clamp(0.0, 1_000.0) as u16
                } else {
                    1_000
                };
                let passive = self
                    .roguelike_build
                    .apply(starsweep_roguelike::HookContext {
                        event: starsweep_roguelike::HookEvent::Passive,
                        weapon: starsweep_roguelike::WeaponClass::Any,
                        player_health_permille,
                        ..starsweep_roguelike::HookContext::default()
                    })
                    .move_speed_permille;
                let temporary = if self.tick < self.roguelike_move_speed_until[index] {
                    self.roguelike_move_speed_permille[index]
                } else {
                    1_000
                };
                combine_move_speed_permille(passive, temporary)
            })
        };
        self.ships
            .move_all_with_speed_modifiers(&input, &move_speed_permille);
        self.tick_weapon_buff_durations();
        #[cfg(feature = "bench-profile")]
        record_bench_phase!(0);
        self.enemy_orbs.step();
        self.enemy_orbs.step_boss(
            self.nearest_ship_position(Vec2::new(ARENA_W * 0.5, ARENA_H * 0.5)),
            self.tick,
        );
        self.resolve_orb_interactions(&input);
        #[cfg(feature = "bench-profile")]
        record_bench_phase!(1);
        self.step_director();
        self.advance_formation_entries();
        self.step_virus_abilities();
        self.expire_spore_clouds();
        self.viruses.move_all();
        self.resolve_virus_boundaries();
        self.step_boss_encounters();
        self.resolve_death_spells();
        #[cfg(feature = "bench-profile")]
        record_bench_phase!(2);
        self.emit_main_fire(&input);
        self.emit_subweapons();
        self.projectiles.step();
        #[cfg(feature = "bench-profile")]
        record_bench_phase!(3);
        self.process_evolved_boost_gates();
        self.refresh_w1_at_fusion_gates();
        self.spawn_weapon_ricochet_children();
        self.resolve_w1_ricochet_arcs();
        self.rebuild_virus_grid();
        #[cfg(feature = "bench-profile")]
        record_bench_phase!(4);
        self.tick_actor_statuses();
        #[cfg(feature = "bench-profile")]
        record_bench_phase!(5);
        self.resolve_projectile_hits();
        #[cfg(feature = "bench-profile")]
        record_bench_phase!(6);
        self.tick_weapon_effects();
        self.tick = self.tick.saturating_add(1);
        self.tick_weapon_buff_durations();

        #[cfg(feature = "bench-profile")]
        BENCH_PROFILE_NS[7].fetch_add(
            profile_start.elapsed().as_nanos() as u64,
            std::sync::atomic::Ordering::Relaxed,
        );
        self.result(true)
    }

    #[cfg(feature = "bench-profile")]
    pub fn reset_bench_profile() {
        for phase in &BENCH_PROFILE_NS {
            phase.store(0, std::sync::atomic::Ordering::Relaxed);
        }
        for metric in &BENCH_PROJECTILE_PROFILE {
            metric.store(0, std::sync::atomic::Ordering::Relaxed);
        }
    }

    #[cfg(feature = "bench-profile")]
    pub fn bench_profile_ns() -> [u64; 8] {
        std::array::from_fn(|index| {
            BENCH_PROFILE_NS[index].load(std::sync::atomic::Ordering::Relaxed)
        })
    }

    #[cfg(feature = "bench-profile")]
    pub fn bench_projectile_profile() -> [u64; 9] {
        std::array::from_fn(|index| {
            BENCH_PROJECTILE_PROFILE[index].load(std::sync::atomic::Ordering::Relaxed)
        })
    }

    fn step_director(&mut self) {
        let Some(level) = self.director.as_ref().map(SpawnDirector::level) else {
            return;
        };
        let frame = self.director_frame();
        let events = self
            .director
            .as_mut()
            .expect("director level was checked")
            .advance(frame);

        for index in 0..events.len() {
            match events.get(index).expect("event index is bounded") {
                DirectorEvent::BossWarning { boss, reason } => {
                    let variant = match reason {
                        starsweep_director::BossEntryReason::LeadingWaveCleared => 0,
                        starsweep_director::BossEntryReason::Deadline => 1,
                        starsweep_director::BossEntryReason::Immediate => 2,
                    };
                    let boss_index = starsweep_content::BOSS_SPECS
                        .iter()
                        .position(|spec| spec.id == boss)
                        .unwrap_or_default();
                    let x = 40.0 + (boss_index as f32 / 19.0) * (ARENA_W - 80.0);
                    self.fx.push(
                        FxKind::VirusWarning,
                        Vec2::new(x, ARENA_H * 0.20),
                        1.2,
                        variant,
                    );
                    self.fx.push(
                        FxKind::BossIntro,
                        Vec2::new(ARENA_W * 0.5, ARENA_H * 0.18),
                        1.2,
                        boss as u8,
                    );
                    self.apply_roguelike_wave_hook(starsweep_roguelike::HookEvent::WaveStart);
                    if self.draft_offers.is_none() {
                        let _ = self.next_roguelike_draft();
                    }
                }
                DirectorEvent::DebutHint {
                    virus,
                    duration_ticks,
                } => self.fx.push(
                    FxKind::VirusWarning,
                    Vec2::new(ARENA_W * 0.5, ARENA_H * 0.34),
                    f32::from(duration_ticks) / 60.0,
                    species_index(virus) as u8,
                ),
                DirectorEvent::Spawn { ticket, request } => {
                    let spawned = self.spawn_directed_virus(level, ticket, request);
                    let _ = self
                        .director
                        .as_mut()
                        .expect("director remains attached during a tick")
                        .report_spawn_result(ticket, spawned);
                }
                DirectorEvent::BossActStarted { act, .. } => self.fx.push(
                    FxKind::BossSynergy,
                    Vec2::new(ARENA_W * 0.5, ARENA_H * 0.16),
                    f32::from(act),
                    255,
                ),
                DirectorEvent::BeatChanged { to, .. } => match to {
                    starsweep_director::PacingBeat::Breather => {
                        self.apply_roguelike_wave_hook(starsweep_roguelike::HookEvent::WaveClear);
                        if self.draft_offers.is_none() {
                            let _ = self.next_roguelike_draft();
                        }
                    }
                    starsweep_director::PacingBeat::Climax => {
                        self.apply_roguelike_wave_hook(starsweep_roguelike::HookEvent::WaveStart);
                    }
                    _ => {}
                },
                DirectorEvent::EmptyScreenFallback { .. }
                | DirectorEvent::BossPressureWave { .. } => {}
            }
        }
        if events.state().tick == 1 {
            self.apply_roguelike_wave_hook(starsweep_roguelike::HookEvent::WaveStart);
        }
        self.director_events = Some(events);
    }

    fn apply_roguelike_wave_hook(&mut self, event: starsweep_roguelike::HookEvent) {
        let ship_count = self.ships.slots.len();
        for ordinal in 0..ship_count {
            let slot = self.ships.slots.indices()[ordinal];
            let index = usize::from(slot);
            let hook = self
                .roguelike_build
                .apply(starsweep_roguelike::HookContext {
                    event,
                    weapon: starsweep_roguelike::WeaponClass::Any,
                    player_health_permille: ((self.ships.hit_points[index]
                        / self.ships.max_hit_points[index].max(1.0))
                    .clamp(0.0, 1.0)
                        * 1_000.0) as u16,
                    ..starsweep_roguelike::HookContext::default()
                });
            self.apply_roguelike_resources(index, hook);
            if event == starsweep_roguelike::HookEvent::WaveStart && hook.fire_rate_permille > 1_000
            {
                if self.tick >= self.ships.weapon_buff_until[index] {
                    self.ships.weapon_power_buff_permille[index] = 1_000;
                    self.ships.weapon_rate_buff_permille[index] = 1_000;
                }
                self.ships.weapon_rate_buff_permille[index] = self.ships.weapon_rate_buff_permille
                    [index]
                    .max(hook.fire_rate_permille.min(3_000));
                self.ships.weapon_buff_until[index] = self
                    .tick
                    .saturating_add(300)
                    .max(self.ships.weapon_buff_until[index]);
            }
            if event == starsweep_roguelike::HookEvent::WaveClear {
                self.score = self
                    .score
                    .saturating_add(100_u64.saturating_mul(u64::from(hook.score_permille)) / 1_000);
            }
        }
    }

    fn step_boss_encounters(&mut self) {
        let mut boss_ids = [None; MAX_ACTIVE_BOSSES];
        let mut boss_count = 0;
        for boss in self.bosses.active_bosses().iter().flatten().copied() {
            let owner = boss_instance_owner(boss);
            let index = owner.index();
            if self.viruses.rank[index] != EnemyRank::Boss
                || self.viruses.slots.id_at(index) != Some(owner)
            {
                continue;
            }
            boss_ids[boss_count] = Some(boss);
            boss_count += 1;

            let hp = self.viruses.hit_points[index].max(0.0);
            let max_hp = self.viruses.max_hit_points[index].max(1.0);
            let hp_permille = ((hp / max_hp) * 1_000.0).clamp(0.0, 1_000.0) as u16;
            let target = self.nearest_ship_position(self.viruses.current[index]);
            let mut events = self
                .bosses
                .runtime_mut(index)
                .expect("registered Boss has a mutable runtime")
                .tick(BossFrame {
                    tick: self.tick,
                    position: self.viruses.current[index],
                    target,
                    hp_permille,
                    alive: hp > 0.0,
                    allowed_patterns: u8::from(self.viruses.break_ticks[index] == 0) * 0b11,
                    externally_staggered: self.viruses.break_ticks[index] > 0,
                });
            self.emit_boss_runtime_events(owner, &mut events);
            if self.bosses.owner(index) != Some(owner) {
                continue;
            }
            if let Some(velocity) = self.bosses.advance_dash(owner, self.tick.saturating_add(1)) {
                self.viruses.velocity[index] = velocity;
            }

            let speed = self
                .bosses
                .runtime(index)
                .expect("registered Boss has a runtime")
                .speed_multiplier();
            if !self
                .bosses
                .skill_scheduler()
                .active_skill(SkillClass::CinematicHeavy)
                .is_some_and(|running| {
                    running.boss.instance_id
                        == ((u32::from(owner.generation) << 16) | u32::from(owner.index))
                })
            {
                self.viruses.velocity[index] = self.viruses.base_velocity[index] * speed;
            }
        }

        let mut candidates = [None; MAX_SKILL_CANDIDATES];
        let mut candidate_count = 0;
        let mut projected_attack_slots = self.bosses.attack_pool().free_slots();
        let mut common_lane_left = 0.0_f32;
        let mut common_lane_right = ARENA_W;
        for attack in self.bosses.attack_pool().views(self.tick) {
            common_lane_left = common_lane_left.max(attack.lane.center_x - attack.lane.half_width);
            common_lane_right =
                common_lane_right.min(attack.lane.center_x + attack.lane.half_width);
        }
        self.enemy_orbs
            .intersect_boss_lanes(&mut common_lane_left, &mut common_lane_right);
        for boss in boss_ids[..boss_count].iter().flatten().copied() {
            let index = (boss.instance_id & 0xffff) as usize;
            let Some(runtime) = self.bosses.runtime(index) else {
                continue;
            };
            for (pattern_index, class) in [SkillClass::CinematicHeavy, SkillClass::Light]
                .into_iter()
                .enumerate()
            {
                let Some(spec) = runtime.ready_pattern(pattern_index as u8, self.tick) else {
                    continue;
                };
                let records = usize::from(spec.projectile_count)
                    + usize::from(spec.kind == PatternKind::SafeCorridor);
                if records > projected_attack_slots {
                    continue;
                }
                let lane_left = spec
                    .telegraph_geometry(Vec2::ZERO, ARENA_W)
                    .safe_lane_center_x
                    - ARENA_W * f32::from(spec.safe_lane_width_permille) / 2_000.0;
                let lane_right = spec
                    .telegraph_geometry(Vec2::ZERO, ARENA_W)
                    .safe_lane_center_x
                    + ARENA_W * f32::from(spec.safe_lane_width_permille) / 2_000.0;
                let next_lane_left = common_lane_left.max(lane_left);
                let next_lane_right = common_lane_right.min(lane_right);
                if next_lane_right - next_lane_left < 2.8 * 8.0 {
                    continue;
                }
                if candidate_count < candidates.len() {
                    candidates[candidate_count] = Some(SkillCandidate::new(
                        boss,
                        class,
                        spec.telegraph_ticks
                            .saturating_add(spec.active_ticks)
                            .saturating_add(spec.active_ticks / 2),
                        spec.cooldown_ticks,
                    ));
                    candidate_count += 1;
                    projected_attack_slots -= records;
                    common_lane_left = next_lane_left;
                    common_lane_right = next_lane_right;
                }
            }
        }

        let output = self
            .bosses
            .skill_scheduler_mut()
            .tick(self.tick, &boss_ids, &candidates);
        for cancellation in output.cancelled.iter().flatten() {
            let owner = boss_instance_owner(cancellation.boss);
            if self.viruses.slots.contains(owner) {
                let index = owner.index();
                self.viruses.velocity[index] = self.viruses.base_velocity[index];
            }
            if cancellation.reason == CancellationReason::BossDespawned {
                self.enemy_orbs.cancel_boss(owner);
                self.bosses.attack_pool_mut().cancel(owner);
            }
        }

        for decision in output.scheduled.iter().flatten() {
            let owner = boss_instance_owner(decision.boss);
            let index = owner.index();
            if !self.viruses.slots.contains(owner) || self.bosses.owner(index) != Some(owner) {
                continue;
            }
            let pattern_index = match decision.class {
                SkillClass::CinematicHeavy => 0,
                SkillClass::Light => 1,
            };
            let Some(spec) = self
                .bosses
                .runtime(index)
                .and_then(|runtime| runtime.ready_pattern(pattern_index, self.tick))
            else {
                continue;
            };
            let origin = self.viruses.current[index];
            let target = self.nearest_ship_position(origin);
            let seed = self.game_rng.next_u32();
            let Ok(emission) = PatternEmitter::emit(spec, origin, target, seed) else {
                continue;
            };
            if !self
                .bosses
                .attack_pool_mut()
                .schedule(owner, self.tick, &emission)
            {
                continue;
            }
            let mut events = self
                .bosses
                .runtime_mut(index)
                .expect("registered Boss has a runtime")
                .apply_command(BossCommand::SchedulePattern {
                    index: pattern_index,
                    tick: self.tick,
                    seed,
                });
            self.emit_boss_runtime_events(owner, &mut events);
        }

        for synergy in output.synergies.iter().flatten() {
            if self.tick % 180 == 0 {
                self.fx.push(
                    FxKind::BossSynergy,
                    Vec2::new(ARENA_W * 0.5, ARENA_H * 0.18),
                    1.0,
                    synergy.tag as u8,
                );
            }
        }

        self.advance_boss_projectiles();
        self.resolve_boss_attack_hits();
    }

    fn emit_boss_runtime_events(
        &mut self,
        owner: EntityId,
        events: &mut starsweep_boss::BossTickEvents,
    ) {
        for event in events.iter().copied() {
            match event {
                BossEvent::IntroStarted { ticks, .. } => {
                    self.fx.push(
                        FxKind::BossIntro,
                        self.viruses.current[owner.index()],
                        f32::from(ticks) / 60.0,
                        self.viruses.kind[owner.index()].map_or(0, |kind| kind as u8),
                    );
                }
                BossEvent::PhaseChanged { phase, .. } => {
                    if matches!(phase, BossPhase::PhaseTwo | BossPhase::PhaseThree) {
                        self.bosses.attack_pool_mut().clear();
                    } else {
                        self.bosses.attack_pool_mut().cancel(owner);
                    }
                    self.enemy_orbs.cancel_boss(owner);
                    let mut converted = 0;
                    if matches!(phase, BossPhase::PhaseTwo | BossPhase::PhaseThree) {
                        converted = self.enemy_orbs.clear_all();
                        let charge = converted.saturating_mul(100).min(3_000) as u16;
                        if charge > 0 {
                            for &ship in self.ships.slots.indices() {
                                self.ship_combat[usize::from(ship)]
                                    .overdrive_mut()
                                    .charge(charge);
                            }
                            self.fx.push(
                                FxKind::BossOrbConverted,
                                self.viruses.current[owner.index()],
                                converted as f32,
                                0,
                            );
                        }
                    }
                    self.fx.push(
                        FxKind::BossPhaseChanged,
                        self.viruses.current[owner.index()],
                        phase as u8 as f32 + converted as f32 / 1_000.0,
                        phase as u8,
                    );
                }
                BossEvent::PatternsCancelled { .. } => {
                    if let Some(runtime) = self.bosses.runtime(owner.index()) {
                        let instance = BossInstance::new(
                            runtime.boss(),
                            (u32::from(owner.generation) << 16) | u32::from(owner.index),
                        );
                        self.bosses.skill_scheduler_mut().cancel_boss(instance);
                    }
                    self.bosses.attack_pool_mut().cancel(owner);
                    self.enemy_orbs.cancel_boss(owner);
                }
                BossEvent::FinisherStarted { ticks } => {
                    self.bosses.attack_pool_mut().clear();
                    let converted = self.enemy_orbs.clear_all();
                    let charge = converted.saturating_mul(100).min(3_000) as u16;
                    if charge > 0 {
                        for &ship in self.ships.slots.indices() {
                            self.ship_combat[usize::from(ship)]
                                .overdrive_mut()
                                .charge(charge);
                        }
                    }
                    self.fx.push(
                        FxKind::BossFinisher,
                        self.viruses.current[owner.index()],
                        f32::from(ticks) / 60.0,
                        charge.min(255) as u8,
                    );
                }
                BossEvent::FinisherCompleted => {
                    self.fx.push(
                        FxKind::BossFinisher,
                        self.viruses.current[owner.index()],
                        0.0,
                        1,
                    );
                    if self.viruses.slots.contains(owner) {
                        let source = self.bosses.finisher_owner(owner).unwrap_or(u8::MAX);
                        let _ = self.remove_virus(owner);
                        self.eliminations = self.eliminations.saturating_add(1);
                        if usize::from(source) < MAX_SHIPS
                            && self.ships.slots.indices().contains(&(source as u16))
                        {
                            self.ship_combat[usize::from(source)].record_kill(self.tick);
                        }
                        self.fx.push(
                            FxKind::Destruction,
                            self.viruses.current[owner.index()],
                            self.viruses.radius[owner.index()],
                            0,
                        );
                    }
                }
                BossEvent::PartBroken { id, effect, .. } => {
                    self.fx.push(
                        FxKind::BossPartBroken,
                        self.viruses.current[owner.index()],
                        f32::from(id),
                        effect_variant(effect),
                    );
                }
                BossEvent::WeakPointOpened { ticks } => self.fx.push(
                    FxKind::Vulnerability,
                    self.viruses.current[owner.index()],
                    f32::from(ticks) / 60.0,
                    20,
                ),
                BossEvent::PatternScheduled { spec, .. } => {
                    self.fx.push(
                        FxKind::BossCast,
                        self.viruses.current[owner.index()],
                        f32::from(spec.telegraph_ticks) / 60.0,
                        spec.kind as u8,
                    );
                }
                BossEvent::AbilityStarted { ability, .. } => {
                    self.activate_boss_ability(owner, ability);
                }
                BossEvent::PartDamaged { .. } => {}
            }
        }
    }

    fn activate_boss_ability(&mut self, owner: EntityId, ability: BossAbility) {
        if !self.viruses.slots.contains(owner) {
            return;
        }
        let index = owner.index();
        match ability {
            BossAbility::None | BossAbility::BreakableNetwork { .. } => {}
            BossAbility::Dash { count, speed } => {
                let target = self.nearest_ship_position(self.viruses.current[index]);
                let direction = (target - self.viruses.current[index]).normalized();
                if let Some(velocity) = self.bosses.start_dash(
                    owner,
                    self.viruses.base_velocity[index],
                    direction,
                    speed,
                    count,
                    self.tick,
                ) {
                    self.viruses.velocity[index] = velocity;
                }
                self.fx.push(
                    FxKind::BossTelegraph,
                    self.viruses.current[index],
                    speed.min(900.0),
                    0,
                );
            }
            BossAbility::Charge { speed, bounces } => {
                let target = self.nearest_ship_position(self.viruses.current[index]);
                let direction = (target - self.viruses.current[index]).normalized();
                if let Some(velocity) = self.bosses.start_dash(
                    owner,
                    self.viruses.base_velocity[index],
                    direction,
                    speed,
                    bounces.saturating_add(1),
                    self.tick,
                ) {
                    self.viruses.velocity[index] = velocity;
                }
                self.fx.push(
                    FxKind::BossTelegraph,
                    self.viruses.current[index],
                    speed.min(900.0),
                    1,
                );
            }
            BossAbility::Summon { count, rank } => {
                self.spawn_boss_guards(owner, count, rank);
            }
            BossAbility::Heal { amount } => {
                if !self
                    .bosses
                    .runtime(index)
                    .is_some_and(BossRuntime::healing_disabled)
                {
                    let healing_factor = self.viruses.statuses[index].healing_multiplier(self.tick);
                    let effective_heal = f64::from(amount) * healing_factor;
                    self.viruses.hit_points[index] = (self.viruses.hit_points[index]
                        + effective_heal)
                        .min(self.viruses.max_hit_points[index]);
                    self.fx
                        .push(FxKind::BossCast, self.viruses.current[index], amount, 1);
                }
            }
            BossAbility::PhaseShift { ticks } => {
                self.bosses
                    .set_ability_invulnerability(index, self.tick.saturating_add(u64::from(ticks)));
            }
            BossAbility::Devour { radius, max_growth } => {
                self.viruses.radius[index] =
                    (self.viruses.radius[index] + max_growth.min(radius)).min(132.0);
            }
            BossAbility::Polarity { radius, .. } => {
                self.apply_boss_polarity(owner, radius);
            }
        }
    }

    fn spawn_boss_guards(&mut self, owner: EntityId, count: u8, rank: BossSummonRank) {
        let parent = owner.index();
        if self
            .bosses
            .runtime(parent)
            .is_some_and(BossRuntime::summons_disabled)
        {
            return;
        }
        for slot in 0..count.min(8) {
            let angle_slot = (i32::from(slot) - i32::from(count.min(8) / 2)) as f32;
            let x =
                (self.viruses.current[parent].x + angle_slot * 28.0).clamp(22.0, ARENA_W - 22.0);
            let y = (self.viruses.current[parent].y + 48.0).clamp(36.0, ARENA_H * 0.40);
            let mut spec = VirusSpec::normal(VirusId::Fast, Vec2::new(x, y));
            spec.rank = match rank {
                BossSummonRank::Normal => EnemyRank::Normal,
                BossSummonRank::Elite => EnemyRank::Elite,
                BossSummonRank::MiniBoss => EnemyRank::MiniBoss,
            };
            spec.radius = match spec.rank {
                EnemyRank::Normal => 12.0,
                EnemyRank::Elite => 18.0,
                EnemyRank::MiniBoss => 28.0,
                EnemyRank::Boss => 0.0,
            };
            spec.hit_points = match spec.rank {
                EnemyRank::Normal => 24.0,
                EnemyRank::Elite => 90.0,
                EnemyRank::MiniBoss => 480.0,
                EnemyRank::Boss => 0.0,
            };
            spec.velocity = Vec2::new(angle_slot * 12.0, 42.0);
            let _ = self.spawn_virus_child(spec, owner);
        }
    }

    fn apply_boss_polarity(&mut self, owner: EntityId, radius: f32) {
        let boss = self.viruses.current[owner.index()];
        let safe_distance = self.viruses.radius[owner.index()] + 8.0 + 14.0;
        for &ship_slot in self.ships.slots.indices() {
            let index = usize::from(ship_slot);
            let delta = self.ships.current[index] - boss;
            let distance = delta.length();
            if distance <= radius && distance > 0.001 {
                let safe = delta.normalized() * safe_distance;
                let boundary = self.ships.current[index] + delta.normalized() * 8.0;
                self.ships.current[index] = if distance < safe_distance {
                    boss + safe
                } else {
                    boundary
                };
                self.ships.current[index].x = self.ships.current[index]
                    .x
                    .clamp(self.ships.radius[index], ARENA_W - self.ships.radius[index]);
                self.ships.current[index].y = self.ships.current[index]
                    .y
                    .clamp(ARENA_H * 0.45, ARENA_H - self.ships.radius[index]);
            }
        }
    }

    fn advance_boss_projectiles(&mut self) {
        let tick = self.tick;
        let (bosses, enemy_orbs) = (&mut self.bosses, &mut self.enemy_orbs);
        bosses.attack_pool_mut().advance(tick, |view| {
            if view.shape != starsweep_boss::patterns::AttackShape::Projectile {
                return;
            }
            let remaining =
                u32::from(view.active_ticks.saturating_sub(view.stage_tick as u16)).max(1);
            let _ = enemy_orbs.spawn_boss(
                EnemyOrbSpec {
                    position: view.position,
                    velocity: view.velocity,
                    radius: view.radius.min(24.0),
                    lifespan: Some(remaining),
                    damage: f64::from(view.damage),
                },
                view.boss,
                view.kind,
                view.lane,
                tick,
            );
        });
    }

    fn resolve_boss_attack_hits(&mut self) {
        let attacks: [Option<crate::BossAttackView>; 128] = {
            let mut attacks = [None; 128];
            for (index, attack) in self.bosses.attack_pool().views(self.tick).enumerate() {
                if index == attacks.len() {
                    break;
                }
                attacks[index] = Some(attack);
            }
            attacks
        };
        for attack in attacks.iter().flatten().copied() {
            if attack.damage <= 0.0
                || attack.shape == starsweep_boss::patterns::AttackShape::Projectile
                || attack.shape == starsweep_boss::patterns::AttackShape::SafeCorridor
            {
                continue;
            }
            for ordinal in 0..self.ships.slots.len() {
                let slot = usize::from(self.ships.slots.indices()[ordinal]);
                if self.ships.invincible_ticks[slot] > 0
                    || !attack.contacts(self.ships.current[slot], self.ships.radius[slot])
                {
                    continue;
                }
                let damage = f64::from(attack.damage);
                let outcome = self.ships.apply_hit(
                    slot,
                    DamagePacket::new(damage, DamageKind::Kinetic),
                    self.tick,
                );
                self.ships.invincible_ticks[slot] = SHIP_INVINCIBLE_TICKS;
                self.emit_damage_events(self.ships.current[slot], outcome, u8::MAX);
                self.fx.push(
                    FxKind::ShipHit,
                    self.ships.current[slot],
                    damage as f32,
                    slot as u8,
                );
            }
        }
    }

    fn director_frame(&self) -> DirectorFrame {
        let mut alive_non_bosses = 0_u16;
        let mut alive_bosses = 0_u8;
        let mut live_non_boss_threat = 0_u16;
        let mut leading_hp = 0.0_f64;
        let mut leading_max_hp = 0.0_f64;
        let mut boss_hp_permille = None;
        for &slot in self.viruses.slots.indices() {
            let index = usize::from(slot);
            if self.viruses.rank[index] == EnemyRank::Boss {
                alive_bosses = alive_bosses.saturating_add(1);
                if boss_hp_permille.is_none() {
                    let max_hp = self.viruses.max_hit_points[index].max(1.0);
                    boss_hp_permille = Some(
                        ((self.viruses.hit_points[index] / max_hp) * 1_000.0).clamp(0.0, 1_000.0)
                            as u16,
                    );
                }
            } else {
                alive_non_bosses = alive_non_bosses.saturating_add(1);
                let role = self.viruses.kind[index]
                    .and_then(virus_spec)
                    .map_or(VirusRole::Baseline, |spec| spec.role);
                live_non_boss_threat =
                    live_non_boss_threat.saturating_add(u16::from(director_threat_weight(role)));
                leading_hp += self.viruses.hit_points[index].max(0.0);
                leading_max_hp += self.viruses.max_hit_points[index].max(0.0);
            }
        }
        let leading_wave_ehp_permille = if leading_max_hp > 0.0 {
            ((leading_hp / leading_max_hp) * 1_000.0).clamp(0.0, 1_000.0) as u16
        } else {
            0
        };
        DirectorFrame {
            alive_non_bosses,
            alive_bosses,
            live_non_boss_threat,
            leading_wave_ehp_permille,
            boss_hp_permille,
            enemy_projectiles: self.enemy_orbs.slots.len().min(usize::from(u16::MAX)) as u16,
            downed_allies: 0,
        }
    }

    fn spawn_directed_virus(&mut self, level: u16, ticket: u32, request: SpawnRequest) -> bool {
        use starsweep_director::formation_geometry;

        let formation_id = request.formation.unwrap_or_else(|| {
            request
                .boss
                .and_then(starsweep_boss::boss_script)
                .map_or_else(
                    || FormationId::ALL[ticket as usize % FormationId::ALL.len()],
                    |script| script.intro_formation,
                )
        });
        let formation = formation_geometry(formation_id)
            .map(|_| starsweep_director::FormationGroup::new(formation_id));
        let position = formation.map_or(Vec2::new(ARENA_W * 0.5, ARENA_H * 0.25), |group| {
            group.spawn_points()[usize::from(request.formation_slot.min(5))]
        });
        let mut spec = VirusSpec::normal(request.virus, position);
        spec.rank = match request.kind {
            SpawnKind::Elite => EnemyRank::Elite,
            SpawnKind::Boss => EnemyRank::Boss,
            SpawnKind::Regular | SpawnKind::Tutorial | SpawnKind::Debut => EnemyRank::Normal,
        };
        spec.radius = match request.kind {
            SpawnKind::Boss => 42.0,
            SpawnKind::Elite => 22.0,
            SpawnKind::Regular | SpawnKind::Tutorial | SpawnKind::Debut => 16.0,
        };
        let base_hp = match request.kind {
            SpawnKind::Boss => 4_000.0 + f64::from(level) * 25.0,
            SpawnKind::Elite => 90.0,
            SpawnKind::Regular | SpawnKind::Tutorial | SpawnKind::Debut => 30.0,
        };
        spec.hit_points = base_hp * f64::from(request.health_scale_permille) / 1_000.0;
        if request.kind == SpawnKind::Boss {
            spec.shield = 1_000.0 + f64::from(level) * 5.0;
            spec.max_stagger = spec.hit_points * 0.35;
            spec.armor = 0.15;
        }
        if matches!(request.kind, SpawnKind::Tutorial | SpawnKind::Debut) {
            // Tutorial previews and first showcases never fan into additional units.
            spec.split_level = 4;
        }
        let horizontal_slot = (ticket % 5) as f32 - 2.0;
        spec.velocity = Vec2::new(horizontal_slot * 8.0, 20.0 + (level % 31) as f32);
        let scripted_boss = if request.kind == SpawnKind::Boss {
            request.boss.or_else(|| boss_spec_for_virus(request.virus))
        } else {
            None
        };
        let spawn = match scripted_boss {
            Some(boss) => self.spawn_boss(boss, spec),
            None => self.spawn_virus(spec),
        };
        let Ok(id) = spawn else {
            return false;
        };
        if let Some(formation) = request
            .formation
            .filter(|_| formation_geometry(formation_id).is_some())
        {
            let index = id.index();
            let group_started_at = self
                .viruses
                .slots
                .indices()
                .iter()
                .copied()
                .map(usize::from)
                .find(|other| {
                    *other != index
                        && self.viruses.formation[*other] == Some(formation)
                        && self.viruses.formation_group[*other] == request.formation_group
                })
                .map_or(self.tick, |other| self.viruses.formation_started_at[other]);
            self.viruses.formation[index] = Some(formation);
            self.viruses.formation_group[index] = request.formation_group;
            self.viruses.formation_slot[index] = request.formation_slot.min(5);
            self.viruses.formation_started_at[index] = group_started_at;
        }
        true
    }

    fn advance_formation_entries(&mut self) {
        for &slot in self.viruses.slots.indices() {
            let index = usize::from(slot);
            let Some(formation) = self.viruses.formation[index] else {
                continue;
            };
            let elapsed = self
                .tick
                .saturating_sub(self.viruses.formation_started_at[index]);
            if elapsed >= u64::from(starsweep_director::FORMATION_LOCK_TICKS) {
                self.viruses.formation[index] = None;
                self.viruses.velocity[index] = self.viruses.base_velocity[index];
                continue;
            }
            let group = starsweep_director::FormationGroup::new(formation);
            let progress = elapsed as f32 / f32::from(starsweep_director::FORMATION_LOCK_TICKS);
            let target = group
                .sample_member(usize::from(self.viruses.formation_slot[index]), progress)
                .unwrap_or(self.viruses.current[index]);
            self.viruses.previous[index] = self.viruses.current[index];
            self.viruses.velocity[index] = (target - self.viruses.current[index]) / DT;
            self.viruses.current[index] = target;
        }
    }

    pub fn state_hash(&self) -> u64 {
        let mut hash = StateHasher::new();
        hash.word(u64::from(self.seed));
        hash.word(self.tick);
        hash.word(u64::from(self.game_rng.state()));
        hash.word(self.eliminations);
        hash.word(self.shots_fired);
        hash.word(self.credits);
        hash.word(self.score);
        hash.word(u64::from(self.rerolls));
        for ship in 0..MAX_SHIPS {
            hash.bytes(&self.roguelike_move_speed_permille[ship].to_le_bytes());
            hash.word(self.roguelike_move_speed_until[ship]);
        }
        match self.run_mode {
            None => hash.bytes(&[0]),
            Some(RunMode::Campaign { level }) => {
                hash.bytes(&[1]);
                hash.word(u64::from(level));
            }
            Some(RunMode::Endless { tier, ascension }) => {
                hash.bytes(&[2, ascension]);
                hash.word(u64::from(tier));
            }
            Some(RunMode::DailyChallenge { date_seed }) => {
                hash.bytes(&[3]);
                hash.word(date_seed);
            }
            Some(RunMode::BossRush { difficulty }) => hash.bytes(&[4, difficulty]),
        }
        if let Some(director) = &self.director {
            hash.bytes(&[1]);
            hash.word(director.state_fingerprint());
        } else {
            hash.bytes(&[0]);
        }
        hash.word(self.active_spore_clouds as u64);
        for ready_at in self.resonance_ready_at.iter() {
            hash.word(*ready_at);
        }
        for cloud in self.spore_clouds.iter() {
            if let Some(cloud) = cloud {
                hash.bytes(&[1]);
                hash.point(cloud.view.position);
                hash.scalar(cloud.view.radius);
                hash.word(cloud.view.expires_at_tick);
                hash.word(
                    (u64::from(cloud.view.owner.generation) << 16)
                        | u64::from(cloud.view.owner.index),
                );
            } else {
                hash.bytes(&[0]);
            }
        }
        for spell in self.death_spells.iter() {
            if let Some(spell) = spell {
                hash.bytes(&[1, spell.kind as u8]);
                hash.point(spell.position);
                hash.bytes(&spell.ticks_left.to_le_bytes());
                hash.scalar(spell.radius);
                hash.real(spell.damage);
                hash.bytes(&[spell.split_level, spell.offspring_count, spell.owner_slot]);
            } else {
                hash.bytes(&[0]);
            }
        }
        for cloud in self.spore_clouds.iter() {
            if let Some(cloud) = cloud {
                hash.bytes(&[1]);
                hash.point(cloud.view.position);
                hash.scalar(cloud.view.radius);
                hash.word(cloud.view.expires_at_tick);
                hash.word(
                    (u64::from(cloud.view.owner.generation) << 16)
                        | u64::from(cloud.view.owner.index),
                );
            } else {
                hash.bytes(&[0]);
            }
        }
        for ready_at in self.resonance_ready_at.iter() {
            hash.word(*ready_at);
        }
        self.ships.write_state(&mut hash);
        self.viruses.write_state(&mut hash);
        for &slot in self.viruses.slots.indices() {
            let index = usize::from(slot);
            self.viruses.ability[index].hash_into(|word| hash.word(word));
            hash.bytes(&[
                self.viruses.split_level[index],
                u8::from(self.viruses.infected[index]),
            ]);
            hash.word(self.viruses.expires_at[index].unwrap_or(u64::MAX));
            hash.real(self.viruses.over_shield[index]);
            hash.scalar(self.viruses.damage_multiplier[index]);
            hash.bytes(&self.viruses.slow_ticks[index].to_le_bytes());
            hash.bytes(&self.viruses.frozen_ticks[index].to_le_bytes());
            hash.word(self.swarm_mark_until[index]);
            hash.word(self.hunter_mark_until[index]);
            hash.word(self.tesla_hit_until[index]);
        }
        self.projectiles.write_state(&mut hash);
        self.enemy_orbs.write_state(&mut hash);
        self.bosses.write_state(&mut hash);
        self.roguelike_build.write_state(|word| hash.word(word));
        if let Some(offers) = self.draft_offers {
            hash.bytes(&[1]);
            for card in offers {
                hash.bytes(&[card as u8]);
            }
        } else {
            hash.bytes(&[0, u8::MAX, u8::MAX, u8::MAX]);
        }
        for ship in 0..MAX_SHIPS {
            for slot in 0..2 {
                hash.bytes(&[
                    self.weapon_ids[ship][slot].map_or(u8::MAX, |weapon| weapon as u8),
                    u8::from(self.weapon_evolved[ship][slot]),
                ]);
                self.weapon_states[ship][slot].write_state(|word| hash.word(word));
            }
            hash.bytes(&[self.weapon_fusions[ship].map_or(u8::MAX, |fusion| fusion as u8)]);
            hash.bytes(&[self.weapon_ward_charges[ship]]);
        }
        hash.word(self.nuke_active_until);
        hash.bytes(&[u8::from(self.nuke_launched)]);
        for budget in self.nuke_damage_budgets.iter() {
            hash.word(budget.owner.map_or(u64::MAX, |owner| {
                (u64::from(owner.generation) << 16) | u64::from(owner.index)
            }));
            hash.real(budget.remaining_health_damage);
        }
        for (effect_slot, effect) in self.active_weapon_effects.iter().enumerate() {
            let Some(effect) = effect else {
                continue;
            };
            hash.bytes(&[1]);
            hash.word(effect.expires_at);
            hash.word(effect.next_damage_at);
            hash_weapon_event(&mut hash, effect.event);
            if matches!(
                effect.event,
                WeaponEvent::Field {
                    weapon: WeaponId::W10TimeField,
                    kind: FieldKind::TimeSlow,
                    magnitude_permille: 150,
                    ..
                }
            ) {
                let start = effect_slot * MAX_VIRUSES;
                let targets = &self.time_field_target_damage[start..start + MAX_VIRUSES];
                hash.word(targets.iter().filter(|target| target.damage > 0.0).count() as u64);
                for (index, target) in targets.iter().enumerate() {
                    if target.damage <= 0.0 {
                        continue;
                    }
                    hash.word(index as u64);
                    hash.bytes(&target.generation.to_le_bytes());
                    hash.real(target.damage);
                }
            } else {
                hash.word(0);
            }
        }
        let active_effects = self.active_weapon_effects.iter().flatten().count();
        hash.word(active_effects as u64);
        for _ in active_effects..self.active_weapon_effects.len() {
            hash.bytes(&[0]);
        }
        for &slot in self.projectiles.slots.indices() {
            let index = usize::from(slot);
            hash.bytes(&self.boost_gate_generation[index].to_le_bytes());
            hash.word(self.boost_gate_expiry[index]);
            hash.bytes(&[self.boost_gate_mask[index]]);
            hash.bytes(&[self.boost_gate_owner[index]]);
        }
        for &slot in self.ships.slots.indices() {
            let index = usize::from(slot);
            self.ship_combat[index].hash_into(|word| hash.word(word));
            hash.word(self.graze_counts[index]);
        }
        hash.finish()
    }

    fn step_virus_abilities(&mut self) {
        let mut player_positions = [Vec2::ZERO; MAX_SHIPS];
        let mut living_players = 0_u8;
        for &slot in self.ships.slots.indices() {
            let index = usize::from(slot);
            player_positions[usize::from(living_players)] = self.ships.current[index];
            living_players += 1;
        }

        let mut ordinal = 0;
        while ordinal < self.viruses.slots.len() {
            let index = usize::from(self.viruses.slots.indices()[ordinal]);
            if self.viruses.expires_at[index].is_some_and(|expires| self.tick >= expires) {
                let id = self.viruses.slots.id_at(index).expect("live timed virus");
                self.remove_virus(id);
                continue;
            }
            if self.viruses.summon_gate[index] {
                if self.viruses.summon_armed_at[index].is_some_and(|armed| self.tick >= armed) {
                    self.viruses.summon_armed_at[index] = None;
                    self.spawn_portal_guard(index);
                }
                ordinal += 1;
                continue;
            }
            if self.viruses.rank[index] == EnemyRank::Boss && self.bosses.has_index(index) {
                ordinal += 1;
                continue;
            }
            let species = self.viruses.kind[index].expect("live virus has a species");
            if self.viruses.formation[index].is_some()
                && self
                    .tick
                    .saturating_sub(self.viruses.formation_started_at[index])
                    < u64::from(starsweep_director::FORMATION_LOCK_TICKS)
            {
                ordinal += 1;
                continue;
            }
            if self.tick >= self.viruses.ability[index].enraged_until_tick {
                self.viruses.damage_multiplier[index] = 1.0;
                if self.viruses.ability[index].resonance_source.is_some() {
                    self.viruses.ability[index].resonance_source = None;
                    self.viruses.ability[index].target_position = Vec2::ZERO;
                    self.viruses.velocity[index] = self.viruses.base_velocity[index];
                }
            }
            if self.viruses.over_shield[index] > 0.0 {
                self.viruses.over_shield[index] = (self.viruses.over_shield[index]
                    - self.viruses.max_hit_points[index] * 0.000_2)
                    .max(0.0);
            }
            let mut profile = *profile_for(species);
            if species == VirusId::Tadpole && self.viruses.summon_parent[index].is_some() {
                profile.trigger = crate::virus_behavior::AbilityTrigger::Never;
            }
            if species == VirusId::Tadpole {
                let target = self.nearest_ship_position(self.viruses.current[index]);
                let desired =
                    (target - self.viruses.current[index]).normalized() * profile.projectile_speed;
                self.viruses.velocity[index] =
                    (self.viruses.velocity[index] * 0.90 + desired * 0.10).clamp_length(210.0);
            }
            let prior_phase = self.viruses.ability[index].phase;
            let health_fraction = (self.viruses.hit_points[index]
                / self.viruses.max_hit_points[index].max(1.0))
                as f32;
            let input = VirusAbilityInput {
                tick: self.tick,
                position: self.viruses.current[index],
                health_fraction,
                player_positions,
                living_players,
            };
            let output = step_ability(&profile, &mut self.viruses.ability[index], input);

            if prior_phase == AbilityPhaseState::Idle
                && output.phase == AbilityPhaseState::Telegraph as u8
            {
                let warning_position = if species == VirusId::Ghost {
                    Vec2::new(
                        output.target_position.x.clamp(
                            self.viruses.radius[index],
                            ARENA_W - self.viruses.radius[index],
                        ),
                        (self.viruses.current[index].y - 50.0)
                            .clamp(self.viruses.radius[index], ARENA_H * 0.45),
                    )
                } else {
                    self.viruses.current[index]
                };
                self.fx.push(
                    FxKind::VirusWarning,
                    warning_position,
                    profile.telegraph_ticks as f32 / 60.0,
                    crate::virus_behavior::species_index(species) as u8,
                );
            }
            if output.teleport {
                let landing = Vec2::new(
                    output.target_position.x.clamp(
                        self.viruses.radius[index],
                        ARENA_W - self.viruses.radius[index],
                    ),
                    (self.viruses.current[index].y - 50.0)
                        .clamp(self.viruses.radius[index], ARENA_H * 0.45),
                );
                self.viruses.current[index] = landing;
                self.viruses.previous[index] = landing;
                self.viruses.ability[index].vulnerable_until_tick = self.tick.saturating_add(60);
                self.fx.push(
                    FxKind::VirusTeleport,
                    landing,
                    profile.radius,
                    species_index(species) as u8,
                );
            }

            if output.start_active {
                self.activate_virus_ability(index, profile, output);
                if profile.kind == AbilityKind::SporeCloud {
                    self.spawn_spore_clouds(index, profile);
                }
            }
            if prior_phase == AbilityPhaseState::Active
                || self.viruses.ability[index].phase == AbilityPhaseState::Active
            {
                self.advance_virus_ability(index, profile, output);
            } else if matches!(
                profile.kind,
                AbilityKind::TailwindDash
                    | AbilityKind::LaneCharge
                    | AbilityKind::QuantumShift
                    | AbilityKind::BerserkCharge
            ) {
                self.viruses.velocity[index] = self.viruses.base_velocity[index];
            } else {
                self.viruses.velocity[index] = self.viruses.velocity[index].clamp_length(420.0);
            }
            if self.viruses.ability[index].phase == AbilityPhaseState::Recovery
                && matches!(
                    profile.kind,
                    AbilityKind::TailwindDash
                        | AbilityKind::LaneCharge
                        | AbilityKind::QuantumShift
                        | AbilityKind::BerserkCharge
                )
            {
                self.viruses.velocity[index] = self.viruses.base_velocity[index];
            }
            if output.fire_projectiles {
                self.fire_virus_pattern(index, profile);
            }
            if output.finish_cycle {
                self.fx.push(
                    FxKind::VirusAbility,
                    self.viruses.current[index],
                    profile.strength,
                    species_index(species) as u8,
                );
            }
            ordinal += 1;
        }
    }

    fn resolve_virus_boundaries(&mut self) {
        for &slot in self.viruses.slots.indices() {
            let index = usize::from(slot);
            let radius = self.viruses.radius[index];
            let mut position = self.viruses.current[index];
            let mut velocity = self.viruses.velocity[index];
            let mut hit_wall = false;
            let boss_stage = self.viruses.rank[index] == EnemyRank::Boss
                && self.bosses.has_index(index)
                && self.viruses.formation[index].is_none();
            let top = if boss_stage { ARENA_H * 0.16 } else { radius };
            let bottom = if boss_stage {
                ARENA_H * 0.36
            } else {
                ARENA_H - radius
            };
            if position.x < radius {
                position.x = radius;
                velocity.x = velocity.x.abs();
                hit_wall = true;
            } else if position.x > ARENA_W - radius {
                position.x = ARENA_W - radius;
                velocity.x = -velocity.x.abs();
                hit_wall = true;
            }
            if position.y < top {
                position.y = top;
                velocity.y = velocity.y.abs();
                hit_wall = true;
            } else if position.y > bottom {
                position.y = bottom;
                velocity.y = -velocity.y.abs();
                hit_wall = true;
            }

            if hit_wall
                && self.viruses.kind[index] == Some(VirusId::Charger)
                && self.viruses.ability[index].phase == AbilityPhaseState::Active
            {
                let profile = profile_for(VirusId::Charger);
                self.viruses.ability[index].phase = AbilityPhaseState::Recovery;
                self.viruses.ability[index].timer_ticks = profile.recovery_ticks;
                self.viruses.ability[index].vulnerable_until_tick = self.tick.saturating_add(36);
                self.viruses.velocity[index] = Vec2::ZERO;
                self.fx
                    .push(FxKind::Vulnerability, position, profile.radius, 10);
            } else {
                self.viruses.velocity[index] = velocity.clamp_length(1_500.0);
            }
            self.viruses.current[index] = position;
        }
    }

    fn expire_spore_clouds(&mut self) {
        for cloud in self.spore_clouds.iter_mut() {
            if cloud.is_some_and(|cloud| self.tick >= cloud.view.expires_at_tick) {
                *cloud = None;
                self.active_spore_clouds = self.active_spore_clouds.saturating_sub(1);
            }
        }
    }

    fn spawn_spore_clouds(&mut self, index: usize, profile: VirusAbilityProfile) {
        let Some(owner) = self.viruses.slots.id_at(index) else {
            return;
        };
        let center = self.viruses.current[index];
        let count = profile.projectile_count.min(3);
        for cloud_index in 0..count {
            let slot = self.spore_clouds.iter().position(Option::is_none);
            let Some(slot) = slot else { break };
            let offset = f32::from(cloud_index) - f32::from(count.saturating_sub(1)) * 0.5;
            let position = Vec2::new(
                (center.x + offset * 52.0).clamp(profile.radius, ARENA_W - profile.radius),
                center.y.clamp(profile.radius, ARENA_H * 0.45),
            );
            let view = SporeCloudView {
                position,
                radius: profile.radius,
                expires_at_tick: self.tick.saturating_add(u64::from(profile.active_ticks)),
                owner,
            };
            self.spore_clouds[slot] = Some(SporeCloud { view });
            self.active_spore_clouds += 1;
            self.fx
                .push(FxKind::VirusAbility, position, profile.radius, 6);
        }
    }

    fn burn_spore_cloud(&mut self, cloud_slot: usize, element: Element, owner: u8) {
        if !matches!(
            element,
            Element::Thermal | Element::Corrosive | Element::Volt | Element::Radiant
        ) {
            return;
        }
        let Some(mut cloud) = self.spore_clouds[cloud_slot].take() else {
            return;
        };
        cloud.view.radius *= 0.65;
        if cloud.view.radius <= 20.0 {
            self.active_spore_clouds = self.active_spore_clouds.saturating_sub(1);
        } else {
            self.spore_clouds[cloud_slot] = Some(cloud);
        }
        let radius_squared = f64::from(cloud.view.radius).powi(2);
        let status_element = match element {
            Element::Thermal => Element::Thermal,
            Element::Corrosive => Element::Corrosive,
            Element::Volt => Element::Volt,
            Element::Radiant => Element::Radiant,
            Element::Cryo | Element::Gravity => unreachable!("filtered special burn element"),
        };
        let hit = DamagePacket::new(12.0, DamageKind::MainWeapon)
            .with_stagger(12.0)
            .with_status(StatusApplication::default_for(status_element));
        let mut ordinal = 0;
        while ordinal < self.viruses.slots.len() {
            let index = usize::from(self.viruses.slots.indices()[ordinal]);
            let delta = self.viruses.current[index] - cloud.view.position;
            if f64::from(delta.x).powi(2) + f64::from(delta.y).powi(2) > radius_squared {
                ordinal += 1;
                continue;
            }
            let outcome = self.viruses.apply_hit(index, hit, self.tick);
            let target = self.viruses.slots.id_at(index).expect("live burn target");
            self.emit_virus_damage_events(target, self.viruses.current[index], outcome, owner);
            if outcome.killed {
                let id = target;
                let position = self.viruses.current[index];
                if self.defer_boss_finisher(id, owner) {
                    ordinal += 1;
                } else {
                    self.queue_virus_death_effect(index, owner);
                    self.remove_virus(id);
                    self.eliminations = self.eliminations.saturating_add(1);
                    if usize::from(owner) < MAX_SHIPS
                        && self.ships.slots.id_at(usize::from(owner)).is_some()
                    {
                        self.ship_combat[usize::from(owner)].record_kill(self.tick);
                    }
                    self.fx.push(FxKind::Destruction, position, 12.0, 6);
                }
            } else {
                ordinal += 1;
            }
        }
        self.fx.push(
            FxKind::Destruction,
            cloud.view.position,
            cloud.view.radius,
            6,
        );
    }

    fn activate_virus_ability(
        &mut self,
        index: usize,
        profile: VirusAbilityProfile,
        output: VirusAbilityOutput,
    ) {
        let species = profile.species;
        match profile.kind {
            AbilityKind::BerserkCharge => {
                let state = &mut self.viruses.ability[index];
                state.enraged_until_tick =
                    self.tick.saturating_add(u64::from(profile.active_ticks));
                state.vulnerable_until_tick = state.enraged_until_tick;
                self.viruses.velocity[index] = output.dash_velocity.clamp_length(220.0);
            }
            AbilityKind::TailwindDash | AbilityKind::LaneCharge => {
                self.viruses.velocity[index] =
                    output.dash_velocity.clamp_length(profile.projectile_speed);
                self.fx.push(
                    FxKind::VirusDash,
                    self.viruses.current[index],
                    profile.radius,
                    species_index(species) as u8,
                );
            }
            AbilityKind::QuantumShift => {
                self.viruses.velocity[index] =
                    output.dash_velocity.clamp_length(profile.projectile_speed);
            }
            _ => {}
        }
    }

    fn advance_virus_ability(
        &mut self,
        index: usize,
        profile: VirusAbilityProfile,
        output: VirusAbilityOutput,
    ) {
        let species = profile.species;
        match profile.kind {
            AbilityKind::TailwindDash | AbilityKind::LaneCharge | AbilityKind::QuantumShift => {
                if output.finish_active {
                    if profile.kind == AbilityKind::QuantumShift {
                        self.viruses.ability[index].vulnerable_until_tick =
                            self.tick.saturating_add(60);
                        self.fx.push(
                            FxKind::Vulnerability,
                            self.viruses.current[index],
                            1.0,
                            species_index(profile.species) as u8,
                        );
                    }
                    self.viruses.velocity[index] = self.viruses.base_velocity[index];
                } else {
                    self.viruses.velocity[index] = self.viruses.ability[index]
                        .dash_velocity
                        .clamp_length(profile.projectile_speed);
                }
            }
            AbilityKind::BerserkCharge => {
                self.viruses.velocity[index] = if output.finish_active {
                    self.viruses.base_velocity[index]
                } else {
                    self.viruses.ability[index]
                        .dash_velocity
                        .clamp_length(220.0)
                };
            }
            _ => {}
        }

        if profile.kind == AbilityKind::GravityWell || profile.kind == AbilityKind::SporeCloud {
            let center = self.viruses.current[index];
            let radius_squared = f64::from(profile.radius).powi(2);
            for &ship_slot in self.ships.slots.indices() {
                let ship_index = usize::from(ship_slot);
                let delta = self.ships.current[ship_index] - center;
                if f64::from(delta.x).powi(2) + f64::from(delta.y).powi(2) <= radius_squared {
                    self.ships.slow_ticks[ship_index] = self.ships.slow_ticks[ship_index].max(2);
                }
            }
        }

        if !output.apply_effect {
            if profile.kind == AbilityKind::GravityWell || profile.kind == AbilityKind::SporeCloud {
                for &slot in self.enemy_orbs.slots.indices() {
                    let orb_index = usize::from(slot);
                    let delta = self.enemy_orbs.current[orb_index] - self.viruses.current[index];
                    if delta.length_squared() <= profile.radius * profile.radius {
                        self.enemy_orbs.slow_ticks[orb_index] =
                            self.enemy_orbs.slow_ticks[orb_index].max(2);
                    }
                }
                if profile.kind == AbilityKind::SporeCloud {
                    for &slot in self.projectiles.slots.indices() {
                        let bullet = usize::from(slot);
                        if (self.projectiles.current[bullet] - self.viruses.current[index])
                            .length_squared()
                            <= profile.radius * profile.radius
                        {
                            self.projectiles.shots[bullet].expires_at = Some(self.tick);
                        }
                    }
                }
            }
            return;
        }

        self.fx.push(
            FxKind::VirusAbility,
            self.viruses.current[index],
            profile.strength,
            species_index(species) as u8,
        );
        match profile.kind {
            AbilityKind::ClusterResonance => self.apply_cluster_resonance(index, profile),
            AbilityKind::Shockwave => self.apply_shockwave(index, profile),
            AbilityKind::GravityWell | AbilityKind::SporeCloud => {
                self.apply_control_field(index, profile)
            }
            AbilityKind::LarvaHatch | AbilityKind::SummonGate => self.spawn_guards(index, profile),
            AbilityKind::BloodSiphon => self.apply_siphon(index, profile),
            AbilityKind::MagnetPulse => self.apply_magnet(index, profile),
            AbilityKind::FrostPulse => self.apply_frost(index, profile),
            AbilityKind::DevourerBite => self.apply_devourer(index, profile),
            AbilityKind::NaniteRepair => self.apply_repair(index, profile),
            AbilityKind::DeathInfection => self.apply_infection(index, profile),
            AbilityKind::TwinArc
            | AbilityKind::TailwindDash
            | AbilityKind::BerserkCharge
            | AbilityKind::NovaCountdown
            | AbilityKind::LaneCharge
            | AbilityKind::PrismGuard
            | AbilityKind::PredictiveVolley
            | AbilityKind::PhaseShield
            | AbilityKind::QuantumShift => {}
        }
    }

    fn apply_cluster_resonance(&mut self, index: usize, profile: VirusAbilityProfile) {
        let Some(source) = self.viruses.slots.id_at(index) else {
            return;
        };
        let center = self.viruses.current[index];
        let radius_squared = profile.radius * profile.radius;
        let expires = self.tick.saturating_add(u64::from(profile.active_ticks));
        let column = (center.x.max(0.0) / CELL_SIZE) as usize;
        let row = (center.y.max(0.0) / CELL_SIZE) as usize;
        let cell = row.min(GRID_ROWS - 1) * GRID_COLS + column.min(GRID_COLS - 1);
        if self.tick < self.resonance_ready_at[cell] {
            return;
        }
        self.resonance_ready_at[cell] = self
            .tick
            .saturating_add(u64::from(profile.pulse_interval_ticks));
        let mut affected = [u16::MAX; MAX_VIRUSES];
        let mut affected_count = 0;
        self.virus_grid
            .query_radius(center, profile.radius, |slot| {
                if affected_count < affected.len() {
                    affected[affected_count] = slot as u16;
                    affected_count += 1;
                }
            });
        for slot in affected.into_iter().take(affected_count) {
            let target = usize::from(slot);
            if self.viruses.slots.id_at(target).is_some()
                && self.viruses.kind[target] == Some(profile.species)
                && (self.viruses.current[target] - center).length_squared() <= radius_squared
            {
                self.viruses.damage_multiplier[target] = profile.strength;
                self.viruses.velocity[target] =
                    (self.viruses.base_velocity[target] * profile.strength).clamp_length(420.0);
                self.viruses.ability[target].enraged_until_tick = expires;
                self.viruses.ability[target].resonance_source = Some(source);
                self.viruses.ability[target].target_position = center;
            }
        }
    }

    fn apply_shockwave(&mut self, index: usize, profile: VirusAbilityProfile) {
        let center = self.viruses.current[index];
        let radius_squared = profile.radius * profile.radius;
        let mut candidates = [u16::MAX; MAX_VIRUSES];
        let mut candidate_count = 0;
        self.virus_grid
            .query_radius(center, profile.radius, |slot| {
                if candidate_count < candidates.len() {
                    candidates[candidate_count] = slot as u16;
                    candidate_count += 1;
                }
            });
        for slot in candidates.into_iter().take(candidate_count) {
            let target = usize::from(slot);
            if target == index {
                continue;
            }
            let delta = self.viruses.current[target] - center;
            if delta.length_squared() <= radius_squared {
                self.viruses.velocity[target] = (self.viruses.velocity[target]
                    + delta.normalized() * profile.projectile_speed)
                    .clamp_length(420.0);
            }
        }
        let mut ships = [u16::MAX; MAX_SHIPS];
        let mut ship_count = 0;
        for &slot in self.ships.slots.indices() {
            ships[ship_count] = slot;
            ship_count += 1;
        }
        for slot in ships.into_iter().take(ship_count) {
            let target = usize::from(slot);
            let delta = self.ships.current[target] - center;
            if delta.length_squared() <= radius_squared {
                self.ships.current[target] = (self.ships.current[target]
                    + delta.normalized() * (profile.projectile_speed * DT))
                    .clamp_length(ARENA_W.max(ARENA_H));
            }
        }
    }

    fn apply_control_field(&mut self, index: usize, profile: VirusAbilityProfile) {
        let center = self.viruses.current[index];
        let radius_squared = profile.radius * profile.radius;
        let slow_ticks = profile.active_ticks;
        let mut candidates = [u16::MAX; MAX_VIRUSES];
        let mut candidate_count = 0;
        self.virus_grid
            .query_radius(center, profile.radius, |slot| {
                if candidate_count < candidates.len() {
                    candidates[candidate_count] = slot as u16;
                    candidate_count += 1;
                }
            });
        for slot in candidates.into_iter().take(candidate_count) {
            let target = usize::from(slot);
            if target != index
                && (self.viruses.current[target] - center).length_squared() <= radius_squared
            {
                self.viruses.slow_ticks[target] = self.viruses.slow_ticks[target].max(slow_ticks);
            }
        }
        let mut ships = [u16::MAX; MAX_SHIPS];
        let mut ship_count = 0;
        for &slot in self.ships.slots.indices() {
            ships[ship_count] = slot;
            ship_count += 1;
        }
        for slot in ships.into_iter().take(ship_count) {
            let ship = usize::from(slot);
            if (self.ships.current[ship] - center).length_squared() <= radius_squared {
                self.ships.slow_ticks[ship] = self.ships.slow_ticks[ship].max(slow_ticks);
            }
        }
        let mut orbs = [u16::MAX; MAX_ENEMY_ORBS];
        let mut orb_count = 0;
        for &slot in self.enemy_orbs.slots.indices() {
            orbs[orb_count] = slot;
            orb_count += 1;
        }
        for slot in orbs.into_iter().take(orb_count) {
            let orb = usize::from(slot);
            if (self.enemy_orbs.current[orb] - center).length_squared() <= radius_squared {
                self.enemy_orbs.slow_ticks[orb] = self.enemy_orbs.slow_ticks[orb].max(slow_ticks);
            }
        }
    }

    fn apply_siphon(&mut self, index: usize, profile: VirusAbilityProfile) {
        if self.viruses.statuses[index].is_active(Element::Thermal, self.tick)
            || self.viruses.statuses[index].is_active(Element::Corrosive, self.tick)
        {
            self.viruses.ability[index].vulnerable_until_tick = self.tick.saturating_add(48);
            self.fx.push(
                FxKind::Vulnerability,
                self.viruses.current[index],
                profile.radius,
                7,
            );
            return;
        }
        let center = self.viruses.current[index];
        let mut selected = None;
        let mut lowest_fraction = f64::INFINITY;
        for &slot in self.viruses.slots.indices() {
            let target = usize::from(slot);
            if target == index
                || (self.viruses.current[target] - center).length_squared()
                    > profile.radius * profile.radius
            {
                continue;
            }
            let fraction =
                self.viruses.hit_points[target] / self.viruses.max_hit_points[target].max(1.0);
            if fraction < lowest_fraction {
                lowest_fraction = fraction;
                selected = Some(target);
            }
        }
        let Some(target) = selected else { return };
        self.viruses.ability[index].target_position = self.viruses.current[target];
        let siphon = profile.damage.min(self.viruses.hit_points[target]);
        self.viruses.hit_points[target] -= siphon;
        if let Some(element) = self.viruses.kind[target].and_then(virus_element) {
            let snapshot = self.viruses.statuses[target].snapshot();
            self.viruses.statuses[index].inherit_statuses(snapshot, self.tick);
            let _ = self.viruses.apply_hit(
                index,
                DamagePacket::new(0.0, DamageKind::Kinetic)
                    .with_status(StatusApplication::default_for(element)),
                self.tick,
            );
        }
        let healed = (self.viruses.max_hit_points[index] - self.viruses.hit_points[index]).max(0.0);
        self.viruses.hit_points[index] += healed.min(siphon);
        let overflow = (siphon - healed).max(0.0);
        let cap = self.viruses.max_hit_points[index] * f64::from(profile.strength);
        self.viruses.over_shield[index] = (self.viruses.over_shield[index] + overflow).min(cap);
        if self.viruses.hit_points[target] <= 0.0 {
            if let Some(id) = self.viruses.slots.id_at(target) {
                if !self.defer_boss_finisher(id, u8::MAX) {
                    self.queue_virus_death_effect(target, u8::MAX);
                    self.remove_virus(id);
                    self.eliminations = self.eliminations.saturating_add(1);
                }
            }
        }
    }

    fn apply_magnet(&mut self, index: usize, profile: VirusAbilityProfile) {
        let origin = self.viruses.current[index];
        for &slot in self.ships.slots.indices() {
            let ship = usize::from(slot);
            let delta = origin - self.ships.current[ship];
            let distance = delta.length();
            if distance <= 0.0 || distance > profile.radius {
                continue;
            }
            let safe_distance =
                self.viruses.radius[index] + self.ships.radius[ship] + profile.strength;
            let step = profile.projectile_speed * DT;
            let new_distance = (distance - step).max(safe_distance);
            self.ships.current[ship] = origin - delta.normalized() * new_distance;
        }
        self.fx.push(
            FxKind::VirusAbility,
            origin,
            profile.radius,
            species_index(profile.species) as u8,
        );
    }

    fn apply_frost(&mut self, index: usize, profile: VirusAbilityProfile) {
        let center = self.viruses.current[index];
        let radius_squared = profile.radius * profile.radius;
        let freeze_now = self.viruses.ability[index].charges > 0;
        if freeze_now {
            self.viruses.ability[index].charges = 0;
        } else {
            self.viruses.ability[index].charges = 1;
        }
        for &slot in self.ships.slots.indices() {
            let ship = usize::from(slot);
            if (self.ships.current[ship] - center).length_squared() <= radius_squared {
                if freeze_now {
                    self.ships.frozen_ticks[ship] = 66;
                } else {
                    self.ships.slow_ticks[ship] = 90;
                }
            }
        }
    }

    fn apply_devourer(&mut self, index: usize, profile: VirusAbilityProfile) {
        let center = self.viruses.current[index];
        let source_rank = self.viruses.rank[index] as u8;
        let source_level = self.viruses.split_level[index];
        let radius_squared = profile.radius * profile.radius;
        let mut target = None;
        let mut weakest_hp = f64::INFINITY;
        for &slot in self.viruses.slots.indices() {
            let candidate = usize::from(slot);
            if candidate == index {
                continue;
            }
            let candidate_rank = self.viruses.rank[candidate] as u8;
            if source_rank == EnemyRank::Normal as u8 {
                if self.viruses.split_level[candidate] >= source_level {
                    continue;
                }
            } else if candidate_rank.saturating_add(1) != source_rank {
                continue;
            }
            if (self.viruses.current[candidate] - center).length_squared() <= radius_squared
                && self.viruses.hit_points[candidate] < weakest_hp
            {
                target = Some(candidate);
                weakest_hp = self.viruses.hit_points[candidate];
            }
        }
        if let Some(target) = target {
            let id = self
                .viruses
                .slots
                .id_at(target)
                .expect("devourable virus is alive");
            let position = self.viruses.current[target];
            let growth = (self.viruses.max_hit_points[index] * 0.12).min(weakest_hp);
            self.viruses.max_hit_points[index] += growth;
            self.viruses.hit_points[index] += growth;
            self.viruses.radius[index] = (self.viruses.radius[index] + 6.0).min(132.0);
            self.remove_virus(id);
            self.eliminations = self.eliminations.saturating_add(1);
            self.fx
                .push(FxKind::Destruction, position, growth as f32, 17);
        }
    }

    fn shorten_gravity_well(&mut self, index: usize, profile: VirusAbilityProfile) {
        let center = self.viruses.current[index];
        let radius_squared = profile.radius * profile.radius;
        let remaining_slow = 18;
        self.viruses.ability[index].phase = AbilityPhaseState::Recovery;
        self.viruses.ability[index].timer_ticks = profile.recovery_ticks;
        for &slot in self.viruses.slots.indices() {
            let target = usize::from(slot);
            if target != index
                && (self.viruses.current[target] - center).length_squared() <= radius_squared
            {
                self.viruses.slow_ticks[target] =
                    self.viruses.slow_ticks[target].min(remaining_slow);
            }
        }
        for &slot in self.ships.slots.indices() {
            let target = usize::from(slot);
            if (self.ships.current[target] - center).length_squared() <= radius_squared {
                self.ships.slow_ticks[target] = self.ships.slow_ticks[target].min(remaining_slow);
            }
        }
        for &slot in self.enemy_orbs.slots.indices() {
            let target = usize::from(slot);
            if (self.enemy_orbs.current[target] - center).length_squared() <= radius_squared {
                self.enemy_orbs.slow_ticks[target] =
                    self.enemy_orbs.slow_ticks[target].min(remaining_slow);
            }
        }
        self.fx
            .push(FxKind::Vulnerability, center, profile.radius, 3);
    }

    fn apply_repair(&mut self, index: usize, profile: VirusAbilityProfile) {
        let center = self.viruses.current[index];
        let radius_squared = profile.radius * profile.radius;
        for &slot in self.viruses.slots.indices() {
            let target = usize::from(slot);
            if target == index
                || (self.viruses.current[target] - center).length_squared() > radius_squared
            {
                continue;
            }
            let efficiency = self.viruses.statuses[target].healing_multiplier(self.tick);
            let anti_heal = self.viruses.statuses[target].is_active(Element::Corrosive, self.tick);
            let efficiency = if anti_heal {
                efficiency * 0.30
            } else {
                efficiency
            };
            self.viruses.hit_points[target] = (self.viruses.hit_points[target]
                + profile.damage * efficiency)
                .min(self.viruses.max_hit_points[target]);
            self.viruses.shield[target] = (self.viruses.shield[target]
                + profile.damage * efficiency * 0.25)
                .min(self.viruses.max_shield[target]);
        }
    }

    fn apply_infection(&mut self, index: usize, profile: VirusAbilityProfile) {
        self.viruses.ability[index].death_armed = true;
        let center = self.viruses.current[index];
        let radius_squared = profile.radius * profile.radius;
        let mut marked = 0;
        let mut ordinal = 0;
        while ordinal < self.viruses.slots.len() && marked < profile.summon_cap {
            let target = usize::from(self.viruses.slots.indices()[ordinal]);
            if target == index {
                ordinal += 1;
                continue;
            }
            if (self.viruses.current[target] - center).length_squared() <= radius_squared
                && !self.viruses.infected[target]
            {
                self.viruses.infected[target] = true;
                marked += 1;
                self.fx.push(
                    FxKind::VirusWarning,
                    self.viruses.current[target],
                    profile.radius,
                    19,
                );
            }
            ordinal += 1;
        }
    }

    fn spawn_guards(&mut self, index: usize, profile: VirusAbilityProfile) {
        let state = &mut self.viruses.ability[index];
        if state.offspring_count >= profile.summon_cap {
            return;
        }
        let remaining = profile.summon_cap - state.offspring_count;
        let count = profile.projectile_count.min(remaining);
        for guard in 0..count {
            let offset = f32::from(guard) * 18.0 - f32::from(count.saturating_sub(1)) * 9.0;
            let mut spec = VirusSpec::normal(
                if profile.kind == AbilityKind::SummonGate {
                    VirusId::Summoner
                } else {
                    VirusId::Tadpole
                },
                Vec2::new(
                    self.viruses.current[index].x + offset,
                    self.viruses.current[index].y + 20.0,
                ),
            );
            spec.rank = EnemyRank::Normal;
            spec.summon_gate = profile.kind == AbilityKind::SummonGate;
            spec.radius = if spec.summon_gate { 14.0 } else { 7.0 };
            spec.position.y = spec.position.y.clamp(spec.radius, ARENA_H * 0.45);
            spec.hit_points = if spec.summon_gate { 45.0 } else { 8.0 };
            spec.shield = 0.0;
            spec.velocity = Vec2::new(offset * 0.5, profile.projectile_speed);
            spec.split_level = self.viruses.split_level[index];
            spec.lifespan_ticks = if profile.kind == AbilityKind::LarvaHatch {
                Some(360)
            } else {
                Some(900)
            };
            let Some(parent) = self.viruses.slots.id_at(index) else {
                break;
            };
            let _ = self.spawn_virus_child(spec, parent);
        }
    }

    fn spawn_portal_guard(&mut self, portal_index: usize) {
        let Some(parent) = self.viruses.summon_parent[portal_index]
            .filter(|parent| self.viruses.slots.contains(*parent))
        else {
            return;
        };
        let parent_rank = self.viruses.rank[parent.index()];
        let position = self.viruses.current[portal_index];
        let mut guard = VirusSpec::normal(VirusId::Fast, position);
        guard.rank = if parent_rank == EnemyRank::Boss {
            EnemyRank::MiniBoss
        } else {
            EnemyRank::Elite
        };
        guard.radius = 18.0;
        guard.hit_points = if guard.rank == EnemyRank::MiniBoss {
            75.0
        } else {
            35.0
        };
        guard.velocity = Vec2::new(0.0, 180.0);
        guard.lifespan_ticks = Some(900);
        let _ = self.spawn_virus_child(guard, self.viruses.slots.id_at(portal_index).unwrap());
        self.fx.push(FxKind::VirusAbility, position, 48.0, 20);
    }

    fn nearest_ship_position(&self, origin: Vec2) -> Vec2 {
        let mut target = Vec2::new(ARENA_W * 0.5, ARENA_H * 0.8);
        let mut distance = f32::INFINITY;
        for &slot in self.ships.slots.indices() {
            let ship = self.ships.current[usize::from(slot)];
            let candidate = (ship - origin).length_squared();
            if candidate < distance {
                distance = candidate;
                target = ship;
            }
        }
        target
    }

    fn nearest_ship_velocity(&self, origin: Vec2) -> Vec2 {
        let mut target = Vec2::ZERO;
        let mut distance = f32::INFINITY;
        for &slot in self.ships.slots.indices() {
            let index = usize::from(slot);
            let candidate = (self.ships.current[index] - origin).length_squared();
            if candidate < distance {
                distance = candidate;
                target = self.ships.velocity[index];
            }
        }
        target
    }

    fn fire_virus_pattern(&mut self, index: usize, profile: VirusAbilityProfile) {
        const RADIAL: [Vec2; 8] = [
            Vec2::new(1.0, 0.0),
            Vec2::new(0.707_106_77, 0.707_106_77),
            Vec2::new(0.0, 1.0),
            Vec2::new(-0.707_106_77, 0.707_106_77),
            Vec2::new(-1.0, 0.0),
            Vec2::new(-0.707_106_77, -0.707_106_77),
            Vec2::new(0.0, -1.0),
            Vec2::new(0.707_106_77, -0.707_106_77),
        ];
        let position = self.viruses.current[index];
        let target = self.nearest_ship_position(position);
        let mut aimed = (target - position).normalized();
        let ability = self.viruses.ability[index];
        let active_elapsed = profile.active_ticks.saturating_sub(ability.timer_ticks);
        let reverse_arc = profile.kind == AbilityKind::TwinArc
            && (active_elapsed / profile.pulse_interval_ticks.max(1)) % 2 == 1;
        if profile.kind == AbilityKind::PredictiveVolley {
            aimed =
                ((target + self.nearest_ship_velocity(position) * 0.45) - position).normalized();
        }
        let count = if profile.kind == AbilityKind::TwinArc {
            profile.projectile_count.min(4)
        } else {
            profile.projectile_count.min(16)
        };
        for projectile_index in 0..count {
            let direction = match profile.pattern {
                ProjectilePattern::Aimed | ProjectilePattern::Beam => aimed,
                ProjectilePattern::Fan | ProjectilePattern::DelayedArc => {
                    let spread = f32::from(projectile_index) - f32::from(count - 1) * 0.5;
                    let handedness = if reverse_arc { -1.0 } else { 1.0 };
                    (aimed + Vec2::new(-aimed.y, aimed.x) * (spread * 0.22 * handedness))
                        .normalized()
                }
                ProjectilePattern::Radial | ProjectilePattern::Spiral => {
                    let shift = if profile.pattern == ProjectilePattern::Spiral {
                        (self.viruses.ability[index].cycles as usize
                            + usize::from(projectile_index))
                            % RADIAL.len()
                    } else {
                        (self.game_rng.next_u32() as usize + usize::from(projectile_index))
                            % RADIAL.len()
                    };
                    RADIAL[shift]
                }
                ProjectilePattern::Cross => match projectile_index % 4 {
                    0 => Vec2::new(1.0, 0.0),
                    1 => Vec2::new(0.0, 1.0),
                    2 => Vec2::new(-1.0, 0.0),
                    _ => Vec2::new(0.0, -1.0),
                },
            };
            let _ = self.enemy_orbs.spawn(
                EnemyOrbSpec {
                    position,
                    velocity: direction * profile.projectile_speed.max(180.0),
                    radius: if profile.pattern == ProjectilePattern::Beam {
                        6.0
                    } else {
                        4.0
                    },
                    lifespan: Some(600),
                    damage: profile.damage,
                },
                self.tick,
            );
        }
    }

    fn queue_virus_death_effect(&mut self, index: usize, owner_slot: u8) {
        let species = self.viruses.kind[index].expect("live virus has a species");
        if self.viruses.summon_parent[index].is_some() {
            return;
        }
        let infected = self.viruses.infected[index]
            && self.viruses.split_level[index] < 4
            && self.viruses.ability[index].offspring_count < 2;
        let death_armed = self.viruses.ability[index].death_armed
            && self.viruses.split_level[index] < 4
            && self.viruses.ability[index].offspring_count < 2;
        let kind = if species == VirusId::Explode {
            Some(DeathSpellKind::Explosion)
        } else if species == VirusId::Mid {
            Some(DeathSpellKind::Implosion)
        } else if death_armed || infected || species == VirusId::Split {
            Some(DeathSpellKind::Infection)
        } else {
            None
        };
        let Some(kind) = kind else { return };
        let profile = *profile_for(species);
        let Some(slot) = self.death_spells.iter().position(Option::is_none) else {
            return;
        };
        let ticks_left = match kind {
            DeathSpellKind::Explosion => 54,
            DeathSpellKind::Infection => profile.telegraph_ticks,
            DeathSpellKind::Implosion => 24,
        };
        let radius = if kind == DeathSpellKind::Explosion {
            match self.viruses.rank[index] {
                EnemyRank::Normal => profile.radius * 0.4,
                EnemyRank::Elite => profile.radius * 0.6,
                EnemyRank::MiniBoss => profile.radius * 0.8,
                EnemyRank::Boss => profile.radius.min(210.0),
            }
        } else {
            profile.radius
        };
        let spell = DeathSpell {
            kind,
            position: self.viruses.current[index],
            ticks_left,
            radius,
            damage: profile.damage,
            split_level: self.viruses.split_level[index],
            offspring_count: 2_u8
                .saturating_sub(self.viruses.ability[index].offspring_count)
                .min(2),
            owner_slot,
        };
        self.death_spells[slot] = Some(spell);
        self.fx.push(
            FxKind::VirusDeath,
            spell.position,
            spell.radius,
            species_index(species) as u8,
        );
    }

    fn resolve_death_spells(&mut self) {
        for slot in 0..MAX_DEATH_SPELLS {
            let Some(mut spell) = self.death_spells[slot] else {
                continue;
            };
            if spell.ticks_left > 0 {
                spell.ticks_left -= 1;
                if spell.ticks_left > 0 {
                    self.death_spells[slot] = Some(spell);
                    self.fx.push(
                        FxKind::VirusWarning,
                        spell.position,
                        spell.radius,
                        spell.kind as u8,
                    );
                    continue;
                }
            }
            self.death_spells[slot] = None;
            match spell.kind {
                DeathSpellKind::Explosion => self.resolve_explosion(spell),
                DeathSpellKind::Infection => self.resolve_infected_split(spell),
                DeathSpellKind::Implosion => self.resolve_implosion(spell),
            }
        }
    }

    fn resolve_implosion(&mut self, spell: DeathSpell) {
        let radius_squared = f64::from(spell.radius).powi(2);
        for &slot in self.viruses.slots.indices() {
            let index = usize::from(slot);
            let delta = spell.position - self.viruses.current[index];
            if f64::from(delta.x).powi(2) + f64::from(delta.y).powi(2) <= radius_squared {
                self.viruses.velocity[index] =
                    (self.viruses.velocity[index] + delta.normalized() * 180.0).clamp_length(420.0);
            }
        }
        self.fx.push(
            FxKind::VirusAbility,
            spell.position,
            spell.radius,
            species_index(VirusId::Mid) as u8,
        );
    }

    fn try_capture_death_spell(&mut self, source: usize, ship: usize, input: &FrameInput) -> bool {
        if !input.pilots.get(ship).is_some_and(|pilot| pilot.overdrive)
            || self.ship_combat[ship].overdrive().charge_basis_points() < 8_000
        {
            return false;
        }
        let target = self.viruses.current[source];
        let capture = self.death_spells.iter().position(|spell| {
            spell.is_some_and(|spell| (spell.position - target).length() <= spell.radius)
        });
        let Some(slot) = capture else { return false };
        self.death_spells[slot] = None;
        self.ship_combat[ship].overdrive_mut().charge(2_000);
        self.fx.push(FxKind::Overdrive, target, 0.2, ship as u8);
        true
    }

    fn resolve_explosion(&mut self, spell: DeathSpell) {
        let radius_squared = f64::from(spell.radius).powi(2);
        for ship_slot in 0..MAX_SHIPS {
            let Some(ship_id) = self.ships.slots.id_at(ship_slot) else {
                continue;
            };
            if (self.ships.current[ship_slot] - spell.position).length_squared() as f64
                > radius_squared
            {
                continue;
            }
            let ship = ship_id.index();
            if self.ships.shield[ship] > 0.0 {
                self.ships.shield[ship] = (self.ships.shield[ship] - 1.0).max(0.0);
            } else {
                self.ships.lives[ship] = self.ships.lives[ship].saturating_sub(1);
                self.ships.hit_points[ship] = self.ships.max_hit_points[ship];
                if self.ships.lives[ship] == 0 {
                    self.ships.slots.remove(ship_id);
                } else {
                    self.ships.invincible_ticks[ship] = SHIP_INVINCIBLE_TICKS;
                }
            }
            self.fx.push(
                FxKind::ShipHit,
                self.ships.current[ship],
                1.0,
                ship_id.index as u8,
            );
        }
        let damage = DamagePacket::new(spell.damage, DamageKind::Kinetic);
        let mut ordinal = 0;
        while ordinal < self.viruses.slots.len() {
            let index = usize::from(self.viruses.slots.indices()[ordinal]);
            if (self.viruses.current[index] - spell.position).length_squared() as f64
                > radius_squared
            {
                ordinal += 1;
                continue;
            }
            let outcome = self.viruses.apply_hit(index, damage, self.tick);
            let target = self
                .viruses
                .slots
                .id_at(index)
                .expect("live explosion target");
            self.emit_virus_damage_events(
                target,
                self.viruses.current[index],
                outcome,
                spell.owner_slot,
            );
            if outcome.killed {
                let id = target;
                if self.defer_boss_finisher(id, spell.owner_slot) {
                    ordinal += 1;
                } else {
                    self.queue_virus_death_effect(index, spell.owner_slot);
                    self.remove_virus(id);
                    self.eliminations = self.eliminations.saturating_add(1);
                }
            } else {
                ordinal += 1;
            }
        }
        if self
            .ships
            .slots
            .id_at(usize::from(spell.owner_slot))
            .is_some()
        {
            self.ship_combat[usize::from(spell.owner_slot)].record_kill(self.tick);
        }
        self.fx
            .push(FxKind::Destruction, spell.position, spell.radius, 10);
    }

    fn resolve_infected_split(&mut self, spell: DeathSpell) {
        if spell.split_level >= 4 {
            return;
        }
        let count = spell.offspring_count.min(2);
        for child in 0..count {
            let direction = if child == 0 { -1.0 } else { 1.0 };
            let mut spec = VirusSpec::normal(
                VirusId::Split,
                Vec2::new(
                    (spell.position.x + direction * 12.0).clamp(1.0, ARENA_W - 1.0),
                    (spell.position.y + 10.0).clamp(1.0, ARENA_H * 0.45),
                ),
            );
            spec.rank = EnemyRank::Normal;
            spec.radius = 8.0;
            spec.hit_points = 6.0;
            spec.split_level = spell.split_level + 1;
            spec.lifespan_ticks = Some(360);
            if self.spawn_virus(spec).is_ok() {
                self.fx.push(FxKind::VirusAbility, spell.position, 1.0, 19);
            }
        }
    }

    fn emit_main_fire(&mut self, input: &FrameInput) {
        let mut ordinal = 0;
        while ordinal < self.ships.slots.len() {
            let slot = usize::from(self.ships.slots.indices()[ordinal]);
            if input.pilots.get(slot).is_some_and(|pilot| pilot.fire) {
                let targets = self.weapon_targets_for_ship(slot, None);
                let ship_position = self.ships.current[slot];
                let mut main_aim = targets[0].map_or(Vec2::new(0.0, -1.0), |target| {
                    let distance = (target.position - ship_position).length();
                    let intercept = target.position + target.velocity * (distance / 680.0);
                    (intercept - ship_position).normalized()
                });
                if main_aim == Vec2::ZERO {
                    main_aim = Vec2::new(0.0, -1.0);
                }
                let main_aim_side = Vec2::new(-main_aim.y, main_aim.x);
                let mut hook = self
                    .roguelike_build
                    .apply(starsweep_roguelike::HookContext {
                        event: starsweep_roguelike::HookEvent::Shot,
                        weapon: starsweep_roguelike::WeaponClass::Kinetic,
                        is_boss: targets[0].is_some_and(|target| target.rank == 3),
                        is_elite: targets[0].is_some_and(|target| target.rank >= 1),
                        target_health_permille: targets[0].map_or(1_000, |target| {
                            ((target.hit_points / 10_000.0).clamp(0.0, 1.0) * 1_000.0) as u16
                        }),
                        player_health_permille: ((self.ships.hit_points[slot]
                            / self.ships.max_hit_points[slot].max(1.0))
                        .clamp(0.0, 1.0)
                            * 1_000.0) as u16,
                        combo: self.ship_combat[slot]
                            .combo()
                            .score()
                            .min(u32::from(u16::MAX)) as u16,
                        wall_bounces: 0,
                        ricochet_limit: None,
                    });
                let combo_crit = self.ship_combat[slot]
                    .combo()
                    .critical_bonus_basis_points(self.tick);
                let overdrive_activation = self.ship_combat[slot].overdrive().activation(self.tick);
                hook.crit_chance_permille = crit_chance_with_combat_bonuses(
                    hook.crit_chance_permille,
                    combo_crit,
                    overdrive_activation.map_or(10_000, |activation| {
                        activation.critical_chance_multiplier_basis_points
                    }),
                );
                hook.crit_damage_permille = hook.crit_damage_permille.max(2_000);
                let overdrive_rate = overdrive_activation.map_or(10_000_u32, |activation| {
                    u32::from(activation.fire_rate_multiplier_basis_points)
                });
                let rate_bonus = (overdrive_rate
                    * u32::from(self.ships.weapon_rate_buff_permille[slot])
                    / 1_000)
                    .saturating_mul(u32::from(hook.fire_rate_permille))
                    .checked_div(1_000)
                    .unwrap_or(0)
                    .min(60_000) as u16;
                let count = self.ships.aim_fire(slot, rate_bonus);
                for _ in 0..count {
                    let (pellets, armor_piercing, ricochet) =
                        match self.ships.main_stats[slot].milestone {
                            MainRateMilestone::None => (1_u8, false, false),
                            MainRateMilestone::TwinShot => (2, false, false),
                            MainRateMilestone::TripleShot => (3, false, false),
                            MainRateMilestone::FiveShotSpread => (5, false, false),
                            // Keep the five-lane spread unlocked at R45 for all
                            // later milestones. The new armor, ricochet, and
                            // beam mechanics add value without dropping four
                            // fifths of the weapon's single-target output.
                            MainRateMilestone::ArmorPiercing => (5, true, false),
                            MainRateMilestone::Ricochet => (5, true, true),
                            MainRateMilestone::OverclockBeam => (5, true, true),
                        };
                    for pellet in 0..pellets {
                        let lateral = f32::from(pellet) - f32::from(pellets - 1) * 0.5;
                        let position = ship_position
                            + Vec2::new(lateral * 7.0, -self.ships.radius[slot] - 2.0);
                        let crit = hook.crit_chance_permille > 0
                            && self.game_rng.next_u32() % 1_000
                                < u32::from(hook.crit_chance_permille.min(1_000));
                        let critical_multiplier = if crit {
                            f64::from(hook.crit_damage_permille) / 1_000.0
                        } else {
                            1.0
                        };
                        let mut damage = self.ships.fire_damage[slot]
                            * f64::from(self.ships.weapon_power_buff_permille[slot])
                            / 1_000.0
                            * f64::from(hook.damage_permille)
                            / 1_000.0
                            * critical_multiplier;
                        let boost_strength = self.boost_line_strength(
                            position,
                            position + Vec2::new(lateral * 13.0, -680.0),
                        );
                        if let Some(strength) = boost_strength {
                            damage *= f64::from(strength) / 1_000.0;
                        }
                        let mut projectile = ProjectileSpec {
                            position,
                            velocity: main_aim * 680.0 + main_aim_side * (lateral * 13.0),
                            owner: slot as u8,
                            damage,
                            armor_piercing,
                            wall_bounces: Some(u16::from(ricochet)),
                            hit_limit: if self.ships.main_stats[slot].milestone
                                == MainRateMilestone::OverclockBeam
                            {
                                None
                            } else {
                                Some(1_u8.saturating_add(hook.pierce))
                            },
                            ..ProjectileSpec::default()
                        };
                        if self.ships.main_stats[slot].milestone == MainRateMilestone::OverclockBeam
                        {
                            projectile.velocity.y = -1_200.0;
                            projectile.element = Some(Element::Radiant);
                        }
                        if let Ok(projectile_id) = self.projectiles.spawn(projectile, self.tick) {
                            if boost_strength.is_some() {
                                self.mark_projectile_boosted(projectile_id);
                            }
                            self.shots_fired = self.shots_fired.saturating_add(1);
                            self.fx.push(
                                FxKind::Fire,
                                position,
                                self.ships.fire_damage[slot] as f32,
                                slot as u8,
                            );
                        }
                    }
                }
            }
            ordinal += 1;
        }
    }

    fn emit_subweapons(&mut self) {
        for ship in 0..MAX_SHIPS {
            if self.ships.slots.id_at(ship).is_none() {
                continue;
            }
            let overdrive_activation = self.ship_combat[ship].overdrive().activation(self.tick);
            let overdrive = overdrive_activation.is_some();
            let combo_score = self.ship_combat[ship].combo().score();
            for slot in 0..2 {
                let Some(weapon) = self.weapon_ids[ship][slot] else {
                    continue;
                };
                let targets = self.weapon_targets_for_ship(ship, Some(weapon));
                if weapon == WeaponId::W18Nuke && self.nuke_launched {
                    continue;
                }
                let mut aim = targets[0].map_or(Vec2::new(0.0, -1.0), |target| {
                    (target.position - self.ships.current[ship]).normalized()
                });
                if aim == Vec2::ZERO {
                    aim = Vec2::new(0.0, -1.0);
                }
                let mut hook = self
                    .roguelike_build
                    .apply(starsweep_roguelike::HookContext {
                        event: starsweep_roguelike::HookEvent::Shot,
                        weapon: roguelike_weapon_class(weapon),
                        is_boss: targets[0].is_some_and(|target| target.rank == 3),
                        is_elite: targets[0].is_some_and(|target| target.rank >= 1),
                        target_health_permille: targets[0].map_or(1_000, |target| {
                            ((target.hit_points / 10_000.0).clamp(0.0, 1.0) * 1_000.0) as u16
                        }),
                        player_health_permille: ((self.ships.hit_points[ship]
                            / self.ships.max_hit_points[ship].max(1.0))
                        .clamp(0.0, 1.0)
                            * 1_000.0) as u16,
                        combo: combo_score.min(u32::from(u16::MAX)) as u16,
                        wall_bounces: u16::MAX,
                        ricochet_limit: None,
                    });
                hook.crit_chance_permille = crit_chance_with_combat_bonuses(
                    hook.crit_chance_permille,
                    self.ship_combat[ship]
                        .combo()
                        .critical_bonus_basis_points(self.tick),
                    overdrive_activation.map_or(10_000, |activation| {
                        activation.critical_chance_multiplier_basis_points
                    }),
                );
                self.apply_roguelike_resources(ship, hook);
                let frame = WeaponFrame {
                    tick: self.tick,
                    owner: ship as u8,
                    weapon,
                    position: self.ships.current[ship],
                    aim,
                    targets,
                    target_count: targets.iter().flatten().count().min(8) as u8,
                    power_level: self.ships.wing_power_level[ship],
                    rate_level: self.ships.wing_rate_level[ship],
                    power_buff_permille: self.ships.weapon_power_buff_permille[ship],
                    rate_buff_permille: (u32::from(self.ships.weapon_rate_buff_permille[ship])
                        * u32::from(hook.fire_rate_permille)
                        / 1_000)
                        .min(4_000) as u16,
                    slot_damage_permille: if slot == 0 { 1_000 } else { 650 },
                    overdrive,
                    // Overdrive temporarily activates each equipped weapon's
                    // evolution. The persistent unlock remains unchanged, so
                    // later shots return to their normal form when the window
                    // expires.
                    evolution_unlocked: self.weapon_evolved[ship][slot] || overdrive,
                    fusion: self.weapon_fusions[ship],
                    fusion_partner: self.weapon_ids[ship][1 - slot],
                };
                let Some(emission) = tick_weapon(&mut self.weapon_states[ship][slot], frame) else {
                    continue;
                };
                self.fx
                    .push_weapon_fire(self.ships.current[ship], 0.0, ship as u8, weapon as u8);
                for mut event in emission.iter() {
                    let critical = hook.crit_chance_permille > 0
                        && self.game_rng.next_u32() % 1_000
                            < u32::from(hook.crit_chance_permille.min(1_000));
                    apply_hook_to_weapon_event(&mut event, hook, critical);
                    self.apply_weapon_event(event);
                    if hook.extra_projectiles > 0 {
                        for extra in 0..hook.extra_projectiles.min(4) {
                            let mut duplicate = event;
                            let lateral = (f32::from(extra) + 1.0) * 4.0;
                            match &mut duplicate {
                                WeaponEvent::Projectile {
                                    position, velocity, ..
                                } => {
                                    let side = Vec2::new(-velocity.y, velocity.x).normalized();
                                    *position += side * lateral;
                                }
                                WeaponEvent::Beam { start, end, .. } => {
                                    let side =
                                        Vec2::new(-(end.y - start.y), end.x - start.x).normalized();
                                    *start += side * lateral;
                                    *end += side * lateral;
                                }
                                _ => break,
                            }
                            self.apply_weapon_event(duplicate);
                        }
                    }
                }
            }
        }
    }

    fn apply_roguelike_resources(
        &mut self,
        ship: usize,
        outcome: starsweep_roguelike::HookOutcome,
    ) {
        if ship < MAX_SHIPS
            && self.ships.slots.id_at(ship).is_some()
            && outcome.move_speed_permille > 1_000
        {
            if self.tick >= self.roguelike_move_speed_until[ship] {
                self.roguelike_move_speed_permille[ship] = 1_000;
            }
            self.roguelike_move_speed_permille[ship] = self.roguelike_move_speed_permille[ship]
                .max(outcome.move_speed_permille.min(2_000));
            self.roguelike_move_speed_until[ship] =
                self.roguelike_move_speed_until[ship].max(self.tick.saturating_add(180));
        }
        self.credits = self.credits.saturating_add(u64::from(outcome.credits));
        self.rerolls = self.rerolls.saturating_add(u16::from(outcome.rerolls));
        self.ships.shield[ship] =
            (self.ships.shield[ship] + f64::from(outcome.shield)).min(self.ships.max_shield[ship]);
        self.ships.hit_points[ship] = (self.ships.hit_points[ship] + f64::from(outcome.healing))
            .min(self.ships.max_hit_points[ship]);
        let charge_multiplier = (u32::from(outcome.overdrive_gain_permille.clamp(1_000, 4_000))
            * u32::from(outcome.graze_reward_permille.clamp(250, 5_000))
            / 1_000)
            .clamp(1_000, 4_000);
        if charge_multiplier > 1_000 {
            let charge = ((charge_multiplier - 1_000) / 4).min(750) as u16;
            self.ship_combat[ship].overdrive_mut().charge(charge);
        }
    }

    fn award_roguelike_kill(&mut self, owner: u8, target: EntityId, weapon: Option<WeaponId>) {
        let ship = usize::from(owner);
        if ship >= MAX_SHIPS || self.ships.slots.id_at(ship).is_none() {
            return;
        }
        let target_index = target.index();
        let target_health_permille = if self.viruses.max_hit_points[target_index] > 0.0 {
            (self.viruses.hit_points[target_index].max(0.0)
                / self.viruses.max_hit_points[target_index]
                * 1_000.0)
                .clamp(0.0, 1_000.0) as u16
        } else {
            0
        };
        let outcome = self
            .roguelike_build
            .apply(starsweep_roguelike::HookContext {
                event: starsweep_roguelike::HookEvent::Kill,
                weapon: weapon.map_or(
                    starsweep_roguelike::WeaponClass::Kinetic,
                    roguelike_weapon_class,
                ),
                is_boss: self.viruses.rank[target_index] == EnemyRank::Boss,
                is_elite: self.viruses.rank[target_index] != EnemyRank::Normal,
                target_health_permille,
                player_health_permille: (self.ships.hit_points[ship]
                    / self.ships.max_hit_points[ship].max(1.0)
                    * 1_000.0)
                    .clamp(0.0, 1_000.0) as u16,
                combo: self.ship_combat[ship]
                    .combo()
                    .score()
                    .min(u32::from(u16::MAX)) as u16,
                wall_bounces: u16::MAX,
                ricochet_limit: None,
            });
        self.apply_roguelike_resources(ship, outcome);
        self.score = self
            .score
            .saturating_add(100_u64.saturating_mul(u64::from(outcome.score_permille)) / 1_000);
    }

    fn spawn_weapon_ricochet_children(&mut self) {
        if !self.projectiles.has_ricochet_split_projectiles() {
            return;
        }
        let mut parents = [u16::MAX; MAX_PROJECTILES];
        let mut parent_count = 0;
        for &slot in self.projectiles.slots.indices() {
            let index = usize::from(slot);
            if self.projectiles.shots[index].ricochet_split_every > 0 {
                parents[parent_count] = slot;
                parent_count += 1;
            }
        }
        for slot in parents.into_iter().take(parent_count) {
            let index = usize::from(slot);
            let Some(parent_id) = self.projectiles.slots.id_at(index) else {
                continue;
            };
            let shot = self.projectiles.shots[index];
            let thresholds = shot.ricochet_bounces_total / u32::from(shot.ricochet_split_every);
            let due = thresholds.saturating_sub(shot.ricochet_splits_done).min(2);
            for _ in 0..due {
                let velocity = self.projectiles.velocity[index];
                let direction = if velocity.length_squared() > 0.0 {
                    velocity.normalized()
                } else {
                    Vec2::new(0.0, -1.0)
                };
                let split_index = self.projectiles.shots[index].ricochet_splits_done;
                let sign = if split_index & 1 == 0 { -1.0 } else { 1.0 };
                let child_direction = Vec2::new(
                    direction.x * 0.923_879_5 - direction.y * sign * 0.382_683_43,
                    direction.x * sign * 0.382_683_43 + direction.y * 0.923_879_5,
                )
                .normalized();
                let child_damage = (shot.damage * f64::from(shot.ricochet_child_damage_permille)
                    / 1_000.0)
                    .max(shot.damage * 0.08);
                let _ = self.projectiles.spawn(
                    ProjectileSpec {
                        position: self.projectiles.current[index],
                        velocity: child_direction * velocity.length().max(220.0),
                        radius: (self.projectiles.radius[index] * 0.72).max(1.5),
                        owner: shot.owner,
                        damage: child_damage,
                        element: shot.element,
                        homing_target: None,
                        homing_turn_permille: 0,
                        hit_limit: None,
                        wall_bounces: None,
                        armor_piercing: shot.armor_piercing,
                        lifespan: None,
                        // Evolution splits the original ball after six wall
                        // bounces. Children retain eternal W1 ricochets but do
                        // not recursively multiply the projectile pool.
                        ricochet_split_every: 0,
                        ricochet_child_damage_permille: shot.ricochet_child_damage_permille,
                        momentum_refraction: shot.momentum_refraction,
                        impact_cluster: false,
                        lightning_on_kill: false,
                        weapon_id: Some(shot.weapon_id),
                    },
                    self.tick,
                );
                if !self.projectiles.slots.contains(parent_id) {
                    break;
                }
                self.projectiles.shots[index].ricochet_splits_done = self.projectiles.shots[index]
                    .ricochet_splits_done
                    .saturating_add(1);
            }
        }
    }

    fn resolve_w1_ricochet_arcs(&mut self) {
        const ARC_DISTANCE: f32 = 110.0;
        const MAX_ARCS_PER_TICK: usize = 32;

        if !self.projectiles.has_ricochet_split_projectiles()
            && !self
                .weapon_fusions
                .contains(&Some(FusionId::ArcBallLightning))
        {
            return;
        }

        self.ricochet_grid.clear();
        let mut eligible_projectiles = 0;
        for &slot in self.projectiles.slots.indices() {
            let index = usize::from(slot);
            let shot = self.projectiles.shots[index];
            let fusion_arcs =
                self.weapon_fusions[usize::from(shot.owner)] == Some(FusionId::ArcBallLightning);
            if shot.ricochet_split_every == 0 && !fusion_arcs {
                continue;
            }
            let _ = self.ricochet_grid.insert_circle(
                u32::from(slot),
                self.projectiles.current[index],
                self.projectiles.radius[index],
            );
            eligible_projectiles += 1;
        }
        if eligible_projectiles < 2 {
            return;
        }

        let mut arcs = [(u16::MAX, u16::MAX); MAX_ARCS_PER_TICK];
        let mut arc_count = 0;
        let arc_distance_squared = ARC_DISTANCE * ARC_DISTANCE;
        let projectiles = &self.projectiles;
        for &slot in self.projectiles.slots.indices() {
            let index = usize::from(slot);
            let shot = projectiles.shots[index];
            let fusion_arcs =
                self.weapon_fusions[usize::from(shot.owner)] == Some(FusionId::ArcBallLightning);
            if shot.ricochet_split_every == 0 && !fusion_arcs {
                continue;
            }
            let position = projectiles.current[index];
            self.ricochet_grid
                .query_radius(position, ARC_DISTANCE, |other_slot| {
                    if other_slot <= u32::from(slot) || arc_count == MAX_ARCS_PER_TICK {
                        return;
                    }
                    let other_index = other_slot as usize;
                    let other_shot = projectiles.shots[other_index];
                    let other_fusion_arcs = self.weapon_fusions[usize::from(other_shot.owner)]
                        == Some(FusionId::ArcBallLightning);
                    if other_shot.ricochet_split_every == 0 && !other_fusion_arcs {
                        return;
                    }
                    let previous_distance = (projectiles.previous[index]
                        - projectiles.previous[other_index])
                        .length_squared();
                    let current_distance =
                        (position - projectiles.current[other_index]).length_squared();
                    let fusion_arc = self.weapon_fusions[usize::from(shot.owner)]
                        == Some(FusionId::ArcBallLightning)
                        || self.weapon_fusions[usize::from(other_shot.owner)]
                            == Some(FusionId::ArcBallLightning);
                    let crossed = previous_distance >= arc_distance_squared
                        && current_distance < arc_distance_squared;
                    let sustained =
                        fusion_arc && current_distance < arc_distance_squared && self.tick % 6 == 0;
                    if crossed || sustained {
                        arcs[arc_count] = (slot, other_slot as u16);
                        arc_count += 1;
                    }
                });
            if arc_count == MAX_ARCS_PER_TICK {
                break;
            }
        }

        for (left_slot, right_slot) in arcs.into_iter().take(arc_count) {
            let left_index = usize::from(left_slot);
            let right_index = usize::from(right_slot);
            let left = self.projectiles.current[left_index];
            let right = self.projectiles.current[right_index];
            let center = (left + right) * 0.5;
            let left_shot = self.projectiles.shots[left_index];
            let right_shot = self.projectiles.shots[right_index];
            let damage = (left_shot.damage + right_shot.damage) * 0.04;
            let owner = left_shot.owner.min(right_shot.owner);
            let fusion_arc = self.weapon_fusions[usize::from(left_shot.owner)]
                == Some(FusionId::ArcBallLightning)
                || self.weapon_fusions[usize::from(right_shot.owner)]
                    == Some(FusionId::ArcBallLightning);
            self.resolve_weapon_area(
                owner,
                AreaKind::ChainArc,
                center,
                Vec2::new(0.0, -1.0),
                24.0,
                damage,
                Some(if fusion_arc {
                    Element::Volt
                } else {
                    Element::Radiant
                }),
                damage * 0.1,
            );
            self.fx
                .push(FxKind::RicochetArc, center, (left - right).length(), 0);
        }
    }

    fn weapon_targets_for_ship(
        &self,
        ship: usize,
        weapon: Option<WeaponId>,
    ) -> [Option<WeaponTarget>; 8] {
        let origin = self.ships.current[ship];
        let mut candidates = [(f32::INFINITY, None); 8];
        for &slot in self.viruses.slots.indices() {
            let index = usize::from(slot);
            if self.viruses.hit_points[index] <= 0.0
                || self
                    .bosses
                    .runtime(index)
                    .is_some_and(|runtime| runtime.is_invulnerable(self.tick))
            {
                continue;
            }
            let offset = self.viruses.current[index] - origin;
            let distance = offset.length_squared();
            let rank_weight = match self.viruses.rank[index] {
                EnemyRank::Normal => 1.0,
                EnemyRank::Elite => 0.80,
                EnemyRank::MiniBoss => 0.55,
                EnemyRank::Boss => 0.35,
            };
            let mark_priority = match weapon {
                Some(WeaponId::W13Swarm) if self.swarm_mark_until[index] > self.tick => 0.25,
                Some(WeaponId::W06Vanguard) if self.hunter_mark_until[index] > self.tick => 0.25,
                _ => 1.0,
            };
            let score = distance * rank_weight * mark_priority;
            let view = WeaponTarget {
                position: self.viruses.current[index],
                velocity: self.viruses.velocity[index],
                hit_points: self.viruses.hit_points[index].min(f64::from(f32::MAX)) as f32,
                rank: match self.viruses.rank[index] {
                    EnemyRank::Normal => 0,
                    EnemyRank::Elite => 1,
                    EnemyRank::MiniBoss => 2,
                    EnemyRank::Boss => 3,
                },
                flags: u16::from(self.viruses.shield[index] > 0.0)
                    | (u16::from(self.viruses.break_ticks[index] > 0) << 1)
                    | (u16::from(self.viruses.kind[index] == Some(VirusId::Healer)) << 2)
                    | (u16::from(self.viruses.statuses[index].slot(Element::Thermal).stacks())
                        << 3),
            };
            let mut insertion = None;
            for (candidate, (candidate_score, _)) in candidates.iter().enumerate() {
                if score < *candidate_score {
                    insertion = Some(candidate);
                    break;
                }
            }
            if let Some(insertion) = insertion {
                for candidate in (insertion + 1..candidates.len()).rev() {
                    candidates[candidate] = candidates[candidate - 1];
                }
                candidates[insertion] = (score, Some(view));
            }
        }
        core::array::from_fn(|index| candidates[index].1)
    }

    fn mark_nearest_virus(
        &mut self,
        position: Vec2,
        radius: f32,
        duration_ticks: u16,
        hunter_mark: bool,
    ) -> Option<EntityId> {
        let radius_squared = radius * radius;
        let mut nearest = None;
        let mut nearest_distance = radius_squared;
        for &slot in self.viruses.slots.indices() {
            let index = usize::from(slot);
            let distance = (self.viruses.current[index] - position).length_squared();
            if distance <= radius_squared && (nearest.is_none() || distance < nearest_distance) {
                nearest = self.viruses.slots.id_at(index);
                nearest_distance = distance;
            }
        }
        let target = nearest?;
        let expiry = self.tick.saturating_add(u64::from(duration_ticks.max(1)));
        if hunter_mark {
            self.hunter_mark_until[target.index()] = expiry;
        } else {
            self.swarm_mark_until[target.index()] = expiry;
        }
        self.fx.push(
            FxKind::Vulnerability,
            self.viruses.current[target.index()],
            8.0,
            if hunter_mark { 6 } else { 13 },
        );
        Some(target)
    }

    fn boost_line_strength(&self, start: Vec2, end: Vec2) -> Option<u16> {
        self.active_weapon_effects
            .iter()
            .flatten()
            .filter_map(|active| {
                if active.expires_at <= self.tick {
                    return None;
                }
                let WeaponEvent::Field {
                    weapon: WeaponId::W07BoostLine,
                    kind: FieldKind::BoostLine,
                    start: gate_start,
                    end: gate_end,
                    radius,
                    magnitude_permille,
                    ..
                } = active.event
                else {
                    return None;
                };

                let half_width = radius.max(0.0);
                let intersects = segments_intersect(start, end, gate_start, gate_end)
                    || starsweep_math::distance_point_to_segment(start, gate_start, gate_end)
                        <= half_width
                    || starsweep_math::distance_point_to_segment(end, gate_start, gate_end)
                        <= half_width
                    || starsweep_math::distance_point_to_segment(gate_start, start, end)
                        <= half_width
                    || starsweep_math::distance_point_to_segment(gate_end, start, end)
                        <= half_width;
                intersects.then_some(magnitude_permille.clamp(1_000, 4_000))
            })
            // Overlapping gates provide the strongest available support bonus;
            // they do not multiply an allied shot's damage repeatedly.
            .max()
    }

    fn mark_projectile_boosted(&mut self, projectile: EntityId) {
        let index = projectile.index();
        self.boost_gate_generation[index] = projectile.generation;
        self.boost_gate_expiry[index] = 0;
        self.boost_gate_mask[index] = 0x40;
        self.boost_gate_owner[index] = u8::MAX;
    }

    fn apply_weapon_event(&mut self, event: WeaponEvent) {
        match event {
            WeaponEvent::Projectile {
                weapon,
                owner,
                position,
                velocity,
                radius,
                damage,
                element,
                homing_target,
                penetration,
                wall_bounces,
                homing_turn_permille,
                lifespan_ticks,
                ricochet_split_every,
                ricochet_child_damage_permille,
                momentum_refraction,
                impact_cluster,
                lightning_on_kill,
            } => {
                if weapon == WeaponId::W05Drones {
                    if let Some(target) = homing_target {
                        self.mark_nearest_virus(target, 48.0, 96, true);
                    }
                }
                let boost_strength = self.boost_line_strength(position, position + velocity * 0.04);
                if let Ok(projectile_id) = self.projectiles.spawn(
                    ProjectileSpec {
                        position,
                        velocity,
                        radius: radius.clamp(1.0, 32.0),
                        owner,
                        damage: damage * f64::from(boost_strength.unwrap_or(1_000)) / 1_000.0,
                        element,
                        homing_target,
                        homing_turn_permille,
                        hit_limit: if weapon == WeaponId::W01Ricochet && wall_bounces.is_none() {
                            None
                        } else {
                            Some(penetration.saturating_add(1).max(1))
                        },
                        wall_bounces,
                        armor_piercing: weapon == WeaponId::W03Laser
                            || weapon == WeaponId::W17Blade,
                        lifespan: lifespan_ticks,
                        ricochet_split_every,
                        ricochet_child_damage_permille,
                        momentum_refraction,
                        impact_cluster,
                        lightning_on_kill,
                        weapon_id: Some(weapon as u8),
                    },
                    self.tick,
                ) {
                    if boost_strength.is_some() {
                        self.mark_projectile_boosted(projectile_id);
                    }
                }
            }
            WeaponEvent::Beam {
                weapon,
                owner,
                start,
                end,
                width,
                damage,
                element,
                penetration: _,
            } => self.resolve_weapon_beam(weapon, owner, start, end, width, damage, element),
            WeaponEvent::Area {
                weapon,
                owner,
                kind,
                center,
                aim,
                radius,
                damage,
                element,
                duration_ticks,
                stagger,
            } => {
                if matches!(
                    kind,
                    AreaKind::FlameCone
                        | AreaKind::AcidPool
                        | AreaKind::TimeDome
                        | AreaKind::SawArc
                        | AreaKind::Singularity
                        | AreaKind::NuclearZone
                ) && duration_ticks > 1
                {
                    self.add_weapon_effect(WeaponEvent::Area {
                        weapon,
                        owner,
                        kind,
                        center,
                        aim,
                        radius: radius.min(225.0),
                        damage,
                        element,
                        duration_ticks,
                        stagger,
                    });
                } else {
                    self.resolve_weapon_area(
                        owner,
                        kind,
                        center,
                        aim,
                        radius.min(225.0),
                        damage,
                        element,
                        stagger,
                    );
                }
            }
            WeaponEvent::DelayedArea { .. } => self.add_weapon_effect(event),
            WeaponEvent::Field {
                weapon,
                owner,
                kind,
                start,
                end,
                radius,
                duration_ticks,
                magnitude_permille,
                element,
            } => {
                if kind == FieldKind::HolyWard && usize::from(owner) < MAX_SHIPS {
                    self.apply_weapon_field(
                        owner,
                        kind,
                        start,
                        end,
                        radius,
                        magnitude_permille,
                        element,
                    );
                    return;
                }
                self.add_weapon_effect(WeaponEvent::Field {
                    weapon,
                    owner,
                    kind,
                    start,
                    end,
                    radius: radius.min(225.0),
                    duration_ticks,
                    magnitude_permille,
                    element,
                });
            }
            WeaponEvent::Shield {
                owner,
                center: _,
                radius: _,
                block_charges,
                damage,
                element,
                ..
            } => {
                if usize::from(owner) < MAX_SHIPS {
                    self.weapon_ward_charges[usize::from(owner)] = self.weapon_ward_charges
                        [usize::from(owner)]
                    .saturating_add(block_charges)
                    .min(8);
                }
                let origin = self
                    .ships
                    .current
                    .get(usize::from(owner))
                    .copied()
                    .unwrap_or(Vec2::ZERO);
                self.resolve_weapon_area(
                    owner,
                    AreaKind::Shockwave,
                    origin,
                    Vec2::new(0.0, -1.0),
                    88.0,
                    damage,
                    element,
                    damage * 0.5,
                );
            }
            WeaponEvent::Nuke {
                owner,
                target,
                radius,
                damage,
                stagger,
                ..
            } => {
                if self.nuke_launched || self.tick < self.nuke_active_until {
                    return;
                }
                self.nuke_launched = true;
                self.nuke_active_until = self.tick.saturating_add(180);
                self.nuke_damage_budgets.fill(NukeDamageBudget::default());
                for &slot in self.viruses.slots.indices() {
                    let index = usize::from(slot);
                    if (self.viruses.current[index] - target).length_squared()
                        <= radius.min(180.0).powi(2)
                    {
                        let Some(id) = self.viruses.slots.id_at(index) else {
                            continue;
                        };
                        self.nuke_damage_budgets[index] = NukeDamageBudget {
                            owner: Some(id),
                            remaining_health_damage: self.viruses.max_hit_points[index].max(0.0)
                                * 0.65,
                        };
                    }
                }
                let cleared = self.enemy_orbs.clear_all();
                let charge = (cleared as u32 * 100).min(3_000) as u16;
                for &ship in self.ships.slots.indices() {
                    self.ship_combat[usize::from(ship)]
                        .overdrive_mut()
                        .charge(charge);
                }
                self.resolve_weapon_area(
                    owner,
                    AreaKind::NuclearZone,
                    target,
                    Vec2::new(0.0, -1.0),
                    radius.min(180.0),
                    damage,
                    Some(Element::Thermal),
                    stagger,
                );
                self.fx.push(FxKind::Overdrive, target, radius, owner);
            }
            WeaponEvent::Fusion {
                id,
                owner,
                center,
                target,
                damage,
                radius,
                duration_ticks,
            } => {
                self.apply_weapon_fusion(id, owner, center, target, damage, radius, duration_ticks);
            }
        }
    }

    fn add_weapon_effect(&mut self, mut event: WeaponEvent) {
        let duration = match event {
            WeaponEvent::Area { duration_ticks, .. }
            | WeaponEvent::Field { duration_ticks, .. } => duration_ticks,
            WeaponEvent::DelayedArea { delay_ticks, .. } => delay_ticks,
            _ => 1,
        };
        let mut expires_at = self.tick.saturating_add(u64::from(duration.max(1)));
        let mut next_damage_at: Option<u64> = None;

        if let WeaponEvent::Area {
            weapon: WeaponId::W09Acid,
            owner,
            kind: AreaKind::AcidPool,
            center,
            radius,
            damage,
            stagger,
            ..
        } = event
        {
            let mut pool_center = center;
            let mut pool_radius = radius.min(180.0);
            let mut pool_damage = damage;
            let mut pool_stagger = stagger;
            let mut merged_expiry = expires_at;
            // Preserve the live damage pulse when refreshing a pool. Restarting
            // the six-tick cadence on every faster weapon activation can make
            // otherwise stronger rate levels skip periodic acid damage.
            let mut changed = true;
            while changed {
                changed = false;
                for slot in 0..self.active_weapon_effects.len() {
                    let Some(active) = self.active_weapon_effects[slot] else {
                        continue;
                    };
                    let WeaponEvent::Area {
                        weapon: WeaponId::W09Acid,
                        owner: active_owner,
                        kind: AreaKind::AcidPool,
                        center: active_center,
                        radius: active_radius,
                        damage: active_damage,
                        stagger: active_stagger,
                        ..
                    } = active.event
                    else {
                        continue;
                    };
                    let combined_radius = pool_radius + active_radius;
                    if active_owner != owner
                        || (pool_center - active_center).length_squared()
                            > combined_radius * combined_radius
                    {
                        continue;
                    }

                    let pool_area = f64::from(pool_radius).powi(2);
                    let active_area = f64::from(active_radius).powi(2);
                    let total_area = (pool_area + active_area).max(1.0);
                    let active_weight = (active_area / total_area) as f32;
                    pool_center += (active_center - pool_center) * active_weight;
                    pool_radius = total_area.sqrt().min(180.0) as f32;
                    pool_damage = (pool_damage + active_damage)
                        .min(f64::from(weapon_spec(WeaponId::W09Acid).base_damage) * 2.0);
                    pool_stagger = (pool_stagger + active_stagger).min(pool_damage * 2.0);
                    merged_expiry = merged_expiry.max(active.expires_at);
                    next_damage_at = Some(next_damage_at.map_or(active.next_damage_at, |next| {
                        next.min(active.next_damage_at)
                    }));
                    self.active_weapon_effects[slot] = None;
                    changed = true;
                    break;
                }
            }

            let remaining = merged_expiry
                .saturating_sub(self.tick)
                .min(u64::from(u16::MAX));
            event = WeaponEvent::Area {
                weapon: WeaponId::W09Acid,
                owner,
                kind: AreaKind::AcidPool,
                center: pool_center,
                aim: Vec2::new(0.0, -1.0),
                radius: pool_radius,
                damage: pool_damage,
                element: Some(Element::Corrosive),
                duration_ticks: remaining.max(1) as u16,
                stagger: pool_stagger,
            };
            expires_at = merged_expiry;
        }

        let Some(slot) = self.active_weapon_effects.iter().position(Option::is_none) else {
            return;
        };
        if matches!(
            event,
            WeaponEvent::Field {
                weapon: WeaponId::W10TimeField,
                kind: FieldKind::TimeSlow,
                magnitude_permille: 150,
                ..
            }
        ) {
            let start = slot * MAX_VIRUSES;
            self.time_field_target_damage[start..start + MAX_VIRUSES]
                .fill(TimeFieldTargetDamage::default());
        }
        self.active_weapon_effects[slot] = Some(ActiveWeaponEffect {
            event,
            expires_at,
            next_damage_at: next_damage_at.unwrap_or(self.tick),
        });
    }

    fn process_evolved_boost_gates(&mut self) {
        let mut gate_count = [0_usize; MAX_SHIPS];
        let mut gate_start = [[Vec2::ZERO; 2]; MAX_SHIPS];
        let mut gate_end = [[Vec2::ZERO; 2]; MAX_SHIPS];
        let mut gate_radius = [[0.0_f32; 2]; MAX_SHIPS];
        let mut gate_strength = [[1_000_u16; 2]; MAX_SHIPS];
        let mut gate_expiry = [[0_u64; 2]; MAX_SHIPS];
        for active in self.active_weapon_effects.iter().flatten() {
            let WeaponEvent::Field {
                weapon: WeaponId::W07BoostLine,
                owner,
                kind: FieldKind::BoostLine,
                start,
                end,
                radius,
                magnitude_permille,
                ..
            } = active.event
            else {
                continue;
            };
            let owner = usize::from(owner);
            if owner >= MAX_SHIPS {
                continue;
            }
            let count = gate_count[owner];
            if count == 2 || active.expires_at <= self.tick {
                continue;
            }
            gate_start[owner][count] = start;
            gate_end[owner][count] = end;
            gate_radius[owner][count] = radius;
            gate_strength[owner][count] = magnitude_permille.clamp(1_000, 4_000);
            gate_expiry[owner][count] = active.expires_at;
            gate_count[owner] += 1;
        }
        let mut gate_owners = [u8::MAX; MAX_SHIPS];
        let mut gate_owner_count = 0;
        for (owner, count) in gate_count.iter().enumerate() {
            if *count >= 1 {
                gate_owners[gate_owner_count] = owner as u8;
                gate_owner_count += 1;
            }
        }
        if gate_owner_count == 0 {
            return;
        }

        let mut snapshot = [u16::MAX; MAX_PROJECTILES];
        let count = self.projectiles.slots.len();
        snapshot[..count].copy_from_slice(self.projectiles.slots.indices());
        for raw_slot in snapshot.into_iter().take(count) {
            let index = usize::from(raw_slot);
            let shot = self.projectiles.shots[index];
            let Some(projectile_id) = self.projectiles.slots.id_at(index) else {
                continue;
            };
            if self.boost_gate_generation[index] != projectile_id.generation {
                self.boost_gate_generation[index] = projectile_id.generation;
                self.boost_gate_expiry[index] = 0;
                self.boost_gate_mask[index] = 0;
                self.boost_gate_owner[index] = u8::MAX;
            }
            if self.boost_gate_mask[index] & 0x80 != 0 {
                continue;
            }

            let traces = self.projectiles.traces[index].legs();
            let touches_gate = |owner: usize, gate: usize| {
                let half_width = gate_radius[owner][gate] + self.projectiles.radius[index];
                traces.iter().any(|leg| {
                    segments_intersect(
                        leg.start,
                        leg.end,
                        gate_start[owner][gate],
                        gate_end[owner][gate],
                    ) || starsweep_math::distance_point_to_segment(
                        leg.start,
                        gate_start[owner][gate],
                        gate_end[owner][gate],
                    ) <= half_width
                        || starsweep_math::distance_point_to_segment(
                            leg.end,
                            gate_start[owner][gate],
                            gate_end[owner][gate],
                        ) <= half_width
                })
            };
            let cached_owner = usize::from(self.boost_gate_owner[index]);
            let (gate_owner, touched_gates) =
                if cached_owner < MAX_SHIPS && gate_count[cached_owner] >= 1 {
                    (
                        cached_owner,
                        [touches_gate(cached_owner, 0), touches_gate(cached_owner, 1)],
                    )
                } else {
                    let mut selected = None;
                    for owner in gate_owners.iter().copied().take(gate_owner_count) {
                        let owner = usize::from(owner);
                        let touched = [touches_gate(owner, 0), touches_gate(owner, 1)];
                        if touched[0] || touched[1] {
                            selected = Some((owner, touched));
                            break;
                        }
                    }
                    let Some(selected) = selected else {
                        self.boost_gate_owner[index] = u8::MAX;
                        self.boost_gate_mask[index] &= 0x80;
                        continue;
                    };
                    selected
                };
            let pair_expiry = if gate_count[gate_owner] >= 2 {
                gate_expiry[gate_owner][0].min(gate_expiry[gate_owner][1])
            } else {
                gate_expiry[gate_owner][0]
            };
            if usize::from(self.boost_gate_owner[index]) != gate_owner {
                self.boost_gate_owner[index] = gate_owner as u8;
                self.boost_gate_mask[index] &= 0xc0;
                self.boost_gate_expiry[index] = pair_expiry;
            } else if self.boost_gate_expiry[index] != pair_expiry {
                self.boost_gate_expiry[index] = pair_expiry;
                self.boost_gate_mask[index] &= 0xc0;
            }
            if self.tick > pair_expiry {
                self.boost_gate_mask[index] &= 0xc0;
            }
            if self.boost_gate_mask[index] & 0x80 != 0 {
                continue;
            }

            for (gate, touched) in touched_gates.iter().enumerate() {
                if *touched {
                    self.boost_gate_mask[index] |= 1 << gate;
                    if self.boost_gate_mask[index] & 0x40 == 0 {
                        self.projectiles.shots[index].damage *=
                            f64::from(gate_strength[gate_owner][gate]) / 1_000.0;
                        self.boost_gate_mask[index] |= 0x40;
                    }
                }
            }
            if gate_count[gate_owner] < 2 || self.boost_gate_mask[index] & 0b11 != 0b11 {
                continue;
            }

            self.boost_gate_mask[index] |= 0x80;
            let is_w1 = shot.weapon_id == WeaponId::W01Ricochet as u8;
            let (shot_owner, element, weapon_id, wall_bounces, child_damage) = {
                let shot = &mut self.projectiles.shots[index];
                // Keep the two-gate evolution's piercing and three-projectile
                // refraction. Each child retains a substantial 40% payload so
                // the split remains useful without doubling every supported
                // ally shot's total damage across a full squad.
                shot.damage *= 1.05;
                shot.armor_piercing = true;
                if !is_w1 {
                    if let Some(hit_limit) = shot.hit_limit.as_mut() {
                        *hit_limit = hit_limit.saturating_add(2);
                    }
                }
                (
                    shot.owner,
                    shot.element,
                    shot.weapon_id,
                    shot.bounces,
                    shot.damage * BOOST_REFRACTION_CHILD_DAMAGE_RATIO,
                )
            };
            let speed = self.projectiles.velocity[index].length();
            if speed <= 0.0 {
                continue;
            }
            let direction = self.projectiles.velocity[index].normalized();
            let side = direction.perpendicular() * 0.22;
            let child_velocity_a = (direction - side).normalized() * speed;
            let child_velocity_b = (direction + side).normalized() * speed;
            let position = self.projectiles.current[index];
            let radius = self.projectiles.radius[index];
            for velocity in [child_velocity_a, child_velocity_b] {
                let child = self.projectiles.spawn(
                    ProjectileSpec {
                        position,
                        velocity,
                        radius,
                        owner: shot_owner,
                        damage: child_damage,
                        element,
                        hit_limit: if is_w1 { None } else { Some(3) },
                        wall_bounces: if is_w1 { None } else { wall_bounces },
                        armor_piercing: true,
                        lifespan: if is_w1 { None } else { Some(180) },
                        weapon_id: Some(weapon_id),
                        ..ProjectileSpec::default()
                    },
                    self.tick,
                );
                if let Ok(child) = child {
                    let child_index = child.index();
                    self.boost_gate_generation[child_index] = child.generation;
                    self.boost_gate_expiry[child_index] = pair_expiry;
                    // Refraction products have already received their one
                    // support/evolution pass; do not let the same gates
                    // multiply or split them again on the next tick.
                    self.boost_gate_mask[child_index] = 0x80;
                    self.boost_gate_owner[child_index] = u8::MAX;
                }
            }
            self.fx.push(FxKind::Destruction, position, 18.0, weapon_id);
        }
    }

    fn refresh_w1_at_fusion_gates(&mut self) {
        // Build the small set of active W7 gates once. The projectile pool can
        // contain thousands of persistent W1 shots, so scanning all 128 effect
        // slots from inside the per-projectile loop is needlessly quadratic in
        // the number of W1 shots and effect capacity (most ticks have no gate).
        let mut boost_gates = [(Vec2::ZERO, Vec2::ZERO, 0.0_f32); 128];
        let mut boost_gate_count = 0;
        for effect in self.active_weapon_effects.iter().flatten() {
            if let WeaponEvent::Field {
                weapon: WeaponId::W07BoostLine,
                kind: FieldKind::BoostLine,
                start,
                end,
                radius,
                magnitude_permille,
                ..
            } = effect.event
            {
                if magnitude_permille > 1_500 {
                    boost_gates[boost_gate_count] = (start, end, radius);
                    boost_gate_count += 1;
                }
            }
        }
        if boost_gate_count == 0 {
            return;
        }

        for &slot in self.projectiles.slots.indices() {
            let index = usize::from(slot);
            if self.projectiles.shots[index].weapon_id != WeaponId::W01Ricochet as u8 {
                continue;
            }
            let traces = self.projectiles.traces[index].legs();
            let projectile_radius = self.projectiles.radius[index];
            let refreshed =
                boost_gates[..boost_gate_count]
                    .iter()
                    .any(|&(gate_start, gate_end, radius)| {
                        traces.iter().any(|leg| {
                            segments_intersect(leg.start, leg.end, gate_start, gate_end)
                                || starsweep_math::distance_point_to_segment(
                                    leg.start, gate_start, gate_end,
                                ) <= radius + projectile_radius
                                || starsweep_math::distance_point_to_segment(
                                    leg.end, gate_start, gate_end,
                                ) <= radius + projectile_radius
                        })
                    });
            if refreshed {
                self.projectiles.shots[index].ricochet_damage_permille = 1_000;
                self.projectiles.velocity[index] = self.projectiles.velocity[index] * 1.08;
            }
        }
    }

    fn tick_weapon_effects(&mut self) {
        for slot in 0..self.active_weapon_effects.len() {
            let Some(mut active) = self.active_weapon_effects[slot] else {
                continue;
            };
            if self.tick >= active.expires_at {
                if let WeaponEvent::DelayedArea {
                    weapon,
                    owner,
                    kind,
                    center,
                    aim,
                    radius,
                    damage,
                    element,
                    stagger,
                    ..
                } = active.event
                {
                    self.active_weapon_effects[slot] = None;
                    if weapon == WeaponId::W18Nuke {
                        self.resolve_weapon_area_with_nuke_budget(
                            WeaponArea {
                                owner,
                                kind,
                                center,
                                aim,
                                radius,
                                damage,
                                element,
                                stagger,
                            },
                            true,
                        );
                    } else {
                        self.resolve_weapon_area(
                            owner, kind, center, aim, radius, damage, element, stagger,
                        );
                    }
                    continue;
                }
                if let WeaponEvent::Field {
                    weapon: WeaponId::W10TimeField,
                    owner,
                    kind: FieldKind::TimeSlow,
                    start,
                    radius,
                    magnitude_permille: 150,
                    ..
                } = active.event
                {
                    self.resolve_time_field_shatter(slot, owner, start, radius);
                }
                if let WeaponEvent::Field {
                    weapon: WeaponId::W14BlackHole,
                    owner,
                    kind: FieldKind::BlackHole,
                    start,
                    radius,
                    ..
                } = active.event
                {
                    if let Some(ship) = self.ships.slots.id_at(usize::from(owner)) {
                        for loadout_slot in 0..2 {
                            if self.weapon_ids[ship.index()][loadout_slot]
                                == Some(WeaponId::W14BlackHole)
                                && self.weapon_evolved[ship.index()][loadout_slot]
                            {
                                let captured = self.weapon_states[ship.index()][loadout_slot]
                                    .captured_ordnance;
                                if captured > 0 {
                                    self.resolve_weapon_area(
                                        owner,
                                        AreaKind::Shockwave,
                                        start,
                                        Vec2::new(0.0, -1.0),
                                        radius.min(180.0),
                                        f64::from(captured) * 12.0,
                                        Some(Element::Radiant),
                                        f64::from(captured) * 8.0,
                                    );
                                    self.weapon_states[ship.index()][loadout_slot]
                                        .captured_ordnance = 0;
                                }
                            }
                        }
                    }
                }
                self.active_weapon_effects[slot] = None;
                continue;
            }
            if let WeaponEvent::Field {
                weapon: WeaponId::W12Bubble,
                owner,
                kind: FieldKind::Bubble,
                start,
                radius,
                magnitude_permille: 1_500,
                ..
            } = active.event
            {
                let radius_squared = f64::from(radius).powi(2);
                let popped = self.viruses.slots.indices().iter().any(|virus_slot| {
                    let index = usize::from(*virus_slot);
                    let delta = self.viruses.current[index] - start;
                    f64::from(delta.x).powi(2) + f64::from(delta.y).powi(2) <= radius_squared
                });
                if popped {
                    let mut centers = [Vec2::ZERO; 128];
                    let mut radii = [0.0_f32; 128];
                    let mut count = 0;
                    for linked_slot in 0..self.active_weapon_effects.len() {
                        let Some(linked) = self.active_weapon_effects[linked_slot] else {
                            continue;
                        };
                        let WeaponEvent::Field {
                            weapon: WeaponId::W12Bubble,
                            owner: linked_owner,
                            kind: FieldKind::Bubble,
                            start: linked_center,
                            radius: linked_radius,
                            magnitude_permille: 1_500,
                            ..
                        } = linked.event
                        else {
                            continue;
                        };
                        if linked_owner == owner && count < centers.len() {
                            centers[count] = linked_center;
                            radii[count] = linked_radius;
                            count += 1;
                            self.active_weapon_effects[linked_slot] = None;
                        }
                    }
                    let damage = f64::from(weapon_spec(WeaponId::W12Bubble).base_damage) * 1.8;
                    for (center, radius) in centers.into_iter().zip(radii).take(count) {
                        self.resolve_weapon_area(
                            owner,
                            AreaKind::Explosion,
                            center,
                            Vec2::new(0.0, -1.0),
                            radius,
                            damage,
                            Some(Element::Cryo),
                            damage * 0.4,
                        );
                        self.fx.push(FxKind::Destruction, center, radius, owner);
                    }
                    continue;
                }
            }
            if self.tick < active.next_damage_at {
                continue;
            }
            active.next_damage_at = self.tick.saturating_add(6);
            self.active_weapon_effects[slot] = Some(active);
            match active.event {
                WeaponEvent::Area {
                    owner,
                    kind,
                    center,
                    aim,
                    radius,
                    damage,
                    element,
                    duration_ticks,
                    stagger,
                    ..
                } => {
                    let tick_scale = match kind {
                        AreaKind::FlameCone
                        | AreaKind::AcidPool
                        | AreaKind::TimeDome
                        | AreaKind::SawArc
                        | AreaKind::Singularity
                        | AreaKind::NuclearZone => 0.12,
                        _ => 1.0,
                    };
                    self.resolve_weapon_area(
                        owner,
                        kind,
                        center,
                        aim,
                        radius,
                        damage * tick_scale,
                        element,
                        stagger * tick_scale,
                    );
                    let _ = duration_ticks;
                }
                WeaponEvent::Field {
                    owner,
                    kind,
                    start,
                    end,
                    radius,
                    magnitude_permille,
                    element,
                    ..
                } => {
                    self.apply_weapon_field(
                        owner,
                        kind,
                        start,
                        end,
                        radius,
                        magnitude_permille,
                        element,
                    );
                }
                _ => {}
            }
        }
    }

    fn resolve_time_field_shatter(
        &mut self,
        effect_slot: usize,
        owner: u8,
        center: Vec2,
        radius: f32,
    ) {
        let start = effect_slot * MAX_VIRUSES;
        let mut shattered = false;
        for virus_index in 0..MAX_VIRUSES {
            let stored = self.time_field_target_damage[start + virus_index];
            if stored.damage <= 0.0 {
                continue;
            }
            let Some(target) = self.viruses.slots.id_at(virus_index) else {
                continue;
            };
            if target.generation != stored.generation {
                continue;
            }
            shattered = true;
            self.resolve_time_field_shatter_target(
                owner,
                target,
                stored.damage * TIME_FIELD_SHATTER_DAMAGE_SCALE,
            );
        }
        if shattered {
            self.fx.push(FxKind::Destruction, center, radius, owner);
        }
    }

    fn resolve_time_field_shatter_target(&mut self, owner: u8, target: EntityId, damage: f64) {
        if !self.viruses.slots.contains(target) {
            return;
        }
        let index = target.index();
        let packet = DamagePacket::new(damage, DamageKind::Kinetic)
            .with_stagger(damage * 0.35)
            .with_status(StatusApplication::default_for(Element::Cryo));
        let outcome = self.viruses.apply_hit(index, packet, self.tick);
        let position = self.viruses.current[index];
        self.emit_damage_events(position, outcome, owner);
        self.apply_reaction_effects(target, usize::from(owner), outcome.reactions);
        if outcome.killed {
            self.award_roguelike_kill(owner, target, None);
            if self.defer_boss_finisher(target, owner) {
                return;
            }
            self.remove_virus(target);
            self.eliminations = self.eliminations.saturating_add(1);
            if let Some(ship) = self.ships.slots.id_at(usize::from(owner)) {
                self.ship_combat[ship.index()].record_kill(self.tick);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_weapon_field(
        &mut self,
        owner: u8,
        kind: FieldKind,
        start: Vec2,
        end: Vec2,
        radius: f32,
        magnitude: u16,
        element: Option<Element>,
    ) {
        match kind {
            FieldKind::TimeSlow => {
                for &slot in self.enemy_orbs.slots.indices() {
                    let i = usize::from(slot);
                    if (self.enemy_orbs.current[i] - start).length_squared() <= radius * radius {
                        self.enemy_orbs.slow_ticks[i] = self.enemy_orbs.slow_ticks[i].max(6);
                        self.enemy_orbs.slow_speed_permille[i] =
                            self.enemy_orbs.slow_speed_permille[i].min(magnitude.clamp(100, 1_000));
                    }
                }
                for &slot in self.viruses.slots.indices() {
                    let i = usize::from(slot);
                    if (self.viruses.current[i] - start).length_squared() <= radius * radius {
                        self.viruses.slow_ticks[i] = self.viruses.slow_ticks[i].max(6);
                    }
                }
            }
            FieldKind::BlackHole => {
                if magnitude >= 1_400 {
                    for &slot in self.projectiles.slots.indices() {
                        let index = usize::from(slot);
                        let shot = self.projectiles.shots[index];
                        if shot.owner != owner || shot.weapon_id != WeaponId::W01Ricochet as u8 {
                            continue;
                        }
                        let radial = self.projectiles.current[index] - start;
                        if radial.length_squared() > radius * radius
                            || radial.length_squared() <= 1.0
                        {
                            continue;
                        }
                        let inward = -radial.normalized();
                        let mut tangent = Vec2::new(-inward.y, inward.x);
                        if self.projectiles.velocity[index].dot(tangent) < 0.0 {
                            tangent = -tangent;
                        }
                        let direction = (tangent * 0.85 + inward * 0.52).normalized();
                        let speed = (self.projectiles.velocity[index].length() * 1.08).min(6_000.0);
                        self.projectiles.velocity[index] = direction * speed;
                    }
                }
                let mut ord = 0;
                let mut captured = 0_u16;
                while ord < self.enemy_orbs.slots.len() {
                    let i = usize::from(self.enemy_orbs.slots.indices()[ord]);
                    if (self.enemy_orbs.current[i] - start).length_squared() <= radius * radius {
                        let id = self.enemy_orbs.slots.id_at(i).unwrap();
                        self.enemy_orbs.slots.remove(id);
                        captured = captured.saturating_add(1);
                        continue;
                    }
                    ord += 1;
                }
                if let Some(ship) = self.ships.slots.id_at(usize::from(owner)) {
                    for loadout_slot in 0..2 {
                        if self.weapon_ids[ship.index()][loadout_slot]
                            == Some(WeaponId::W14BlackHole)
                        {
                            self.weapon_states[ship.index()][loadout_slot].captured_ordnance = self
                                .weapon_states[ship.index()][loadout_slot]
                                .captured_ordnance
                                .saturating_add(captured);
                        }
                    }
                }
                self.resolve_weapon_area(
                    owner,
                    AreaKind::Singularity,
                    start,
                    Vec2::new(0.0, -1.0),
                    radius,
                    2.0,
                    element,
                    5.0,
                );
            }
            FieldKind::OrbitDrones => {
                let orbit_radius = radius.clamp(36.0, 90.0);
                let mut ordinal = 0;
                while ordinal < self.enemy_orbs.slots.len() {
                    let index = usize::from(self.enemy_orbs.slots.indices()[ordinal]);
                    if (self.enemy_orbs.current[index] - start).length_squared()
                        <= orbit_radius * orbit_radius
                    {
                        let id = self.enemy_orbs.slots.id_at(index).unwrap();
                        self.enemy_orbs.slots.remove(id);
                    } else {
                        ordinal += 1;
                    }
                }
                self.resolve_weapon_area(
                    owner,
                    AreaKind::Explosion,
                    start,
                    Vec2::new(0.0, -1.0),
                    orbit_radius,
                    4.0,
                    element,
                    1.0,
                );
            }
            FieldKind::HolyWard => {
                let mut ordinal = 0;
                while ordinal < self.enemy_orbs.slots.len() {
                    let i = usize::from(self.enemy_orbs.slots.indices()[ordinal]);
                    if (self.enemy_orbs.current[i] - start).length_squared() <= radius * radius {
                        let id = self.enemy_orbs.slots.id_at(i).unwrap();
                        self.enemy_orbs.slots.remove(id);
                    } else {
                        ordinal += 1;
                    }
                }
                let multiplier = f64::from(magnitude.clamp(500, 2_000)) / 1_000.0;
                let evolution = self.weapon_ids[usize::from(owner)]
                    .iter()
                    .zip(self.weapon_evolved[usize::from(owner)].iter())
                    .any(|(weapon, unlocked)| *weapon == Some(WeaponId::W15HolyWard) && *unlocked);
                self.resolve_weapon_area(
                    owner,
                    AreaKind::Shockwave,
                    start,
                    Vec2::new(0.0, -1.0),
                    radius,
                    f64::from(weapon_spec(WeaponId::W15HolyWard).base_damage)
                        * multiplier
                        * if evolution { 1.3 } else { 1.0 },
                    element,
                    f64::from(weapon_spec(WeaponId::W15HolyWard).base_damage) * 0.35,
                );
            }
            FieldKind::BoostLine => {
                let _ = (end, magnitude);
            }
            FieldKind::TeslaNet if (end - start).length_squared() > 1.0 => {
                self.apply_tesla_network(owner, start, end, radius, magnitude);
            }
            FieldKind::Bubble if magnitude >= 1_500 => {}
            FieldKind::InfernoTower | FieldKind::TeslaNet | FieldKind::Bubble => {
                let _ = (end, magnitude);
                self.resolve_weapon_area(
                    owner,
                    AreaKind::Explosion,
                    start,
                    Vec2::new(0.0, -1.0),
                    radius,
                    3.0,
                    element,
                    1.0,
                );
            }
        }
    }

    fn apply_tesla_network(
        &mut self,
        owner: u8,
        start: Vec2,
        end: Vec2,
        half_width: f32,
        magnitude_permille: u16,
    ) {
        let base_damage = f64::from(weapon_spec(WeaponId::W16ChainLightning).base_damage);
        let damage = base_damage * f64::from(magnitude_permille.clamp(500, 2_000)) / 1_000.0;
        let mut ordinal = 0;
        while ordinal < self.viruses.slots.len() {
            let index = usize::from(self.viruses.slots.indices()[ordinal]);
            let previous = self.viruses.previous[index];
            let current = self.viruses.current[index];
            let radius = half_width + self.viruses.radius[index];
            let previous_distance = starsweep_math::distance_point_to_segment(previous, start, end);
            let current_distance = starsweep_math::distance_point_to_segment(current, start, end);
            let crossed = segments_intersect(previous, current, start, end)
                || (previous_distance > radius && current_distance <= radius);
            if !crossed || self.tick < self.tesla_hit_until[index] {
                ordinal += 1;
                continue;
            }
            self.tesla_hit_until[index] = self.tick.saturating_add(60);
            let packet = DamagePacket::new(damage, DamageKind::Radiant)
                .with_status(StatusApplication::default_for(Element::Volt));
            let outcome = self.viruses.apply_hit(index, packet, self.tick);
            let position = self.viruses.current[index];
            let target = self.viruses.slots.id_at(index).unwrap();
            self.emit_virus_damage_events(target, position, outcome, owner);
            self.apply_reaction_effects(target, usize::from(owner), outcome.reactions);
            self.fx.push(FxKind::Destruction, position, radius, owner);
            if outcome.killed {
                self.award_roguelike_kill(owner, target, Some(WeaponId::W16ChainLightning));
                if self.defer_boss_finisher(target, owner) {
                    ordinal += 1;
                } else {
                    self.remove_virus(target);
                    self.eliminations = self.eliminations.saturating_add(1);
                    if let Some(ship) = self.ships.slots.id_at(usize::from(owner)) {
                        self.ship_combat[ship.index()].record_kill(self.tick);
                    }
                }
            } else {
                ordinal += 1;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_weapon_beam(
        &mut self,
        weapon: WeaponId,
        owner: u8,
        start: Vec2,
        end: Vec2,
        width: f32,
        damage: f64,
        element: Option<Element>,
    ) {
        let mut ordinal = 0;
        while ordinal < self.viruses.slots.len() {
            let index = usize::from(self.viruses.slots.indices()[ordinal]);
            let point = self.viruses.current[index];
            let distance = starsweep_math::distance_point_to_segment(point, start, end);
            if distance > width + self.viruses.radius[index] {
                ordinal += 1;
                continue;
            }
            let mut hit_damage = damage;
            if weapon == WeaponId::W18Nuke {
                let id = self.viruses.slots.id_at(index).expect("live nuke target");
                let budget = self.nuke_damage_budgets[index];
                if budget.owner != Some(id) || budget.remaining_health_damage <= 0.0 {
                    ordinal += 1;
                    continue;
                }
                hit_damage = self.nuke_limited_packet_damage(
                    index,
                    DamageKind::Radiant,
                    hit_damage,
                    budget.remaining_health_damage,
                );
            }
            let mut packet =
                DamagePacket::new(hit_damage, DamageKind::Radiant).with_stagger(hit_damage);
            if let Some(element) = element {
                let status = if weapon == WeaponId::W18Nuke {
                    StatusApplication::new(element, 180, 0.0)
                } else {
                    StatusApplication::default_for(element)
                };
                packet = packet.with_status(status);
            }
            let outcome = self.viruses.apply_hit(index, packet, self.tick);
            if weapon == WeaponId::W18Nuke {
                let id = self.viruses.slots.id_at(index).expect("live nuke target");
                self.settle_nuke_damage_budget(index, id, outcome.health_damage);
                let target = id;
                self.emit_virus_damage_events(target, point, outcome, owner);
                self.apply_reaction_effects(target, usize::from(owner), outcome.reactions);
                if outcome.killed {
                    self.award_roguelike_kill(owner, target, Some(weapon));
                    if self.defer_boss_finisher(target, owner) {
                        ordinal += 1;
                    } else {
                        self.remove_virus(target);
                        self.eliminations = self.eliminations.saturating_add(1);
                        if self.ships.slots.id_at(usize::from(owner)).is_some() {
                            self.ship_combat[usize::from(owner)].record_kill(self.tick);
                        }
                    }
                } else {
                    ordinal += 1;
                }
                continue;
            }
            let target = self.viruses.slots.id_at(index).unwrap();
            self.emit_virus_damage_events(target, point, outcome, owner);
            self.apply_reaction_effects(target, usize::from(owner), outcome.reactions);
            if outcome.killed {
                let id = target;
                self.award_roguelike_kill(owner, id, Some(weapon));
                if self.defer_boss_finisher(id, owner) {
                    ordinal += 1;
                } else {
                    self.remove_virus(id);
                    self.eliminations = self.eliminations.saturating_add(1);
                    if self.ships.slots.id_at(usize::from(owner)).is_some() {
                        self.ship_combat[usize::from(owner)].record_kill(self.tick);
                    }
                }
            } else {
                ordinal += 1;
            }
        }
    }

    /// Limits a nuke packet so target defenses and active vulnerability effects
    /// cannot turn its remaining health-damage budget into a larger hit.
    fn nuke_limited_packet_damage(
        &self,
        index: usize,
        kind: DamageKind,
        requested: f64,
        remaining_health_damage: f64,
    ) -> f64 {
        let requested = if requested.is_finite() {
            requested.max(0.0)
        } else {
            f64::MAX
        };
        let budget = if remaining_health_damage.is_finite() {
            remaining_health_damage.max(0.0)
        } else {
            f64::MAX
        };
        if requested == 0.0 || budget == 0.0 {
            return 0.0;
        }

        let mut multiplier = self.viruses.statuses[index].damage_multiplier(kind, self.tick);
        if self.viruses.break_ticks[index] > 0 {
            multiplier *= 1.65;
        }
        if !multiplier.is_finite() || multiplier <= 0.0 {
            return requested;
        }

        // Damage resolves against shields first and then armor. Calculate the
        // largest raw packet that can spend this health budget after both.
        let effective_damage_cap = if kind == DamageKind::TrueDamage {
            budget
        } else {
            let armor = self.viruses.armor[index].clamp(0.0, 1.0);
            if armor >= 1.0 {
                return requested;
            }
            self.viruses.shield[index].max(0.0) + budget / (1.0 - armor)
        };
        (effective_damage_cap / multiplier).min(requested).max(0.0)
    }

    /// Accounts only health damage against the shared per-target nuke budget;
    /// shield damage does not reduce the guaranteed health floor.
    fn settle_nuke_damage_budget(&mut self, index: usize, target: EntityId, health_damage: f64) {
        let budget = &mut self.nuke_damage_budgets[index];
        if budget.owner == Some(target) {
            budget.remaining_health_damage =
                (budget.remaining_health_damage - health_damage).max(0.0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_weapon_area(
        &mut self,
        owner: u8,
        kind: AreaKind,
        center: Vec2,
        aim: Vec2,
        radius: f32,
        damage: f64,
        element: Option<Element>,
        stagger: f64,
    ) {
        self.resolve_weapon_area_with_nuke_budget(
            WeaponArea {
                owner,
                kind,
                center,
                aim,
                radius,
                damage,
                element,
                stagger,
            },
            false,
        );
    }

    fn resolve_weapon_area_with_nuke_budget(&mut self, area: WeaponArea, is_nuke_pulse: bool) {
        let WeaponArea {
            owner,
            kind,
            center,
            aim,
            radius,
            damage,
            element,
            stagger,
        } = area;
        let radius = radius.clamp(0.0, 225.0);
        let radius_squared = f64::from(radius).powi(2);
        if kind == AreaKind::SawArc {
            let mut ordinal = 0;
            while ordinal < self.enemy_orbs.slots.len() {
                let index = usize::from(self.enemy_orbs.slots.indices()[ordinal]);
                if starsweep_math::distance_point_to_segment(
                    self.enemy_orbs.current[index],
                    center,
                    center + aim * radius,
                ) <= self.enemy_orbs.radius[index] + 10.0
                {
                    let id = self.enemy_orbs.slots.id_at(index).unwrap();
                    self.enemy_orbs.slots.remove(id);
                } else {
                    ordinal += 1;
                }
            }
        }
        if matches!(kind, AreaKind::FlameCone | AreaKind::AcidPool) {
            for cloud_slot in 0..MAX_SPORE_CLOUDS {
                let Some(cloud) = self.spore_clouds[cloud_slot] else {
                    continue;
                };
                if (cloud.view.position - center).length_squared()
                    <= (radius + cloud.view.radius).powi(2)
                {
                    if let Some(element) = element {
                        self.burn_spore_cloud(cloud_slot, element, owner);
                    }
                }
            }
        }
        let mut ordinal = 0;
        while ordinal < self.viruses.slots.len() {
            let index = usize::from(self.viruses.slots.indices()[ordinal]);
            let point = self.viruses.current[index];
            let delta = point - center;
            if f64::from(delta.x).powi(2) + f64::from(delta.y).powi(2) > radius_squared
                || (kind == AreaKind::FlameCone
                    && !starsweep_math::point_in_fan(
                        point,
                        center,
                        aim,
                        radius,
                        core::f32::consts::FRAC_PI_4,
                    ))
            {
                ordinal += 1;
                continue;
            }
            let damage_kind = if kind == AreaKind::AcidPool {
                DamageKind::Radiant
            } else {
                DamageKind::Kinetic
            };
            let mut hit_damage = damage;
            if kind == AreaKind::AcidPool && self.viruses.shield[index] > 0.0 {
                hit_damage *= 2.5;
            }
            let nuke_budget_applies = kind == AreaKind::NuclearZone || is_nuke_pulse;
            if nuke_budget_applies {
                let id = self
                    .viruses
                    .slots
                    .id_at(index)
                    .expect("live nuke zone target");
                let mut budget = self.nuke_damage_budgets[index];
                if self.tick < self.nuke_active_until && budget.owner != Some(id) {
                    budget = NukeDamageBudget {
                        owner: Some(id),
                        remaining_health_damage: self.viruses.max_hit_points[index].max(0.0) * 0.65,
                    };
                    self.nuke_damage_budgets[index] = budget;
                }
                if budget.owner == Some(id) {
                    if budget.remaining_health_damage <= 0.0 {
                        ordinal += 1;
                        continue;
                    }
                    hit_damage = self.nuke_limited_packet_damage(
                        index,
                        damage_kind,
                        hit_damage,
                        budget.remaining_health_damage,
                    );
                }
            }
            let mut packet =
                DamagePacket::new(hit_damage, damage_kind).with_stagger(stagger.min(hit_damage));
            if let Some(element) = element {
                let status = if nuke_budget_applies {
                    StatusApplication::new(element, 180, 0.0)
                } else {
                    StatusApplication::default_for(element)
                };
                packet = packet.with_status(status);
            }
            let outcome = self.viruses.apply_hit(index, packet, self.tick);
            if kind == AreaKind::AcidPool {
                self.viruses.statuses[index].reduce_healing(self.tick.saturating_add(180), 700);
                self.viruses.statuses[index].expose_to_acid(self.tick.saturating_add(180), 1_200);
            }
            if nuke_budget_applies {
                let id = self
                    .viruses
                    .slots
                    .id_at(index)
                    .expect("live nuke zone target");
                self.settle_nuke_damage_budget(index, id, outcome.health_damage);
            }
            let target = self.viruses.slots.id_at(index).unwrap();
            self.emit_virus_damage_events(target, point, outcome, owner);
            self.apply_reaction_effects(target, usize::from(owner), outcome.reactions);
            if outcome.killed {
                self.award_roguelike_kill(owner, target, None);
                if self.defer_boss_finisher(target, owner) {
                    ordinal += 1;
                } else {
                    self.remove_virus(target);
                    self.eliminations = self.eliminations.saturating_add(1);
                    if self.ships.slots.id_at(usize::from(owner)).is_some() {
                        self.ship_combat[usize::from(owner)].record_kill(self.tick);
                    }
                }
            } else {
                ordinal += 1;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_weapon_fusion(
        &mut self,
        id: FusionId,
        owner: u8,
        center: Vec2,
        target: Vec2,
        damage: f64,
        radius: f32,
        duration: u16,
    ) {
        let spec = fusion_spec(id);
        match spec.effect {
            FusionEffect::ArcBetweenRicochets => {}
            FusionEffect::ResetRicochetFalloff => self.add_weapon_effect(WeaponEvent::Field {
                weapon: WeaponId::W07BoostLine,
                owner,
                kind: FieldKind::BoostLine,
                start: center - Vec2::new(spec.radius, 0.0),
                end: center + Vec2::new(spec.radius, 0.0),
                radius: 18.0,
                duration_ticks: duration.min(180),
                magnitude_permille: 2_000,
                element: Some(Element::Radiant),
            }),
            FusionEffect::IgniteAcidPool => {
                let mut pools = [(Vec2::ZERO, 0.0_f32, 0.0_f64); 128];
                let mut pool_count = 0;
                for active in self.active_weapon_effects.iter().flatten() {
                    let WeaponEvent::Area {
                        weapon: WeaponId::W09Acid,
                        kind: AreaKind::AcidPool,
                        center: pool_center,
                        radius: pool_radius,
                        damage: pool_damage,
                        ..
                    } = active.event
                    else {
                        continue;
                    };
                    let reach = radius + pool_radius;
                    if (pool_center - target).length_squared() <= reach * reach
                        && pool_count < pools.len()
                    {
                        pools[pool_count] = (pool_center, pool_radius, pool_damage);
                        pool_count += 1;
                    }
                }
                for (pool_center, pool_radius, pool_damage) in pools.into_iter().take(pool_count) {
                    self.resolve_weapon_area(
                        owner,
                        AreaKind::Explosion,
                        pool_center,
                        Vec2::new(0.0, -1.0),
                        pool_radius.min(180.0),
                        (pool_damage * 1.45 + damage).min(1.0e100),
                        Some(Element::Thermal),
                        damage,
                    );
                }
            }
            FusionEffect::CrossBeamsOnBladeArc => {
                let vertical_top = Vec2::new(target.x.clamp(18.0, ARENA_W - 18.0), 0.0);
                let vertical_bottom = Vec2::new(vertical_top.x, ARENA_H);
                let horizontal_left = Vec2::new(0.0, target.y.clamp(18.0, ARENA_H - 18.0));
                let horizontal_right = Vec2::new(ARENA_W, horizontal_left.y);
                self.resolve_weapon_beam(
                    id.trigger_weapon(),
                    owner,
                    vertical_top,
                    vertical_bottom,
                    18.0,
                    damage * 0.5,
                    Some(Element::Radiant),
                );
                self.resolve_weapon_beam(
                    id.trigger_weapon(),
                    owner,
                    horizontal_left,
                    horizontal_right,
                    18.0,
                    damage * 0.5,
                    Some(Element::Thermal),
                );
            }
            FusionEffect::MarkForSwarmFocus => {
                self.mark_nearest_virus(target, spec.radius, duration, false);
                self.add_weapon_effect(WeaponEvent::Field {
                    weapon: id.trigger_weapon(),
                    owner,
                    kind: FieldKind::TeslaNet,
                    start: target,
                    end: target,
                    radius: 56.0,
                    duration_ticks: duration.min(180),
                    magnitude_permille: 1_400,
                    element: Some(Element::Volt),
                });
            }
            FusionEffect::DetonateHunterMark => {
                let marked_target = self
                    .viruses
                    .slots
                    .indices()
                    .iter()
                    .map(|slot| usize::from(*slot))
                    .filter(|index| {
                        self.hunter_mark_until[*index] > self.tick
                            && (self.viruses.current[*index] - target).length_squared()
                                <= spec.radius * spec.radius
                    })
                    .min_by(|left, right| {
                        (self.viruses.current[*left] - target)
                            .length_squared()
                            .total_cmp(&(self.viruses.current[*right] - target).length_squared())
                    });
                if let Some(index) = marked_target {
                    let marked_position = self.viruses.current[index];
                    self.hunter_mark_until[index] = 0;
                    self.resolve_weapon_area(
                        owner,
                        AreaKind::ChainArc,
                        marked_position,
                        Vec2::new(0.0, -1.0),
                        spec.radius.min(110.0),
                        damage * 1.65,
                        Some(Element::Volt),
                        damage * 1.4,
                    );
                }
            }
            FusionEffect::ClearOrbsAndExtendSaw => {}
            FusionEffect::AmplifyOverlappingGravityFields => {
                self.add_weapon_effect(WeaponEvent::Field {
                    weapon: WeaponId::W14BlackHole,
                    owner,
                    kind: FieldKind::BlackHole,
                    start: center,
                    end: target,
                    radius: radius.min(180.0),
                    duration_ticks: duration.min(300),
                    magnitude_permille: 1_800,
                    element: Some(Element::Gravity),
                });
                self.add_weapon_effect(WeaponEvent::Field {
                    weapon: WeaponId::W10TimeField,
                    owner,
                    kind: FieldKind::TimeSlow,
                    start: center,
                    end: center,
                    radius: radius.min(180.0),
                    duration_ticks: duration.min(300),
                    magnitude_permille: 250,
                    element: Some(Element::Cryo),
                });
            }
            FusionEffect::DoubleInfernoHeat => {
                let owner_index = usize::from(owner);
                for slot in 0..2 {
                    if self.weapon_ids[owner_index][slot] == Some(WeaponId::W11Inferno) {
                        self.weapon_states[owner_index][slot].heat_permille = self.weapon_states
                            [owner_index][slot]
                            .heat_permille
                            .saturating_mul(2)
                            .min(1_000);
                    }
                }
                self.resolve_weapon_beam(
                    WeaponId::W11Inferno,
                    owner,
                    center,
                    target,
                    18.0,
                    damage,
                    Some(Element::Thermal),
                );
            }
            FusionEffect::ChargeBubbleWithLightning => {
                let mut bubbles = [Vec2::ZERO; 128];
                let mut bubble_count = 0;
                for slot in 0..self.active_weapon_effects.len() {
                    let Some(active) = self.active_weapon_effects[slot] else {
                        continue;
                    };
                    let WeaponEvent::Field {
                        weapon: WeaponId::W12Bubble,
                        kind: FieldKind::Bubble,
                        start,
                        radius: bubble_radius,
                        ..
                    } = active.event
                    else {
                        continue;
                    };
                    let reach = spec.radius + bubble_radius;
                    if (start - target).length_squared() <= reach * reach {
                        bubbles[bubble_count] = start;
                        bubble_count += 1;
                        self.active_weapon_effects[slot] = None;
                    }
                }
                for bubble in bubbles.into_iter().take(bubble_count) {
                    self.resolve_weapon_area(
                        owner,
                        AreaKind::ChainArc,
                        bubble,
                        Vec2::new(0.0, -1.0),
                        spec.radius.min(120.0),
                        damage * 1.3,
                        Some(Element::Volt),
                        damage,
                    );
                }
            }
            FusionEffect::AccelerateRicochetAroundHole => {
                self.add_weapon_effect(WeaponEvent::Field {
                    weapon: WeaponId::W14BlackHole,
                    owner,
                    kind: FieldKind::BlackHole,
                    start: target,
                    end: target,
                    radius: radius.min(132.0),
                    duration_ticks: duration.min(300),
                    magnitude_permille: 1_450,
                    element: Some(Element::Gravity),
                });
            }
            FusionEffect::NuclearTimeDilation => {
                self.enemy_orbs.clear_all();
                self.add_weapon_effect(WeaponEvent::Field {
                    weapon: WeaponId::W18Nuke,
                    owner,
                    kind: FieldKind::TimeSlow,
                    start: target,
                    end: target,
                    radius: radius.min(180.0),
                    duration_ticks: duration.min(300),
                    magnitude_permille: 250,
                    element: Some(Element::Cryo),
                });
                self.resolve_weapon_area(
                    owner,
                    AreaKind::Shockwave,
                    target,
                    Vec2::new(0.0, -1.0),
                    radius.min(180.0),
                    damage,
                    Some(Element::Radiant),
                    damage,
                );
            }
        }
    }

    fn activate_overdrives(&mut self, input: &FrameInput) {
        let mut ships = [u16::MAX; MAX_SHIPS];
        let mut ship_count = 0;
        for &slot in self.ships.slots.indices() {
            ships[ship_count] = slot;
            ship_count += 1;
        }
        for slot in ships.into_iter().take(ship_count) {
            let index = usize::from(slot);
            if input.pilots[index].overdrive
                && self.ship_combat[index]
                    .overdrive_mut()
                    .try_activate(self.tick)
                    .is_some()
            {
                self.clear_overdrive_dangers(index);
                self.fx.push(
                    FxKind::Overdrive,
                    self.ships.current[index],
                    1.0,
                    slot as u8,
                );
            }
        }
    }

    fn clear_overdrive_dangers(&mut self, ship_index: usize) {
        let center = self.ships.current[ship_index];
        let radius_squared = 180.0_f32 * 180.0;
        let mut ordnance = [u16::MAX; MAX_ENEMY_ORBS];
        let mut ordnance_count = 0;
        for &slot in self.enemy_orbs.slots.indices() {
            let index = usize::from(slot);
            if (self.enemy_orbs.current[index] - center).length_squared() <= radius_squared {
                ordnance[ordnance_count] = slot;
                ordnance_count += 1;
            }
        }
        for slot in ordnance.into_iter().take(ordnance_count) {
            if let Some(id) = self.enemy_orbs.slots.id_at(usize::from(slot)) {
                self.enemy_orbs.slots.remove(id);
            }
        }

        for slot in 0..MAX_DEATH_SPELLS {
            let Some(active) = self.death_spells[slot] else {
                continue;
            };
            if (active.position - center).length() <= 180.0 {
                self.death_spells[slot] = None;
                self.ship_combat[ship_index].overdrive_mut().charge(2_000);
                self.fx
                    .push(FxKind::Overdrive, active.position, 0.2, ship_index as u8);
            }
        }
    }

    fn tick_actor_statuses(&mut self) {
        let mut ordinal = 0;
        while ordinal < self.viruses.slots.len() {
            let index = usize::from(self.viruses.slots.indices()[ordinal]);
            let outcome = self.viruses.tick_status(index, self.tick);
            let target = self.viruses.slots.id_at(index).expect("live virus slot");
            self.emit_virus_damage_events(target, self.viruses.current[index], outcome, u8::MAX);
            if outcome.killed {
                let id = target;
                if self.defer_boss_finisher(id, u8::MAX) {
                    ordinal += 1;
                } else {
                    self.queue_virus_death_effect(index, u8::MAX);
                    self.remove_virus(id);
                    self.eliminations = self.eliminations.saturating_add(1);
                    self.fx
                        .push(FxKind::Destruction, self.viruses.current[index], 1.0, 0);
                }
            } else {
                ordinal += 1;
            }
        }

        let mut ordinal = 0;
        while ordinal < self.ships.slots.len() {
            let index = usize::from(self.ships.slots.indices()[ordinal]);
            self.ship_combat[index].tick(self.tick);
            let outcome = self.ships.tick_status(index, self.tick);
            self.emit_damage_events(self.ships.current[index], outcome, u8::MAX);
            if outcome.killed {
                self.ships.lives[index] = self.ships.lives[index].saturating_sub(1);
                if self.ships.lives[index] == 0 {
                    let id = self.ships.slots.id_at(index).expect("live ship slot");
                    self.ships.slots.remove(id);
                    continue;
                }
                self.ships.hit_points[index] = self.ships.max_hit_points[index];
                self.ships.invincible_ticks[index] = SHIP_INVINCIBLE_TICKS;
            }
            ordinal += 1;
        }
    }

    fn emit_damage_events(
        &mut self,
        position: Vec2,
        outcome: starsweep_combat::DamageOutcome,
        source_ship: u8,
    ) {
        let total_damage = outcome.health_damage + outcome.shield_damage;
        if total_damage > 0.0 {
            self.fx
                .push(FxKind::Hit, position, total_damage as f32, source_ship);
        }
        if outcome.critical {
            self.fx
                .push(FxKind::Critical, position, total_damage as f32, source_ship);
        }
        if outcome.broke {
            self.fx
                .push(FxKind::Stagger, position, outcome.stagger_damage as f32, 0);
        }
        for reaction in outcome.reactions.iter() {
            self.fx.push(
                FxKind::Reaction,
                position,
                reaction.instant_damage as f32,
                reaction.kind as u8,
            );
        }
    }

    fn emit_virus_damage_events(
        &mut self,
        target: EntityId,
        position: Vec2,
        outcome: starsweep_combat::DamageOutcome,
        source_ship: u8,
    ) {
        self.capture_time_field_damage(target, position, outcome);
        self.emit_damage_events(position, outcome, source_ship);
    }

    fn capture_time_field_damage(
        &mut self,
        target: EntityId,
        position: Vec2,
        outcome: starsweep_combat::DamageOutcome,
    ) {
        let damage = outcome.health_damage + outcome.shield_damage;
        if damage <= 0.0 {
            return;
        }
        let target_index = target.index();
        for effect_slot in 0..self.active_weapon_effects.len() {
            let Some(active) = self.active_weapon_effects[effect_slot] else {
                continue;
            };
            let WeaponEvent::Field {
                weapon: WeaponId::W10TimeField,
                kind: FieldKind::TimeSlow,
                start,
                radius,
                magnitude_permille: 150,
                ..
            } = active.event
            else {
                continue;
            };
            if (position - start).length_squared() > radius * radius {
                continue;
            }
            let stored =
                &mut self.time_field_target_damage[effect_slot * MAX_VIRUSES + target_index];
            if stored.generation != target.generation {
                *stored = TimeFieldTargetDamage {
                    generation: target.generation,
                    damage: 0.0,
                };
            }
            stored.damage = (stored.damage + damage).min(1.0e12);
        }
    }

    fn resolve_projectile_hits(&mut self) {
        #[cfg(feature = "bench-profile")]
        let resolver_start = std::time::Instant::now();
        if self.active_spore_clouds > 0 {
            self.rebuild_spore_cloud_grid();
        }
        // The projectile contact loop performs a boss-part sweep for every
        // unlimited-hit shot. Cache this once per tick so an empty boss roster
        // does not need to be rediscovered for every projectile trace.
        let has_active_bosses = self.bosses.active_owners().next().is_some();
        #[cfg(feature = "bench-profile")]
        let mut contact_collection_ns = 0_u64;
        #[cfg(feature = "bench-profile")]
        let mut contact_heap_ns = 0_u64;
        #[cfg(feature = "bench-profile")]
        let mut contact_candidates = 0_u64;
        #[cfg(feature = "bench-profile")]
        let mut contact_collectors = 0_u64;
        #[cfg(feature = "bench-profile")]
        let mut hit_limited_contact_ns = 0_u64;
        #[cfg(feature = "bench-profile")]
        let mut hit_limited_contact_calls = 0_u64;
        #[cfg(feature = "bench-profile")]
        let mut projectile_preflight_ns = 0_u64;
        #[cfg(feature = "bench-profile")]
        let mut contact_processing_ns = 0_u64;
        let mut ordinal = 0;
        while ordinal < self.projectiles.slots.len() {
            #[cfg(feature = "bench-profile")]
            let preflight_start = std::time::Instant::now();
            let bullet_index = usize::from(self.projectiles.slots.indices()[ordinal]);
            if self.projectiles.expired(bullet_index, self.tick) {
                #[cfg(feature = "bench-profile")]
                {
                    projectile_preflight_ns += preflight_start.elapsed().as_nanos() as u64;
                }
                self.projectiles.remove(
                    self.projectiles
                        .slots
                        .id_at(bullet_index)
                        .expect("live projectile slot"),
                );
                continue;
            }

            let use_contact_snapshot = self.projectiles.shots[bullet_index].hit_limit.is_none();
            let trace_overlaps_virus_bounds =
                self.projectile_trace_overlaps_virus_bounds(bullet_index);

            // The projectile-specific narrow phase below also checks these
            // broadphase bounds, but only after dispatching each shot through
            // the full contact path. In crowded frames, long-lived shots can
            // number in the thousands and spend most ticks nowhere near any
            // virus. When there are no boss parts or spore clouds to consider,
            // reject those traces here before entering per-shot contact logic.
            if !has_active_bosses && self.active_spore_clouds == 0 && !trace_overlaps_virus_bounds {
                #[cfg(feature = "bench-profile")]
                {
                    projectile_preflight_ns += preflight_start.elapsed().as_nanos() as u64;
                }
                ordinal += 1;
                continue;
            }

            let mut candidate_count = 0;
            let mut candidate_heap_len = 0;
            if use_contact_snapshot {
                #[cfg(feature = "bench-profile")]
                let collect_start = std::time::Instant::now();
                candidate_count = self.collect_projectile_contacts(
                    bullet_index,
                    has_active_bosses,
                    trace_overlaps_virus_bounds,
                );
                #[cfg(feature = "bench-profile")]
                {
                    contact_collection_ns += collect_start.elapsed().as_nanos() as u64;
                    contact_candidates += candidate_count as u64;
                    contact_collectors += 1;
                }
                candidate_heap_len = candidate_count;
                if candidate_count > 1 {
                    #[cfg(feature = "bench-profile")]
                    let heap_start = std::time::Instant::now();
                    heapify_projectile_contacts(
                        &mut self.projectile_contact_candidates[..candidate_count],
                        candidate_count,
                    );
                    #[cfg(feature = "bench-profile")]
                    {
                        contact_heap_ns += heap_start.elapsed().as_nanos() as u64;
                    }
                }
                // Unlimited-hit projectiles use the contact snapshot path. If
                // it found no virus or boss contacts, and there are no spore
                // clouds to burn, the per-projectile hit loop cannot produce
                // any effects. Skip its repeated contact dispatch entirely.
                if candidate_count == 0 && self.active_spore_clouds == 0 {
                    #[cfg(feature = "bench-profile")]
                    {
                        projectile_preflight_ns += preflight_start.elapsed().as_nanos() as u64;
                    }
                    ordinal += 1;
                    continue;
                }
            }

            #[cfg(feature = "bench-profile")]
            {
                projectile_preflight_ns += preflight_start.elapsed().as_nanos() as u64;
            }
            #[cfg(feature = "bench-profile")]
            let contact_processing_start = std::time::Instant::now();
            let mut contact_count = 0_u8;
            while contact_count < 8 {
                let bullet_id = self
                    .projectiles
                    .slots
                    .id_at(bullet_index)
                    .expect("live projectile slot");
                let shot = self.projectiles.shots[bullet_index];
                let virus_contact = if use_contact_snapshot {
                    let mut contact = None;
                    while let Some(candidate) = pop_projectile_contact(
                        &mut self.projectile_contact_candidates[..candidate_count],
                        &mut candidate_heap_len,
                    ) {
                        let target_id = candidate.target.entity_id();
                        if !self.viruses.slots.contains(target_id)
                            || shot
                                .recent
                                .blocked(target_id, self.tick, HIT_COOLDOWN_TICKS)
                        {
                            continue;
                        }
                        if let ProjectileTarget::BossPart { boss, part } = candidate.target {
                            let boss_index = boss.index();
                            if self.bosses.runtime(boss_index).is_none_or(|runtime| {
                                runtime.is_invulnerable(self.tick)
                                    || runtime.part_health(part).is_none_or(|hp| hp <= 0.0)
                            }) || self.bosses.is_ability_invulnerable(boss_index, self.tick)
                            {
                                continue;
                            }
                        }
                        contact = Some((candidate.time, candidate.target));
                        break;
                    }
                    contact
                } else {
                    #[cfg(feature = "bench-profile")]
                    let contact_start = std::time::Instant::now();
                    let contact = self.first_projectile_contact(
                        bullet_index,
                        has_active_bosses,
                        trace_overlaps_virus_bounds,
                    );
                    #[cfg(feature = "bench-profile")]
                    {
                        hit_limited_contact_ns += contact_start.elapsed().as_nanos() as u64;
                        hit_limited_contact_calls += 1;
                    }
                    contact
                };
                let cloud_contact = self.first_spore_cloud_contact(bullet_index);
                if let Some((cloud_time, cloud_slot)) = cloud_contact {
                    if virus_contact.is_none_or(|(virus_time, _)| cloud_time <= virus_time) {
                        if let Some(element) = shot.element.filter(|element| {
                            matches!(
                                element,
                                Element::Thermal
                                    | Element::Corrosive
                                    | Element::Volt
                                    | Element::Radiant
                            )
                        }) {
                            self.burn_spore_cloud(cloud_slot, element, shot.owner);
                        }
                        self.projectiles.remove(bullet_id);
                        break;
                    }
                }
                let Some((_, target)) = virus_contact else {
                    break;
                };
                let (boss_id, hit_position, outcome, body_target) = match target {
                    ProjectileTarget::Body(id) => (
                        id,
                        self.viruses.current[id.index()],
                        self.apply_virus_damage(bullet_index, id),
                        Some(id),
                    ),
                    ProjectileTarget::BossPart { boss, part } => {
                        let (position, outcome) =
                            self.apply_boss_part_damage(bullet_index, boss, part);
                        (boss, position, outcome, None)
                    }
                };
                if self.projectiles.shots[bullet_index].expires_at == Some(self.tick) {
                    self.projectiles.remove(bullet_id);
                    break;
                }
                self.projectiles.shots[bullet_index]
                    .recent
                    .record(boss_id, self.tick);
                self.projectiles.shots[bullet_index].hit_count = self.projectiles.shots
                    [bullet_index]
                    .hit_count
                    .saturating_add(1);
                self.emit_virus_damage_events(boss_id, hit_position, outcome, shot.owner);
                if self.projectiles.shots[bullet_index].impact_cluster {
                    self.projectiles.shots[bullet_index].impact_cluster = false;
                    self.spawn_missile_impact_cluster(
                        boss_id,
                        shot.owner,
                        shot.damage,
                        shot.element,
                        hit_position,
                    );
                }
                if let Some(target) = body_target {
                    self.apply_reaction_effects(target, shot.owner as usize, outcome.reactions);
                }
                contact_count += 1;

                if outcome.killed {
                    let virus_position = self.viruses.current[boss_id.index()];
                    if let Some(Element::Corrosive | Element::Cryo) = shot.element {
                        self.viruses.infected[boss_id.index()] = false;
                    }
                    self.ship_combat[shot.owner as usize].record_hit(self.tick);
                    self.award_roguelike_kill(
                        shot.owner,
                        boss_id,
                        WeaponId::ALL.get(usize::from(shot.weapon_id)).copied(),
                    );
                    if self.defer_boss_finisher(boss_id, shot.owner) {
                        self.fx.push(FxKind::BossFinisher, virus_position, 0.0, 2);
                    } else {
                        self.queue_virus_death_effect(boss_id.index(), shot.owner);
                        self.remove_virus(boss_id);
                        self.eliminations = self.eliminations.saturating_add(1);
                        self.ship_combat[shot.owner as usize].record_kill(self.tick);
                        self.fx.push(FxKind::Destruction, virus_position, 1.0, 0);
                    }
                    if shot.lightning_on_kill {
                        let owner = usize::from(shot.owner);
                        if owner < MAX_SHIPS {
                            for slot in 0..2 {
                                if self.weapon_ids[owner][slot] == Some(WeaponId::W06Vanguard)
                                    && self.weapon_evolved[owner][slot]
                                {
                                    self.weapon_states[owner][slot].cooldown_ticks = 0;
                                }
                            }
                        }
                        self.fx.push_weapon_fire(
                            virus_position,
                            (shot.damage * 0.35).min(f32::MAX as f64) as f32,
                            shot.owner,
                            WeaponId::W16ChainLightning as u8,
                        );
                        self.resolve_weapon_area(
                            shot.owner,
                            AreaKind::Shockwave,
                            virus_position,
                            Vec2::new(0.0, -1.0),
                            150.0,
                            shot.damage * 0.35,
                            Some(Element::Volt),
                            shot.damage * 0.35,
                        );
                    }
                } else {
                    self.ship_combat[shot.owner as usize].record_hit(self.tick);
                }

                let shot = &self.projectiles.shots[bullet_index];
                if shot
                    .hit_limit
                    .is_some_and(|limit| shot.hit_count >= u32::from(limit))
                {
                    self.projectiles.remove(bullet_id);
                    break;
                }
            }
            #[cfg(feature = "bench-profile")]
            {
                contact_processing_ns += contact_processing_start.elapsed().as_nanos() as u64;
            }
            if self.projectiles.slots.id_at(bullet_index).is_some() {
                ordinal += 1;
            }
        }
        #[cfg(feature = "bench-profile")]
        {
            for (metric, value) in BENCH_PROJECTILE_PROFILE.iter().zip([
                contact_collection_ns,
                contact_heap_ns,
                contact_candidates,
                contact_collectors,
                hit_limited_contact_ns,
                hit_limited_contact_calls,
                projectile_preflight_ns,
                contact_processing_ns,
                resolver_start.elapsed().as_nanos() as u64,
            ]) {
                metric.fetch_add(value, std::sync::atomic::Ordering::Relaxed);
            }
        }
    }

    fn projectile_trace_overlaps_virus_bounds(&self, bullet_index: usize) -> bool {
        if self.viruses.slots.is_empty() {
            return false;
        }
        let padding = self.projectiles.radius[bullet_index] + self.max_virus_motion;
        self.projectiles.traces[bullet_index].overlaps_expanded_bounds(
            self.virus_bounds_min,
            self.virus_bounds_max,
            padding,
        )
    }

    fn spawn_missile_impact_cluster(
        &mut self,
        primary_target: EntityId,
        owner: u8,
        damage: f64,
        element: Option<Element>,
        origin: Vec2,
    ) {
        const CLUSTER_COUNT: usize = 4;
        const ACQUIRE_RADIUS_SQUARED: f32 = 360.0 * 360.0;
        const FALLBACK_DIRECTIONS: [Vec2; CLUSTER_COUNT] = [
            Vec2::new(0.0, -1.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(0.0, 1.0),
            Vec2::new(-1.0, 0.0),
        ];

        let mut targets = [None; CLUSTER_COUNT];
        let mut distances = [f32::INFINITY; CLUSTER_COUNT];
        for &slot in self.viruses.slots.indices() {
            let index = usize::from(slot);
            let Some(id) = self.viruses.slots.id_at(index) else {
                continue;
            };
            if id == primary_target {
                continue;
            }
            let distance = (self.viruses.current[index] - origin).length_squared();
            if distance > ACQUIRE_RADIUS_SQUARED {
                continue;
            }
            for candidate in 0..CLUSTER_COUNT {
                if distance < distances[candidate] {
                    for shift in (candidate + 1..CLUSTER_COUNT).rev() {
                        targets[shift] = targets[shift - 1];
                        distances[shift] = distances[shift - 1];
                    }
                    targets[candidate] = Some(id);
                    distances[candidate] = distance;
                    break;
                }
            }
        }

        for (index, direction) in FALLBACK_DIRECTIONS.into_iter().enumerate() {
            let homing_target = targets[index].map(|target| self.viruses.current[target.index()]);
            let flight_direction = homing_target
                .map(|target| (target - origin).normalized())
                .filter(|direction| *direction != Vec2::ZERO)
                .unwrap_or(direction);
            let Ok(id) = self.projectiles.spawn(
                ProjectileSpec {
                    position: origin + flight_direction * 28.0,
                    velocity: flight_direction * 520.0,
                    radius: 2.8,
                    owner,
                    damage: (damage * 0.35).max(1.0),
                    element,
                    hit_limit: Some(1),
                    wall_bounces: Some(0),
                    armor_piercing: false,
                    lifespan: Some(120),
                    homing_target,
                    homing_turn_permille: 110,
                    ricochet_split_every: 0,
                    ricochet_child_damage_permille: 0,
                    momentum_refraction: false,
                    impact_cluster: false,
                    lightning_on_kill: false,
                    weapon_id: Some(WeaponId::W04HomingMissile as u8),
                },
                self.tick,
            ) else {
                continue;
            };
            self.projectiles.shots[id.index()]
                .recent
                .record(primary_target, self.tick);
            self.fx
                .push_weapon_fire(origin, 0.35, owner, WeaponId::W04HomingMissile as u8);
        }
    }

    fn collect_projectile_contacts(
        &mut self,
        bullet_index: usize,
        has_active_bosses: bool,
        trace_overlaps_virus_bounds: bool,
    ) -> usize {
        let recent = &self.projectiles.shots[bullet_index].recent;
        let radius = self.projectiles.radius[bullet_index];
        let traces = self.projectiles.traces[bullet_index].legs();
        let tick = self.tick;
        let max_virus_motion = self.max_virus_motion;
        let virus_bounds_min = self.virus_bounds_min;
        let virus_bounds_max = self.virus_bounds_max;
        let viruses = &self.viruses;
        let bosses = &self.bosses;

        // The caller computes whether any trace leg overlaps the aggregate
        // virus bounds. Reuse that result here to avoid rescanning every leg
        // for long-lived ricochets before the per-leg broadphase.
        if !trace_overlaps_virus_bounds && !has_active_bosses {
            return 0;
        }
        self.projectile_contact_stamp = self.projectile_contact_stamp.wrapping_add(1);
        if self.projectile_contact_stamp == 0 {
            self.projectile_contact_stamps.fill(0);
            self.projectile_contact_stamp = 1;
        }
        let current_stamp = self.projectile_contact_stamp;
        let projectile_virus_grid = &mut self.projectile_virus_grid;
        let mut collector = ProjectileContactCollector::new(
            &mut self.projectile_contact_candidates,
            &mut self.projectile_contact_stamps,
            current_stamp,
        );

        for leg in traces {
            if trace_overlaps_virus_bounds {
                let query_bounds = swept_bounds(leg.start, leg.end, radius + max_virus_motion);
                let overlaps_virus_bounds = query_bounds.max.x >= virus_bounds_min.x
                    && query_bounds.min.x <= virus_bounds_max.x
                    && query_bounds.max.y >= virus_bounds_min.y
                    && query_bounds.min.y <= virus_bounds_max.y;
                if overlaps_virus_bounds {
                    projectile_virus_grid.query_aabb(query_bounds, |id| {
                        // Trace legs are visited in time order, so a body
                        // already recorded on an earlier leg cannot produce
                        // an earlier contact. Skip its repeated narrow phase.
                        if collector.contains(ProjectileTarget::Body(id), 0) {
                            return;
                        }
                        if recent.blocked(id, tick, HIT_COOLDOWN_TICKS) {
                            return;
                        }
                        let index = id.index();
                        if viruses.kind[index] == Some(VirusId::Ghost)
                            && viruses.ability[index].phase == AbilityPhaseState::Active
                        {
                            return;
                        }
                        let target_start =
                            viruses.previous[index].lerp(viruses.current[index], leg.time_start);
                        let target_end =
                            viruses.previous[index].lerp(viruses.current[index], leg.time_end);
                        let relative_start = leg.start - target_start;
                        let relative_end = leg.end - target_end;
                        let combined_radius = radius + viruses.radius[index];
                        if relative_start.x.min(relative_end.x) > combined_radius
                            || relative_start.x.max(relative_end.x) < -combined_radius
                            || relative_start.y.min(relative_end.y) > combined_radius
                            || relative_start.y.max(relative_end.y) < -combined_radius
                        {
                            return;
                        }
                        let Some(time) =
                            circle_contact_time(relative_start, relative_end, combined_radius)
                        else {
                            return;
                        };
                        let global_time = leg.time_start + (leg.time_end - leg.time_start) * time;
                        collector.record_unseen(ProjectileTarget::Body(id), 0, global_time);
                    });
                }
            }

            if has_active_bosses {
                for owner in bosses.active_owners() {
                    let owner_slot = owner.index();
                    if recent.blocked(owner, tick, HIT_COOLDOWN_TICKS)
                        || bosses
                            .runtime(owner_slot)
                            .is_none_or(|runtime| runtime.is_invulnerable(tick))
                        || bosses.is_ability_invulnerable(owner_slot, tick)
                    {
                        continue;
                    }
                    let boss_start = viruses.previous[owner_slot]
                        .lerp(viruses.current[owner_slot], leg.time_start);
                    let boss_end = viruses.previous[owner_slot]
                        .lerp(viruses.current[owner_slot], leg.time_end);
                    let part_count = bosses
                        .runtime(owner_slot)
                        .map_or(0, |runtime| usize::from(runtime.script().part_count));
                    for part_index in 0..part_count {
                        let part = bosses
                            .runtime(owner_slot)
                            .expect("active owner has a runtime")
                            .script()
                            .parts[part_index];
                        let target = ProjectileTarget::BossPart {
                            boss: owner,
                            part: part.id,
                        };
                        let part_slot = part_index + 1;
                        if collector.contains(target, part_slot) {
                            continue;
                        }
                        if bosses
                            .runtime(owner_slot)
                            .and_then(|runtime| runtime.part_health(part.id))
                            .is_none_or(|health| health <= 0.0)
                        {
                            continue;
                        }
                        let offset = viruses.radius[owner_slot] + 16.0;
                        let start = bosses
                            .runtime(owner_slot)
                            .expect("active owner has a runtime")
                            .part_position(part.id, boss_start, offset)
                            .unwrap_or(boss_start);
                        let end = bosses
                            .runtime(owner_slot)
                            .expect("active owner has a runtime")
                            .part_position(part.id, boss_end, offset)
                            .unwrap_or(boss_end);
                        let relative_start = leg.start - start;
                        let relative_end = leg.end - end;
                        let hit_radius = radius + (viruses.radius[owner_slot] * 0.12).max(6.0);
                        // The exact sweep is a circle test in relative space.
                        // Reject paths outside its bounding square before the
                        // square root and discriminant work in the CCD solve.
                        if relative_start.x.min(relative_end.x) > hit_radius
                            || relative_start.x.max(relative_end.x) < -hit_radius
                            || relative_start.y.min(relative_end.y) > hit_radius
                            || relative_start.y.max(relative_end.y) < -hit_radius
                        {
                            continue;
                        }
                        let Some(time) =
                            circle_contact_time(relative_start, relative_end, hit_radius)
                        else {
                            continue;
                        };
                        let global_time = leg.time_start + (leg.time_end - leg.time_start) * time;
                        collector.record_unseen(target, part_slot, global_time);
                    }
                }
            }
        }

        collector.count()
    }

    fn first_projectile_contact(
        &mut self,
        bullet_index: usize,
        has_active_bosses: bool,
        trace_overlaps_virus_bounds: bool,
    ) -> Option<(f32, ProjectileTarget)> {
        let radius = self.projectiles.radius[bullet_index];
        let recent = &self.projectiles.shots[bullet_index].recent;
        let traces = self.projectiles.traces[bullet_index].legs();
        let viruses = &self.viruses;

        // Most hit-limited shots have one trace leg. Reject those misses using
        // scalar ranges before constructing the swept AABB for the grid query.
        if viruses.slots.is_empty() {
            return None;
        }
        let padding = radius + self.max_virus_motion;
        let single_trace_leg = traces.len() == 1;
        let mut collision: Option<(f32, ProjectileTarget)> = None;

        for leg in traces {
            // Virus bounds already include each target's radius. Expand by
            // the maximum target displacement since the grid was rebuilt so
            // fast targets remain discoverable along their previous path.
            let query_bounds = swept_bounds(leg.start, leg.end, padding);
            // The resolver preflights the trace against the aggregate bounds.
            // A one-leg trace has the same bounds, so reuse that result rather
            // than repeating its scalar and AABB overlap checks. Multi-leg
            // traces still need a per-leg check because their aggregate AABB
            // can cover empty space between ricochets.
            let overlaps_virus_bounds = trace_overlaps_virus_bounds
                && (single_trace_leg
                    || (query_bounds.max.x >= self.virus_bounds_min.x
                        && query_bounds.min.x <= self.virus_bounds_max.x
                        && query_bounds.max.y >= self.virus_bounds_min.y
                        && query_bounds.min.y <= self.virus_bounds_max.y));
            if overlaps_virus_bounds {
                self.projectile_virus_grid.query_aabb(query_bounds, |id| {
                    if recent.blocked(id, self.tick, HIT_COOLDOWN_TICKS) {
                        return;
                    }
                    let index = id.index();
                    if viruses.kind[index] == Some(VirusId::Ghost)
                        && viruses.ability[index].phase == AbilityPhaseState::Active
                    {
                        return;
                    }
                    let start_time = leg.time_start;
                    let end_time = leg.time_end;
                    let target_start =
                        viruses.previous[index].lerp(viruses.current[index], start_time);
                    let target_end = viruses.previous[index].lerp(viruses.current[index], end_time);
                    let relative_start = leg.start - target_start;
                    let relative_end = leg.end - target_end;
                    let combined_radius = radius + viruses.radius[index];
                    // The spatial grid uses a conservative swept AABB expanded
                    // by the largest virus. Reject candidates whose relative
                    // path misses the collision circle's bounding square before
                    // paying for the exact swept-circle solve.
                    if relative_start.x.min(relative_end.x) > combined_radius
                        || relative_start.x.max(relative_end.x) < -combined_radius
                        || relative_start.y.min(relative_end.y) > combined_radius
                        || relative_start.y.max(relative_end.y) < -combined_radius
                    {
                        return;
                    }
                    let Some(time) =
                        circle_contact_time(relative_start, relative_end, combined_radius)
                    else {
                        return;
                    };
                    let global_time = start_time + (end_time - start_time) * time;
                    if collision.is_none_or(|(nearest, _)| global_time < nearest) {
                        collision = Some((global_time, ProjectileTarget::Body(id)));
                    }
                });
            }
            if has_active_bosses {
                for owner in self.bosses.active_owners() {
                    let owner_slot = owner.index();
                    if recent.blocked(owner, self.tick, HIT_COOLDOWN_TICKS)
                        || self
                            .bosses
                            .runtime(owner_slot)
                            .is_none_or(|runtime| runtime.is_invulnerable(self.tick))
                        || self.bosses.is_ability_invulnerable(owner_slot, self.tick)
                    {
                        continue;
                    }
                    let boss_start = self.viruses.previous[owner_slot]
                        .lerp(self.viruses.current[owner_slot], leg.time_start);
                    let boss_end = self.viruses.previous[owner_slot]
                        .lerp(self.viruses.current[owner_slot], leg.time_end);
                    let part_count = self
                        .bosses
                        .runtime(owner_slot)
                        .map_or(0, |runtime| usize::from(runtime.script().part_count));
                    for part_index in 0..part_count {
                        let part = self
                            .bosses
                            .runtime(owner_slot)
                            .expect("owner has runtime")
                            .script()
                            .parts[part_index];
                        if self
                            .bosses
                            .runtime(owner_slot)
                            .and_then(|runtime| runtime.part_health(part.id))
                            .is_none_or(|health| health <= 0.0)
                        {
                            continue;
                        }
                        let offset = self.viruses.radius[owner_slot] + 16.0;
                        let start = self
                            .bosses
                            .runtime(owner_slot)
                            .unwrap()
                            .part_position(part.id, boss_start, offset)
                            .unwrap_or(boss_start);
                        let end = self
                            .bosses
                            .runtime(owner_slot)
                            .unwrap()
                            .part_position(part.id, boss_end, offset)
                            .unwrap_or(boss_end);
                        for trace in
                            [(leg.start, leg.end, start, end, leg.time_start, leg.time_end)]
                        {
                            let (shot_start, shot_end, part_start, part_end, time_start, time_end) =
                                trace;
                            let relative_start = shot_start - part_start;
                            let relative_end = shot_end - part_end;
                            let hit_radius =
                                radius + (self.viruses.radius[owner_slot] * 0.12).max(6.0);
                            let Some(local_time) =
                                circle_contact_time(relative_start, relative_end, hit_radius)
                            else {
                                continue;
                            };
                            let global_time = time_start + (time_end - time_start) * local_time;
                            if collision.is_none_or(|(nearest, _)| global_time < nearest) {
                                collision = Some((
                                    global_time,
                                    ProjectileTarget::BossPart {
                                        boss: owner,
                                        part: part.id,
                                    },
                                ));
                            }
                        }
                    }
                }
            }
        }
        collision
    }

    fn apply_boss_part_damage(
        &mut self,
        bullet_index: usize,
        owner: EntityId,
        part: u8,
    ) -> (Vec2, starsweep_combat::DamageOutcome) {
        let index = owner.index();
        let position = self
            .bosses
            .runtime(index)
            .and_then(|runtime| {
                runtime.part_position(
                    part,
                    self.viruses.current[index],
                    self.viruses.radius[index] + 16.0,
                )
            })
            .unwrap_or(self.viruses.current[index]);
        let shot = self.projectiles.shots[bullet_index];
        let events = self
            .bosses
            .runtime_mut(index)
            .expect("Boss part contact has a runtime")
            .apply_command(BossCommand::HitPart(starsweep_boss::PartHit::new(
                part,
                shot.damage.min(f32::MAX as f64) as f32,
                shot.element,
            )));
        let Some(hit) = events.part_hit() else {
            return (position, starsweep_combat::DamageOutcome::default());
        };
        for event in events.iter().copied() {
            if let BossEvent::PartBroken { id, effect, .. } = event {
                self.fx.push(
                    FxKind::BossPartBroken,
                    position,
                    f32::from(id),
                    effect_variant(effect),
                );
            }
        }
        let outcome = self.viruses.apply_hit(
            index,
            DamagePacket::new(0.0, DamageKind::TrueDamage)
                .with_stagger(f64::from(hit.stagger_budget)),
            self.tick,
        );
        (position, outcome)
    }

    fn rebuild_spore_cloud_grid(&mut self) {
        let mut max_radius = 0.0_f32;
        self.spore_cloud_grid
            .rebuild(
                self.spore_clouds
                    .iter()
                    .enumerate()
                    .filter_map(|(slot, cloud)| {
                        cloud.map(|cloud| {
                            max_radius = max_radius.max(cloud.view.radius);
                            let position = cloud.view.position;
                            (slot as u32, Aabb::new(position, position))
                        })
                    }),
            );
        self.spore_cloud_grid_max_radius = max_radius;
    }

    fn first_spore_cloud_contact(&mut self, bullet_index: usize) -> Option<(f32, usize)> {
        if self.active_spore_clouds == 0 {
            return None;
        }
        if self.spore_cloud_grid.len() != self.active_spore_clouds {
            self.rebuild_spore_cloud_grid();
        }
        let radius = self.projectiles.radius[bullet_index];
        let traces = self.projectiles.traces[bullet_index].legs();
        let padding = Vec2::splat(radius + self.spore_cloud_grid_max_radius);
        let clouds = &self.spore_clouds;
        let grid = &mut self.spore_cloud_grid;
        for leg in traces {
            let query_bounds = Aabb::new(
                leg.start.component_min(leg.end) - padding,
                leg.start.component_max(leg.end) + padding,
            );
            let mut collision: Option<(f32, usize)> = None;
            grid.query_aabb(query_bounds, |slot| {
                let cloud_slot = slot as usize;
                let Some(cloud) = clouds[cloud_slot] else {
                    return;
                };
                let relative_start = leg.start - cloud.view.position;
                let relative_end = leg.end - cloud.view.position;
                let Some(time) =
                    circle_contact_time(relative_start, relative_end, radius + cloud.view.radius)
                else {
                    return;
                };
                let global_time = leg.time_start + (leg.time_end - leg.time_start) * time;
                if collision.is_none_or(|(nearest, nearest_slot)| {
                    global_time < nearest || (global_time == nearest && cloud_slot < nearest_slot)
                }) {
                    collision = Some((global_time, cloud_slot));
                }
            });
            if let Some(hit) = collision {
                return Some(hit);
            }
        }
        None
    }

    fn apply_virus_damage(
        &mut self,
        bullet_index: usize,
        target: EntityId,
    ) -> starsweep_combat::DamageOutcome {
        let index = target.index();
        let shot = self.projectiles.shots[bullet_index];
        if self
            .bosses
            .runtime(index)
            .is_some_and(|runtime| runtime.is_invulnerable(self.tick))
            || self.bosses.is_ability_invulnerable(index, self.tick)
        {
            return starsweep_combat::DamageOutcome::default();
        }
        let ricochet_scale = if shot.weapon_id == WeaponId::W01Ricochet as u8 {
            f64::from(shot.ricochet_damage_permille) / 1_000.0
        } else {
            1.0
        };
        let mut damage =
            shot.damage * ricochet_scale * f64::from(self.viruses.damage_multiplier[index]);
        if shot.weapon_id == WeaponId::W13Swarm as u8 && self.swarm_mark_until[index] > self.tick {
            damage *= 1.4;
        }
        if let Some(runtime) = self.bosses.runtime(index) {
            damage *= f64::from(runtime.damage_multiplier_at(self.tick));
        }
        if self.viruses.ability[index].vulnerable_until_tick > self.tick {
            damage *= if self.viruses.kind[index] == Some(VirusId::Charger) {
                1.30
            } else {
                1.25
            };
        }
        if self.viruses.kind[index] == Some(VirusId::Slow)
            && self.viruses.ability[index].phase == AbilityPhaseState::Active
            && (shot.damage >= 18.0 || shot.element == Some(Element::Radiant))
        {
            self.shorten_gravity_well(index, *profile_for(VirusId::Slow));
        }

        if self.viruses.kind[index] == Some(VirusId::Reflector)
            && self.viruses.ability[index].vulnerable_until_tick <= self.tick
            && !shot.armor_piercing
            && !matches!(shot.element, Some(Element::Corrosive | Element::Volt))
        {
            let offset = self.projectiles.current[bullet_index] - self.viruses.current[index];
            let axis_index = ((self.tick / 60) as usize + 4) % SHIELD_ARC_DIRECTIONS.len();
            let covered_by_prism =
                offset.normalized().dot(SHIELD_ARC_DIRECTIONS[axis_index]) >= 0.642_787_6;
            if covered_by_prism {
                let heat = self.viruses.ability[index].charges.saturating_add(1);
                self.viruses.ability[index].charges = heat;
                let incoming_direction = (self.projectiles.velocity[bullet_index]).normalized();
                let projectile_speed = self.projectiles.velocity[bullet_index].length();
                let reflection = -incoming_direction;
                let reflected = EnemyOrbSpec {
                    position: self.projectiles.current[bullet_index],
                    velocity: reflection * projectile_speed.min(420.0),
                    radius: 4.0,
                    lifespan: Some(360),
                    damage: shot.damage.min(30.0),
                };
                let _ = self.enemy_orbs.spawn(reflected, self.tick);
                self.projectiles.shots[bullet_index].expires_at = Some(self.tick);
                if heat >= 6 {
                    self.viruses.ability[index].charges = 0;
                    self.viruses.ability[index].vulnerable_until_tick =
                        self.tick.saturating_add(180);
                    self.fx
                        .push(FxKind::Vulnerability, self.viruses.current[index], 3.0, 12);
                }
                return starsweep_combat::DamageOutcome::default();
            }
        }

        if self.viruses.kind[index] == Some(VirusId::Shield) && self.viruses.shield[index] > 0.0 {
            let offset = self.projectiles.current[bullet_index] - self.viruses.current[index];
            let axis_index = ((self.tick / 45) as usize + 4) % SHIELD_ARC_DIRECTIONS.len();
            let weak_gap =
                offset.normalized().dot(SHIELD_ARC_DIRECTIONS[axis_index]) >= 0.707_106_77;
            if weak_gap || matches!(shot.element, Some(Element::Corrosive | Element::Volt)) {
                damage *= 2.5;
            } else {
                damage *= 0.25;
            }
        }

        if self.viruses.kind[index] == Some(VirusId::Frost)
            && matches!(shot.element, Some(Element::Thermal | Element::Radiant))
        {
            self.viruses.frozen_ticks[index] = 0;
            self.viruses.ability[index].vulnerable_until_tick = self.tick.saturating_add(60);
            let radius_squared = f64::from(profile_for(VirusId::Frost).radius).powi(2);
            for &slot in self.ships.slots.indices() {
                let ship = usize::from(slot);
                if (self.ships.current[ship] - self.viruses.current[index]).length_squared() as f64
                    <= radius_squared
                {
                    self.ships.frozen_ticks[ship] = 0;
                    self.ships.slow_ticks[ship] = 0;
                }
            }
        }
        if (self.viruses.infected[index] || self.viruses.ability[index].death_armed)
            && (matches!(shot.element, Some(Element::Corrosive | Element::Cryo))
                || shot.damage >= self.viruses.hit_points[index] * 0.8)
        {
            self.viruses.infected[index] = false;
            self.viruses.ability[index].death_armed = false;
            self.viruses.ability[index].death_armed = false;
            self.fx
                .push(FxKind::Vulnerability, self.viruses.current[index], 1.0, 19);
        }
        if self.viruses.kind[index] == Some(VirusId::Spore)
            && self.viruses.ability[index].phase == AbilityPhaseState::Active
            && matches!(
                shot.element,
                Some(Element::Thermal | Element::Corrosive | Element::Volt | Element::Radiant)
            )
        {
            self.viruses.ability[index].phase = AbilityPhaseState::Recovery;
            self.viruses.ability[index].timer_ticks = 1;
            self.fx.push(
                FxKind::Destruction,
                self.viruses.current[index],
                self.viruses.radius[index],
                6,
            );
        }

        let mut packet = DamagePacket::new(damage, DamageKind::MainWeapon)
            .with_stagger(shot.damage)
            .with_armor_piercing(shot.armor_piercing);
        let absorbed_by_over_shield = damage.min(self.viruses.over_shield[index]);
        self.viruses.over_shield[index] -= absorbed_by_over_shield;
        if absorbed_by_over_shield > 0.0 {
            packet = DamagePacket::new(damage - absorbed_by_over_shield, DamageKind::MainWeapon)
                .with_stagger(shot.damage)
                .with_armor_piercing(shot.armor_piercing);
        }
        if let Some(element) = shot.element {
            packet = packet.with_status(StatusApplication::default_for(element));
        }
        self.viruses.apply_hit(index, packet, self.tick)
    }

    fn apply_reaction_effects(
        &mut self,
        source: EntityId,
        owner: usize,
        reactions: starsweep_combat::ReactionBatch,
    ) {
        if self.ships.slots.id_at(owner).is_some() {
            self.ship_combat[owner].apply_reactions(&reactions);
        }
        let center = self.viruses.current[source.index()];

        for reaction in reactions.iter().copied() {
            if reaction.kind == ReactionKind::SingularitySpread {
                if let Some(snapshot) = reaction.status_snapshot() {
                    let radius_squared = f64::from(reaction.radius).powi(2);
                    let spread_count = self.viruses.slots.len();
                    for ordinal in 0..spread_count {
                        let index = usize::from(self.viruses.slots.indices()[ordinal]);
                        if index == source.index() {
                            continue;
                        }
                        let delta = self.viruses.current[index] - center;
                        if f64::from(delta.x).powi(2) + f64::from(delta.y).powi(2) <= radius_squared
                        {
                            self.viruses.inherit_statuses(index, snapshot, self.tick);
                        }
                    }
                }
            }

            let (radius, damage, damage_kind) = match reaction.kind {
                ReactionKind::VolatileMeltdown => (
                    reaction.radius,
                    reaction.instant_damage,
                    DamageKind::Kinetic,
                ),
                ReactionKind::RadiantOvercharge => {
                    (160.0, reaction.piercing_wave_damage, DamageKind::Radiant)
                }
                _ => continue,
            };
            if radius <= 0.0 || damage <= 0.0 {
                continue;
            }

            let radius_squared = f64::from(radius).powi(2);
            let packet = DamagePacket::new(damage, damage_kind).with_stagger(damage);
            let mut ordinal = 0;
            while ordinal < self.viruses.slots.len() {
                let index = usize::from(self.viruses.slots.indices()[ordinal]);
                if index == source.index() {
                    ordinal += 1;
                    continue;
                }
                let delta = self.viruses.current[index] - center;
                if f64::from(delta.x).powi(2) + f64::from(delta.y).powi(2) > radius_squared {
                    ordinal += 1;
                    continue;
                }
                let outcome = self.viruses.apply_hit(index, packet, self.tick);
                let id = self
                    .viruses
                    .slots
                    .id_at(index)
                    .expect("live reaction target");
                self.emit_virus_damage_events(
                    id,
                    self.viruses.current[index],
                    outcome,
                    owner as u8,
                );
                if outcome.killed {
                    let position = self.viruses.current[index];
                    if self.defer_boss_finisher(id, owner as u8) {
                        ordinal += 1;
                    } else {
                        self.queue_virus_death_effect(index, owner as u8);
                        self.remove_virus(id);
                        self.eliminations = self.eliminations.saturating_add(1);
                        if self.ships.slots.id_at(owner).is_some() {
                            self.ship_combat[owner].record_kill(self.tick);
                        }
                        self.fx.push(FxKind::Destruction, position, 1.0, 0);
                    }
                } else {
                    ordinal += 1;
                }
            }
        }
    }

    fn rebuild_virus_grid(&mut self) {
        let mut maximum_motion_squared = 0.0_f32;
        let mut minimum = Vec2::splat(f32::INFINITY);
        let mut maximum = Vec2::splat(f32::NEG_INFINITY);
        let viruses = &self.viruses;
        let mut projectile_entries = [(
            EntityId {
                index: 0,
                generation: 0,
            },
            starsweep_grid::Aabb::new(Vec2::ZERO, Vec2::ZERO),
        ); MAX_VIRUSES];
        let mut projectile_entry_count = 0;
        let entries = viruses.slots.indices().iter().copied().map(|slot| {
            let index = usize::from(slot);
            let id = viruses.slots.id_at(index).expect("live virus slot");
            let radius = viruses.radius[index];
            maximum_motion_squared = maximum_motion_squared
                .max((viruses.current[index] - viruses.previous[index]).length_squared());
            let half_extent = Vec2::splat(radius);
            let bounds_min = viruses.current[index] - half_extent;
            let bounds_max = viruses.current[index] + half_extent;
            projectile_entries[projectile_entry_count] =
                (id, starsweep_grid::Aabb::new(bounds_min, bounds_max));
            projectile_entry_count += 1;
            minimum = minimum.component_min(bounds_min);
            maximum = maximum.component_max(bounds_max);
            (
                u32::from(slot),
                starsweep_grid::Aabb::new(bounds_min, bounds_max),
            )
        });
        let report = self.virus_grid.rebuild(entries);
        self.projectile_virus_grid
            .rebuild(projectile_entries.into_iter().take(projectile_entry_count));
        // Only the largest displacement is needed for broadphase padding. Keep
        // the reduction in squared space and take one square root after scanning
        // the SoA instead of calling hypot for every virus each tick. The tiny
        // outward pad preserves conservative tangency coverage after rounding.
        self.max_virus_motion = maximum_motion_squared.sqrt() + 0.001;
        if viruses.slots.is_empty() {
            self.virus_bounds_min = Vec2::ZERO;
            self.virus_bounds_max = Vec2::ZERO;
        } else {
            self.virus_bounds_min = minimum;
            self.virus_bounds_max = maximum;
        }
        debug_assert_eq!(report.rejected, 0);
    }

    fn resolve_orb_interactions(&mut self, input: &FrameInput) {
        let empty_bounds = SweptCircleAabb::new(Vec2::ZERO, Vec2::ZERO, 0.0, 0.0);
        let mut ship_slots = [u16::MAX; MAX_SHIPS];
        let mut ship_bounds = [empty_bounds; MAX_SHIPS];
        let mut ship_bounds_union: Option<SweptCircleAabb> = None;
        let mut ship_count = 0;
        for &slot in self.ships.slots.indices() {
            let index = usize::from(slot);
            ship_slots[ship_count] = slot;
            let bounds = SweptCircleAabb::new(
                self.ships.previous[index],
                self.ships.current[index],
                self.ships.radius[index],
                GRAZE_RING_EXTRA_RADIUS,
            );
            ship_bounds[index] = bounds;
            ship_bounds_union = Some(ship_bounds_union.map_or(bounds, |union| union.union(bounds)));
            ship_count += 1;
        }

        let mut ordinal = 0;
        while ordinal < self.enemy_orbs.slots.len() {
            let orb_index = usize::from(self.enemy_orbs.slots.indices()[ordinal]);
            if self.enemy_orbs.expired(orb_index, self.tick) {
                let id = self
                    .enemy_orbs
                    .slots
                    .id_at(orb_index)
                    .expect("live enemy orb slot");
                self.enemy_orbs.slots.remove(id);
                continue;
            }

            let mut hit_ship = None;
            let orb_previous = self.enemy_orbs.previous[orb_index];
            let orb_current = self.enemy_orbs.current[orb_index];
            let orb_bounds = SweptCircleAabb::new(
                orb_previous,
                orb_current,
                self.enemy_orbs.radius[orb_index],
                0.0,
            );
            if !ship_bounds_union.is_some_and(|bounds| bounds.overlaps(orb_bounds)) {
                ordinal += 1;
                continue;
            }
            for &ship_slot in ship_slots.iter().take(ship_count) {
                let ship_index = usize::from(ship_slot);
                if !ship_bounds[ship_index].overlaps(orb_bounds) {
                    continue;
                }
                // A prior orb in this tick may have removed the ship. The
                // spatial snapshot remains useful for broadphase filtering,
                // but its slot is no longer guaranteed to contain a live
                // entity after a lethal hit.
                let Some(ship_id) = self.ships.slots.id_at(ship_index) else {
                    continue;
                };
                if self.enemy_orbs.protect_lane(
                    orb_index,
                    self.ships.previous[ship_index],
                    self.ships.current[ship_index],
                    self.ships.radius[ship_index],
                ) {
                    continue;
                }
                let ship_previous = self.ships.previous[ship_index];
                let ship_current = self.ships.current[ship_index];
                let contact = GrazeRing::new(self.ships.radius[ship_index]).classify_sweep(
                    ship_previous,
                    ship_current,
                    orb_previous,
                    orb_current,
                    self.enemy_orbs.radius[orb_index],
                );

                if contact == GrazeContact::Collision
                    && self.ships.invincible_ticks[ship_index] == 0
                {
                    hit_ship = Some(ship_id);
                    break;
                }
                let orb_id = self
                    .enemy_orbs
                    .slots
                    .id_at(orb_index)
                    .expect("live enemy orb slot");
                let hazard_id = (u64::from(orb_id.generation) << 32) | u64::from(orb_id.index);
                if self.ship_combat[ship_index].record_graze(
                    ship_slot as u8,
                    hazard_id,
                    contact,
                    self.tick,
                ) {
                    self.graze_counts[ship_index] = self.graze_counts[ship_index].saturating_add(1);
                    let hook = self
                        .roguelike_build
                        .apply(starsweep_roguelike::HookContext {
                            event: starsweep_roguelike::HookEvent::Graze,
                            weapon: starsweep_roguelike::WeaponClass::Any,
                            is_boss: self.enemy_orbs.is_boss_orb(orb_index),
                            is_elite: self.enemy_orbs.is_boss_orb(orb_index),
                            player_health_permille: ((self.ships.hit_points[ship_index]
                                / self.ships.max_hit_points[ship_index].max(1.0))
                            .clamp(0.0, 1.0)
                                * 1_000.0)
                                as u16,
                            ..starsweep_roguelike::HookContext::default()
                        });
                    let extra_charge = (u32::from(hook.overdrive_gain_permille)
                        * u32::from(hook.graze_reward_permille)
                        / 1_000)
                        .saturating_sub(1_000)
                        .min(3_000) as u16;
                    self.ship_combat[ship_index]
                        .overdrive_mut()
                        .charge(extra_charge);
                    self.fx.push(
                        FxKind::Graze,
                        self.ships.current[ship_index],
                        0.025,
                        ship_slot as u8,
                    );
                }
            }

            if let Some(id) = hit_ship {
                let ship_index = id.index();
                if self.weapon_ward_charges[ship_index] > 0 {
                    self.weapon_ward_charges[ship_index] -= 1;
                    let attacker = self.enemy_orbs.current[orb_index];
                    self.resolve_weapon_area(
                        ship_index as u8,
                        AreaKind::Shockwave,
                        self.ships.current[ship_index],
                        Vec2::new(0.0, -1.0),
                        96.0,
                        self.ships.fire_damage[ship_index] * 1.25,
                        Some(Element::Radiant),
                        80.0,
                    );
                    if self.weapon_fusions[ship_index] == Some(FusionId::HolySawBastion) {
                        let center = self.ships.current[ship_index];
                        let radius = fusion_spec(FusionId::HolySawBastion).radius * 1.6;
                        let radius_squared = radius * radius;
                        let mut ordinal = 0;
                        while ordinal < self.enemy_orbs.slots.len() {
                            let orb_index = usize::from(self.enemy_orbs.slots.indices()[ordinal]);
                            if (self.enemy_orbs.current[orb_index] - center).length_squared()
                                <= radius_squared
                            {
                                let orb_id = self.enemy_orbs.slots.id_at(orb_index).unwrap();
                                self.enemy_orbs.slots.remove(orb_id);
                            } else {
                                ordinal += 1;
                            }
                        }
                        self.resolve_weapon_area(
                            ship_index as u8,
                            AreaKind::SawArc,
                            center,
                            Vec2::new(0.0, -1.0),
                            radius,
                            self.ships.fire_damage[ship_index] * 1.6,
                            Some(Element::Radiant),
                            self.ships.fire_damage[ship_index],
                        );
                    } else {
                        let orb_id = self
                            .enemy_orbs
                            .slots
                            .id_at(orb_index)
                            .expect("ward-blocked hostile orb remains live");
                        self.enemy_orbs.slots.remove(orb_id);
                    }
                    self.fx.push(
                        FxKind::ShieldBreak,
                        self.ships.current[ship_index],
                        1.0,
                        ship_index as u8,
                    );
                    let _ = attacker;
                    continue;
                }
                let damage = self.enemy_orbs.damage[orb_index];
                let mut cleared = false;
                let mut danger_id = ordinal;
                while danger_id < self.viruses.slots.len() {
                    let virus_index = usize::from(self.viruses.slots.indices()[danger_id]);
                    if self.viruses.kind[virus_index] == Some(VirusId::Explode)
                        && self.try_capture_death_spell(virus_index, ship_index, input)
                    {
                        cleared = true;
                        break;
                    }
                    danger_id += 1;
                }
                if cleared {
                    self.enemy_orbs.slots.remove(
                        self.enemy_orbs
                            .slots
                            .id_at(orb_index)
                            .expect("captured projectile slot remains alive"),
                    );
                    continue;
                }
                let boss_orb = self.enemy_orbs.is_boss_orb(orb_index);
                let defense = self
                    .roguelike_build
                    .apply(starsweep_roguelike::HookContext {
                        event: starsweep_roguelike::HookEvent::Hit,
                        weapon: starsweep_roguelike::WeaponClass::Any,
                        is_boss: boss_orb,
                        is_elite: boss_orb,
                        player_health_permille: ((self.ships.hit_points[ship_index]
                            / self.ships.max_hit_points[ship_index].max(1.0))
                        .clamp(0.0, 1.0)
                            * 1_000.0) as u16,
                        ..starsweep_roguelike::HookContext::default()
                    });
                let damage = damage
                    * f64::from(
                        1_000_u16.saturating_sub(defense.damage_reduction_permille.min(900)),
                    )
                    / 1_000.0;
                let outcome = self.ships.apply_hit(
                    ship_index,
                    DamagePacket::new(damage, DamageKind::Kinetic),
                    self.tick,
                );
                if outcome.killed {
                    self.ships.lives[ship_index] = self.ships.lives[ship_index].saturating_sub(1);
                    self.ship_combat[ship_index].record_hit(self.tick);
                } else if outcome.health_damage > 0.0 || outcome.shield_damage > 0.0 {
                    self.ship_combat[ship_index].record_hit(self.tick);
                }
                if self.ships.lives[ship_index] > 0 {
                    if outcome.killed {
                        self.ships.hit_points[ship_index] = self.ships.max_hit_points[ship_index];
                    }
                    self.ships.invincible_ticks[ship_index] = SHIP_INVINCIBLE_TICKS;
                    self.emit_damage_events(self.ships.current[ship_index], outcome, u8::MAX);
                    self.fx.push(
                        FxKind::ShipHit,
                        self.ships.current[ship_index],
                        damage as f32,
                        id.index as u8,
                    );
                } else {
                    self.ships.slots.remove(id);
                }
                let orb_id = self
                    .enemy_orbs
                    .slots
                    .id_at(orb_index)
                    .expect("live enemy orb slot");
                self.enemy_orbs.slots.remove(orb_id);
                continue;
            }

            ordinal += 1;
        }
    }

    fn result(&self, simulated: bool) -> TickResult {
        TickResult {
            tick: self.tick,
            simulated,
            defeated: self.ships.slots.is_empty(),
            living_ships: self.ships.slots.len(),
            living_viruses: self.viruses.slots.len(),
            live_projectiles: self.projectiles.slots.len(),
            live_enemy_orbs: self.enemy_orbs.slots.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use starsweep_boss::patterns::PatternEmitter;
    use starsweep_boss::BossPhase;
    use starsweep_combat::{
        AreaKind, Element, FieldKind, FusionId, GrazeContact, GrazeRing, WeaponEvent,
        GRAZE_RING_EXTRA_RADIUS,
    };
    use starsweep_content::{BossId, VirusId, BOSS_SPECS};

    use super::{
        combine_move_speed_permille, crit_chance_with_combat_bonuses, heapify_projectile_contacts,
        pop_projectile_contact, profile_for, species_index, AbilityPhaseState, FxKind,
        ProjectileContactCandidate, ProjectileTarget, SimWorld, SporeCloud, SporeCloudView,
        SweptCircleAabb, TickResult, TimeFieldTargetDamage,
    };
    use crate::{
        CombatBuffKind, DirectorEvent, EnemyOrbSpec, EnemyRank, EntityId, FrameInput, MoveIntent,
        PilotInput, ProjectileSpec, RunMode, ShipSpec, Vec2, VirusSpec, ARENA_H, ARENA_W,
        MAX_SHIPS, MAX_VIRUSES,
    };
    use starsweep_content::WeaponId;

    fn idle_frame() -> FrameInput {
        FrameInput {
            pilots: [PilotInput {
                fire: false,
                ..PilotInput::default()
            }; MAX_SHIPS],
            paused: false,
        }
    }

    #[test]
    fn combo_and_overdrive_crit_bonuses_compose_and_remain_capped() {
        // The 2,500bp SSS bonus adds 25 percentage points to the hook/relic
        // chance; active overdrive then multiplies that combined chance by 1.5.
        assert_eq!(crit_chance_with_combat_bonuses(200, 2_500, 10_000), 450);
        assert_eq!(crit_chance_with_combat_bonuses(200, 2_500, 15_000), 675);
        assert_eq!(crit_chance_with_combat_bonuses(900, 2_500, 15_000), 1_000);
    }

    #[test]
    fn move_speed_modifiers_compound_without_u16_saturation_corrupting_the_default() {
        assert_eq!(combine_move_speed_permille(1_000, 1_000), 1_000);
        assert_eq!(combine_move_speed_permille(1_200, 1_500), 1_800);
        assert_eq!(combine_move_speed_permille(600, 1_000), 600);
        assert_eq!(combine_move_speed_permille(u16::MAX, u16::MAX), u16::MAX);
    }

    #[test]
    fn projectile_contact_heap_pops_contacts_in_time_then_collection_order() {
        let target = |index| {
            ProjectileTarget::Body(EntityId {
                index,
                generation: 0,
            })
        };
        let mut heap = [
            Some(ProjectileContactCandidate {
                time: 0.8,
                order: 0,
                target: target(0),
            }),
            Some(ProjectileContactCandidate {
                time: 0.2,
                order: 2,
                target: target(1),
            }),
            Some(ProjectileContactCandidate {
                time: 0.2,
                order: 1,
                target: target(2),
            }),
            Some(ProjectileContactCandidate {
                time: 0.1,
                order: 3,
                target: target(3),
            }),
        ];
        let mut heap_len = heap.len();
        heapify_projectile_contacts(&mut heap, heap_len);

        let mut ordered = Vec::new();
        while let Some(candidate) = pop_projectile_contact(&mut heap, &mut heap_len) {
            ordered.push((candidate.time, candidate.order));
        }

        assert_eq!(ordered, [(0.1, 3), (0.2, 1), (0.2, 2), (0.8, 0)]);
        assert_eq!(heap_len, 0);
    }

    #[test]
    fn empty_roguelike_build_still_applies_temporary_movement_speed_pickups() {
        let mut baseline = SimWorld::new(0x51_0EED);
        let mut boosted = SimWorld::new(0x51_0EED);
        let baseline_ship = baseline.spawn_ship(ShipSpec::default()).unwrap();
        let boosted_ship = boosted.spawn_ship(ShipSpec::default()).unwrap();
        boosted.roguelike_move_speed_permille[boosted_ship.index()] = 1_500;
        boosted.roguelike_move_speed_until[boosted_ship.index()] = 10;

        let mut input = idle_frame();
        input.pilots[0].movement = MoveIntent::Axis(Vec2::new(1.0, 0.0));
        baseline.step(input);
        boosted.step(input);

        let baseline_delta =
            baseline.ship(baseline_ship).unwrap().position.x - ShipSpec::default().position.x;
        let boosted_delta =
            boosted.ship(boosted_ship).unwrap().position.x - ShipSpec::default().position.x;
        assert!(boosted_delta > baseline_delta * 1.49);
        assert!(boosted_delta < baseline_delta * 1.51);
    }

    #[test]
    fn campaign_world_keeps_spawning_regular_enemies_through_all_level_one_budget_waves() {
        use starsweep_director::SpawnKind;

        const CAMPAIGN_WAVE_COUNT: usize = starsweep_director::director::CAMPAIGN_WAVE_COUNT;

        let mut world = SimWorld::with_run_mode(0xCA4A_0001, RunMode::Campaign { level: 1 })
            .expect("level one is a valid campaign run");
        let mut observed_budget_waves = [false; CAMPAIGN_WAVE_COUNT];
        let mut regular_spawns_by_wave = [0_u32; CAMPAIGN_WAVE_COUNT];
        let mut last_budget_wave = 0;
        let mut last_director_tick = 0;

        // Clear every live enemy after each frame to model a player who wins
        // each encounter immediately. The real core path must keep issuing and
        // successfully materializing regular spawns as the schedule advances.
        for _ in 0..4_200 {
            world.step(idle_frame());
            let events = world
                .director_events()
                .expect("campaign frames expose director events");
            let state = world
                .director_state()
                .expect("campaign worlds retain their spawn director");
            assert!(state.tick >= last_director_tick);
            assert!(state.current_budget_wave >= last_budget_wave);

            let wave = usize::from(state.current_budget_wave);
            assert!(wave < CAMPAIGN_WAVE_COUNT);
            observed_budget_waves[wave] = true;
            last_budget_wave = state.current_budget_wave;
            last_director_tick = state.tick;

            let mut requested_regular = [0_u8; starsweep_content::VIRUS_SPECS.len()];
            for event in events.iter() {
                if let DirectorEvent::Spawn { request, .. } = event {
                    if request.kind == SpawnKind::Regular {
                        let species = starsweep_content::VIRUS_SPECS
                            .iter()
                            .position(|spec| spec.id == request.virus)
                            .expect("regular requests use a catalog virus");
                        requested_regular[species] = requested_regular[species].saturating_add(1);
                        regular_spawns_by_wave[wave] += 1;
                    }
                }
            }

            let mut live_regular = [0_u8; starsweep_content::VIRUS_SPECS.len()];
            for &slot in world.viruses.slots.indices() {
                let index = usize::from(slot);
                if world.viruses.rank[index] == EnemyRank::Normal {
                    if let Some(kind) = world.viruses.kind[index] {
                        if let Some(species) = starsweep_content::VIRUS_SPECS
                            .iter()
                            .position(|spec| spec.id == kind)
                        {
                            live_regular[species] = live_regular[species].saturating_add(1);
                        }
                    }
                }
            }
            assert!(requested_regular
                .iter()
                .zip(live_regular.iter())
                .all(|(requested, live)| requested <= live));

            while let Some(&slot) = world.viruses.slots.indices().first() {
                let id = world
                    .viruses
                    .slots
                    .id_at(usize::from(slot))
                    .expect("live slot has an entity handle");
                assert!(world.remove_virus(id));
            }

            if state.remaining_planned_enemies == 0
                && state.spawn_queue_len == 0
                && state.deferred_queue_len == 0
                && state.in_flight_len == 0
            {
                break;
            }
        }

        assert_eq!(observed_budget_waves, [true; CAMPAIGN_WAVE_COUNT]);
        assert!(regular_spawns_by_wave.iter().all(|count| *count > 0));
        assert_eq!(world.director_state().unwrap().remaining_planned_enemies, 0);
    }

    #[test]
    fn campaign_stationary_primary_fire_clears_enemies_and_keeps_spawning() {
        use starsweep_director::SpawnKind;

        let mut world = SimWorld::with_run_mode(0xCA4A_0001, RunMode::Campaign { level: 1 })
            .expect("level one is a valid campaign run");
        world.spawn_ship(ShipSpec::default()).unwrap();

        let mut regular_spawn_events = 0_u32;
        let mut last_score = 0;
        let mut last_wave = 0;
        let mut saw_score_increase = false;
        let mut saw_wave_progress = false;
        for _ in 0..8_000 {
            let mut input = idle_frame();
            input.pilots[0].fire = true;
            world.step(input);

            if let Some(events) = world.director_events() {
                regular_spawn_events += events
                    .iter()
                    .filter(|event| {
                        matches!(event, DirectorEvent::Spawn { request, .. } if request.kind == SpawnKind::Regular)
                    })
                    .count() as u32;
            }

            let state = world.director_state().expect("campaign director is active");
            assert!(state.current_budget_wave >= last_wave);
            saw_wave_progress |= state.current_budget_wave > last_wave;
            last_wave = state.current_budget_wave;

            let score = world.score();
            saw_score_increase |= score > last_score;
            last_score = score;
        }

        assert!(
            world.eliminations() > 6,
            "autofire should keep eliminating enemies"
        );
        assert!(saw_score_increase, "real combat should award score");
        assert!(
            regular_spawn_events > 12,
            "the campaign should keep dispatching viruses"
        );
        assert!(
            saw_wave_progress,
            "the campaign wave counter should progress"
        );
        assert!(world.director_state().unwrap().remaining_planned_enemies < 70);
    }

    fn authored_boss_world(boss: BossId) -> (SimWorld, crate::EntityId) {
        let spec = starsweep_content::boss_spec(boss).unwrap();
        let mut world = SimWorld::new(0xB055_0001);
        world.spawn_ship(ShipSpec::default()).unwrap();
        let mut body = VirusSpec::normal(spec.virus, Vec2::new(ARENA_W * 0.5, ARENA_H * 0.25));
        body.rank = EnemyRank::Boss;
        body.radius = 42.0;
        body.hit_points = 2_000.0;
        body.shield = 0.0;
        body.max_stagger = 900.0;
        body.velocity = Vec2::ZERO;
        let owner = world.spawn_boss(boss, body).unwrap();
        (world, owner)
    }

    fn enter_authored_phase_one(world: &mut SimWorld) {
        for _ in 0..=72 {
            world.step(idle_frame());
        }
    }

    #[test]
    fn all_twenty_director_catalog_bosses_register_their_own_hud_and_unique_part_mounts() {
        assert_eq!(BOSS_SPECS.len(), 20);
        for spec in BOSS_SPECS {
            let (world, owner) = authored_boss_world(spec.id);
            let hud = world.boss_hud(owner).unwrap();
            assert_eq!(hud.boss, spec.id);
            assert_eq!(hud.phase, BossPhase::Intro);
            assert_eq!(
                hud.part_count,
                starsweep_boss::boss_script(spec.id).unwrap().part_count
            );
            assert!(hud.parts[..usize::from(hud.part_count)]
                .iter()
                .all(Option::is_some));
            for left in 0..usize::from(hud.part_count) {
                for right in (left + 1)..usize::from(hud.part_count) {
                    assert_ne!(
                        hud.parts[left].unwrap().position,
                        hud.parts[right].unwrap().position,
                        "{:?} part sockets overlap",
                        spec.id
                    );
                }
            }
        }
    }

    #[test]
    fn authored_boss_transitions_at_exact_hp_thresholds_and_exposes_live_phase_hints() {
        let (mut world, boss) = authored_boss_world(BossId::Apex01);
        enter_authored_phase_one(&mut world);
        assert_eq!(world.boss_hud(boss).unwrap().phase, BossPhase::PhaseOne);
        assert!(world.boss_hud(boss).unwrap().phase_hint.is_some());

        let slot = boss.index();
        world.viruses.hit_points[slot] = world.viruses.max_hit_points[slot] * 0.651;
        world.step(idle_frame());
        assert_eq!(world.boss_hud(boss).unwrap().phase, BossPhase::PhaseOne);
        world.viruses.hit_points[slot] = world.viruses.max_hit_points[slot] * 0.65;
        world.step(idle_frame());
        assert_eq!(world.boss_hud(boss).unwrap().phase, BossPhase::PhaseTwo);

        world.viruses.hit_points[slot] = world.viruses.max_hit_points[slot] * 0.30;
        for _ in 0..48 {
            world.step(idle_frame());
        }
        assert_eq!(world.boss_hud(boss).unwrap().phase, BossPhase::PhaseThree);
    }

    #[test]
    fn phase_transition_clears_the_screen_and_converts_enemy_orbs_into_overdrive() {
        let (mut world, boss) = authored_boss_world(BossId::Apex01);
        let ship = world
            .ships
            .slots
            .id_at(usize::from(world.ships.slots.indices()[0]))
            .unwrap();
        enter_authored_phase_one(&mut world);
        world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: Vec2::new(225.0, 300.0),
                velocity: Vec2::ZERO,
                lifespan: Some(600),
                ..EnemyOrbSpec::default()
            })
            .unwrap();
        assert_eq!(world.overdrive_charge(ship), Some(0.0));
        let index = boss.index();
        world.viruses.hit_points[index] = world.viruses.max_hit_points[index] * 0.65;
        world.step(idle_frame());
        assert_eq!(world.boss_hud(boss).unwrap().phase, BossPhase::PhaseTwo);
        assert_eq!(world.result(false).live_enemy_orbs, 0);
        assert_eq!(world.overdrive_charge(ship), Some(0.01));
        assert!(world
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::BossOrbConverted));
    }

    #[test]
    fn authored_pattern_emitter_reaches_the_simulation_and_spawns_boss_projectiles() {
        let (mut world, boss) = authored_boss_world(BossId::Apex01);
        enter_authored_phase_one(&mut world);
        for _ in 0..200 {
            world.step(idle_frame());
        }
        assert!(world
            .bosses
            .attack_pool()
            .views(world.tick())
            .next()
            .is_some());
        assert!(!world.enemy_orbs.slots.is_empty());
        assert!(world
            .bosses
            .attack_pool()
            .views(world.tick())
            .all(|attack| attack.lane.half_width * 2.0 >= 22.4
                && attack.lane.center_x - attack.lane.half_width >= 0.0
                && attack.lane.center_x + attack.lane.half_width <= ARENA_W));
        assert!(world.boss_hud(boss).is_some());
    }

    #[test]
    fn hit_limited_projectile_still_contacts_virus_when_no_bosses_are_active() {
        let mut world = SimWorld::new(0x0C01_11DE);
        let virus = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 75.0),
                velocity: Vec2::ZERO,
                radius: 5.0,
                hit_points: 25.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 75.0))
            })
            .unwrap();
        let shot = world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 75.0),
                velocity: Vec2::ZERO,
                radius: 1.0,
                damage: 5.0,
                hit_limit: Some(1),
                lifespan: Some(5),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.projectiles.step();
        world.rebuild_virus_grid();

        let trace_overlaps_virus_bounds =
            world.projectile_trace_overlaps_virus_bounds(shot.index());
        let contact =
            world.first_projectile_contact(shot.index(), false, trace_overlaps_virus_bounds);
        assert!(matches!(
            contact,
            Some((_, ProjectileTarget::Body(target))) if target == virus
        ));
    }

    #[test]
    fn matching_element_breaks_a_located_part_and_routes_its_stagger_through_combat_vitals() {
        let (mut world, boss) = authored_boss_world(BossId::Apex01);
        enter_authored_phase_one(&mut world);
        let part = world.boss_hud(boss).unwrap().parts[0].unwrap();
        let script_part = starsweep_boss::boss_script(BossId::Apex01).unwrap().parts[0];
        let shot = world
            .spawn_projectile(ProjectileSpec {
                position: part.position,
                velocity: Vec2::ZERO,
                radius: 2.0,
                damage: f64::from(part.max_hit_points) * 2.0,
                element: script_part.weakness,
                hit_limit: None,
                lifespan: Some(5),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.projectiles.step();
        world.rebuild_virus_grid();
        let trace_overlaps_virus_bounds =
            world.projectile_trace_overlaps_virus_bounds(shot.index());
        let contact =
            world.first_projectile_contact(shot.index(), true, trace_overlaps_virus_bounds);
        assert!(
            matches!(
                contact,
                Some((_, ProjectileTarget::BossPart { boss: target, part: 0 })) if target == boss
            ),
            "contact {contact:?}, part position {:?}, boss position {:?}",
            part.position,
            world.viruses.current[boss.index()]
        );
        world.step(idle_frame());
        let hud = world.boss_hud(boss).unwrap();
        assert_eq!(hud.parts[0].unwrap().hit_points, 0.0);
        assert!(world.virus(boss).unwrap().stagger > 0.0);
        assert!(world
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::BossPartBroken));
    }

    #[test]
    fn fast_projectile_trace_collects_a_boss_part_contact() {
        let (mut world, boss) = authored_boss_world(BossId::Apex01);
        enter_authored_phase_one(&mut world);
        let part = world.boss_hud(boss).unwrap().parts[0].unwrap();
        let shot = world
            .spawn_projectile(ProjectileSpec {
                position: part.position - Vec2::new(48.0, 0.0),
                velocity: Vec2::new(6_000.0, 0.0),
                radius: 2.0,
                damage: 10.0,
                hit_limit: None,
                lifespan: Some(5),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.projectiles.step();
        world.rebuild_virus_grid();

        let candidate_count = world.collect_projectile_contacts(shot.index(), true, true);
        assert!(world.projectile_contact_candidates[..candidate_count]
            .iter()
            .flatten()
            .any(|candidate| matches!(
                candidate.target,
                ProjectileTarget::BossPart { boss: target, part: 0 } if target == boss
            )));
    }

    #[test]
    fn lethal_boss_damage_runs_the_full_thirty_nine_tick_finisher_before_removal() {
        let (mut world, boss) = authored_boss_world(BossId::Apex01);
        enter_authored_phase_one(&mut world);
        world.viruses.hit_points[boss.index()] = 10.0;
        world.viruses.velocity[boss.index()] = Vec2::ZERO;
        world.viruses.base_velocity[boss.index()] = Vec2::ZERO;
        world.bosses.attack_pool_mut().clear();
        world.enemy_orbs.clear_all();
        world
            .spawn_projectile(ProjectileSpec {
                position: world.viruses.current[boss.index()],
                velocity: Vec2::ZERO,
                radius: 2.0,
                damage: 100.0,
                hit_limit: Some(1),
                lifespan: Some(4),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.projectiles.step();
        world.rebuild_virus_grid();
        let trace_overlaps_virus_bounds = world.projectile_trace_overlaps_virus_bounds(0);
        assert!(world
            .first_projectile_contact(0, true, trace_overlaps_virus_bounds)
            .is_some());
        world.resolve_projectile_hits();
        assert_eq!(world.virus(boss).unwrap().hit_points, 0.0);
        world.step(idle_frame());
        assert_eq!(world.virus(boss).unwrap().hit_points, 0.0);
        for _ in 0..8 {
            world.step(idle_frame());
        }
        assert_eq!(world.boss_hud(boss).unwrap().phase, BossPhase::Finisher);
        for _ in 0..30 {
            world.step(idle_frame());
            assert!(world.virus(boss).is_some());
        }
        world.step(idle_frame());
        assert!(world.virus(boss).is_none());
        assert_eq!(world.eliminations(), 1);
    }

    #[test]
    fn director_boss_warning_and_spawn_bind_the_same_authored_encounter_runtime() {
        let mut world =
            SimWorld::with_run_mode(0xD1EC_7001, RunMode::Campaign { level: 5 }).unwrap();
        let request = starsweep_director::SpawnRequest::boss(BossId::Apex01).unwrap();
        assert!(world.spawn_directed_virus(5, 0xB055, request));
        let boss = world
            .viruses
            .slots
            .indices()
            .iter()
            .find_map(|slot| {
                let index = usize::from(*slot);
                (world.viruses.rank[index] == EnemyRank::Boss && world.bosses.has_index(index))
                    .then(|| world.viruses.slots.id_at(index).unwrap())
            })
            .expect("director Boss request must register its cinematic script");
        assert_eq!(world.boss_hud(boss).unwrap().boss, BossId::Apex01);
        assert!(world.director_state().unwrap().effective_boss_count <= 4);
    }

    #[test]
    fn all_eighteen_selected_weapons_run_through_fixed_tick_simulation_and_unique_slots() {
        for weapon in WeaponId::ALL.iter().copied() {
            let mut world = SimWorld::new(0xA55E_7001);
            let ship = world.spawn_ship(ShipSpec::default()).unwrap();
            world
                .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 320.0)))
                .unwrap();
            assert!(world.configure_weapon_loadout(ship, weapon, None, [false, false]));
            for _ in 0..180 {
                world.step(FrameInput::default());
            }
            assert!(
                world.weapon_states[ship.index()][0].activations > 0,
                "{weapon}"
            );
            assert!(world.state_hash() != 0);
        }
    }

    #[test]
    fn timed_power_and_rate_pickups_buff_primary_and_both_selected_weapons_then_expire() {
        let mut base = SimWorld::new(0xB0FF_0001);
        let mut buffed = SimWorld::new(0xB0FF_0001);
        let base_ship = base.spawn_ship(ShipSpec::default()).unwrap();
        let buffed_ship = buffed.spawn_ship(ShipSpec::default()).unwrap();
        let mut body = VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 320.0));
        body.radius = 18.0;
        body.hit_points = 1_000_000.0;
        let base_enemy = base.spawn_virus(body).unwrap();
        let buffed_enemy = buffed.spawn_virus(body).unwrap();
        assert!(base.configure_weapon_loadout(
            base_ship,
            WeaponId::W03Laser,
            Some(WeaponId::W16ChainLightning),
            [false, false]
        ));
        assert!(buffed.configure_weapon_loadout(
            buffed_ship,
            WeaponId::W03Laser,
            Some(WeaponId::W16ChainLightning),
            [false, false]
        ));
        assert!(buffed.apply_combat_buff(
            buffed_ship,
            CombatBuffKind::PowerAndRate,
            2_000,
            1_500,
            60,
        ));
        assert_eq!(
            buffed.ships.weapon_power_buff_permille[buffed_ship.index()],
            2_000
        );
        assert_eq!(
            buffed.ships.weapon_rate_buff_permille[buffed_ship.index()],
            1_500
        );
        base.step(idle_frame());
        buffed.step(idle_frame());
        assert!(
            buffed.virus(buffed_enemy).unwrap().hit_points
                < base.virus(base_enemy).unwrap().hit_points
        );
        for _ in 0..60 {
            buffed.step(idle_frame());
        }
        assert_eq!(
            buffed.ships.weapon_power_buff_permille[buffed_ship.index()],
            1_000
        );
        assert_eq!(
            buffed.ships.weapon_rate_buff_permille[buffed_ship.index()],
            1_000
        );
    }

    #[test]
    fn w15_holy_ward_blocks_boss_orbs_without_trading_ship_health_and_pulses_back() {
        let mut world = SimWorld::new(0xA6E1_0001);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 430.0),
                hit_points: 100.0,
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let mut enemy_spec = VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 350.0));
        enemy_spec.hit_points = 10_000.0;
        let enemy = world.spawn_virus(enemy_spec).unwrap();
        assert!(world.configure_weapon_loadout(
            ship,
            WeaponId::W08Saw,
            Some(WeaponId::W15HolyWard),
            [false, false],
        ));
        for _ in 0..2 {
            world.step(FrameInput::default());
        }
        assert!(world.weapon_ward_charges[ship.index()] > 0);
        let before = world.virus(enemy).unwrap().hit_points;
        world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: world.ships.current[ship.index()],
                velocity: Vec2::ZERO,
                radius: 3.0,
                lifespan: Some(20),
                damage: 99.0,
            })
            .unwrap();
        world.step(FrameInput::default());
        let protected = world.ship(ship).unwrap();
        assert_eq!(protected.hit_points, 100.0);
        assert_eq!(world.weapon_ward_charges[ship.index()], 0);
        assert!(world.enemy_orbs.slots.is_empty());
        assert!(world.virus(enemy).unwrap().hit_points < before);
    }

    #[test]
    fn holy_saw_bastion_extends_ward_counterattack_and_clears_nearby_orbs_only() {
        let mut world = SimWorld::new(0xA6E1_0002);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 430.0),
                hit_points: 100.0,
                ..ShipSpec::default()
            })
            .unwrap();
        let center = world.ships.current[ship.index()];
        let enemy = world
            .spawn_virus(VirusSpec {
                hit_points: 10_000.0,
                ..VirusSpec::normal(VirusId::Normal, center + Vec2::new(0.0, -145.0))
            })
            .unwrap();
        assert!(world.configure_weapon_loadout(
            ship,
            WeaponId::W08Saw,
            Some(WeaponId::W15HolyWard),
            [false, false],
        ));
        // Keep the periodic support pulse out of this tick so the seeded
        // charge can exercise the fusion's collision response in isolation.
        world.weapon_states[ship.index()][1].cooldown_ticks = 2;

        // Seed one ready Ward charge so this exercises the actual collision
        // path without waiting for its periodic pulse.
        world.weapon_ward_charges[ship.index()] = 1;
        world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: center,
                velocity: Vec2::ZERO,
                radius: 3.0,
                lifespan: Some(20),
                damage: 99.0,
            })
            .unwrap();
        world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: center + Vec2::new(130.0, 0.0),
                velocity: Vec2::ZERO,
                radius: 3.0,
                lifespan: Some(20),
                damage: 1.0,
            })
            .unwrap();
        world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: center + Vec2::new(180.0, 0.0),
                velocity: Vec2::ZERO,
                radius: 3.0,
                lifespan: Some(20),
                damage: 1.0,
            })
            .unwrap();
        let before = world.virus(enemy).unwrap().hit_points;

        world.step(FrameInput::default());

        assert_eq!(world.ship(ship).unwrap().hit_points, 100.0);
        assert_eq!(world.weapon_ward_charges[ship.index()], 0);
        assert!(world.virus(enemy).unwrap().hit_points < before);
        assert!(world.enemy_orbs.slots.indices().iter().any(|slot| {
            (world.enemy_orbs.current[usize::from(*slot)] - (center + Vec2::new(180.0, 0.0)))
                .length_squared()
                < 1.0
        }));
        assert!(!world.enemy_orbs.slots.indices().iter().any(|slot| {
            (world.enemy_orbs.current[usize::from(*slot)] - (center + Vec2::new(130.0, 0.0)))
                .length_squared()
                < 1.0
        }));
    }

    #[test]
    fn evolved_time_dome_accumulates_damage_and_releases_it_on_expiry() {
        let mut world = SimWorld::new(0x7100_0001);
        world.spawn_ship(ShipSpec::default()).unwrap();
        let target = world
            .spawn_virus(VirusSpec {
                hit_points: 10_000.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 300.0))
            })
            .unwrap();
        world.add_weapon_effect(WeaponEvent::Field {
            weapon: WeaponId::W10TimeField,
            owner: 0,
            kind: FieldKind::TimeSlow,
            start: Vec2::new(225.0, 300.0),
            end: Vec2::new(225.0, 300.0),
            radius: 100.0,
            duration_ticks: 150,
            magnitude_permille: 150,
            element: Some(Element::Cryo),
        });
        world.resolve_weapon_area(
            0,
            AreaKind::Shockwave,
            Vec2::new(225.0, 300.0),
            Vec2::new(0.0, -1.0),
            32.0,
            20.0,
            Some(Element::Radiant),
            0.0,
        );
        let after_captured_damage = world.virus(target).unwrap().hit_points;
        let stored = world.time_field_target_damage[target.index()];
        assert_eq!(stored.generation, target.generation);
        assert!(stored.damage > 0.0);
        world.active_weapon_effects[0].as_mut().unwrap().expires_at = world.tick;

        world.tick_weapon_effects();

        assert!(world.virus(target).unwrap().hit_points < after_captured_damage - 1.0);
        assert!(world.active_weapon_effects[0].is_none());
    }

    #[test]
    fn evolved_time_dome_shatters_each_target_for_only_its_own_stored_damage() {
        let mut world = SimWorld::new(0x7100_0005);
        world.spawn_ship(ShipSpec::default()).unwrap();
        let first = world
            .spawn_virus(VirusSpec {
                hit_points: 10_000.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(200.0, 300.0))
            })
            .unwrap();
        let second = world
            .spawn_virus(VirusSpec {
                hit_points: 10_000.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(250.0, 300.0))
            })
            .unwrap();
        world.add_weapon_effect(WeaponEvent::Field {
            weapon: WeaponId::W10TimeField,
            owner: 0,
            kind: FieldKind::TimeSlow,
            start: Vec2::new(225.0, 300.0),
            end: Vec2::new(225.0, 300.0),
            radius: 100.0,
            duration_ticks: 150,
            magnitude_permille: 150,
            element: Some(Element::Cryo),
        });

        for (target, damage) in [(first, 10.0), (second, 30.0)] {
            let position = world.virus(target).unwrap().position;
            world.resolve_weapon_area(
                0,
                AreaKind::Shockwave,
                position,
                Vec2::new(0.0, -1.0),
                1.0,
                damage,
                Some(Element::Radiant),
                0.0,
            );
        }
        assert_eq!(world.virus(first).unwrap().hit_points, 9_990.0);
        assert_eq!(world.virus(second).unwrap().hit_points, 9_970.0);
        assert_eq!(world.time_field_target_damage[first.index()].damage, 10.0);
        assert_eq!(world.time_field_target_damage[second.index()].damage, 30.0);
        world.active_weapon_effects[0].as_mut().unwrap().expires_at = world.tick;

        world.tick_weapon_effects();

        assert_eq!(world.virus(first).unwrap().hit_points, 9_986.5);
        assert_eq!(world.virus(second).unwrap().hit_points, 9_959.5);
    }

    #[test]
    fn evolved_time_dome_does_not_shatter_into_a_reused_virus_slot() {
        let mut world = SimWorld::new(0x7100_0006);
        world.spawn_ship(ShipSpec::default()).unwrap();
        let old_target = world
            .spawn_virus(VirusSpec {
                hit_points: 10_000.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 300.0))
            })
            .unwrap();
        world.add_weapon_effect(WeaponEvent::Field {
            weapon: WeaponId::W10TimeField,
            owner: 0,
            kind: FieldKind::TimeSlow,
            start: Vec2::new(225.0, 300.0),
            end: Vec2::new(225.0, 300.0),
            radius: 100.0,
            duration_ticks: 150,
            magnitude_permille: 150,
            element: Some(Element::Cryo),
        });
        world.resolve_weapon_area(
            0,
            AreaKind::Shockwave,
            Vec2::new(225.0, 300.0),
            Vec2::new(0.0, -1.0),
            1.0,
            40.0,
            Some(Element::Radiant),
            0.0,
        );
        assert_eq!(
            world.time_field_target_damage[old_target.index()].generation,
            old_target.generation
        );
        assert!(world.remove_virus(old_target));

        let replacement = world
            .spawn_virus(VirusSpec {
                hit_points: 10_000.0,
                ..VirusSpec::normal(VirusId::Fast, Vec2::new(225.0, 300.0))
            })
            .unwrap();
        assert_eq!(replacement.index, old_target.index);
        assert_ne!(replacement.generation, old_target.generation);
        world.active_weapon_effects[0].as_mut().unwrap().expires_at = world.tick;

        world.tick_weapon_effects();

        assert_eq!(world.virus(replacement).unwrap().hit_points, 10_000.0);
    }

    #[test]
    fn evolved_time_dome_shatter_does_not_feed_other_domes() {
        let mut world = SimWorld::new(0x7100_0004);
        world.spawn_ship(ShipSpec::default()).unwrap();
        let target = world
            .spawn_virus(VirusSpec {
                hit_points: 10_000.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 300.0))
            })
            .unwrap();
        for duration_ticks in [1, 120] {
            world.add_weapon_effect(WeaponEvent::Field {
                weapon: WeaponId::W10TimeField,
                owner: 0,
                kind: FieldKind::TimeSlow,
                start: Vec2::new(225.0, 300.0),
                end: Vec2::new(225.0, 300.0),
                radius: 100.0,
                duration_ticks,
                magnitude_permille: 150,
                element: Some(Element::Cryo),
            });
        }
        world.time_field_target_damage[target.index()] = TimeFieldTargetDamage {
            generation: target.generation,
            damage: 100.0,
        };
        world.time_field_target_damage[MAX_VIRUSES + target.index()] = TimeFieldTargetDamage {
            generation: target.generation,
            damage: 60.0,
        };
        world.tick = 1;

        world.tick_weapon_effects();

        assert!(world.virus(target).unwrap().hit_points < 10_000.0);
        assert_eq!(
            world.time_field_target_damage[MAX_VIRUSES + target.index()].damage,
            60.0
        );
    }

    #[test]
    fn evolved_bubble_pop_detonates_every_linked_bubble_once() {
        let mut world = SimWorld::new(0x7100_0002);
        world.spawn_ship(ShipSpec::default()).unwrap();
        let first = world
            .spawn_virus(VirusSpec {
                hit_points: 10_000.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(100.0, 300.0))
            })
            .unwrap();
        let second = world
            .spawn_virus(VirusSpec {
                hit_points: 10_000.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(300.0, 300.0))
            })
            .unwrap();
        for center in [Vec2::new(100.0, 300.0), Vec2::new(300.0, 300.0)] {
            world.add_weapon_effect(WeaponEvent::Field {
                weapon: WeaponId::W12Bubble,
                owner: 0,
                kind: FieldKind::Bubble,
                start: center,
                end: center,
                radius: 36.0,
                duration_ticks: 180,
                magnitude_permille: 1_500,
                element: Some(Element::Cryo),
            });
        }
        let first_before = world.virus(first).unwrap().hit_points;
        let second_before = world.virus(second).unwrap().hit_points;

        world.tick_weapon_effects();

        assert!(world.virus(first).unwrap().hit_points < first_before);
        assert!(world.virus(second).unwrap().hit_points < second_before);
        assert!(!world
            .active_weapon_effects
            .iter()
            .flatten()
            .any(|active| matches!(
                active.event,
                WeaponEvent::Field {
                    weapon: WeaponId::W12Bubble,
                    kind: FieldKind::Bubble,
                    magnitude_permille: 1_500,
                    ..
                }
            )));
    }

    #[test]
    fn delayed_shockwave_waits_for_its_authoritative_tick_before_damaging() {
        let mut world = SimWorld::new(0x7100_0005);
        world.spawn_ship(ShipSpec::default()).unwrap();
        let target = world
            .spawn_virus(VirusSpec {
                hit_points: 10_000.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 300.0))
            })
            .unwrap();
        world.apply_weapon_event(WeaponEvent::DelayedArea {
            weapon: WeaponId::W18Nuke,
            owner: 0,
            delay_ticks: 3,
            kind: AreaKind::Shockwave,
            center: Vec2::new(225.0, 300.0),
            aim: Vec2::new(0.0, -1.0),
            radius: 72.0,
            damage: 120.0,
            element: Some(Element::Thermal),
            duration_ticks: 1,
            stagger: 40.0,
        });
        let initial_health = world.virus(target).unwrap().hit_points;

        world.tick_weapon_effects();
        world.tick = 1;
        world.tick_weapon_effects();
        world.tick = 2;
        world.tick_weapon_effects();
        assert_eq!(world.virus(target).unwrap().hit_points, initial_health);
        world.tick = 3;
        world.tick_weapon_effects();

        assert!(world.virus(target).unwrap().hit_points < initial_health);
        assert!(world.active_weapon_effects.iter().all(Option::is_none));
    }

    #[test]
    fn evolved_tesla_network_damages_crossers_at_most_once_per_second() {
        let mut world = SimWorld::new(0x7100_0003);
        world.spawn_ship(ShipSpec::default()).unwrap();
        let target = world
            .spawn_virus(VirusSpec {
                hit_points: 10_000.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(230.0, 300.0))
            })
            .unwrap();
        world.viruses.previous[target.index()] = Vec2::new(220.0, 300.0);
        world.apply_weapon_field(
            0,
            FieldKind::TeslaNet,
            Vec2::new(225.0, 200.0),
            Vec2::new(225.0, 400.0),
            5.0,
            1_000,
            Some(Element::Volt),
        );
        let after_crossing = world.virus(target).unwrap().hit_points;
        assert!(after_crossing < 10_000.0);

        world.viruses.previous[target.index()] = world.viruses.current[target.index()];
        world.apply_weapon_field(
            0,
            FieldKind::TeslaNet,
            Vec2::new(225.0, 200.0),
            Vec2::new(225.0, 400.0),
            5.0,
            1_000,
            Some(Element::Volt),
        );
        assert_eq!(world.virus(target).unwrap().hit_points, after_crossing);
    }

    #[test]
    fn holy_ward_field_uses_its_own_slot_evolution_state() {
        let make_world = |evolved_ward: bool, evolved_other: bool| {
            let mut world = SimWorld::new(0x7100_0004);
            let ship = world.spawn_ship(ShipSpec::default()).unwrap();
            let target = world
                .spawn_virus(VirusSpec {
                    hit_points: 10_000.0,
                    ..VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 300.0))
                })
                .unwrap();
            assert!(world.configure_weapon_loadout(
                ship,
                WeaponId::W08Saw,
                Some(WeaponId::W15HolyWard),
                [evolved_other, evolved_ward],
            ));
            world.apply_weapon_field(
                ship.index as u8,
                FieldKind::HolyWard,
                Vec2::new(225.0, 300.0),
                Vec2::new(225.0, 300.0),
                88.0,
                1_000,
                Some(Element::Radiant),
            );
            world.virus(target).unwrap().hit_points
        };

        assert_eq!(make_world(false, true), make_world(false, false));
        assert!(make_world(true, false) < make_world(false, false));
    }

    #[test]
    fn boost_line_strength_uses_strongest_live_intersected_gate() {
        let mut world = SimWorld::new(0xB007_0010);
        for (owner, x, magnitude) in [(0, 200.0, 1_500), (1, 200.0, 2_000), (0, 400.0, 4_000)] {
            world.add_weapon_effect(WeaponEvent::Field {
                weapon: WeaponId::W07BoostLine,
                owner,
                kind: FieldKind::BoostLine,
                start: Vec2::new(x, 90.0),
                end: Vec2::new(x, 110.0),
                radius: 4.0,
                duration_ticks: 120,
                magnitude_permille: magnitude,
                element: Some(Element::Radiant),
            });
        }
        world.add_weapon_effect(WeaponEvent::Field {
            weapon: WeaponId::W10TimeField,
            owner: 0,
            kind: FieldKind::TimeSlow,
            start: Vec2::new(200.0, 90.0),
            end: Vec2::new(200.0, 110.0),
            radius: 4.0,
            duration_ticks: 120,
            magnitude_permille: 4_000,
            element: Some(Element::Cryo),
        });
        world.add_weapon_effect(WeaponEvent::Field {
            weapon: WeaponId::W07BoostLine,
            owner: 0,
            kind: FieldKind::BoostLine,
            start: Vec2::new(200.0, 90.0),
            end: Vec2::new(200.0, 110.0),
            radius: 4.0,
            duration_ticks: 120,
            magnitude_permille: 4_000,
            element: Some(Element::Radiant),
        });
        world
            .active_weapon_effects
            .iter_mut()
            .flatten()
            .find(|active| {
                matches!(
                    active.event,
                    WeaponEvent::Field {
                        weapon: WeaponId::W07BoostLine,
                        start,
                        magnitude_permille: 4_000,
                        ..
                    } if start.x == 200.0
                )
            })
            .unwrap()
            .expires_at = world.tick;

        assert_eq!(
            world.boost_line_strength(Vec2::new(100.0, 100.0), Vec2::new(300.0, 100.0)),
            Some(2_000)
        );
        assert_eq!(
            world.boost_line_strength(Vec2::new(100.0, 300.0), Vec2::new(300.0, 300.0)),
            None
        );
    }

    #[test]
    fn boosted_projectile_is_not_strengthened_again_when_its_trace_crosses_the_gate() {
        let mut world = SimWorld::new(0xB007_0011);
        let ship = world.spawn_ship(ShipSpec::default()).unwrap();
        world.add_weapon_effect(WeaponEvent::Field {
            weapon: WeaponId::W07BoostLine,
            owner: ship.index as u8,
            kind: FieldKind::BoostLine,
            start: Vec2::new(105.0, 290.0),
            end: Vec2::new(105.0, 310.0),
            radius: 4.0,
            duration_ticks: 120,
            magnitude_permille: 2_000,
            element: Some(Element::Radiant),
        });
        let position = Vec2::new(100.0, 300.0);
        let velocity = Vec2::new(600.0, 0.0);
        let strength = world
            .boost_line_strength(position, position + velocity * 0.04)
            .unwrap();
        let projectile = world
            .spawn_projectile(ProjectileSpec {
                position,
                velocity,
                owner: ship.index as u8,
                damage: 10.0 * f64::from(strength) / 1_000.0,
                wall_bounces: None,
                lifespan: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.mark_projectile_boosted(projectile);

        world.step(idle_frame());

        assert!((world.projectiles.shots[projectile.index()].damage - 20.0).abs() < 0.001);
        assert_ne!(world.boost_gate_mask[projectile.index()] & 0x40, 0);
    }

    #[test]
    fn boost_line_amplifies_primary_and_allied_subweapon_projectiles_and_pickup_buffs_expire() {
        let mut world = SimWorld::new(0xB007_0001);
        let ship = world.spawn_ship(ShipSpec::default()).unwrap();
        let ally = world
            .spawn_ship(ShipSpec {
                pilot: false,
                position: Vec2::new(225.0, 650.0),
                ..ShipSpec::default()
            })
            .unwrap();
        assert!(world.configure_weapon_loadout(ship, WeaponId::W07BoostLine, None, [false, false]));
        assert!(world.configure_weapon_loadout(ally, WeaponId::W01Ricochet, None, [false, false]));
        assert!(world.apply_combat_buff(ship, CombatBuffKind::PowerAndRate, 1_500, 1_500, 12));
        for _ in 0..12 {
            world.step(FrameInput::default());
        }
        assert_eq!(world.ships.weapon_power_buff_permille[ship.index()], 1_000);
        assert_eq!(world.ships.weapon_rate_buff_permille[ship.index()], 1_000);
        assert!(world.weapon_states[ship.index()][0].activations > 0);
        assert!(world.weapon_states[ally.index()][0].activations > 0);
        assert!(world.projectiles.slots.indices().iter().any(|slot| {
            let index = usize::from(*slot);
            world.projectiles.shots[index].owner == ally.index as u8
                && world.projectiles.shots[index].weapon_id == WeaponId::W01Ricochet as u8
                && world.projectiles.shots[index].damage > 12.0 * 0.65
        }));
    }

    #[test]
    fn two_evolved_boost_gates_transform_a_projectile_and_split_it_once() {
        let mut world = SimWorld::new(0xB007_0002);
        let ship = world.spawn_ship(ShipSpec::default()).unwrap();
        for (left, right) in [(200.0, 200.0), (250.0, 250.0)] {
            world.add_weapon_effect(WeaponEvent::Field {
                weapon: WeaponId::W07BoostLine,
                owner: ship.index as u8,
                kind: FieldKind::BoostLine,
                start: Vec2::new(left, 250.0),
                end: Vec2::new(right, 350.0),
                radius: 8.0,
                duration_ticks: 120,
                magnitude_permille: 1_250,
                element: Some(Element::Radiant),
            });
        }
        let parent = world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(100.0, 300.0),
                velocity: Vec2::new(600.0, 0.0),
                radius: 4.0,
                owner: ship.index as u8,
                damage: 10.0,
                element: Some(Element::Radiant),
                hit_limit: Some(1),
                lifespan: Some(120),
                weapon_id: Some(WeaponId::W03Laser as u8),
                ..ProjectileSpec::default()
            })
            .unwrap();

        for _ in 0..20 {
            world.step(idle_frame());
        }

        let parent_index = parent.index();
        let live_owner_shots = world
            .projectiles
            .slots
            .indices()
            .iter()
            .filter(|slot| world.projectiles.shots[usize::from(**slot)].owner == ship.index as u8)
            .count();
        assert_eq!(live_owner_shots, 3);
        assert!(world.projectiles.shots[parent_index].armor_piercing);
        assert!(world.projectiles.shots[parent_index].hit_limit.unwrap() >= 3);
        // The first gate applies its authored 1.25x strength once; crossing
        // both gates then adds the evolution's 1.05x refraction bonus.
        assert!((world.projectiles.shots[parent_index].damage - 13.125).abs() < 0.001);
        let children = world
            .projectiles
            .slots
            .indices()
            .iter()
            .map(|slot| usize::from(*slot))
            .filter(|index| *index != parent_index)
            .map(|index| world.projectiles.shots[index].damage)
            .collect::<Vec<_>>();
        assert_eq!(children.len(), 2);
        assert!(
            children.iter().all(|damage| (*damage - 5.25).abs() < 0.001),
            "unexpected refracted child damage: {children:?}"
        );
        assert!(world.projectiles.slots.indices().iter().all(|slot| {
            let index = usize::from(*slot);
            index == parent_index || world.boost_gate_mask[index] & 0x80 != 0
        }));
        assert_eq!(world.boost_gate_mask[parent_index] & 0x80, 0x80);
    }

    #[test]
    fn evolved_boost_gates_preserve_unlimited_non_w1_projectile_contacts() {
        let mut world = SimWorld::new(0xB007_0003);
        let ship = world.spawn_ship(ShipSpec::default()).unwrap();
        for x in [120.0, 150.0, 180.0, 270.0, 300.0] {
            world
                .spawn_virus(VirusSpec {
                    position: Vec2::new(x, 300.0),
                    hit_points: 10_000.0,
                    radius: 8.0,
                    velocity: Vec2::ZERO,
                    ..VirusSpec::normal(VirusId::Normal, Vec2::new(x, 300.0))
                })
                .unwrap();
        }
        for x in [200.0, 250.0] {
            world.add_weapon_effect(WeaponEvent::Field {
                weapon: WeaponId::W07BoostLine,
                owner: ship.index as u8,
                kind: FieldKind::BoostLine,
                start: Vec2::new(x, 250.0),
                end: Vec2::new(x, 350.0),
                radius: 8.0,
                duration_ticks: 120,
                magnitude_permille: 1_250,
                element: Some(Element::Radiant),
            });
        }
        let parent = world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(100.0, 300.0),
                velocity: Vec2::new(600.0, 0.0),
                radius: 4.0,
                owner: ship.index as u8,
                damage: 10.0,
                element: Some(Element::Radiant),
                hit_limit: None,
                wall_bounces: Some(0),
                lifespan: None,
                weapon_id: Some(WeaponId::W03Laser as u8),
                ..ProjectileSpec::default()
            })
            .unwrap();

        for _ in 0..30 {
            world.step(idle_frame());
        }

        let parent_index = parent.index();
        assert!(world.projectiles.slots.contains(parent));
        assert_eq!(world.projectiles.shots[parent_index].hit_limit, None);
        assert!(world.projectiles.shots[parent_index].hit_count > 3);
        let children = world
            .projectiles
            .slots
            .indices()
            .iter()
            .map(|slot| usize::from(*slot))
            .filter(|index| *index != parent_index)
            .collect::<Vec<_>>();
        assert_eq!(children.len(), 2);
        assert!(children
            .iter()
            .all(|index| { world.projectiles.shots[*index].hit_limit == Some(3) }));
    }

    #[test]
    fn live_evolved_boost_line_splits_allied_ricochet_shots() {
        let mut world = SimWorld::new(0xB007_0006);
        world
            .spawn_virus(VirusSpec {
                hit_points: 100_000.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 220.0))
            })
            .unwrap();
        let booster = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 400.0),
                wing_rate: 36,
                ..ShipSpec::default()
            })
            .unwrap();
        let ally = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 430.0),
                pilot: false,
                ..ShipSpec::default()
            })
            .unwrap();
        assert!(world.configure_weapon_loadout(
            booster,
            WeaponId::W07BoostLine,
            None,
            [true, false]
        ));
        assert!(world.configure_weapon_loadout(ally, WeaponId::W01Ricochet, None, [false, false]));
        let mut input = FrameInput::IDLE;
        input.pilots[booster.index()].fire = true;
        input.pilots[ally.index()].fire = true;

        for _ in 0..30 {
            world.step(input);
        }

        let ally_projectiles = world
            .projectiles
            .slots
            .indices()
            .iter()
            .map(|slot| usize::from(*slot))
            .filter(|index| {
                world.projectiles.shots[*index].owner == ally.index as u8
                    && world.projectiles.shots[*index].weapon_id == WeaponId::W01Ricochet as u8
            })
            .collect::<Vec<_>>();
        assert_eq!(ally_projectiles.len(), 3);
        assert!(ally_projectiles.iter().all(|index| {
            world.projectiles.shots[*index].bounces.is_none()
                && world.projectiles.shots[*index].expires_at.is_none()
                && world.projectiles.shots[*index].hit_limit.is_none()
        }));
        assert!(ally_projectiles.iter().any(|index| {
            world.boost_gate_owner[*index] == booster.index as u8
                && world.boost_gate_mask[*index] & 0x80 != 0
        }));
    }

    #[test]
    fn evolved_boost_gates_transform_projectiles_owned_by_allied_ships() {
        let mut world = SimWorld::new(0xB007_0005);
        let booster = world.spawn_ship(ShipSpec::default()).unwrap();
        let ally = world
            .spawn_ship(ShipSpec {
                pilot: false,
                position: Vec2::new(225.0, 400.0),
                ..ShipSpec::default()
            })
            .unwrap();
        for y in [350.0, 250.0] {
            world.add_weapon_effect(WeaponEvent::Field {
                weapon: WeaponId::W07BoostLine,
                owner: booster.index as u8,
                kind: FieldKind::BoostLine,
                start: Vec2::new(-75.0, y),
                end: Vec2::new(525.0, y),
                radius: 8.0,
                duration_ticks: 120,
                magnitude_permille: 1_250,
                element: Some(Element::Radiant),
            });
        }
        let parent = world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(225.0, 400.0),
                velocity: Vec2::new(0.0, -600.0),
                radius: 4.0,
                owner: ally.index as u8,
                damage: 10.0,
                hit_limit: Some(1),
                lifespan: Some(120),
                weapon_id: Some(WeaponId::W03Laser as u8),
                ..ProjectileSpec::default()
            })
            .unwrap();

        for _ in 0..20 {
            world.step(idle_frame());
        }

        let parent_index = parent.index();
        let ally_shots = world
            .projectiles
            .slots
            .indices()
            .iter()
            .filter(|slot| world.projectiles.shots[usize::from(**slot)].owner == ally.index as u8)
            .count();
        assert_eq!(ally_shots, 3);
        assert_eq!(
            world.projectiles.shots[parent_index].owner,
            ally.index as u8
        );
        assert!(world.projectiles.shots[parent_index].armor_piercing);
        assert!(world.projectiles.shots[parent_index].hit_limit.unwrap() >= 3);
        assert_eq!(world.boost_gate_owner[parent_index], booster.index as u8);
    }

    #[test]
    fn evolved_boost_gates_split_w1_without_bounding_its_bounces_hits_or_lifetime() {
        let mut world = SimWorld::new(0xB007_0004);
        let ship = world.spawn_ship(ShipSpec::default()).unwrap();
        for x in [200.0, 250.0] {
            world.add_weapon_effect(WeaponEvent::Field {
                weapon: WeaponId::W07BoostLine,
                owner: ship.index as u8,
                kind: FieldKind::BoostLine,
                start: Vec2::new(x, 250.0),
                end: Vec2::new(x, 350.0),
                radius: 8.0,
                duration_ticks: 120,
                magnitude_permille: 1_300,
                element: Some(Element::Radiant),
            });
        }
        let parent = world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(100.0, 300.0),
                velocity: Vec2::new(600.0, 0.0),
                radius: 4.0,
                owner: ship.index as u8,
                damage: 12.0,
                hit_limit: None,
                wall_bounces: None,
                lifespan: None,
                ricochet_split_every: 6,
                ricochet_child_damage_permille: 800,
                weapon_id: Some(WeaponId::W01Ricochet as u8),
                ..ProjectileSpec::default()
            })
            .unwrap();

        for _ in 0..20 {
            world.step(idle_frame());
        }

        let owner_shots = world
            .projectiles
            .slots
            .indices()
            .iter()
            .filter_map(|slot| {
                let index = usize::from(*slot);
                (world.projectiles.shots[index].owner == ship.index as u8)
                    .then_some((index, world.projectiles.shots[index]))
            })
            .collect::<Vec<_>>();
        assert_eq!(owner_shots.len(), 3);
        assert!(owner_shots.iter().all(|(_, shot)| {
            shot.weapon_id == WeaponId::W01Ricochet as u8
                && shot.hit_limit.is_none()
                && shot.bounces.is_none()
                && shot.expires_at.is_none()
        }));
        assert_eq!(
            world.projectiles.shots[parent.index()].ricochet_split_every,
            6
        );
        // W1 receives the W07 1.30x support strength and the same 1.05x
        // evolution bonus while retaining unbounded bounce/hit/lifetime state.
        assert!((world.projectiles.shots[parent.index()].damage - 16.38).abs() < 0.001);
        assert!(owner_shots.iter().all(|(index, _)| {
            *index == parent.index() || world.boost_gate_mask[*index] & 0x80 != 0
        }));
    }

    #[test]
    fn w1_refreshes_once_when_a_live_high_magnitude_boost_gate_crosses_its_trace() {
        let mut world = SimWorld::new(0xB007_0003);
        let ship = world.spawn_ship(ShipSpec::default()).unwrap();
        let projectile = world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(100.0, 300.0),
                velocity: Vec2::new(600.0, 0.0),
                owner: ship.index as u8,
                damage: 12.0,
                wall_bounces: None,
                lifespan: None,
                weapon_id: Some(WeaponId::W01Ricochet as u8),
                ..ProjectileSpec::default()
            })
            .unwrap();
        let index = projectile.index();
        world.projectiles.shots[index].ricochet_damage_permille = 500;
        world.projectiles.step();
        world.add_weapon_effect(WeaponEvent::Field {
            weapon: WeaponId::W07BoostLine,
            owner: ship.index as u8,
            kind: FieldKind::BoostLine,
            start: Vec2::new(105.0, 290.0),
            end: Vec2::new(105.0, 310.0),
            radius: 4.0,
            duration_ticks: 12,
            magnitude_permille: 1_501,
            element: Some(Element::Radiant),
        });
        // A second qualifying gate must not apply the speed boost twice.
        world.add_weapon_effect(WeaponEvent::Field {
            weapon: WeaponId::W07BoostLine,
            owner: ship.index as u8,
            kind: FieldKind::BoostLine,
            start: Vec2::new(105.0, 280.0),
            end: Vec2::new(105.0, 320.0),
            radius: 4.0,
            duration_ticks: 12,
            magnitude_permille: 2_000,
            element: Some(Element::Radiant),
        });

        world.refresh_w1_at_fusion_gates();

        assert_eq!(
            world.projectiles.shots[index].ricochet_damage_permille,
            1_000
        );
        assert!((world.projectiles.velocity[index].x - 648.0).abs() < 0.001);
        assert_eq!(world.projectiles.velocity[index].y, 0.0);
    }

    #[test]
    fn loadout_fusions_validate_exact_pair_and_support_slot_uses_sixty_five_percent() {
        let mut world = SimWorld::new(101);
        let ship = world.spawn_ship(ShipSpec::default()).unwrap();
        assert!(world.configure_weapon_loadout(
            ship,
            WeaponId::W01Ricochet,
            Some(WeaponId::W16ChainLightning),
            [true, false],
        ));
        assert!(!world.configure_weapon_loadout(
            ship,
            WeaponId::W01Ricochet,
            Some(WeaponId::W01Ricochet),
            [false, false],
        ));
        assert!(world.configure_weapon_loadout(
            ship,
            WeaponId::W03Laser,
            Some(WeaponId::W04HomingMissile),
            [false, false],
        ));
        assert_eq!(
            world.weapon_loadout(ship),
            Some([Some(WeaponId::W03Laser), Some(WeaponId::W04HomingMissile)])
        );

        let mut early = SimWorld::with_run_mode(12, RunMode::Campaign { level: 29 }).unwrap();
        let ship = early.spawn_ship(ShipSpec::default()).unwrap();
        assert!(!early.configure_weapon_loadout(
            ship,
            WeaponId::W03Laser,
            Some(WeaponId::W04HomingMissile),
            [false, false],
        ));
        let mut unlocked = SimWorld::with_run_mode(12, RunMode::Campaign { level: 30 }).unwrap();
        let ship = unlocked.spawn_ship(ShipSpec::default()).unwrap();
        assert!(unlocked.configure_weapon_loadout(
            ship,
            WeaponId::W03Laser,
            Some(WeaponId::W04HomingMissile),
            [false, false],
        ));
    }

    #[test]
    fn melt_armor_fusion_doubles_the_w11_state_in_its_actual_loadout_slot() {
        let mut world = SimWorld::new(0xF051_0001);
        let ship = world.spawn_ship(ShipSpec::default()).unwrap();
        assert!(world.configure_weapon_loadout(
            ship,
            WeaponId::W09Acid,
            Some(WeaponId::W11Inferno),
            [false, false],
        ));
        world.weapon_states[ship.index()][0].heat_permille = 175;
        world.weapon_states[ship.index()][1].heat_permille = 240;

        world.apply_weapon_fusion(
            FusionId::MeltArmorRay,
            ship.index as u8,
            Vec2::new(225.0, 700.0),
            Vec2::new(225.0, 300.0),
            12.0,
            18.0,
            120,
        );

        assert_eq!(world.weapon_states[ship.index()][0].heat_permille, 175);
        assert_eq!(world.weapon_states[ship.index()][1].heat_permille, 480);
    }

    #[test]
    fn swarm_focus_prioritizes_its_mark_and_increases_swarm_hit_damage() {
        let mut world = SimWorld::new(0xF051_0002);
        let ship = world.spawn_ship(ShipSpec::default()).unwrap();
        let nearer = world
            .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(200.0, 300.0)))
            .unwrap();
        let marked = world
            .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(360.0, 300.0)))
            .unwrap();
        world.mark_nearest_virus(world.viruses.current[marked.index()], 82.0, 90, false);

        let targets = world.weapon_targets_for_ship(ship.index(), Some(WeaponId::W13Swarm));
        assert_eq!(
            targets[0].unwrap().position,
            world.viruses.current[marked.index()]
        );
        assert_ne!(
            targets[0].unwrap().position,
            world.viruses.current[nearer.index()]
        );

        let shot = world
            .spawn_projectile(ProjectileSpec {
                position: world.viruses.current[marked.index()],
                velocity: Vec2::ZERO,
                damage: 10.0,
                owner: ship.index as u8,
                hit_limit: None,
                wall_bounces: Some(0),
                lifespan: Some(20),
                weapon_id: Some(WeaponId::W13Swarm as u8),
                ..ProjectileSpec::default()
            })
            .unwrap();
        let outcome = world.apply_virus_damage(shot.index(), marked);
        assert!((outcome.health_damage - 14.0).abs() < 0.001);
    }

    #[test]
    fn acid_pool_fusion_ignites_the_existing_pool_and_keeps_its_corrosive_field() {
        let mut world = SimWorld::new(0xF051_0003);
        let target = world
            .spawn_virus(VirusSpec {
                hit_points: 1_000.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 300.0))
            })
            .unwrap();
        world.add_weapon_effect(WeaponEvent::Area {
            weapon: WeaponId::W09Acid,
            owner: 0,
            kind: AreaKind::AcidPool,
            center: Vec2::new(225.0, 300.0),
            aim: Vec2::new(0.0, -1.0),
            radius: 42.0,
            damage: 12.0,
            element: Some(Element::Corrosive),
            duration_ticks: 120,
            stagger: 4.0,
        });
        let before = world.virus(target).unwrap().hit_points;

        world.apply_weapon_fusion(
            FusionId::VolatileMelt,
            0,
            Vec2::new(225.0, 700.0),
            Vec2::new(225.0, 300.0),
            20.0,
            112.0,
            54,
        );

        assert!(world.virus(target).unwrap().hit_points < before - 35.0);
        assert!(world.active_weapon_effects.iter().flatten().any(|active| {
            matches!(
                active.event,
                WeaponEvent::Area {
                    weapon: WeaponId::W09Acid,
                    kind: AreaKind::AcidPool,
                    ..
                }
            )
        }));
    }

    #[test]
    fn refreshing_an_acid_pool_preserves_its_damage_pulse_phase() {
        let mut world = SimWorld::new(0xAC1D_0001);
        let acid_pool = || WeaponEvent::Area {
            weapon: WeaponId::W09Acid,
            owner: 0,
            kind: AreaKind::AcidPool,
            center: Vec2::new(225.0, 300.0),
            aim: Vec2::new(0.0, -1.0),
            radius: 42.0,
            damage: 12.0,
            element: Some(Element::Corrosive),
            duration_ticks: 120,
            stagger: 4.0,
        };
        world.add_weapon_effect(acid_pool());
        world.active_weapon_effects[0]
            .as_mut()
            .expect("first acid pool is active")
            .next_damage_at = 6;
        world.tick = 3;

        world.add_weapon_effect(acid_pool());

        let refreshed_pool = world
            .active_weapon_effects
            .iter()
            .flatten()
            .find(|active| {
                matches!(
                    active.event,
                    WeaponEvent::Area {
                        weapon: WeaponId::W09Acid,
                        kind: AreaKind::AcidPool,
                        ..
                    }
                )
            })
            .expect("refreshed acid pool remains active");
        assert_eq!(refreshed_pool.next_damage_at, 6);
    }

    #[test]
    fn orbital_slingshot_turns_and_accelerates_live_w1_projectiles() {
        let mut world = SimWorld::new(0xF051_0004);
        let ship = world.spawn_ship(ShipSpec::default()).unwrap();
        assert!(world.configure_weapon_loadout(
            ship,
            WeaponId::W14BlackHole,
            Some(WeaponId::W01Ricochet),
            [false, false],
        ));
        let shot = world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(230.0, 300.0),
                velocity: Vec2::new(100.0, 0.0),
                owner: ship.index as u8,
                wall_bounces: None,
                hit_limit: None,
                weapon_id: Some(WeaponId::W01Ricochet as u8),
                ..ProjectileSpec::default()
            })
            .unwrap();
        let old_velocity = world.projectiles.velocity[shot.index()];

        world.apply_weapon_field(
            ship.index as u8,
            FieldKind::BlackHole,
            Vec2::new(225.0, 300.0),
            Vec2::ZERO,
            132.0,
            1_450,
            Some(Element::Gravity),
        );

        let new_velocity = world.projectiles.velocity[shot.index()];
        assert!(new_velocity.length() > old_velocity.length());
        assert_ne!(new_velocity.normalized(), old_velocity.normalized());
    }

    #[test]
    fn cross_blade_fusion_sweeps_perpendicular_beams_on_the_blade_trigger() {
        let mut world = SimWorld::new(0xF051_0005);
        let vertical_target = world
            .spawn_virus(VirusSpec {
                hit_points: 1_000.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 200.0))
            })
            .unwrap();
        let horizontal_target = world
            .spawn_virus(VirusSpec {
                hit_points: 1_000.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(100.0, 320.0))
            })
            .unwrap();
        let before = [
            world.virus(vertical_target).unwrap().hit_points,
            world.virus(horizontal_target).unwrap().hit_points,
        ];

        world.apply_weapon_fusion(
            FusionId::CrossBladeVerdict,
            0,
            Vec2::new(60.0, 700.0),
            Vec2::new(225.0, 320.0),
            60.0,
            36.0,
            12,
        );

        assert!(world.virus(vertical_target).unwrap().hit_points < before[0]);
        assert!(world.virus(horizontal_target).unwrap().hit_points < before[1]);
    }

    #[test]
    fn hunter_mark_detonates_only_after_the_vanguard_trigger() {
        let mut world = SimWorld::new(0xF051_0006);
        let target = world
            .spawn_virus(VirusSpec {
                hit_points: 1_000.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 300.0))
            })
            .unwrap();
        world.hunter_mark_until[target.index()] = 90;
        let before = world.virus(target).unwrap().hit_points;

        world.apply_weapon_fusion(
            FusionId::HunterMarkNetwork,
            0,
            Vec2::new(225.0, 700.0),
            Vec2::new(225.0, 300.0),
            20.0,
            64.0,
            96,
        );

        assert_eq!(world.hunter_mark_until[target.index()], 0);
        assert!(world.virus(target).unwrap().hit_points < before);
    }

    #[test]
    fn chain_lightning_charges_and_consumes_a_nearby_bubble() {
        let mut world = SimWorld::new(0xF051_0007);
        let target = world
            .spawn_virus(VirusSpec {
                hit_points: 1_000.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 300.0))
            })
            .unwrap();
        world.add_weapon_effect(WeaponEvent::Field {
            weapon: WeaponId::W12Bubble,
            owner: 0,
            kind: FieldKind::Bubble,
            start: Vec2::new(225.0, 300.0),
            end: Vec2::new(225.0, 300.0),
            radius: 48.0,
            duration_ticks: 120,
            magnitude_permille: 750,
            element: Some(Element::Cryo),
        });
        let before = world.virus(target).unwrap().hit_points;

        world.apply_weapon_fusion(
            FusionId::ThunderCrystalChain,
            0,
            Vec2::new(225.0, 700.0),
            Vec2::new(225.0, 300.0),
            20.0,
            96.0,
            36,
        );

        assert!(world.virus(target).unwrap().hit_points < before);
        assert!(!world.active_weapon_effects.iter().flatten().any(|active| {
            matches!(
                active.event,
                WeaponEvent::Field {
                    weapon: WeaponId::W12Bubble,
                    kind: FieldKind::Bubble,
                    ..
                }
            )
        }));
    }

    #[test]
    fn ricochet_pair_keeps_arcing_while_close_under_the_fusion() {
        let mut world = SimWorld::new(0xF051_0008);
        let ship = world.spawn_ship(ShipSpec::default()).unwrap();
        assert!(world.configure_weapon_loadout(
            ship,
            WeaponId::W01Ricochet,
            Some(WeaponId::W16ChainLightning),
            [false, false],
        ));
        let target = world
            .spawn_virus(VirusSpec {
                hit_points: 1_000.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(105.0, 100.0))
            })
            .unwrap();
        for x in [100.0, 110.0] {
            world
                .spawn_projectile(ProjectileSpec {
                    position: Vec2::new(x, 100.0),
                    velocity: Vec2::ZERO,
                    damage: 100.0,
                    owner: ship.index as u8,
                    weapon_id: Some(WeaponId::W01Ricochet as u8),
                    ..ProjectileSpec::default()
                })
                .unwrap();
        }
        world.tick = 6;
        world.resolve_w1_ricochet_arcs();
        let after_first_arc = world.virus(target).unwrap().hit_points;
        world.tick = 12;
        world.resolve_w1_ricochet_arcs();

        assert!(world.virus(target).unwrap().hit_points < after_first_arc);
    }

    #[test]
    fn roguelike_weapon_relic_hooks_modify_actual_weapon_damage_and_drafts_require_an_offer() {
        let mut baseline = SimWorld::new(55);
        let mut empowered = SimWorld::new(55);
        let base_ship = baseline.spawn_ship(ShipSpec::default()).unwrap();
        let relic_ship = empowered.spawn_ship(ShipSpec::default()).unwrap();
        let mut target = VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 320.0));
        target.radius = 14.0;
        target.hit_points = 100_000.0;
        let base_target = baseline.spawn_virus(target).unwrap();
        let relic_target = empowered.spawn_virus(target).unwrap();
        for (world, ship) in [(&mut baseline, base_ship), (&mut empowered, relic_ship)] {
            assert!(world.configure_weapon_loadout(ship, WeaponId::W03Laser, None, [false, false]));
        }
        empowered
            .equip_campaign_relic(0, starsweep_roguelike::RelicId::EmberLens)
            .unwrap();
        let no_offer = starsweep_roguelike::CardId::ALL[0];
        assert_eq!(baseline.choose_roguelike_card(no_offer), 0);
        let offer = empowered.next_roguelike_draft();
        assert_eq!(empowered.choose_roguelike_card(offer[0]), 1);
        let before_card = empowered
            .roguelike_build
            .apply(starsweep_roguelike::HookContext {
                event: starsweep_roguelike::HookEvent::Shot,
                weapon: starsweep_roguelike::WeaponClass::Energy,
                ..starsweep_roguelike::HookContext::default()
            });
        assert!(before_card.is_bounded());
        let input = FrameInput {
            pilots: [PilotInput::IDLE; MAX_SHIPS],
            paused: false,
        };
        baseline.step(input);
        empowered.step(input);
        assert!(
            empowered.virus(relic_target).unwrap().hit_points
                < baseline.virus(base_target).unwrap().hit_points
        );
    }

    #[test]
    fn campaign_weapon_unlocks_follow_authored_levels_and_w18_is_squad_singleton() {
        let mut early = SimWorld::with_run_mode(7, RunMode::Campaign { level: 179 }).unwrap();
        let early_ship = early.spawn_ship(ShipSpec::default()).unwrap();
        assert!(!early.configure_weapon_loadout(
            early_ship,
            WeaponId::W18Nuke,
            None,
            [false, false],
        ));

        let mut late = SimWorld::with_run_mode(8, RunMode::Campaign { level: 180 }).unwrap();
        let ship = late.spawn_ship(ShipSpec::default()).unwrap();
        let mut target = VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 320.0));
        target.hit_points = 20_000.0;
        let enemy = late.spawn_virus(target).unwrap();
        assert!(late.configure_weapon_loadout(ship, WeaponId::W18Nuke, None, [true, false]));
        // Isolate the nuke budget from the ordinary primary cannon, which
        // remains free to deal damage during the nuke's active window.
        let mut no_primary_fire = FrameInput::default();
        no_primary_fire.pilots[0].fire = false;
        late.step(no_primary_fire);
        let hp_after_first = late.virus(enemy).unwrap().hit_points;
        assert!(hp_after_first < 20_000.0);
        assert!(hp_after_first >= 20_000.0 * 0.35);
        assert!(late.fx_events().iter().any(|event| {
            event.kind == crate::FxKind::Overdrive && event.variant == ship.index() as u8
        }));
        for _ in 0..100 {
            if late.nuke_damage_budgets[enemy.index()].remaining_health_damage <= 0.0 {
                break;
            }
            late.step(no_primary_fire);
        }
        let hp_at_budget_exhaustion = late.virus(enemy).unwrap().hit_points;
        assert_eq!(
            late.nuke_damage_budgets[enemy.index()].remaining_health_damage,
            0.0
        );
        assert!(
            hp_at_budget_exhaustion >= 20_000.0 * 0.35,
            "W18 execute and radiation pulses share a strict 65% damage budget, remaining hp was {hp_at_budget_exhaustion}"
        );
        let mut second = SimWorld::with_run_mode(9, RunMode::Campaign { level: 180 }).unwrap();
        let pilot = second.spawn_ship(ShipSpec::default()).unwrap();
        let wing = second
            .spawn_ship(ShipSpec {
                pilot: false,
                position: Vec2::new(180.0, 650.0),
                ..ShipSpec::default()
            })
            .unwrap();
        let mut target = VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 320.0));
        target.hit_points = 100_000.0;
        let enemy = second.spawn_virus(target).unwrap();
        assert!(second.configure_weapon_loadout(pilot, WeaponId::W18Nuke, None, [false, false]));
        assert!(second.configure_weapon_loadout(wing, WeaponId::W18Nuke, None, [false, false]));
        second.step(FrameInput::default());
        assert!(second.virus(enemy).unwrap().hit_points < 100_000.0);
        assert_eq!(second.weapon_states[wing.index()][0].activations, 0);
    }

    #[test]
    fn w1_keeps_eternal_unbounded_four_wall_ricochets_and_evolution_splits_after_six_bounces() {
        let mut world = SimWorld::new(0xB011_0001);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 650.0),
                ..ShipSpec::default()
            })
            .unwrap();
        let mut target = VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 320.0));
        target.hit_points = 20_000.0;
        world.spawn_virus(target).unwrap();
        assert!(world.configure_weapon_loadout(ship, WeaponId::W01Ricochet, None, [true, false],));
        let mut input = FrameInput::default();
        input.pilots[ship.index()].movement = MoveIntent::Axis(Vec2::new(1.0, 0.0));
        for _ in 0..900 {
            world.step(input);
        }
        assert!(!world.projectiles.slots.is_empty());
        assert!(world.projectiles.slots.indices().iter().any(|slot| {
            world.projectiles.shots[usize::from(*slot)]
                .bounces
                .is_none()
                && world.projectiles.shots[usize::from(*slot)]
                    .expires_at
                    .is_none()
        }));
        assert!(world
            .projectiles
            .slots
            .indices()
            .iter()
            .any(|slot| world.projectiles.shots[usize::from(*slot)].ricochet_splits_done > 0));
        assert!(world.projectiles.slots.indices().iter().any(|slot| {
            let shot = world.projectiles.shots[usize::from(*slot)];
            shot.weapon_id == WeaponId::W01Ricochet as u8
                && shot.ricochet_bounces_total >= 6
                && shot.ricochet_damage_permille >= 80
                && shot.ricochet_damage_permille < 1_000
        }));
        assert!(world.projectiles.slots.indices().iter().any(|slot| {
            let shot = world.projectiles.shots[usize::from(*slot)];
            shot.weapon_id == WeaponId::W01Ricochet as u8
                && shot.ricochet_split_every == 0
                && shot.bounces.is_none()
                && shot.expires_at.is_none()
        }));
    }

    #[test]
    fn evolved_w1_balls_arc_when_their_swept_paths_close_within_one_hundred_ten_pixels() {
        let mut world = SimWorld::new(0xB011_0002);
        world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 700.0),
                ..ShipSpec::default()
            })
            .unwrap();
        let target = VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 340.0));
        let target = world.spawn_virus(target).unwrap();

        for (position, velocity) in [
            (Vec2::new(150.0, 320.0), Vec2::new(1_200.0, 0.0)),
            (Vec2::new(300.0, 320.0), Vec2::new(-1_200.0, 0.0)),
        ] {
            world
                .spawn_projectile(ProjectileSpec {
                    position,
                    velocity,
                    radius: 1.0,
                    owner: 0,
                    damage: 12.0,
                    element: Some(Element::Radiant),
                    hit_limit: None,
                    wall_bounces: None,
                    lifespan: None,
                    ricochet_split_every: 6,
                    ricochet_child_damage_permille: 80,
                    weapon_id: Some(WeaponId::W01Ricochet as u8),
                    ..ProjectileSpec::default()
                })
                .unwrap();
        }

        world.step(idle_frame());
        assert!(world
            .fx_events()
            .iter()
            .all(|event| event.kind != FxKind::RicochetArc));
        let initial_health = world.virus(target).unwrap().hit_points;
        world.step(idle_frame());

        assert!(world
            .fx_events()
            .iter()
            .any(|event| event.kind == FxKind::RicochetArc));
        assert!(world.virus(target).unwrap().hit_points < initial_health);
    }

    #[test]
    fn every_boss_pattern_family_has_a_live_attack_and_projectile_contact_path() {
        let patterns = [
            starsweep_boss::PatternKind::RingScatter,
            starsweep_boss::PatternKind::TwinSpiral,
            starsweep_boss::PatternKind::AimedFan,
            starsweep_boss::PatternKind::CrossGrid,
            starsweep_boss::PatternKind::DelayedBurst,
            starsweep_boss::PatternKind::GravityArc,
            starsweep_boss::PatternKind::RefractingWall,
            starsweep_boss::PatternKind::SweepLaser,
            starsweep_boss::PatternKind::CrossLaserCage,
            starsweep_boss::PatternKind::HomingOrbs,
            starsweep_boss::PatternKind::DelayedMinefield,
            starsweep_boss::PatternKind::WaveCurtain,
            starsweep_boss::PatternKind::BlackHolePull,
            starsweep_boss::PatternKind::SafeCorridor,
        ];
        for kind in patterns {
            let (mut world, boss) = authored_boss_world(BossId::Apex01);
            enter_authored_phase_one(&mut world);
            let spec = starsweep_boss::boss_script(BossId::Apex01)
                .unwrap()
                .phase_one
                .primary;
            let mut spec = spec;
            spec.kind = kind;
            spec.telegraph_ticks = 1;
            spec.projectile_count = 1;
            spec.safe_lane_center_permille = 500;
            spec.safe_lane_width_permille = 150;
            let emission = PatternEmitter::emit(
                spec,
                Vec2::new(ARENA_W * 0.5, ARENA_H * 0.25),
                Vec2::new(ARENA_W * 0.5, ARENA_H * 0.80),
                0x1234 ^ kind as u32,
            )
            .unwrap();
            let tick = world.tick();
            world.bosses.attack_pool_mut().clear();
            assert!(world
                .bosses
                .attack_pool_mut()
                .schedule(boss, tick, &emission));
            for _ in 0..64 {
                world.tick = world.tick.saturating_add(1);
                world.advance_boss_projectiles();
                if !world.enemy_orbs.slots.is_empty()
                    || world.bosses.attack_pool().views(world.tick()).any(|view| {
                        view.kind == kind && view.stage == crate::BossAttackStage::Active
                    })
                {
                    break;
                }
            }
            let view = world
                .bosses
                .attack_pool()
                .views(world.tick())
                .find(|view| view.kind == kind);
            assert!(
                view.is_some() || !world.enemy_orbs.slots.is_empty(),
                "{kind:?} attack should stay active or emit a projectile"
            );
            if view
                .is_some_and(|view| view.shape == starsweep_boss::patterns::AttackShape::Projectile)
            {
                assert!(
                    !world.enemy_orbs.slots.is_empty(),
                    "{kind:?} should emit its projectile"
                );
            }
            assert!(world.boss_hud(boss).is_some());
        }
    }

    #[test]
    fn one_heavy_and_one_light_boss_skill_never_close_the_shared_safe_lane() {
        let mut world = SimWorld::new(0x0B05_5A11);
        world.spawn_ship(ShipSpec::default()).unwrap();
        for (index, boss_id) in [BossId::Apex01, BossId::Titan02].into_iter().enumerate() {
            let spec = starsweep_content::boss_spec(boss_id).unwrap();
            let mut body = VirusSpec::normal(
                spec.virus,
                Vec2::new(ARENA_W * (0.25 + index as f32 * 0.5), ARENA_H * 0.25),
            );
            body.rank = EnemyRank::Boss;
            body.radius = 34.0;
            body.hit_points = 2_000.0;
            body.max_stagger = 900.0;
            world.spawn_boss(boss_id, body).unwrap();
        }
        enter_authored_phase_one(&mut world);
        for _ in 0..240 {
            world.step(idle_frame());
            let views: Vec<_> = world.boss_attacks().collect();
            let active_patterns: Vec<_> = views
                .iter()
                .filter(|view| view.stage == crate::BossAttackStage::Active)
                .map(|view| (view.boss, view.kind))
                .fold(Vec::new(), |mut unique, candidate| {
                    if !unique.contains(&candidate) {
                        unique.push(candidate);
                    }
                    unique
                });
            assert!(active_patterns.len() <= 2, "{active_patterns:?}");
            let mut left = 0.0_f32;
            let mut right = ARENA_W;
            for view in &views {
                left = left.max(view.lane.center_x - view.lane.half_width);
                right = right.min(view.lane.center_x + view.lane.half_width);
            }
            world.enemy_orbs.intersect_boss_lanes(&mut left, &mut right);
            assert!(right - left >= 22.4, "shared corridor {left}..{right}");
        }
    }

    #[test]
    fn directed_campaign_world_uses_the_same_fixed_tick_engine_for_p2c_debut_spawns() {
        let mut world = SimWorld::with_run_mode(0x5157, RunMode::Campaign { level: 5 }).unwrap();
        world.spawn_ship(ShipSpec::default()).unwrap();
        assert_eq!(world.run_mode(), Some(RunMode::Campaign { level: 5 }));
        assert_eq!(world.result(false).living_viruses, 0);

        let result = world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(result.tick, 1);
        assert_eq!(result.living_viruses, 2);
        let debut = world
            .director_events()
            .unwrap()
            .iter()
            .find_map(|event| match event {
                DirectorEvent::Spawn { request, .. }
                    if request.kind == starsweep_director::SpawnKind::Debut =>
                {
                    Some(request)
                }
                _ => None,
            })
            .unwrap();
        assert_eq!(debut.virus, VirusId::Fast);
        let fast = world
            .viruses
            .slots
            .indices()
            .iter()
            .find_map(|slot| {
                let index = usize::from(*slot);
                (world.viruses.kind[index] == Some(VirusId::Fast)).then_some(index)
            })
            .unwrap();
        assert_eq!(world.viruses.max_hit_points[fast], 10.5);
        assert_eq!(world.viruses.split_level[fast], 4);
        assert!(world.viruses.current[fast].y <= crate::ARENA_H * 0.45);
    }

    #[test]
    fn ordinary_manual_world_stays_undirected_and_mode_bounds_are_validated() {
        let mut world = SimWorld::new(3);
        for _ in 0..100 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert!(world.director_state().is_none());
        assert!(world.director_events().is_none());
        assert!(SimWorld::with_run_mode(3, RunMode::Campaign { level: 0 }).is_none());
        assert!(SimWorld::with_run_mode(
            3,
            RunMode::Endless {
                tier: 0,
                ascension: 0
            }
        )
        .is_none());
    }

    #[test]
    fn campaign_mode_ticks_hash_identically_and_includes_director_latent_state() {
        let mode = RunMode::Campaign { level: 24 };
        let mut left = SimWorld::with_run_mode(19, mode).unwrap();
        let mut right = SimWorld::with_run_mode(19, mode).unwrap();
        for _ in 0..180 {
            let input = FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            };
            assert_eq!(left.step(input), right.step(input));
            assert_eq!(left.state_hash(), right.state_hash());
        }
        let manual = SimWorld::new(19);
        assert_ne!(manual.state_hash(), left.state_hash());
        assert_eq!(left.director_state().unwrap().level, 24);
    }

    #[test]
    fn finale_world_enforces_four_live_bosses_while_act_roster_remains_scheduled() {
        let mut world = SimWorld::with_run_mode(21, RunMode::Campaign { level: 300 }).unwrap();
        world.spawn_ship(ShipSpec::default()).unwrap();
        let idle = FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..1_000 {
            world.step(idle);
        }
        let bosses = world
            .viruses
            .slots
            .indices()
            .iter()
            .filter(|slot| world.viruses.rank[usize::from(**slot)] == EnemyRank::Boss)
            .count();
        assert_eq!(bosses, usize::from(starsweep_director::GLOBAL_BOSS_CAP));
        assert!(
            world
                .director_events()
                .unwrap()
                .state()
                .effective_boss_count
                <= u16::from(starsweep_director::GLOBAL_BOSS_CAP)
        );
    }

    #[test]
    fn directed_wave_spawns_a_shared_six_slot_spline_and_releases_after_72_ticks() {
        let mut world = SimWorld::with_run_mode(22, RunMode::Campaign { level: 1 }).unwrap();
        let idle = FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..62 {
            world.step(idle);
        }
        let members: Vec<_> = world
            .viruses
            .slots
            .indices()
            .iter()
            .copied()
            .map(usize::from)
            .filter(|index| {
                world.viruses.formation[*index].is_some()
                    && world.viruses.kind[*index] == Some(VirusId::Normal)
            })
            .collect();
        assert_eq!(members.len(), 4);
        let group = world.viruses.formation_group[members[0]];
        let started_at = world.viruses.formation_started_at[members[0]];
        assert!(members.iter().all(|index| {
            world.viruses.formation_group[*index] == group
                && world.viruses.formation_started_at[*index] == started_at
        }));
        let mut slots: Vec<_> = members
            .iter()
            .map(|index| world.viruses.formation_slot[*index])
            .collect();
        slots.sort_unstable();
        assert_eq!(slots, [0, 1, 2, 3]);
        for _ in 0..starsweep_director::FORMATION_LOCK_TICKS {
            world.step(idle);
        }
        assert!(members
            .iter()
            .all(|index| world.viruses.formation[*index].is_none()));
        assert!(members
            .iter()
            .all(|index| world.viruses.velocity[*index].y > 0.0));
    }

    #[test]
    fn every_non_death_virus_state_machine_enters_a_telegraphed_run_state() {
        for species in VirusId::ALL.iter().copied() {
            let profile = profile_for(species);
            if profile.trigger == crate::virus_behavior::AbilityTrigger::Never {
                continue;
            }
            let mut world = SimWorld::with_fx(species_index(species) as u32 + 300, false);
            world
                .spawn_ship(ShipSpec {
                    position: Vec2::new(225.0, 350.0),
                    main_rate: 1,
                    ..ShipSpec::default()
                })
                .unwrap();
            let virus = world
                .spawn_virus(VirusSpec::normal(species, Vec2::new(225.0, 300.0)))
                .unwrap();
            if profile.trigger == crate::virus_behavior::AbilityTrigger::BelowHalfHealth {
                world.viruses.hit_points[virus.index()] *= 0.4;
            }
            world.step(FrameInput {
                pilots: [PilotInput {
                    fire: false,
                    ..PilotInput::default()
                }; crate::MAX_SHIPS],
                paused: false,
            });
            assert_eq!(
                world.viruses.ability[virus.index()].phase,
                AbilityPhaseState::Telegraph,
                "{} failed to enter its telegraphed ability",
                species.as_str()
            );
            assert!(world.viruses.ability[virus.index()].timer_ticks > 0);
        }
    }

    #[test]
    fn normal_cluster_kill_immediately_breaks_its_allies_resonance_boost() {
        let mut world = SimWorld::with_fx(300, false);
        let center = world
            .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 200.0)))
            .unwrap();
        let ally = world
            .spawn_virus(VirusSpec {
                velocity: Vec2::new(30.0, 0.0),
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(290.0, 200.0))
            })
            .unwrap();
        world.viruses.ability[ally.index()].phase = AbilityPhaseState::Cooldown;
        world.viruses.ability[ally.index()].timer_ticks = 100;
        let idle = FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..20 {
            world.step(idle);
        }
        assert_eq!(
            world.viruses.ability[ally.index()].resonance_source,
            Some(center)
        );
        assert!((world.viruses.damage_multiplier[ally.index()] - 1.12).abs() < 0.001);
        assert!((world.viruses.velocity[ally.index()].x - 33.6).abs() < 0.01);

        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(center).unwrap().position,
                velocity: Vec2::ZERO,
                damage: 100.0,
                hit_limit: Some(1),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(idle);
        assert!(world.virus(center).is_none());
        assert_eq!(world.viruses.ability[ally.index()].resonance_source, None);
        assert_eq!(world.viruses.damage_multiplier[ally.index()], 1.0);
        assert_eq!(world.viruses.velocity[ally.index()], Vec2::new(30.0, 0.0));
    }

    #[test]
    fn tadpole_hatch_spawns_four_six_second_homing_larvae_with_a_live_parent_cap() {
        let mut world = SimWorld::with_fx(301, false);
        world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 350.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let mother = world
            .spawn_virus(VirusSpec::normal(VirusId::Tadpole, Vec2::new(225.0, 300.0)))
            .unwrap();
        let idle = FrameInput {
            pilots: [PilotInput {
                fire: false,
                ..PilotInput::default()
            }; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..34 {
            world.step(idle);
        }
        let larvae: Vec<_> = world
            .viruses
            .slots
            .indices()
            .iter()
            .copied()
            .filter(|slot| usize::from(*slot) != mother.index())
            .map(usize::from)
            .collect();
        assert_eq!(larvae.len(), 4);
        assert_eq!(world.viruses.ability[mother.index()].offspring_count, 4);
        for larva in larvae {
            assert_eq!(world.viruses.kind[larva], Some(VirusId::Tadpole));
            assert_eq!(world.viruses.expires_at[larva], Some(31 + 360));
            assert!(world.viruses.velocity[larva].length() <= 210.0);
            assert!(world.viruses.velocity[larva].y > 0.0);
            assert_eq!(world.viruses.summon_parent[larva], Some(mother));
        }
    }

    #[test]
    fn vampire_siphon_transfers_health_and_caps_overflow_at_sixty_percent() {
        let mut world = SimWorld::with_fx(302, false);
        let vampire = world
            .spawn_virus(VirusSpec {
                kind: VirusId::Vampire,
                position: Vec2::new(225.0, 180.0),
                ..VirusSpec::normal(VirusId::Vampire, Vec2::new(225.0, 180.0))
            })
            .unwrap();
        let donor = world
            .spawn_virus(VirusSpec {
                hit_points: 20.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 200.0))
            })
            .unwrap();
        for _ in 0..32 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert!(world.virus(donor).unwrap().hit_points < 20.0);
        assert!(world.virus(vampire).unwrap().over_shield > 0.0);
        assert!(world.virus(vampire).unwrap().over_shield <= 60.0);
    }

    #[test]
    fn devourer_keeps_strict_next_rank_consumption_and_the_132px_boss_cap() {
        let mut world = SimWorld::with_fx(303, false);
        world
            .spawn_ship(ShipSpec {
                position: Vec2::new(245.0, 175.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let devourer = world
            .spawn_virus(VirusSpec {
                rank: EnemyRank::Boss,
                split_level: 0,
                position: Vec2::new(225.0, 160.0),
                radius: 132.0,
                hit_points: 500.0,
                ..VirusSpec::normal(VirusId::Devourer, Vec2::new(225.0, 160.0))
            })
            .unwrap();
        let weaker = world
            .spawn_virus(VirusSpec {
                rank: EnemyRank::MiniBoss,
                position: Vec2::new(240.0, 160.0),
                hit_points: 100.0,
                ..VirusSpec::normal(VirusId::Fast, Vec2::new(240.0, 160.0))
            })
            .unwrap();
        let peer = world
            .spawn_virus(VirusSpec {
                rank: EnemyRank::Boss,
                position: Vec2::new(235.0, 180.0),
                hit_points: 100.0,
                ..VirusSpec::normal(VirusId::Fast, Vec2::new(235.0, 180.0))
            })
            .unwrap();
        for _ in 0..36 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert!(world.virus(weaker).is_none());
        assert!(world.virus(peer).is_some());
        assert!(world.virus(devourer).unwrap().radius <= 132.0);
        assert!(world.virus(devourer).unwrap().max_hit_points > 500.0);
    }

    #[test]
    fn explode_death_warning_hits_once_after_a_fixed_nine_hundred_milliseconds() {
        let mut world = SimWorld::with_fx(304, false);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(200.0, 260.0),
                main_rate: 1,
                max_shield: 50.0,
                ..ShipSpec::default()
            })
            .unwrap();
        let exploder = world
            .spawn_virus(VirusSpec::normal(VirusId::Explode, Vec2::new(200.0, 290.0)))
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(200.0, 290.0),
                velocity: Vec2::ZERO,
                damage: 40.0,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world.virus(exploder).is_none());
        assert_eq!(world.ship(ship).unwrap().shield, 50.0);
        assert_eq!(world.ship(ship).unwrap().lives, 3);
        assert_eq!(world.death_spells.iter().flatten().count(), 1);
        for _ in 0..53 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert_eq!(world.ship(ship).unwrap().lives, 3);
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(world.ship(ship).unwrap().lives, 3);
        assert_eq!(world.ship(ship).unwrap().shield, 49.0);
    }

    #[test]
    fn split_death_spell_warns_then_creates_only_next_level_offspring() {
        let mut world = SimWorld::with_fx(305, false);
        let split = world
            .spawn_virus(VirusSpec::normal(VirusId::Split, Vec2::new(200.0, 200.0)))
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(200.0, 200.0),
                velocity: Vec2::ZERO,
                damage: 40.0,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world.virus(split).is_none());
        for _ in 0..31 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        let offspring: Vec<_> = world
            .viruses
            .slots
            .indices()
            .iter()
            .map(|slot| usize::from(*slot))
            .collect();
        assert_eq!(offspring.len(), 2);
        assert!(offspring
            .iter()
            .all(|child| world.viruses.split_level[*child] == 1));
        assert!(offspring
            .iter()
            .all(|child| world.viruses.expires_at[*child].is_some()));
    }

    #[test]
    fn split_active_pulse_marks_nearby_units_and_exposes_the_warning_flag() {
        let mut world = SimWorld::with_fx(306, true);
        let _split = world
            .spawn_virus(VirusSpec::normal(VirusId::Split, Vec2::new(200.0, 200.0)))
            .unwrap();
        let target = world
            .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(250.0, 200.0)))
            .unwrap();
        let idle = FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..32 {
            world.step(idle);
        }
        let view = world.virus(target).unwrap();
        assert!(view.infected);
        assert!(world
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::VirusWarning));
    }

    #[test]
    fn new_world_starts_at_virtual_tick_zero_and_has_no_entities() {
        let world = SimWorld::new(42);
        assert_eq!(world.tick(), 0);
        assert_eq!(
            world.result(false),
            TickResult {
                tick: 0,
                simulated: false,
                defeated: true,
                living_ships: 0,
                living_viruses: 0,
                live_projectiles: 0,
                live_enemy_orbs: 0
            }
        );
    }

    #[test]
    fn paused_frames_preserve_virtual_time_and_simulation_state() {
        let mut world = SimWorld::new(1);
        let ship = world.spawn_ship(ShipSpec::default()).unwrap();
        let hash = world.state_hash();
        let result = world.step(FrameInput {
            paused: true,
            ..FrameInput::default()
        });
        assert_eq!(world.tick(), 0);
        assert_eq!(world.state_hash(), hash);
        assert!(!result.simulated);
        assert_eq!(
            world.ship(ship).unwrap().position,
            ShipSpec::default().position
        );
    }

    #[test]
    fn empty_but_unpaused_world_advances_exactly_one_fixed_tick() {
        let mut world = SimWorld::new(1);
        assert_eq!(
            world
                .step(FrameInput {
                    pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                    paused: false
                })
                .tick,
            1
        );
        assert_eq!(world.step(FrameInput::default()).tick, 2);
    }

    #[test]
    fn repeated_seed_and_inputs_produce_the_same_hash_each_tick() {
        let mut left = SimWorld::new(0xDEADBEEF);
        let mut right = SimWorld::new(0xDEADBEEF);
        for world in [&mut left, &mut right] {
            world.spawn_ship(ShipSpec::default()).unwrap();
            world
                .spawn_virus(VirusSpec {
                    position: Vec2::new(225.0, 220.0),
                    ..VirusSpec::normal(VirusId::Fast, Vec2::new(225.0, 220.0))
                })
                .unwrap();
            world
                .spawn_enemy_orb(EnemyOrbSpec {
                    position: Vec2::new(215.0, 500.0),
                    velocity: Vec2::new(12.0, 80.0),
                    ..EnemyOrbSpec::default()
                })
                .unwrap();
        }
        for tick in 0..240 {
            let mut input = FrameInput::default();
            input.pilots[0].movement = if tick % 80 < 40 {
                MoveIntent::Axis(Vec2::new(1.0, -0.25))
            } else {
                MoveIntent::Axis(Vec2::new(-0.5, 0.75))
            };
            left.step(input);
            right.step(input);
            assert_eq!(left.state_hash(), right.state_hash(), "tick {tick}");
        }
    }

    #[test]
    fn visual_fx_enablement_does_not_change_any_simulation_hash() {
        let mut visible = SimWorld::with_fx(9, true);
        let mut headless = SimWorld::with_fx(9, false);
        for world in [&mut visible, &mut headless] {
            world.spawn_ship(ShipSpec::default()).unwrap();
            world
                .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 210.0)))
                .unwrap();
        }
        let mut saw_visual_events = false;
        for _ in 0..300 {
            visible.step(FrameInput::default());
            headless.step(FrameInput::default());
            assert_eq!(visible.state_hash(), headless.state_hash());
            saw_visual_events |= !visible.fx_events().is_empty();
        }
        assert!(saw_visual_events);
        assert!(headless.fx_events().is_empty());
    }

    #[test]
    fn offscreen_resize_cannot_change_the_fixed_logical_coordinate_system() {
        let mut world = SimWorld::new(1);
        let id = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(220.0, 630.0),
                ..ShipSpec::default()
            })
            .unwrap();
        for _ in 0..30 {
            world.step(FrameInput::default());
        }
        let ship = world.ship(id).unwrap();
        assert!((0.0..=crate::ARENA_W).contains(&ship.position.x));
        assert!((crate::ARENA_H * 0.45..=crate::ARENA_H).contains(&ship.position.y));
        assert_eq!(crate::ARENA_W, 450.0);
        assert_eq!(crate::ARENA_H, 800.0);
    }

    #[test]
    fn projectiles_hit_and_destroy_a_virus_using_the_shared_damage_state() {
        let mut world = SimWorld::with_fx(1, true);
        let virus = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 90.0),
                radius: 5.0,
                hit_points: 5.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 90.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 55.0),
                velocity: Vec2::new(0.0, 2_400.0),
                radius: 1.0,
                damage: 10.0,
                element: Some(Element::Radiant),
                ..ProjectileSpec::default()
            })
            .unwrap();
        let result = world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(result.living_viruses, 0);
        assert!(world.virus(virus).is_none());
        assert_eq!(world.eliminations(), 1);
        assert!(world
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::Destruction));
    }

    #[test]
    fn continuous_collision_catches_a_projectile_that_crosses_the_virus_between_ticks() {
        let mut world = SimWorld::with_fx(1, false);
        let virus = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 90.0),
                radius: 8.0,
                hit_points: 10.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 90.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 35.0),
                velocity: Vec2::new(0.0, 5_400.0),
                radius: 1.0,
                damage: 10.0,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world.virus(virus).is_none());
    }

    #[test]
    fn moving_virus_and_player_projectile_use_relative_swept_collision() {
        let mut world = SimWorld::new(1);
        let virus = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 80.0),
                velocity: Vec2::new(0.0, 600.0),
                radius: 6.0,
                hit_points: 10.0,
                ..VirusSpec::normal(VirusId::Fast, Vec2::new(90.0, 80.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 90.0),
                velocity: Vec2::ZERO,
                radius: 1.0,
                damage: 10.0,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world.virus(virus).is_none());
    }

    #[test]
    fn fast_small_virus_crossing_a_stationary_shot_is_kept_by_collision_broadphase() {
        let mut world = SimWorld::new(1);
        let virus = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 80.0),
                velocity: Vec2::new(0.0, 1_500.0),
                radius: 1.0,
                hit_points: 10.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 80.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 86.0),
                velocity: Vec2::ZERO,
                radius: 1.0,
                damage: 10.0,
                ..ProjectileSpec::default()
            })
            .unwrap();

        world.step(FrameInput::IDLE);

        assert!(world.virus(virus).is_none());
    }

    #[test]
    fn nearest_projectile_contact_is_resolved_before_bodies_behind_it() {
        let mut world = SimWorld::new(1);
        let front = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 75.0),
                radius: 5.0,
                hit_points: 5.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 75.0))
            })
            .unwrap();
        let rear = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 100.0),
                radius: 5.0,
                hit_points: 5.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 100.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 50.0),
                velocity: Vec2::new(0.0, 2_400.0),
                radius: 1.0,
                damage: 10.0,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world.virus(front).is_none());
        assert!(world.virus(rear).is_some());
    }

    #[test]
    fn armor_and_shields_are_applied_before_health() {
        let mut world = SimWorld::new(1);
        let virus = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 75.0),
                radius: 5.0,
                hit_points: 100.0,
                shield: 20.0,
                armor: 0.5,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 75.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 50.0),
                velocity: Vec2::new(0.0, 2_400.0),
                radius: 1.0,
                damage: 30.0,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        let view = world.virus(virus).unwrap();
        assert_eq!(view.shield, 0.0);
        assert_eq!(view.hit_points, 95.0);
    }

    #[test]
    fn armor_piercing_bypasses_armor_but_still_strips_a_boss_shield() {
        let mut world = SimWorld::new(1);
        let virus = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 75.0),
                radius: 5.0,
                hit_points: 100.0,
                shield: 20.0,
                armor: 0.95,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 75.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 50.0),
                velocity: Vec2::new(0.0, 2_400.0),
                radius: 1.0,
                damage: 30.0,
                armor_piercing: true,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        let view = world.virus(virus).unwrap();
        assert_eq!(view.shield, 0.0);
        assert_eq!(view.hit_points, 90.0);
    }

    #[test]
    fn piercing_projectile_damages_several_distinct_targets_in_one_tick() {
        let mut world = SimWorld::new(1);
        let first = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 65.0),
                radius: 5.0,
                hit_points: 10.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 65.0))
            })
            .unwrap();
        let second = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 95.0),
                radius: 5.0,
                hit_points: 10.0,
                ..VirusSpec::normal(VirusId::Fast, Vec2::new(90.0, 95.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 40.0),
                velocity: Vec2::new(0.0, 5_400.0),
                radius: 1.0,
                damage: 10.0,
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world.virus(first).is_none());
        assert!(world.virus(second).is_none());
    }

    #[test]
    fn repeated_contacts_respect_the_generation_aware_hit_cooldown() {
        let mut world = SimWorld::new(1);
        let virus = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 75.0),
                radius: 5.0,
                hit_points: 100.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 75.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 72.0),
                velocity: Vec2::ZERO,
                radius: 1.0,
                damage: 10.0,
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(world.virus(virus).unwrap().hit_points, 90.0);
        for _ in 0..5 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert_eq!(world.virus(virus).unwrap().hit_points, 90.0);
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world.virus(virus).unwrap().hit_points < 90.0);
    }

    #[test]
    fn one_ship_can_graze_a_projectile_only_once() {
        let mut world = SimWorld::new(1);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(100.0, 600.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: Vec2::new(120.0, 588.0),
                velocity: Vec2::new(0.0, 720.0),
                radius: 4.0,
                lifespan: None,
                ..EnemyOrbSpec::default()
            })
            .unwrap();
        for _ in 0..120 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert_eq!(world.grazes(ship), Some(1));
        assert_eq!(world.overdrive_charge(ship), Some(0.025));
    }

    #[test]
    fn orb_sweep_aabb_keeps_grazes_and_collisions_for_exact_classification() {
        let mut graze_world = SimWorld::new(1);
        let ship = graze_world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 600.0),
                ..ShipSpec::default()
            })
            .unwrap();
        let orb_start = Vec2::new(185.0, 620.0);
        let orb_end = Vec2::new(265.0, 620.0);
        let orb = graze_world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: orb_start,
                velocity: Vec2::ZERO,
                radius: 2.0,
                lifespan: None,
                ..EnemyOrbSpec::default()
            })
            .unwrap();
        let orb_index = orb.index();
        graze_world.enemy_orbs.previous[orb_index] = orb_start;
        graze_world.enemy_orbs.current[orb_index] = orb_end;

        let ship_position = graze_world.ship(ship).unwrap().position;
        let ship_bounds = SweptCircleAabb::new(
            ship_position,
            ship_position,
            graze_world.ships.radius[ship.index()],
            GRAZE_RING_EXTRA_RADIUS,
        );
        let orb_bounds = SweptCircleAabb::new(orb_start, orb_end, 2.0, 0.0);
        assert!(ship_bounds.overlaps(orb_bounds));
        assert_eq!(
            GrazeRing::new(graze_world.ships.radius[ship.index()]).classify_sweep(
                ship_position,
                ship_position,
                orb_start,
                orb_end,
                2.0
            ),
            GrazeContact::Grazed
        );
        graze_world.resolve_orb_interactions(&idle_frame());
        assert_eq!(graze_world.grazes(ship), Some(1));
        assert_eq!(graze_world.overdrive_charge(ship), Some(0.025));

        let mut collision_world = SimWorld::new(2);
        let ship = collision_world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 600.0),
                ..ShipSpec::default()
            })
            .unwrap();
        let orb_start = Vec2::new(185.0, 600.0);
        let orb_end = Vec2::new(265.0, 600.0);
        let orb = collision_world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: orb_start,
                velocity: Vec2::ZERO,
                radius: 2.0,
                lifespan: None,
                ..EnemyOrbSpec::default()
            })
            .unwrap();
        let orb_index = orb.index();
        collision_world.enemy_orbs.previous[orb_index] = orb_start;
        collision_world.enemy_orbs.current[orb_index] = orb_end;
        let ship_position = collision_world.ship(ship).unwrap().position;
        let ship_radius = collision_world.ships.radius[ship.index()];
        assert!(SweptCircleAabb::new(
            ship_position,
            ship_position,
            ship_radius,
            GRAZE_RING_EXTRA_RADIUS,
        )
        .overlaps(SweptCircleAabb::new(orb_start, orb_end, 2.0, 0.0)));
        assert_eq!(
            GrazeRing::new(ship_radius).classify_sweep(
                ship_position,
                ship_position,
                orb_start,
                orb_end,
                2.0
            ),
            GrazeContact::Collision
        );
        collision_world.resolve_orb_interactions(&idle_frame());
        assert_eq!(collision_world.ship(ship).unwrap().hit_points, 75.0);
        assert_eq!(collision_world.grazes(ship), Some(0));
    }

    #[test]
    fn later_orbs_skip_a_ship_removed_by_an_earlier_lethal_orb() {
        let mut world = SimWorld::new(1);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 600.0),
                lives: 1,
                hit_points: 10.0,
                ..ShipSpec::default()
            })
            .unwrap();
        let position = world.ship(ship).unwrap().position;
        for _ in 0..2 {
            world
                .spawn_enemy_orb(EnemyOrbSpec {
                    position,
                    velocity: Vec2::ZERO,
                    radius: 2.0,
                    lifespan: None,
                    damage: 25.0,
                })
                .unwrap();
        }

        world.resolve_orb_interactions(&idle_frame());

        assert!(world.ship(ship).is_none());
        assert_eq!(world.enemy_orbs.slots.len(), 1);
    }

    #[test]
    fn distant_orb_sweep_is_skipped_without_changing_world_state() {
        let mut world = SimWorld::new(3);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 700.0),
                ..ShipSpec::default()
            })
            .unwrap();
        let orb_position = Vec2::new(225.0, 200.0);
        world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: orb_position,
                velocity: Vec2::ZERO,
                radius: 2.0,
                lifespan: None,
                ..EnemyOrbSpec::default()
            })
            .unwrap();
        let ship_position = world.ship(ship).unwrap().position;
        let ship_radius = world.ships.radius[ship.index()];
        assert!(!SweptCircleAabb::new(
            ship_position,
            ship_position,
            ship_radius,
            GRAZE_RING_EXTRA_RADIUS,
        )
        .overlaps(SweptCircleAabb::new(orb_position, orb_position, 2.0, 0.0)));

        let before = world.state_hash();
        world.resolve_orb_interactions(&idle_frame());
        assert_eq!(world.state_hash(), before);
        assert_eq!(world.ship(ship).unwrap().hit_points, 100.0);
        assert_eq!(world.grazes(ship), Some(0));
        assert_eq!(world.overdrive_charge(ship), Some(0.0));
    }

    #[test]
    fn high_speed_enemy_projectile_cannot_tunnel_through_player() {
        let mut world = SimWorld::new(1);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(100.0, 600.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: Vec2::new(100.0, 560.0),
                velocity: Vec2::new(0.0, 5_400.0),
                radius: 2.0,
                ..EnemyOrbSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(world.ship(ship).unwrap().hit_points, 75.0);
        assert_eq!(world.ship(ship).unwrap().lives, 3);
    }

    #[test]
    fn ship_hit_loses_a_life_once_then_respects_invulnerability_window() {
        let mut world = SimWorld::new(1);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(100.0, 600.0),
                hit_points: 10.0,
                ..ShipSpec::default()
            })
            .unwrap();
        world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: Vec2::new(100.0, 560.0),
                velocity: Vec2::new(0.0, 2_400.0),
                radius: 2.0,
                damage: 25.0,
                ..EnemyOrbSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(world.ship(ship).unwrap().lives, 2);
        assert_eq!(world.ship(ship).unwrap().hit_points, 10.0);
        for _ in 0..40 {
            world
                .spawn_enemy_orb(EnemyOrbSpec {
                    position: world.ship(ship).unwrap().position,
                    velocity: Vec2::ZERO,
                    radius: 4.0,
                    damage: 25.0,
                    ..EnemyOrbSpec::default()
                })
                .unwrap();
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert_eq!(world.ship(ship).unwrap().lives, 2);
    }

    #[test]
    fn all_ten_ships_and_all_caps_obey_fixed_workspace_bounds_and_performance_gate() {
        let mut world = SimWorld::new(1);
        for slot in 0..crate::MAX_SHIPS {
            world
                .spawn_ship(ShipSpec {
                    position: Vec2::new(40.0 + slot as f32 * 32.0, 650.0),
                    ..ShipSpec::default()
                })
                .unwrap();
        }
        for slot in 0..512 {
            world
                .spawn_virus(VirusSpec::normal(
                    VirusId::Normal,
                    Vec2::new((slot % 22) as f32 * 20.0, (slot % 17) as f32 * 20.0),
                ))
                .unwrap();
        }
        for _ in 0..crate::MAX_PROJECTILES {
            world
                .spawn_projectile(ProjectileSpec {
                    position: Vec2::new(200.0, 400.0),
                    velocity: Vec2::ZERO,
                    lifespan: None,
                    ..ProjectileSpec::default()
                })
                .unwrap();
        }
        for _ in 0..crate::MAX_ENEMY_ORBS {
            world
                .spawn_enemy_orb(EnemyOrbSpec {
                    position: Vec2::new(200.0, 400.0),
                    velocity: Vec2::ZERO,
                    lifespan: None,
                    ..EnemyOrbSpec::default()
                })
                .unwrap();
        }
        let input = FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        };
        let mut result = world.step(input);
        let mut elapsed_ns = [0_u128; 120];
        for sample in &mut elapsed_ns {
            let started = std::time::Instant::now();
            result = world.step(input);
            *sample = started.elapsed().as_nanos();
        }
        elapsed_ns.sort_unstable();
        let total_ns: u128 = elapsed_ns.iter().sum();
        let mean_ns = total_ns / elapsed_ns.len() as u128;
        let p99_ns = elapsed_ns[elapsed_ns.len() * 99 / 100];
        println!(
            "512 viruses + 4,096 projectiles + 1,024 enemy orbs + 10 ships: mean {mean_ns} ns/tick, p99 {p99_ns} ns/tick"
        );
        #[cfg(not(debug_assertions))]
        assert!(
            mean_ns < 1_000_000,
            "mean tick time {mean_ns}ns exceeds 1ms"
        );
        assert_eq!(result.living_ships, crate::MAX_SHIPS);
        assert_eq!(result.living_viruses, 512);
        assert_eq!(result.live_projectiles, crate::MAX_PROJECTILES);
        assert_eq!(result.live_enemy_orbs, crate::MAX_ENEMY_ORBS);
        assert!(world.fx_events().len() <= crate::MAX_FX_EVENTS);
    }

    #[test]
    fn saturated_actor_and_projectile_pools_report_capacity_without_overwrite() {
        let mut world = SimWorld::new(1);
        for _ in 0..crate::MAX_SHIPS {
            world.spawn_ship(ShipSpec::default()).unwrap();
        }
        assert!(world.spawn_ship(ShipSpec::default()).is_err());
        for _ in 0..crate::MAX_VIRUSES {
            world
                .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(10.0, 10.0)))
                .unwrap();
        }
        assert!(world
            .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(10.0, 10.0)))
            .is_err());
        for _ in 0..crate::MAX_PROJECTILES {
            world
                .spawn_projectile(ProjectileSpec {
                    velocity: Vec2::ZERO,
                    ..ProjectileSpec::default()
                })
                .unwrap();
        }
        assert!(world.spawn_projectile(ProjectileSpec::default()).is_err());
    }

    #[test]
    fn invalid_or_non_finite_ordnance_is_rejected_without_consuming_capacity() {
        let mut world = SimWorld::new(1);
        for spec in [
            ProjectileSpec {
                position: Vec2::new(f32::NAN, 0.0),
                ..ProjectileSpec::default()
            },
            ProjectileSpec {
                velocity: Vec2::new(6_001.0, 0.0),
                ..ProjectileSpec::default()
            },
            ProjectileSpec {
                damage: f64::INFINITY,
                ..ProjectileSpec::default()
            },
            ProjectileSpec {
                lifespan: Some(0),
                ..ProjectileSpec::default()
            },
            ProjectileSpec {
                hit_limit: Some(0),
                ..ProjectileSpec::default()
            },
            ProjectileSpec {
                radius: 33.0,
                ..ProjectileSpec::default()
            },
        ] {
            assert!(world.spawn_projectile(spec).is_err());
        }
        assert_eq!(world.result(false).live_projectiles, 0);
        assert!(world
            .spawn_enemy_orb(EnemyOrbSpec {
                damage: f64::NAN,
                ..EnemyOrbSpec::default()
            })
            .is_err());
    }

    #[test]
    fn default_main_weapon_generates_exactly_eight_shots_per_second() {
        let mut world = SimWorld::new(1);
        world.spawn_ship(ShipSpec::default()).unwrap();
        for _ in 0..60 {
            world.step(FrameInput::default());
        }
        assert_eq!(world.shots_fired(), 8);
    }

    #[test]
    fn player_fire_button_stops_the_weapon_without_corrupting_fractional_cooldown() {
        let mut world = SimWorld::new(1);
        world.spawn_ship(ShipSpec::default()).unwrap();
        for _ in 0..30 {
            world.step(FrameInput {
                pilots: [PilotInput {
                    fire: false,
                    ..PilotInput::default()
                }; crate::MAX_SHIPS],
                paused: false,
            });
        }
        let stopped = world.result(false).live_projectiles;
        assert_eq!(stopped, 0);
        world.step(FrameInput::default());
        assert_eq!(world.result(false).live_projectiles, 0);
    }

    #[test]
    fn primary_fire_rate_upgrade_and_overdrive_both_change_shots_per_second() {
        let mut base = SimWorld::new(1);
        let mut upgraded = SimWorld::new(1);
        base.spawn_ship(ShipSpec {
            main_rate: 1,
            ..ShipSpec::default()
        })
        .unwrap();
        upgraded
            .spawn_ship(ShipSpec {
                main_rate: 120,
                ..ShipSpec::default()
            })
            .unwrap();
        for _ in 0..60 {
            base.step(FrameInput::default());
            upgraded.step(FrameInput::default());
        }
        assert_eq!(base.shots_fired(), 8);
        assert_eq!(upgraded.shots_fired(), 110);

        let mut overdriven = SimWorld::new(1);
        let ship = overdriven
            .spawn_ship(ShipSpec {
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        overdriven.ship_combat[ship.index()]
            .overdrive_mut()
            .charge(10_000);
        let mut activation = FrameInput::default();
        activation.pilots[0].fire = false;
        activation.pilots[0].overdrive = true;
        overdriven.step(activation);
        assert!(overdriven.ship_combat[ship.index()]
            .overdrive()
            .is_active(0));
        assert!(overdriven.any_overdrive_active());
        assert_eq!(overdriven.overdrive_charge(ship), Some(0.0));
        assert!(overdriven
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::Overdrive));
        let fire = FrameInput::default();
        for _ in 0..60 {
            overdriven.step(fire);
        }
        assert_eq!(overdriven.shots_fired(), 12);
    }

    #[test]
    fn main_weapon_rate_milestones_never_reduce_live_single_target_damage() {
        const TARGET_HEALTH: f64 = 1_000_000_000.0;
        let mut previous_damage = 0.0;
        for rate in [44, 45, 69, 70, 94, 95, 119, 120] {
            let mut world = SimWorld::new(0xA7E_0000 + u32::from(rate));
            world
                .spawn_ship(ShipSpec {
                    main_rate: rate,
                    ..ShipSpec::default()
                })
                .unwrap();
            let target = world
                .spawn_virus(VirusSpec {
                    position: Vec2::new(225.0, 340.0),
                    radius: 80.0,
                    hit_points: TARGET_HEALTH,
                    ..VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 340.0))
                })
                .unwrap();
            for _ in 0..300 {
                world.step(FrameInput::default());
            }
            let damage = TARGET_HEALTH - world.virus(target).unwrap().hit_points;
            assert!(
                damage > previous_damage,
                "main weapon rate R{rate} dealt {damage:.3}, no more than previous {previous_damage:.3}"
            );
            previous_damage = damage;
        }
    }

    #[test]
    fn overdrive_temporarily_activates_weapon_evolutions_without_unlocking_them() {
        const TARGET_HEALTH: f64 = 1_000_000.0;
        let mut baseline = SimWorld::new(0x0DD0_0001);
        let mut overdriven = SimWorld::new(0x0DD0_0001);
        let baseline_ship = baseline.spawn_ship(ShipSpec::default()).unwrap();
        let overdrive_ship = overdriven.spawn_ship(ShipSpec::default()).unwrap();
        let target_spec = VirusSpec {
            position: Vec2::new(225.0, 320.0),
            hit_points: TARGET_HEALTH,
            ..VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 320.0))
        };
        let baseline_target = baseline.spawn_virus(target_spec).unwrap();
        let overdrive_target = overdriven.spawn_virus(target_spec).unwrap();
        assert!(baseline.configure_weapon_loadout(
            baseline_ship,
            WeaponId::W03Laser,
            None,
            [false, false],
        ));
        assert!(overdriven.configure_weapon_loadout(
            overdrive_ship,
            WeaponId::W03Laser,
            None,
            [false, false],
        ));
        overdriven.ship_combat[overdrive_ship.index()]
            .overdrive_mut()
            .charge(10_000);

        baseline.step(idle_frame());
        let mut activation = idle_frame();
        activation.pilots[overdrive_ship.index()].overdrive = true;
        overdriven.step(activation);

        let baseline_damage = TARGET_HEALTH - baseline.virus(baseline_target).unwrap().hit_points;
        let overdrive_damage =
            TARGET_HEALTH - overdriven.virus(overdrive_target).unwrap().hit_points;
        assert!(baseline_damage > 0.0);
        // W3's evolution adds two side beams. Overdrive's 1.5x damage alone
        // would stay below this threshold, so this also proves the evolved
        // attack reached the real beam resolver.
        assert!(overdrive_damage > baseline_damage * 2.0);
        assert!(!overdriven.weapon_evolved[overdrive_ship.index()][0]);
        assert!(overdriven.weapon_states[overdrive_ship.index()][0].active_evolution);

        for _ in 1..300 {
            overdriven.step(idle_frame());
        }
        assert!(!overdriven.ship_combat[overdrive_ship.index()]
            .overdrive()
            .is_active(overdriven.tick));
        overdriven.step(idle_frame());
        assert!(!overdriven.weapon_evolved[overdrive_ship.index()][0]);
        assert!(!overdriven.weapon_states[overdrive_ship.index()][0].active_evolution);
    }

    #[test]
    fn elemental_reactions_flow_through_projectiles_actor_states_and_fx_events() {
        let mut world = SimWorld::new(1);
        let virus = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 75.0),
                radius: 5.0,
                hit_points: 100.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 75.0))
            })
            .unwrap();
        for element in [Element::Thermal, Element::Cryo] {
            world
                .spawn_projectile(ProjectileSpec {
                    position: Vec2::new(90.0, 75.0),
                    velocity: Vec2::ZERO,
                    radius: 1.0,
                    damage: 1.0,
                    element: Some(element),
                    hit_limit: None,
                    ..ProjectileSpec::default()
                })
                .unwrap();
        }
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        let target = world.virus(virus).unwrap();
        assert!(target.statuses.is_active(Element::Thermal, 1));
        assert!(target.statuses.is_active(Element::Cryo, 1));
        assert!(target.hit_points < 98.0);
        assert!(world
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::Reaction));
    }

    #[test]
    fn singularity_reaction_spreads_the_snapshot_only_within_its_true_radius() {
        let mut world = SimWorld::new(1);
        let source = world
            .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 75.0)))
            .unwrap();
        let nearby = world
            .spawn_virus(VirusSpec::normal(VirusId::Fast, Vec2::new(120.0, 75.0)))
            .unwrap();
        let distant = world
            .spawn_virus(VirusSpec::normal(VirusId::Fast, Vec2::new(300.0, 75.0)))
            .unwrap();
        for element in [Element::Thermal, Element::Gravity] {
            world
                .spawn_projectile(ProjectileSpec {
                    position: Vec2::new(90.0, 75.0),
                    velocity: Vec2::ZERO,
                    radius: 1.0,
                    damage: 1.0,
                    element: Some(element),
                    hit_limit: None,
                    ..ProjectileSpec::default()
                })
                .unwrap();
        }
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world
            .virus(source)
            .unwrap()
            .statuses
            .is_active(Element::Thermal, 1));
        assert!(world
            .virus(nearby)
            .unwrap()
            .statuses
            .is_active(Element::Thermal, 1));
        assert!(!world
            .virus(distant)
            .unwrap()
            .statuses
            .is_active(Element::Thermal, 1));
    }

    #[test]
    fn volatile_meltdown_splashes_its_consumed_dot_damage_to_nearby_viruses() {
        let mut world = SimWorld::new(1);
        let source = world
            .spawn_virus(VirusSpec {
                hit_points: 1_000.0,
                ..VirusSpec::normal(VirusId::Spore, Vec2::new(90.0, 75.0))
            })
            .unwrap();
        let nearby = world
            .spawn_virus(VirusSpec {
                hit_points: 200.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(130.0, 75.0))
            })
            .unwrap();
        let distant = world
            .spawn_virus(VirusSpec {
                hit_points: 200.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(250.0, 75.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 75.0),
                velocity: Vec2::ZERO,
                radius: 1.0,
                damage: 1.0,
                element: Some(Element::Thermal),
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        let nearby_health = world.virus(nearby).unwrap().hit_points;
        let distant_health = world.virus(distant).unwrap().hit_points;
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 75.0),
                velocity: Vec2::ZERO,
                radius: 1.0,
                damage: 1.0,
                element: Some(Element::Corrosive),
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world.virus(source).unwrap().hit_points < 999.0);
        assert!(world.virus(nearby).unwrap().hit_points < nearby_health);
        assert_eq!(world.virus(distant).unwrap().hit_points, distant_health);
    }

    #[test]
    fn radiant_overcharge_reaction_fills_the_ships_meter_and_emits_a_piercing_wave() {
        let mut world = SimWorld::new(1);
        let ship = world
            .spawn_ship(ShipSpec {
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let source = world
            .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 75.0)))
            .unwrap();
        let neighbor = world
            .spawn_virus(VirusSpec::normal(VirusId::Fast, Vec2::new(120.0, 75.0)))
            .unwrap();
        for element in [Element::Volt, Element::Radiant] {
            world
                .spawn_projectile(ProjectileSpec {
                    position: Vec2::new(90.0, 75.0),
                    velocity: Vec2::ZERO,
                    radius: 1.0,
                    damage: 1.0,
                    element: Some(element),
                    hit_limit: None,
                    ..ProjectileSpec::default()
                })
                .unwrap();
        }
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(world.overdrive_charge(ship), Some(0.06));
        assert!(world.virus(neighbor).unwrap().hit_points < 30.0);
        assert!(world.virus(source).unwrap().hit_points < 29.0);
    }

    #[test]
    fn boss_stagger_break_uses_the_fixed_three_point_five_second_window() {
        let mut world = SimWorld::new(1);
        let boss = world
            .spawn_virus(VirusSpec {
                kind: VirusId::Fast,
                rank: crate::EnemyRank::Boss,
                position: Vec2::new(90.0, 75.0),
                radius: 12.0,
                hit_points: 100.0,
                max_stagger: 10.0,
                ..VirusSpec::normal(VirusId::Fast, Vec2::new(90.0, 75.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 75.0),
                velocity: Vec2::ZERO,
                radius: 1.0,
                damage: 10.0,
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(world.virus(boss).unwrap().break_ticks, 210);
        assert!(world
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::Stagger));
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 75.0),
                velocity: Vec2::ZERO,
                radius: 1.0,
                damage: 10.0,
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(world.virus(boss).unwrap().hit_points, 73.5);
        assert_eq!(world.virus(boss).unwrap().break_ticks, 209);
    }

    #[test]
    fn spore_ability_runs_for_regular_viruses_and_its_cloud_slow_is_visible_and_repeatable() {
        let mut world = SimWorld::with_fx(7, true);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 230.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let spore = world
            .spawn_virus(VirusSpec::normal(VirusId::Spore, Vec2::new(225.0, 330.0)))
            .unwrap();
        world.step(FrameInput::default());
        assert_eq!(
            world.viruses.ability[spore.index()].phase,
            AbilityPhaseState::Telegraph
        );
        let mut saw_warning = world
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::VirusWarning);
        let mut saw_field = false;
        let mut saw_slowed = false;
        let idle = FrameInput {
            pilots: [PilotInput {
                fire: false,
                ..PilotInput::default()
            }; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..200 {
            world.step(idle);
            saw_warning |= world
                .fx_events()
                .iter()
                .any(|event| event.kind == crate::FxKind::VirusWarning);
            saw_field |= world
                .fx_events()
                .iter()
                .any(|event| event.kind == crate::FxKind::VirusAbility);
            saw_slowed |= world.ships.slow_ticks[ship.index()] > 0;
        }
        assert!(saw_warning);
        assert!(saw_field);
        assert!(world.enemy_orbs.slots.len() >= 3);
        assert!(saw_slowed);
        assert_ne!(
            world.viruses.ability[spore.index()].phase,
            AbilityPhaseState::Idle
        );
    }

    #[test]
    fn spore_cloud_blocks_plain_rounds_and_special_elements_burn_the_cloud() {
        let mut world = SimWorld::with_fx(17, true);
        let mut idle = FrameInput::default();
        idle.pilots[0].fire = false;
        world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 230.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        world
            .spawn_virus(VirusSpec::normal(VirusId::Spore, Vec2::new(225.0, 330.0)))
            .unwrap();
        let target = world
            .spawn_virus(VirusSpec {
                hit_points: 200.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 340.0))
            })
            .unwrap();
        for _ in 0..30 {
            world.step(idle);
        }
        assert_eq!(world.spore_clouds().count(), 3);

        let plain_id = world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(225.0, 330.0),
                velocity: Vec2::ZERO,
                lifespan: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.projectiles.step();
        assert!(world.first_spore_cloud_contact(plain_id.index()).is_some());
        world.resolve_projectile_hits();
        assert_eq!(world.result(false).live_projectiles, 0);
        assert_eq!(world.spore_clouds().count(), 3);

        let hit_points_before_burn = world.virus(target).unwrap().hit_points;
        let thermal_id = world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(225.0, 330.0),
                velocity: Vec2::ZERO,
                element: Some(Element::Thermal),
                lifespan: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.projectiles.step();
        assert!(world
            .first_spore_cloud_contact(thermal_id.index())
            .is_some());
        world.resolve_projectile_hits();
        assert_eq!(world.spore_clouds().count(), 3);
        let reduced_cloud = world.spore_clouds().next().unwrap();
        let reduced_radius = reduced_cloud.radius;
        assert!(reduced_radius < 135.0);
        assert!(world.virus(target).unwrap().hit_points < hit_points_before_burn);
        assert!(world
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::Destruction));

        for _ in 0..4 {
            world
                .spawn_projectile(ProjectileSpec {
                    position: reduced_cloud.position,
                    velocity: Vec2::ZERO,
                    element: Some(Element::Thermal),
                    lifespan: None,
                    ..ProjectileSpec::default()
                })
                .unwrap();
            world.projectiles.step();
            world.resolve_projectile_hits();
        }
        assert_eq!(world.spore_clouds().count(), 2);
    }

    #[test]
    fn spore_cloud_contact_grid_matches_swept_circle_contact_and_slot_ties() {
        let mut world = SimWorld::with_fx(19, false);
        let first = SporeCloud {
            view: SporeCloudView {
                position: Vec2::new(200.0, 220.0),
                radius: 35.0,
                expires_at_tick: 100,
                owner: EntityId {
                    index: 0,
                    generation: 0,
                },
            },
        };
        let second = SporeCloud {
            view: SporeCloudView {
                position: Vec2::new(200.0, 220.0),
                radius: 35.0,
                ..first.view
            },
        };
        world.spore_clouds[3] = Some(first);
        world.spore_clouds[8] = Some(second);
        world.active_spore_clouds = 2;
        let projectile = world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(200.0, 150.0),
                velocity: Vec2::new(0.0, 2_400.0),
                radius: 5.0,
                lifespan: None,
                wall_bounces: Some(0),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.projectiles.step();

        let (time, slot) = world
            .first_spore_cloud_contact(projectile.index())
            .expect("the projectile's swept path intersects the cloud circles");

        assert_eq!(slot, 3);
        assert!((time - 0.75).abs() < 0.000_01);

        world.spore_clouds[3] = None;
        world.active_spore_clouds = 1;
        assert_eq!(
            world.first_spore_cloud_contact(projectile.index()),
            Some((time, 8))
        );
    }

    #[test]
    fn spore_cloud_lifetime_expires_on_a_fixed_tick_boundary() {
        let mut world = SimWorld::with_fx(18, false);
        let mut idle = FrameInput::default();
        idle.pilots[0].fire = false;
        world
            .spawn_virus(VirusSpec::normal(VirusId::Spore, Vec2::new(225.0, 330.0)))
            .unwrap();
        for _ in 0..32 {
            world.step(idle);
        }
        assert_eq!(world.spore_clouds().count(), 3);
        for _ in 0..150 {
            world.step(idle);
        }
        assert!(world.spore_clouds().next().is_none());
    }

    #[test]
    fn fan_double_arc_fires_eight_telegraphed_projectiles_without_velocity_squaring() {
        let mut world = SimWorld::with_fx(8, true);
        world
            .spawn_ship(ShipSpec {
                position: Vec2::new(180.0, 780.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let fan = world
            .spawn_virus(VirusSpec::normal(VirusId::Fan, Vec2::new(180.0, 100.0)))
            .unwrap();
        let mut saw_warning = false;
        for _ in 0..62 {
            world.step(FrameInput::default());
            saw_warning |= world
                .fx_events()
                .iter()
                .any(|event| event.kind == crate::FxKind::VirusWarning);
        }
        assert_eq!(world.enemy_orbs.slots.len(), 4);
        let first_arc: [Vec2; 4] = std::array::from_fn(|i| {
            world.enemy_orbs.velocity[usize::from(world.enemy_orbs.slots.indices()[i])]
        });
        for _ in 0..45 {
            world.step(FrameInput::default());
        }
        assert_eq!(world.enemy_orbs.slots.len(), 8);
        for (i, &slot) in world.enemy_orbs.slots.indices().iter().enumerate() {
            let velocity = world.enemy_orbs.velocity[usize::from(slot)];
            assert!(velocity.length() <= 260.0);
            if i < 4 {
                assert_eq!(velocity, first_arc[i]);
            } else {
                assert!((velocity.x + first_arc[i - 4].x).abs() < 0.01);
                assert!((velocity.y - first_arc[i - 4].y).abs() < 0.01);
            }
        }
        assert_eq!(
            world.viruses.ability[fan.index()].phase,
            AbilityPhaseState::Active
        );
        assert!(saw_warning);
    }

    #[test]
    fn charger_locks_the_warned_heading_and_recovers_to_its_authored_speed() {
        let mut world = SimWorld::new(9);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(150.0, 360.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let charger = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(150.0, 100.0),
                velocity: Vec2::new(10.0, 0.0),
                ..VirusSpec::normal(VirusId::Charger, Vec2::new(150.0, 100.0))
            })
            .unwrap();
        for _ in 0..44 {
            world.step(FrameInput::default());
        }
        let locked_velocity = world.viruses.velocity[charger.index()];
        assert!((locked_velocity.length() - 450.0).abs() < 0.01);
        let ship_position = world.ship(ship).unwrap().position;
        for _ in 0..5 {
            let mut input = FrameInput::default();
            input.pilots[0].movement = MoveIntent::Axis(Vec2::new(-1.0, 0.0));
            world.step(input);
        }
        assert_eq!(world.viruses.velocity[charger.index()], locked_velocity);
        let warned_direction = locked_velocity.normalized();
        assert!(warned_direction.y > 0.8);
        assert!(world.ship(ship).unwrap().position.x < ship_position.x);
    }

    #[test]
    fn charger_wall_stagger_applies_exactly_thirty_percent_bonus_damage() {
        let mut world = SimWorld::with_fx(43, false);
        world
            .spawn_ship(ShipSpec {
                position: Vec2::new(440.0, 350.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let charger = world
            .spawn_virus(VirusSpec::normal(VirusId::Charger, Vec2::new(420.0, 300.0)))
            .unwrap();
        for _ in 0..50 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert_eq!(
            world.viruses.ability[charger.index()].phase,
            AbilityPhaseState::Recovery
        );
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(charger).unwrap().position,
                velocity: Vec2::ZERO,
                damage: 10.0,
                hit_limit: Some(1),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!((world.virus(charger).unwrap().hit_points - 17.0).abs() < 0.001);
    }

    #[test]
    fn frost_applies_chill_then_freezes_and_thermal_breaks_the_ice() {
        let mut world = SimWorld::with_fx(44, false);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 360.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let frost = world
            .spawn_virus(VirusSpec::normal(VirusId::Frost, Vec2::new(225.0, 300.0)))
            .unwrap();
        let idle = FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..32 {
            world.step(idle);
        }
        assert!(world.ships.slow_ticks[ship.index()] > 0);
        assert_eq!(world.ships.frozen_ticks[ship.index()], 0);
        for _ in 0..66 {
            world.step(idle);
        }
        assert!((65..=66).contains(&world.ships.frozen_ticks[ship.index()]));
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(frost).unwrap().position,
                velocity: Vec2::ZERO,
                damage: 1.0,
                hit_limit: Some(1),
                element: Some(Element::Thermal),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(idle);
        assert_eq!(world.ships.frozen_ticks[ship.index()], 0);
        assert_eq!(world.ships.slow_ticks[ship.index()], 0);
    }

    #[test]
    fn berserk_warning_exposes_one_exact_twenty_five_percent_damage_window() {
        let mut world = SimWorld::with_fx(45, false);
        let berserk = world
            .spawn_virus(VirusSpec::normal(VirusId::Berserk, Vec2::new(225.0, 200.0)))
            .unwrap();
        world.viruses.hit_points[berserk.index()] = 15.0;
        let idle = FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..34 {
            world.step(idle);
        }
        assert!(world.viruses.ability[berserk.index()].vulnerable_until_tick > world.tick);
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(berserk).unwrap().position,
                velocity: Vec2::ZERO,
                damage: 4.0,
                hit_limit: Some(1),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(idle);
        assert!((world.virus(berserk).unwrap().hit_points - 10.0).abs() < 0.001);
    }

    #[test]
    fn a_strong_hit_shortens_the_slow_virus_gravity_field() {
        let mut world = SimWorld::with_fx(46, false);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 280.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let slow = world
            .spawn_virus(VirusSpec::normal(VirusId::Slow, Vec2::new(225.0, 200.0)))
            .unwrap();
        let idle = FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..44 {
            world.step(idle);
        }
        assert_eq!(world.ships.slow_ticks[ship.index()], 180);
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(slow).unwrap().position,
                velocity: Vec2::ZERO,
                damage: 18.0,
                hit_limit: Some(1),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(idle);
        assert!(world.ships.slow_ticks[ship.index()] <= 18);
        assert_eq!(
            world.virus(slow).unwrap().ability_phase,
            AbilityPhaseState::Recovery
        );
    }

    #[test]
    fn ghost_warning_marks_the_teleport_landing_and_exposes_phase_state() {
        let mut world = SimWorld::with_fx(47, true);
        world
            .spawn_ship(ShipSpec {
                position: Vec2::new(220.0, 360.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let ghost = world
            .spawn_virus(VirusSpec::normal(VirusId::Ghost, Vec2::new(200.0, 340.0)))
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        let warning = world
            .fx_events()
            .iter()
            .find(|event| event.kind == crate::FxKind::VirusWarning)
            .unwrap();
        assert_eq!(warning.position, Vec2::new(220.0, 290.0));
        let view = world.virus(ghost).unwrap();
        assert_eq!(view.ability_phase, AbilityPhaseState::Telegraph);
        assert_eq!(view.ability_ticks_remaining, 18);
        assert_eq!(view.ability_target, Vec2::new(220.0, 360.0));
    }

    #[test]
    fn mid_death_implosion_pulls_nearby_viruses_into_an_aoe_cluster() {
        let mut world = SimWorld::with_fx(48, true);
        let mid = world
            .spawn_virus(VirusSpec::normal(VirusId::Mid, Vec2::new(225.0, 200.0)))
            .unwrap();
        let target = world
            .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(275.0, 200.0)))
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(mid).unwrap().position,
                velocity: Vec2::ZERO,
                damage: 100.0,
                hit_limit: Some(1),
                ..ProjectileSpec::default()
            })
            .unwrap();
        let idle = FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        };
        world.step(idle);
        assert!(world.virus(mid).is_none());
        for _ in 0..24 {
            world.step(idle);
        }
        assert!(world.virus(target).unwrap().velocity.x < 0.0);
        let before = world.virus(target).unwrap().position.x;
        world.step(idle);
        assert!(world.virus(target).unwrap().position.x < before);
    }

    #[test]
    fn reflector_has_a_repeatable_breakable_overheat_arc_and_boss_is_not_immune() {
        let mut world = SimWorld::new(10);
        let reflector = world
            .spawn_virus(VirusSpec {
                rank: crate::EnemyRank::Boss,
                position: Vec2::new(100.0, 100.0),
                radius: 30.0,
                hit_points: 100.0,
                ..VirusSpec::normal(VirusId::Reflector, Vec2::new(100.0, 100.0))
            })
            .unwrap();
        for _ in 0..6 {
            world
                .spawn_projectile(ProjectileSpec {
                    position: Vec2::new(100.0, 124.0),
                    velocity: Vec2::ZERO,
                    radius: 1.0,
                    damage: 5.0,
                    hit_limit: None,
                    ..ProjectileSpec::default()
                })
                .unwrap();
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert_eq!(
            world.viruses.ability[reflector.index()].vulnerable_until_tick,
            185
        );
        assert!(world
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::Vulnerability));
    }

    #[test]
    fn prism_guard_reflects_standard_bullets_and_leaves_radial_weapons_counterplay() {
        let mut world = SimWorld::with_fx(38, false);
        let prism = world
            .spawn_virus(VirusSpec {
                rank: EnemyRank::Boss,
                radius: 24.0,
                position: Vec2::new(120.0, 120.0),
                hit_points: 100.0,
                ..VirusSpec::normal(VirusId::Reflector, Vec2::new(120.0, 120.0))
            })
            .unwrap();
        let projectile = world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(120.0, 140.0),
                velocity: Vec2::new(0.0, -180.0),
                radius: 1.0,
                damage: 8.0,
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(world.virus(prism).unwrap().hit_points, 100.0);
        assert_eq!(world.enemy_orbs.slots.len(), 1);
        assert!(world.enemy_orbs.velocity[0].y > 0.0);
        assert!(world.projectiles.slots.id_at(projectile.index()).is_none());

        let before = world.virus(prism).unwrap().hit_points;
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(prism).unwrap().position,
                velocity: Vec2::ZERO,
                radius: 1.0,
                damage: 8.0,
                hit_limit: None,
                element: Some(Element::Corrosive),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world.virus(prism).unwrap().hit_points < before);
    }

    #[test]
    fn phase_shield_uses_a_rotating_ninety_degree_gap_and_elemental_break_damage() {
        let mut guarded = SimWorld::with_fx(31, false);
        let core = guarded
            .spawn_virus(VirusSpec::normal(VirusId::Shield, Vec2::new(100.0, 100.0)))
            .unwrap();
        guarded
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(114.0, 100.0),
                velocity: Vec2::ZERO,
                damage: 10.0,
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        guarded.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(guarded.virus(core).unwrap().shield, 17.5);
        assert_eq!(guarded.virus(core).unwrap().hit_points, 30.0);

        let mut weak_gap = SimWorld::with_fx(32, false);
        let core = weak_gap
            .spawn_virus(VirusSpec::normal(VirusId::Shield, Vec2::new(100.0, 100.0)))
            .unwrap();
        weak_gap
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(100.0, 114.0),
                velocity: Vec2::ZERO,
                damage: 10.0,
                hit_limit: None,
                element: Some(Element::Corrosive),
                ..ProjectileSpec::default()
            })
            .unwrap();
        weak_gap.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(weak_gap.virus(core).unwrap().shield, 0.0);
        assert!(weak_gap.virus(core).unwrap().hit_points < 30.0);
    }

    #[test]
    fn shield_weak_gap_rotates_and_incoming_shield_arcs_reduce_standard_damage() {
        let mut guarded = SimWorld::new(36);
        let core = guarded
            .spawn_virus(VirusSpec::normal(VirusId::Shield, Vec2::new(100.0, 100.0)))
            .unwrap();
        guarded
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(114.0, 100.0),
                velocity: Vec2::ZERO,
                damage: 10.0,
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        guarded.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(guarded.virus(core).unwrap().shield, 17.5);
        assert_eq!(guarded.virus(core).unwrap().hit_points, 30.0);

        let mut gap = SimWorld::new(37);
        let core = gap
            .spawn_virus(VirusSpec::normal(VirusId::Shield, Vec2::new(100.0, 100.0)))
            .unwrap();
        gap.spawn_projectile(ProjectileSpec {
            position: Vec2::new(100.0, 114.0),
            velocity: Vec2::ZERO,
            damage: 10.0,
            hit_limit: None,
            ..ProjectileSpec::default()
        })
        .unwrap();
        gap.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(gap.virus(core).unwrap().shield, 0.0);
        gap.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        gap.spawn_projectile(ProjectileSpec {
            position: Vec2::new(86.0, 100.0),
            velocity: Vec2::ZERO,
            damage: 10.0,
            hit_limit: None,
            ..ProjectileSpec::default()
        })
        .unwrap();
        gap.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(gap.virus(core).unwrap().shield < 10.0);
    }

    #[test]
    fn ghost_is_untargetable_for_the_dash_and_becomes_vulnerable_on_rematerialization() {
        let mut world = SimWorld::with_fx(33, false);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 350.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let ghost = world
            .spawn_virus(VirusSpec::normal(VirusId::Ghost, Vec2::new(225.0, 300.0)))
            .unwrap();
        let idle = FrameInput {
            pilots: [PilotInput {
                fire: false,
                ..PilotInput::default()
            }; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..19 {
            world.step(idle);
        }
        assert!(world.virus(ghost).unwrap().phased);
        let hit_points = world.virus(ghost).unwrap().hit_points;
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(ghost).unwrap().position,
                velocity: Vec2::ZERO,
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(idle);
        assert_eq!(world.virus(ghost).unwrap().hit_points, hit_points);
        for _ in 0..72 {
            world.step(idle);
        }
        assert!(!world.virus(ghost).unwrap().phased);
        assert!(world.virus(ghost).unwrap().position.x.is_finite());
        assert!(world.ship(ship).is_some());
    }

    #[test]
    fn moving_while_brittle_frozen_breaks_the_ice_before_the_full_timer() {
        let mut world = SimWorld::new(34);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 380.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        world.ships.frozen_ticks[ship.index()] = 66;
        let before = world.ship(ship).unwrap().position;
        let mut wiggle = FrameInput::default();
        wiggle.pilots[0].movement = MoveIntent::Axis(Vec2::new(1.0, 0.0));
        for _ in 0..11 {
            world.step(wiggle);
        }
        assert_eq!(world.ships.frozen_ticks[ship.index()], 0);
        assert!(world.ship(ship).unwrap().position.x > before.x);
    }

    #[test]
    fn magnetic_pulse_never_closes_the_authored_ship_to_boss_safe_distance() {
        let mut world = SimWorld::with_fx(39, false);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(220.0, 380.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let magnet = world
            .spawn_virus(VirusSpec {
                rank: EnemyRank::Boss,
                position: Vec2::new(220.0, 200.0),
                radius: 40.0,
                ..VirusSpec::normal(VirusId::Magnet, Vec2::new(220.0, 200.0))
            })
            .unwrap();
        for _ in 0..50 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        let distance = world
            .ship(ship)
            .unwrap()
            .position
            .distance(world.virus(magnet).unwrap().position);
        assert!(distance >= 40.0 + 8.0 + 14.0 - 0.01);
        assert!(distance < 180.0);
    }

    #[test]
    fn track_uses_a_timed_projected_target_lead_for_its_aimed_shot() {
        let mut world = SimWorld::with_fx(40, false);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(150.0, 300.0),
                speed: 150.0,
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let tracker = world
            .spawn_virus(VirusSpec::normal(VirusId::Track, Vec2::new(100.0, 250.0)))
            .unwrap();
        let mut input = FrameInput::default();
        input.pilots[0].movement = MoveIntent::Axis(Vec2::new(1.0, 0.0));
        for _ in 0..68 {
            world.step(input);
        }
        assert_eq!(world.enemy_orbs.slots.len(), 1);
        let velocity = world.enemy_orbs.velocity[0];
        assert!(velocity.x > 0.0);
        assert!(velocity.y > 0.0);
        assert!((179.9..=300.0).contains(&velocity.length()));
        let line_of_sight =
            world.ship(ship).unwrap().position - world.virus(tracker).unwrap().position;
        assert!(velocity.x * line_of_sight.y > velocity.y * line_of_sight.x);
        assert!(world.virus(tracker).is_some());
    }

    #[test]
    fn nanite_repair_heals_a_damaged_guard_and_acid_status_reduces_the_pulse() {
        let mut world = SimWorld::with_fx(41, false);
        let healer = world
            .spawn_virus(VirusSpec::normal(VirusId::Healer, Vec2::new(200.0, 160.0)))
            .unwrap();
        let guard = world
            .spawn_virus(VirusSpec {
                hit_points: 20.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(210.0, 160.0))
            })
            .unwrap();
        world.viruses.hit_points[guard.index()] = 10.0;
        for _ in 0..58 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        let first = world.virus(guard).unwrap().hit_points;
        assert!((first - 11.5).abs() < 0.001);

        let acid_target = world
            .spawn_virus(VirusSpec {
                hit_points: 20.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(260.0, 160.0))
            })
            .unwrap();
        world.viruses.hit_points[acid_target.index()] = 10.0;
        let corrosion_control = world
            .spawn_virus(VirusSpec {
                hit_points: 20.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(400.0, 160.0))
            })
            .unwrap();
        world.viruses.hit_points[corrosion_control.index()] = 10.0;
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(acid_target).unwrap().position,
                velocity: Vec2::ZERO,
                damage: 0.01,
                hit_limit: Some(1),
                element: Some(Element::Corrosive),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(corrosion_control).unwrap().position,
                velocity: Vec2::ZERO,
                damage: 0.01,
                hit_limit: Some(1),
                element: Some(Element::Corrosive),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        let acid_start = world.virus(acid_target).unwrap().hit_points;
        let control_start = world.virus(corrosion_control).unwrap().hit_points;
        for _ in 0..15 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        let acid_heal = world.virus(acid_target).unwrap().hit_points - acid_start;
        let control_change = world.virus(corrosion_control).unwrap().hit_points - control_start;
        assert!(
            (acid_heal - control_change - 0.45).abs() < 0.001,
            "acid healing delta {acid_heal} versus corrosion-only delta {control_change}"
        );
        assert!(world.virus(healer).is_some());
    }

    #[test]
    fn overdrive_clears_nearby_enemy_orbs_and_captures_warning_circles() {
        let mut world = SimWorld::new(35);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(220.0, 360.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let explosive = world
            .spawn_virus(VirusSpec::normal(VirusId::Explode, Vec2::new(220.0, 350.0)))
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(explosive).unwrap().position,
                velocity: Vec2::ZERO,
                damage: 40.0,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput {
                fire: false,
                ..PilotInput::default()
            }; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(world.death_spells.iter().flatten().count(), 1);
        world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: Vec2::new(220.0, 350.0),
                velocity: Vec2::ZERO,
                ..EnemyOrbSpec::default()
            })
            .unwrap();
        world.ship_combat[ship.index()]
            .overdrive_mut()
            .charge(10_000);
        let mut activate = FrameInput::default();
        activate.pilots[0].fire = false;
        activate.pilots[0].overdrive = true;
        world.step(activate);
        assert_eq!(world.death_spells.iter().flatten().count(), 0);
        assert_eq!(world.enemy_orbs.slots.len(), 0);
        assert!(world.ship_combat[ship.index()]
            .overdrive()
            .is_active(world.tick() - 1));
        assert_eq!(world.overdrive_charge(ship), Some(0.2));
    }

    #[test]
    fn summoner_guard_cap_blocks_recursive_boss_summoning() {
        let mut world = SimWorld::with_fx(11, false);
        let summoner = world
            .spawn_virus(VirusSpec {
                rank: crate::EnemyRank::Boss,
                position: Vec2::new(200.0, 100.0),
                ..VirusSpec::normal(VirusId::Summoner, Vec2::new(200.0, 100.0))
            })
            .unwrap();
        for _ in 0..400 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert!(world.virus(summoner).is_some());
        let summons = world
            .viruses
            .slots
            .indices()
            .iter()
            .filter(|slot| world.viruses.rank[usize::from(**slot)] == crate::EnemyRank::MiniBoss)
            .count();
        assert_eq!(summons, 2);
        assert_eq!(world.viruses.ability[summoner.index()].offspring_count, 2);
    }

    #[test]
    fn changing_any_future_affecting_resource_changes_the_replay_hash() {
        let mut no_shield = SimWorld::new(1);
        let mut shield = SimWorld::new(1);
        no_shield.spawn_ship(ShipSpec::default()).unwrap();
        shield
            .spawn_ship(ShipSpec {
                max_shield: 1.0,
                ..ShipSpec::default()
            })
            .unwrap();
        assert_ne!(no_shield.state_hash(), shield.state_hash());
    }

    #[test]
    fn one_generation_handle_stops_referring_to_a_recycled_virus() {
        let mut world = SimWorld::new(1);
        let old = world
            .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(20.0, 20.0)))
            .unwrap();
        world.viruses.slots.remove(old);
        let new = world
            .spawn_virus(VirusSpec::normal(VirusId::Fast, Vec2::new(40.0, 40.0)))
            .unwrap();
        assert_eq!(old.index, new.index);
        assert_ne!(old.generation, new.generation);
        assert!(world.virus(old).is_none());
        assert_eq!(world.virus(new).unwrap().kind, VirusId::Fast);
    }
}
