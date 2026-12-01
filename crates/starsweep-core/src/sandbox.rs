//! A small, deterministic scene wrapper for demonstrating one virus at a time.
//!
//! The sandbox owns a regular [`SimWorld`] and delegates every frame to it. It
//! only supplies a stable ship/virus setup; all movement, combat, and abilities
//! remain in the simulation engine.

use crate::{
    EntityId, FrameInput, ShipSpec, SimWorld, SpawnError, TickResult, Vec2, VirusSpec, ARENA_H,
    ARENA_W,
};
use starsweep_content::VirusId;

/// Seed used when a sandbox is created without an explicit seed.
pub const VIRUS_SANDBOX_DEFAULT_SEED: u32 = 0x5357_4E44;

/// Why a virus demonstration scene could not be created.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SandboxError {
    /// No virus was selected for the single-virus demonstration.
    VirusNotSelected,
    /// The underlying simulation rejected one of the preset actors.
    Spawn(SpawnError),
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

impl VirusSandbox {
    /// Creates the preset scene with the default deterministic seed.
    ///
    /// Passing `None` returns [`SandboxError::VirusNotSelected`] before a world
    /// or any actors are created.
    pub fn new(virus_id: Option<VirusId>) -> Result<Self, SandboxError> {
        Self::build(virus_id, VIRUS_SANDBOX_DEFAULT_SEED)
    }

    /// Creates the preset scene with an explicit deterministic seed.
    pub fn with_seed(virus_id: Option<VirusId>, seed: u32) -> Result<Self, SandboxError> {
        Self::build(virus_id, seed)
    }

    fn build(virus_id: Option<VirusId>, seed: u32) -> Result<Self, SandboxError> {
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
    use super::{SandboxError, VirusSandbox, VIRUS_SANDBOX_DEFAULT_SEED};
    use crate::{
        EntityId, FrameInput, FxKind, MoveIntent, PilotInput, ShipSpec, Vec2, VirusSpec, ARENA_H,
        ARENA_W, MAX_SHIPS,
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
}
