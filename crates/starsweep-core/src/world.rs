use starsweep_combat::{
    DamageKind, DamagePacket, Element, GrazeContact, GrazeRing, MainRateMilestone, ReactionKind,
    ShipCombat, StatusApplication,
};
use starsweep_grid::SpatialHashGrid;
use starsweep_math::GameRng;

use crate::collision::{circle_contact_time, swept_bounds};
use crate::entities::{ShipPool, ShipSpec, VirusPool, VirusSpec, MAX_SHIPS, MAX_VIRUSES};
use crate::events::{FxBuffer, FxEvent, FxKind};
use crate::hash::StateHasher;
use crate::ordnance::{EnemyOrbPool, EnemyOrbSpec, ProjectilePool, ProjectileSpec};
use crate::{EntityId, FrameInput, SpawnError, Vec2, VirusView};

const HIT_COOLDOWN_TICKS: u32 = 6;
const SHIP_INVINCIBLE_TICKS: u16 = 90;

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

pub struct SimWorld {
    tick: u64,
    seed: u32,
    game_rng: GameRng,
    ships: ShipPool,
    viruses: VirusPool,
    projectiles: ProjectilePool,
    enemy_orbs: EnemyOrbPool,
    virus_grid: SpatialHashGrid<MAX_VIRUSES>,
    max_virus_radius: f32,
    fx: FxBuffer,
    ship_combat: Box<[ShipCombat]>,
    graze_counts: Box<[u64]>,
    eliminations: u64,
    shots_fired: u64,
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
            max_virus_radius: 0.0,
            fx: FxBuffer::new(fx_enabled),
            ship_combat: vec![ShipCombat::default(); MAX_SHIPS].into_boxed_slice(),
            graze_counts: vec![0; MAX_SHIPS].into_boxed_slice(),
            eliminations: 0,
            shots_fired: 0,
        }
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
        self.viruses.spawn(spec)
    }

    pub fn spawn_projectile(&mut self, spec: ProjectileSpec) -> Result<EntityId, SpawnError> {
        self.projectiles.spawn(spec, self.tick)
    }

    pub fn spawn_enemy_orb(&mut self, spec: EnemyOrbSpec) -> Result<EntityId, SpawnError> {
        self.enemy_orbs.spawn(spec, self.tick)
    }

    pub fn ship(&self, id: EntityId) -> Option<crate::Ship> {
        self.ships.ship(id)
    }

    pub fn virus(&self, id: EntityId) -> Option<VirusView> {
        self.viruses.view(id)
    }

    pub fn fx_events(&self) -> &[FxEvent] {
        self.fx.as_slice()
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

    pub fn step(&mut self, input: FrameInput) -> TickResult {
        if input.paused {
            return self.result(false);
        }

        self.fx.clear();
        self.activate_overdrives(&input);
        self.ships.move_all(&input);
        self.viruses.move_all();
        self.emit_main_fire(&input);
        self.projectiles.step();
        self.enemy_orbs.step();
        self.rebuild_virus_grid();
        self.tick_actor_statuses();
        self.resolve_projectile_hits();
        self.resolve_orb_interactions();
        self.tick = self.tick.saturating_add(1);

        self.result(true)
    }

    pub fn state_hash(&self) -> u64 {
        let mut hash = StateHasher::new();
        hash.word(u64::from(self.seed));
        hash.word(self.tick);
        hash.word(u64::from(self.game_rng.state()));
        hash.word(self.eliminations);
        hash.word(self.shots_fired);
        self.ships.write_state(&mut hash);
        self.viruses.write_state(&mut hash);
        self.projectiles.write_state(&mut hash);
        self.enemy_orbs.write_state(&mut hash);
        for &slot in self.ships.slots.indices() {
            let index = usize::from(slot);
            self.ship_combat[index].hash_into(|word| hash.word(word));
            hash.word(self.graze_counts[index]);
        }
        hash.finish()
    }

    fn emit_main_fire(&mut self, input: &FrameInput) {
        let mut ordinal = 0;
        while ordinal < self.ships.slots.len() {
            let slot = usize::from(self.ships.slots.indices()[ordinal]);
            if input.pilots.get(slot).is_some_and(|pilot| pilot.fire) {
                let rate_bonus = self.ship_combat[slot]
                    .overdrive()
                    .activation(self.tick)
                    .map_or(10_000, |activation| {
                        activation.fire_rate_multiplier_basis_points
                    });
                let count = self.ships.aim_fire(slot, rate_bonus);
                for _ in 0..count {
                    let (pellets, armor_piercing, ricochet) =
                        match self.ships.main_stats[slot].milestone {
                            MainRateMilestone::None => (1_u8, false, false),
                            MainRateMilestone::TwinShot => (2, false, false),
                            MainRateMilestone::TripleShot => (3, false, false),
                            MainRateMilestone::FiveShotSpread => (5, false, false),
                            MainRateMilestone::ArmorPiercing => (1, true, false),
                            MainRateMilestone::Ricochet => (1, true, true),
                            MainRateMilestone::OverclockBeam => (1, true, true),
                        };
                    for pellet in 0..pellets {
                        let lateral = f32::from(pellet) - f32::from(pellets - 1) * 0.5;
                        let position = self.ships.current[slot]
                            + Vec2::new(lateral * 7.0, -self.ships.radius[slot] - 2.0);
                        let mut projectile = ProjectileSpec {
                            position,
                            velocity: Vec2::new(lateral * 13.0, -680.0),
                            owner: slot as u8,
                            damage: self.ships.fire_damage[slot],
                            armor_piercing,
                            wall_bounces: Some(u16::from(ricochet)),
                            hit_limit: if self.ships.main_stats[slot].milestone
                                == MainRateMilestone::OverclockBeam
                            {
                                None
                            } else {
                                Some(1)
                            },
                            ..ProjectileSpec::default()
                        };
                        if self.ships.main_stats[slot].milestone == MainRateMilestone::OverclockBeam
                        {
                            projectile.velocity.y = -1_200.0;
                            projectile.element = Some(Element::Radiant);
                        }
                        if self.projectiles.spawn(projectile, self.tick).is_ok() {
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

    fn activate_overdrives(&mut self, input: &FrameInput) {
        for &slot in self.ships.slots.indices() {
            let index = usize::from(slot);
            if input.pilots[index].overdrive
                && self.ship_combat[index]
                    .overdrive_mut()
                    .try_activate(self.tick)
                    .is_some()
            {
                self.fx.push(
                    FxKind::Overdrive,
                    self.ships.current[index],
                    1.0,
                    slot as u8,
                );
            }
        }
    }

    fn rebuild_virus_grid(&mut self) {
        let pool = &self.viruses;
        self.max_virus_radius = 0.0;
        let entities = pool.slots.indices().iter().copied().map(|slot| {
            let index = usize::from(slot);
            let radius = pool.radius[index];
            self.max_virus_radius = self.max_virus_radius.max(radius);
            let bounds = swept_bounds(pool.previous[index], pool.current[index], radius);
            (u32::from(slot), bounds)
        });
        let report = self.virus_grid.rebuild(entities);
        debug_assert_eq!(report.rejected, 0);
    }

    fn tick_actor_statuses(&mut self) {
        let mut ordinal = 0;
        while ordinal < self.viruses.slots.len() {
            let index = usize::from(self.viruses.slots.indices()[ordinal]);
            let outcome = self.viruses.tick_status(index, self.tick);
            self.emit_damage_events(self.viruses.current[index], outcome);
            if outcome.killed {
                let id = self.viruses.slots.id_at(index).expect("live virus slot");
                self.viruses.slots.remove(id);
                self.eliminations = self.eliminations.saturating_add(1);
                self.fx
                    .push(FxKind::Destruction, self.viruses.current[index], 1.0, 0);
            } else {
                ordinal += 1;
            }
        }

        let mut ordinal = 0;
        while ordinal < self.ships.slots.len() {
            let index = usize::from(self.ships.slots.indices()[ordinal]);
            self.ship_combat[index].tick(self.tick);
            let outcome = self.ships.tick_status(index, self.tick);
            self.emit_damage_events(self.ships.current[index], outcome);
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

    fn emit_damage_events(&mut self, position: Vec2, outcome: starsweep_combat::DamageOutcome) {
        let total_damage = outcome.health_damage + outcome.shield_damage;
        if total_damage > 0.0 {
            self.fx.push(FxKind::Hit, position, total_damage as f32, 0);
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

    fn resolve_projectile_hits(&mut self) {
        let mut ordinal = 0;
        while ordinal < self.projectiles.slots.len() {
            let bullet_index = usize::from(self.projectiles.slots.indices()[ordinal]);
            if self.projectiles.expired(bullet_index, self.tick) {
                self.projectiles.slots.remove(
                    self.projectiles
                        .slots
                        .id_at(bullet_index)
                        .expect("live projectile slot"),
                );
                continue;
            }

            let mut contact_count = 0_u8;
            while contact_count < 8 {
                let Some(target) = self.first_projectile_contact(bullet_index) else {
                    break;
                };
                let bullet_id = self
                    .projectiles
                    .slots
                    .id_at(bullet_index)
                    .expect("live projectile slot");
                let shot = self.projectiles.shots[bullet_index];
                let outcome = self.apply_virus_damage(bullet_index, target);
                self.projectiles.shots[bullet_index]
                    .recent
                    .record(target, self.tick);
                self.projectiles.shots[bullet_index].hit_count = self.projectiles.shots
                    [bullet_index]
                    .hit_count
                    .saturating_add(1);
                self.emit_damage_events(self.viruses.current[target.index()], outcome);
                self.apply_reaction_effects(target, shot.owner as usize, outcome.reactions);
                contact_count += 1;

                if outcome.killed {
                    let virus_position = self.viruses.current[target.index()];
                    self.viruses.slots.remove(target);
                    self.eliminations = self.eliminations.saturating_add(1);
                    self.ship_combat[shot.owner as usize].record_hit(self.tick);
                    self.ship_combat[shot.owner as usize].record_kill(self.tick);
                    self.fx.push(FxKind::Destruction, virus_position, 1.0, 0);
                } else {
                    self.ship_combat[shot.owner as usize].record_hit(self.tick);
                }

                let shot = &self.projectiles.shots[bullet_index];
                if shot
                    .hit_limit
                    .is_some_and(|limit| shot.hit_count >= u32::from(limit))
                {
                    self.projectiles.slots.remove(bullet_id);
                    break;
                }
            }
            if self.projectiles.slots.id_at(bullet_index).is_some() {
                ordinal += 1;
            }
        }
    }

    fn first_projectile_contact(&mut self, bullet_index: usize) -> Option<EntityId> {
        let shot = self.projectiles.shots[bullet_index];
        let radius = self.projectiles.radius[bullet_index];
        let recent = shot.recent;
        let traces = self.projectiles.traces[bullet_index].legs();
        let viruses = &self.viruses;
        let mut collision: Option<(f32, EntityId)> = None;

        for leg in traces {
            let query_bounds = swept_bounds(leg.start, leg.end, radius + self.max_virus_radius);
            self.virus_grid.query_aabb(query_bounds, |slot| {
                let Some(id) = viruses.slots.id_at(slot as usize) else {
                    return;
                };
                if recent.blocked(id, self.tick, HIT_COOLDOWN_TICKS) {
                    return;
                }
                let index = id.index();
                let start_time = leg.time_start;
                let end_time = leg.time_end;
                let target_start = viruses.previous[index].lerp(viruses.current[index], start_time);
                let target_end = viruses.previous[index].lerp(viruses.current[index], end_time);
                let relative_start = leg.start - target_start;
                let relative_end = leg.end - target_end;
                let combined_radius = radius + viruses.radius[index];
                let Some(time) = circle_contact_time(relative_start, relative_end, combined_radius)
                else {
                    return;
                };
                let global_time = start_time + (end_time - start_time) * time;
                if collision.is_none_or(|(nearest, _)| global_time < nearest) {
                    collision = Some((global_time, id));
                }
            });
            if let Some((_, target)) = collision {
                return Some(target);
            }
        }
        collision.map(|(_, target)| target)
    }

    fn apply_virus_damage(
        &mut self,
        bullet_index: usize,
        target: EntityId,
    ) -> starsweep_combat::DamageOutcome {
        let index = target.index();
        let shot = self.projectiles.shots[bullet_index];
        let mut packet = DamagePacket::new(shot.damage, DamageKind::MainWeapon)
            .with_stagger(shot.damage)
            .with_armor_piercing(shot.armor_piercing);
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
                self.emit_damage_events(self.viruses.current[index], outcome);
                if outcome.killed {
                    let id = self
                        .viruses
                        .slots
                        .id_at(index)
                        .expect("live reaction target");
                    let position = self.viruses.current[index];
                    self.viruses.slots.remove(id);
                    self.eliminations = self.eliminations.saturating_add(1);
                    if self.ships.slots.id_at(owner).is_some() {
                        self.ship_combat[owner].record_kill(self.tick);
                    }
                    self.fx.push(FxKind::Destruction, position, 1.0, 0);
                } else {
                    ordinal += 1;
                }
            }
        }
    }

    fn resolve_orb_interactions(&mut self) {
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
            for &ship_slot in self.ships.slots.indices() {
                let ship_index = usize::from(ship_slot);
                let ship_id = self.ships.slots.id_at(ship_index).expect("live ship slot");
                let contact = GrazeRing::new(self.ships.radius[ship_index]).classify_sweep(
                    self.ships.previous[ship_index],
                    self.ships.current[ship_index],
                    self.enemy_orbs.previous[orb_index],
                    self.enemy_orbs.current[orb_index],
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
                let damage = self.enemy_orbs.damage[orb_index];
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
                    self.emit_damage_events(self.ships.current[ship_index], outcome);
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
    use starsweep_combat::Element;
    use starsweep_content::VirusId;

    use super::{SimWorld, TickResult};
    use crate::{
        EnemyOrbSpec, FrameInput, MoveIntent, PilotInput, ProjectileSpec, ShipSpec, Vec2, VirusSpec,
    };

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
                ..VirusSpec::normal(VirusId::Shield, Vec2::new(90.0, 75.0))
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
                ..VirusSpec::normal(VirusId::Shield, Vec2::new(90.0, 75.0))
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
        eprintln!("512 viruses + 4,096 projectiles + 1,024 enemy orbs + 10 ships: mean {mean_ns} ns/tick, p99 {p99_ns} ns/tick");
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
        assert_eq!(upgraded.shots_fired(), 22);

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
