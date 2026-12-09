//! A small, deterministic scene wrapper for demonstrating one virus at a time.
//!
//! The sandbox owns a regular [`SimWorld`] and delegates every frame to it. It
//! only supplies a stable ship/virus setup; all movement, combat, and abilities
//! remain in the simulation engine.

use crate::{
    EnemyRank, EntityId, FrameInput, ShipSpec, SimWorld, SpawnError, TickResult, Vec2, VirusSpec,
    ARENA_H, ARENA_W,
};
use starsweep_boss::BossPhase;
use starsweep_content::{boss_spec, BossId, VirusId, WeaponId};

/// Seed used when a sandbox is created without an explicit seed.
pub const VIRUS_SANDBOX_DEFAULT_SEED: u32 = 0x5357_4E44;

/// Why a virus demonstration scene could not be created.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SandboxError {
    /// No virus was selected for the single-virus demonstration.
    VirusNotSelected,
    /// The underlying simulation rejected one of the preset actors.
    Spawn(SpawnError),
    /// A selected weapon combination could not be installed on the sandbox ship.
    InvalidLoadout,
    /// The requested scripted Boss phase could not be reached by the simulation.
    BossPhaseUnavailable,
}

impl From<SpawnError> for SandboxError {
    fn from(error: SpawnError) -> Self {
        Self::Spawn(error)
    }
}

/// A preset player ship and a single selected virus running in [`SimWorld`].
pub struct VirusSandbox {
    world: SimWorld,
    ship: EntityId,
    virus: EntityId,
    virus_id: VirusId,
}

/// The subject and requested stage of a live encyclopedia sandbox.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SandboxSubject {
    Virus { species: VirusId, rank: EnemyRank },
    Boss { id: BossId, phase: u8 },
}

/// Weapon configuration applied to the sandbox's player ship.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SandboxLoadout {
    pub primary: WeaponId,
    pub support: Option<WeaponId>,
    pub evolved: [bool; 2],
}

impl Default for SandboxLoadout {
    fn default() -> Self {
        Self {
            primary: WeaponId::W01Ricochet,
            support: None,
            evolved: [false; 2],
        }
    }
}

/// Complete deterministic setup for one interactive encyclopedia encounter.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SandboxConfig {
    pub seed: u32,
    pub subject: SandboxSubject,
    pub loadout: SandboxLoadout,
}

impl VirusSandbox {
    /// Creates the preset scene with the default deterministic seed.
    ///
    /// Passing `None` returns [`SandboxError::VirusNotSelected`] before a world
    /// or any actors are created.
    pub fn new(virus_id: Option<VirusId>) -> Result<Self, SandboxError> {
        Self::build_legacy(virus_id, VIRUS_SANDBOX_DEFAULT_SEED)
    }

    /// Creates the preset scene with an explicit deterministic seed.
    pub fn with_seed(virus_id: Option<VirusId>, seed: u32) -> Result<Self, SandboxError> {
        Self::build_legacy(virus_id, seed)
    }

    /// Creates a single-engine demonstration or trial scene with an authored
    /// virus rank or scripted Boss phase and the requested weapon pair.
    pub fn with_config(config: SandboxConfig) -> Result<Self, SandboxError> {
        let mut world = SimWorld::new(config.seed);
        let ship = world.spawn_ship(preset_ship_spec())?;
        if !world.configure_weapon_loadout(
            ship,
            config.loadout.primary,
            config.loadout.support,
            config.loadout.evolved,
        ) {
            return Err(SandboxError::InvalidLoadout);
        }

        let (virus, virus_id) = match config.subject {
            SandboxSubject::Virus { species, rank } => {
                if rank == EnemyRank::Boss {
                    return Err(SandboxError::BossPhaseUnavailable);
                }
                let mut spec = ranked_virus_spec(species, rank);
                spec.position = Vec2::new(ARENA_W * 0.5, ARENA_H * 0.4125);
                (world.spawn_virus(spec)?, species)
            }
            SandboxSubject::Boss { id, phase } => {
                if !(1..=3).contains(&phase) {
                    return Err(SandboxError::BossPhaseUnavailable);
                }
                let boss = boss_spec(id).ok_or(SandboxError::BossPhaseUnavailable)?;
                let mut spec =
                    VirusSpec::normal(boss.virus, Vec2::new(ARENA_W * 0.5, ARENA_H * 0.25));
                spec.rank = EnemyRank::Boss;
                spec.radius = 42.0;
                spec.hit_points = 2_000.0;
                spec.max_stagger = 900.0;
                let virus = world.spawn_scripted_boss(id, spec)?;
                let start_health = match phase {
                    1 => 2_000.0,
                    2 => 1_200.0,
                    3 => 500.0,
                    _ => unreachable!("Boss phase was validated"),
                };
                if !world.set_sandbox_boss_health(virus, start_health, 2_000.0) {
                    return Err(SandboxError::BossPhaseUnavailable);
                }
                prepare_boss_phase(&mut world, virus, phase)?;
                (virus, boss.virus)
            }
        };

        Ok(Self {
            world,
            ship,
            virus,
            virus_id,
        })
    }

    fn build_legacy(virus_id: Option<VirusId>, seed: u32) -> Result<Self, SandboxError> {
        let virus_id = virus_id.ok_or(SandboxError::VirusNotSelected)?;
        let mut world = SimWorld::new(seed);
        let ship = world.spawn_ship(preset_ship_spec())?;
        let virus = world.spawn_virus(VirusSpec::normal(
            virus_id,
            Vec2::new(ARENA_W * 0.5, ARENA_H * 0.4125),
        ))?;
        Ok(Self {
            world,
            ship,
            virus,
            virus_id,
        })
    }

    /// Transfers the prepared authoritative world and actor handles to a host
    /// such as the WASM game runtime without copying or rebuilding the scene.
    pub fn into_parts(self) -> (SimWorld, EntityId, EntityId) {
        (self.world, self.ship, self.virus)
    }

    /// Returns the simulation world owned and driven by this sandbox.
    pub fn world(&self) -> &SimWorld {
        &self.world
    }

    /// Returns mutable access to the owned simulation world.
    pub fn world_mut(&mut self) -> &mut SimWorld {
        &mut self.world
    }

    /// Advances one frame using the same fixed-tick engine as the game.
    pub fn step(&mut self, input: FrameInput) -> TickResult {
        self.world.step(input)
    }

    /// Returns the handle of the preset player ship.
    pub const fn ship_handle(&self) -> EntityId {
        self.ship
    }

    /// Returns the handle of the demonstrated virus.
    pub const fn virus_handle(&self) -> EntityId {
        self.virus
    }

    /// Returns the selected species, even after the virus is removed in combat.
    pub const fn virus_id(&self) -> VirusId {
        self.virus_id
    }
}

fn ranked_virus_spec(species: VirusId, rank: EnemyRank) -> VirusSpec {
    let mut spec = VirusSpec::normal(species, Vec2::new(ARENA_W * 0.5, ARENA_H * 0.4125));
    match rank {
        EnemyRank::Normal => {}
        EnemyRank::Elite => {
            spec.rank = EnemyRank::Elite;
            spec.radius = 21.0;
            spec.hit_points = 120.0;
            spec.shield = if species == VirusId::Shield {
                50.0
            } else {
                24.0
            };
            spec.armor = 0.12;
            spec.max_stagger = 240.0;
        }
        EnemyRank::MiniBoss => {
            spec.rank = EnemyRank::MiniBoss;
            spec.radius = 31.0;
            spec.hit_points = 500.0;
            spec.shield = if species == VirusId::Shield {
                160.0
            } else {
                90.0
            };
            spec.armor = 0.28;
            spec.max_stagger = 720.0;
        }
        EnemyRank::Boss => unreachable!("boss rank is configured with a scripted Boss ID"),
    }
    spec
}

fn prepare_boss_phase(
    world: &mut SimWorld,
    boss: EntityId,
    requested_phase: u8,
) -> Result<(), SandboxError> {
    let expected = match requested_phase {
        1 => BossPhase::PhaseOne,
        2 => BossPhase::PhaseTwo,
        3 => BossPhase::PhaseThree,
        _ => return Err(SandboxError::BossPhaseUnavailable),
    };
    let frame = FrameInput::IDLE;
    for _ in 0..600 {
        if world
            .boss_hud(boss)
            .is_some_and(|hud| hud.phase == expected)
        {
            return Ok(());
        }
        world.step(frame);
    }
    if world
        .boss_hud(boss)
        .is_some_and(|hud| hud.phase == expected)
    {
        Ok(())
    } else {
        Err(SandboxError::BossPhaseUnavailable)
    }
}

fn preset_ship_spec() -> ShipSpec {
    ShipSpec {
        position: Vec2::new(ARENA_W * 0.5, ARENA_H * 0.4875),
        hit_points: 300.0,
        main_rate: 120,
        ..ShipSpec::default()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        SandboxConfig, SandboxError, SandboxLoadout, SandboxSubject, VirusSandbox,
        VIRUS_SANDBOX_DEFAULT_SEED,
    };
    use crate::{
        BossId, EnemyRank, EntityId, FrameInput, FxKind, MoveIntent, PilotInput, ShipSpec, Vec2,
        VirusSpec, WeaponId, ARENA_H, ARENA_W, MAX_SHIPS,
    };
    use starsweep_content::VirusId;

    fn no_fire_input() -> FrameInput {
        FrameInput {
            pilots: [PilotInput {
                fire: false,
                ..PilotInput::default()
            }; MAX_SHIPS],
            paused: false,
        }
    }

    fn assert_finite_and_in_bounds(sandbox: &VirusSandbox) {
        let ship = sandbox
            .world()
            .ship(sandbox.ship_handle())
            .expect("preset ship remains addressable");
        assert!(ship.position.is_finite());
        assert!(ship.velocity.is_finite());
        assert!(ship.position.x >= ship.radius);
        assert!(ship.position.x <= ARENA_W - ship.radius);
        assert!(ship.position.y >= ARENA_H * 0.45);
        assert!(ship.position.y <= ARENA_H - ship.radius);

        if let Some(virus) = sandbox.world().virus(sandbox.virus_handle()) {
            assert!(virus.position.is_finite());
            assert!(virus.velocity.is_finite());
            assert!(virus.hit_points.is_finite());
            assert!(virus.shield.is_finite());
            assert!(virus.position.x >= virus.radius);
            assert!(virus.position.x <= ARENA_W - virus.radius);
            assert!(virus.position.y >= virus.radius);
            assert!(virus.position.y <= ARENA_H - virus.radius);
        }
    }

    #[test]
    fn missing_selection_fails_before_a_sandbox_can_be_observed() {
        assert!(matches!(
            VirusSandbox::new(None),
            Err(SandboxError::VirusNotSelected)
        ));
        assert!(matches!(
            VirusSandbox::with_seed(None, 17),
            Err(SandboxError::VirusNotSelected)
        ));
    }

    #[test]
    fn default_and_explicit_seeds_are_preserved_by_the_owned_world() {
        let default = VirusSandbox::new(Some(VirusId::Normal)).unwrap();
        assert_eq!(default.world().seed(), VIRUS_SANDBOX_DEFAULT_SEED);

        let explicit = VirusSandbox::with_seed(Some(VirusId::Spore), 0x1234_ABCD).unwrap();
        assert_eq!(explicit.world().seed(), 0x1234_ABCD);
    }

    #[test]
    fn preset_handles_resolve_to_the_selected_ship_and_virus() {
        let sandbox = VirusSandbox::new(Some(VirusId::Ghost)).unwrap();
        let ship = sandbox
            .world()
            .ship(sandbox.ship_handle())
            .expect("preset ship is spawned");
        let virus = sandbox
            .world()
            .virus(sandbox.virus_handle())
            .expect("demonstrated virus is spawned");

        assert_eq!(ship.id, sandbox.ship_handle());
        assert_eq!(virus.id, sandbox.virus_handle());
        assert_eq!(virus.kind, VirusId::Ghost);
        assert_eq!(sandbox.virus_id(), VirusId::Ghost);
    }

    #[test]
    fn preset_scene_respects_actor_bounds_and_keeps_a_clear_demo_gap() {
        let sandbox = VirusSandbox::new(Some(VirusId::Fast)).unwrap();
        let ship = sandbox.world().ship(sandbox.ship_handle()).unwrap();
        let virus = sandbox.world().virus(sandbox.virus_handle()).unwrap();

        assert!(ship.position.x >= ship.radius);
        assert!(ship.position.x <= ARENA_W - ship.radius);
        assert!(ship.position.y >= ARENA_H * 0.45);
        assert!(ship.position.y <= ARENA_H - ship.radius);
        assert!(virus.position.x >= virus.radius);
        assert!(virus.position.x <= ARENA_W - virus.radius);
        assert!(virus.position.y >= virus.radius);
        assert!(virus.position.y <= ARENA_H * 0.45);
        assert!((ship.position - virus.position).length() > ship.radius + virus.radius);
    }

    #[test]
    fn all_twenty_one_species_construct_and_advance_in_the_shared_engine() {
        assert_eq!(VirusId::ALL.len(), 21);
        for &species in VirusId::ALL {
            let mut sandbox = VirusSandbox::new(Some(species))
                .unwrap_or_else(|error| panic!("{species} setup failed: {error:?}"));
            assert_eq!(sandbox.virus_id(), species);
            assert!(sandbox.world().virus(sandbox.virus_handle()).is_some());

            for expected_tick in 1..=120 {
                let result = sandbox.step(no_fire_input());
                assert!(
                    result.simulated,
                    "{species} did not simulate tick {expected_tick}"
                );
                assert_eq!(result.tick, expected_tick, "{species} tick");
                assert_finite_and_in_bounds(&sandbox);
            }

            assert_eq!(sandbox.world().tick(), 120, "{species} engine tick");
        }
    }

    #[test]
    fn paused_frame_does_not_advance_or_mutate_the_world() {
        let mut sandbox = VirusSandbox::new(Some(VirusId::Fast)).unwrap();
        let hash_before = sandbox.world().state_hash();
        let ship_before = sandbox.world().ship(sandbox.ship_handle()).unwrap();
        let virus_before = sandbox.world().virus(sandbox.virus_handle()).unwrap();
        let paused = FrameInput {
            pilots: [PilotInput {
                movement: MoveIntent::Axis(Vec2::new(1.0, -1.0)),
                overdrive: true,
                ..PilotInput::default()
            }; MAX_SHIPS],
            paused: true,
        };

        let result = sandbox.step(paused);

        assert!(!result.simulated);
        assert_eq!(result.tick, 0);
        assert_eq!(sandbox.world().tick(), 0);
        assert_eq!(sandbox.world().state_hash(), hash_before);
        assert_eq!(
            sandbox.world().ship(sandbox.ship_handle()).unwrap(),
            ship_before
        );
        assert_eq!(
            sandbox.world().virus(sandbox.virus_handle()).unwrap(),
            virus_before
        );
    }

    #[test]
    fn world_mut_exposes_the_same_world_without_replacing_the_demo_handles() {
        let mut sandbox = VirusSandbox::new(Some(VirusId::Normal)).unwrap();
        let added: EntityId = sandbox
            .world_mut()
            .spawn_virus(VirusSpec::normal(
                VirusId::Slow,
                Vec2::new(ARENA_W * 0.25, ARENA_H * 0.2),
            ))
            .unwrap();

        assert_eq!(sandbox.world().virus(added).unwrap().kind, VirusId::Slow);
        assert!(sandbox.world().ship(sandbox.ship_handle()).is_some());
        assert!(sandbox.world().virus(sandbox.virus_handle()).is_some());
    }

    #[test]
    fn spore_demo_starts_its_authored_field_through_world_steps() {
        let mut sandbox = VirusSandbox::new(Some(VirusId::Spore)).unwrap();
        for _ in 0..32 {
            sandbox.step(no_fire_input());
        }

        assert_eq!(sandbox.world().spore_clouds().count(), 3);
        assert!(sandbox.world().virus(sandbox.virus_handle()).is_some());
    }

    #[test]
    fn close_fast_demo_emits_its_dash_ability() {
        let mut sandbox = VirusSandbox::new(Some(VirusId::Fast)).unwrap();
        let mut saw_dash = false;
        for _ in 0..28 {
            sandbox.step(no_fire_input());
            saw_dash |= sandbox
                .world()
                .fx_events()
                .iter()
                .any(|event| event.kind == FxKind::VirusDash);
        }

        assert!(
            saw_dash,
            "Fast should begin its telegraphed dash in the preset scene"
        );
        assert_finite_and_in_bounds(&sandbox);
    }

    #[test]
    fn summoner_demo_opens_its_gate_and_spawns_additional_viruses() {
        let mut sandbox = VirusSandbox::new(Some(VirusId::Summoner)).unwrap();
        let mut peak_living_viruses = 0;
        for _ in 0..80 {
            let result = sandbox.step(no_fire_input());
            peak_living_viruses = peak_living_viruses.max(result.living_viruses);
        }

        assert!(peak_living_viruses > 1);
        assert!(sandbox.world().virus(sandbox.virus_handle()).is_some());
        assert_finite_and_in_bounds(&sandbox);
    }

    #[test]
    fn preset_ship_keeps_the_authored_demo_health_and_fire_cadence() {
        let sandbox = VirusSandbox::new(Some(VirusId::Tadpole)).unwrap();
        let ship = sandbox.world().ship(sandbox.ship_handle()).unwrap();
        assert_eq!(ship.max_hit_points, 300.0);
        assert_eq!(ship.lives, ShipSpec::default().lives);
        assert!(ship.pilot);
    }

    #[test]
    fn configured_virus_sandbox_applies_rank_and_fusion_loadout() {
        let sandbox = VirusSandbox::with_config(SandboxConfig {
            seed: 0xEC0_0001,
            subject: SandboxSubject::Virus {
                species: VirusId::Spore,
                rank: EnemyRank::Elite,
            },
            loadout: SandboxLoadout {
                primary: WeaponId::W01Ricochet,
                support: Some(WeaponId::W16ChainLightning),
                evolved: [true, false],
            },
        })
        .unwrap();

        let virus = sandbox.world().virus(sandbox.virus_handle()).unwrap();
        assert_eq!(virus.kind, VirusId::Spore);
        assert_eq!(virus.rank, EnemyRank::Elite);
        assert_eq!(virus.max_hit_points, 120.0);
        assert_eq!(
            sandbox.world().weapon_loadout(sandbox.ship_handle()),
            Some([
                Some(WeaponId::W01Ricochet),
                Some(WeaponId::W16ChainLightning)
            ])
        );
    }

    #[test]
    fn configured_boss_sandbox_starts_in_each_requested_authored_phase() {
        for phase in 1..=3 {
            let sandbox = VirusSandbox::with_config(SandboxConfig {
                seed: 0xB055_0001,
                subject: SandboxSubject::Boss {
                    id: BossId::Apex01,
                    phase,
                },
                loadout: SandboxLoadout::default(),
            })
            .unwrap();

            let hud = sandbox.world().boss_hud(sandbox.virus_handle()).unwrap();
            assert_eq!(hud.boss, BossId::Apex01);
            assert_eq!(hud.phase as u8, phase);
            assert!(sandbox.world().tick() > 0);
        }
    }

    #[test]
    fn configured_sandbox_rejects_invalid_subject_and_weapon_pair() {
        let invalid_boss = VirusSandbox::with_config(SandboxConfig {
            seed: 1,
            subject: SandboxSubject::Boss {
                id: BossId::Apex01,
                phase: 4,
            },
            loadout: SandboxLoadout::default(),
        });
        assert!(matches!(
            invalid_boss,
            Err(SandboxError::BossPhaseUnavailable)
        ));

        let invalid_loadout = VirusSandbox::with_config(SandboxConfig {
            seed: 1,
            subject: SandboxSubject::Virus {
                species: VirusId::Normal,
                rank: EnemyRank::Normal,
            },
            loadout: SandboxLoadout {
                primary: WeaponId::W01Ricochet,
                support: Some(WeaponId::W01Ricochet),
                evolved: [false, false],
            },
        });
        assert!(matches!(invalid_loadout, Err(SandboxError::InvalidLoadout)));
    }
}
