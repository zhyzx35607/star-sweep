//! WebAssembly bindings and a fixed-layout renderer bridge for the Rust simulation.

mod studio;

use starsweep_ai::{
    AIPersonality, BattlefieldPerception, PilotDecision, SquadCommand, SquadCoordinator,
};
use starsweep_content::{boss_spec, WeaponId};
use starsweep_core::{
    BossAttackGeometry, BossAttackView, DirectorState, EnemyRank, FrameInput, FxKind, MoveIntent,
    PartEffect, PilotInput, RunMode, SandboxConfig, SandboxLoadout, SandboxSubject, ShipSpec,
    SimWorld, TickResult, Vec2, VirusSandbox, ARENA_H, ARENA_W, MAX_ENEMY_ORBS, MAX_FX_EVENTS,
    MAX_PROJECTILES, MAX_SHIPS,
};
use starsweep_economy::{
    achievement, AchievementGoal, EconomyCurve, SaveData, TechNode, UpgradeLevel, UpgradeTrack,
    ACHIEVEMENTS, ACHIEVEMENT_COUNT, CAMPAIGN_LEVELS,
};
use starsweep_replay::{Replay, ReplayFrame, ReplayProgression, ReplayShipSetup};
use starsweep_roguelike::{card_spec, CardId};
use wasm_bindgen::prelude::*;

pub use studio::{
    run_studio_sample, run_studio_scenario_sample, studio_element_count, studio_element_name,
    studio_element_reaction_matrix, studio_formation_count, studio_formation_id,
    studio_formation_name, studio_progression_curve, studio_reaction_name, studio_weapon_available,
    StudioSampleResult,
};

const HEADER_FLOATS: usize = 8;
const SHIP_FLOATS: usize = 8;
const VIRUS_FLOATS: usize = 10;
const MAX_RENDER_VIRUSES: usize = 512;
const MAX_AI_SHIPS: usize = MAX_SHIPS - 1;
const AI_SHIP_FLOATS: usize = 12;
const VIRUS_RENDER_START: usize = HEADER_FLOATS + SHIP_FLOATS;
const AI_SHIP_RENDER_START: usize = VIRUS_RENDER_START + MAX_RENDER_VIRUSES * VIRUS_FLOATS;
const RENDER_META_START: usize = AI_SHIP_RENDER_START + MAX_AI_SHIPS * AI_SHIP_FLOATS;
const RENDER_META_FLOATS: usize = 16;
const PROJECTILE_FLOATS: usize = 8;
const ENEMY_ORB_FLOATS: usize = 5;
const PROJECTILE_RENDER_START: usize = RENDER_META_START + RENDER_META_FLOATS;
const ENEMY_ORB_RENDER_START: usize = PROJECTILE_RENDER_START + MAX_PROJECTILES * PROJECTILE_FLOATS;
const MAX_RENDER_ATTACKS: usize = 128;
const BOSS_ATTACK_FLOATS: usize = 16;
const BOSS_ATTACK_RENDER_START: usize = ENEMY_ORB_RENDER_START + MAX_ENEMY_ORBS * ENEMY_ORB_FLOATS;
const MAX_RENDER_BOSSES: usize = 4;
const BOSS_FLOATS: usize = 10;
const BOSS_RENDER_START: usize = BOSS_ATTACK_RENDER_START + MAX_RENDER_ATTACKS * BOSS_ATTACK_FLOATS;
const MAX_RENDER_PARTS: usize = 16;
const BOSS_PART_FLOATS: usize = 9;
const BOSS_PART_RENDER_START: usize = BOSS_RENDER_START + MAX_RENDER_BOSSES * BOSS_FLOATS;
const MAX_RENDER_CLOUDS: usize = 48;
const CLOUD_FLOATS: usize = 4;
const CLOUD_RENDER_START: usize = BOSS_PART_RENDER_START + MAX_RENDER_PARTS * BOSS_PART_FLOATS;
const FX_FLOATS: usize = 5;
const FX_RENDER_START: usize = CLOUD_RENDER_START + MAX_RENDER_CLOUDS * CLOUD_FLOATS;
const RENDER_FLOATS: usize = FX_RENDER_START + MAX_FX_EVENTS * FX_FLOATS;
const NO_TARGETS: [Option<Vec2>; MAX_SHIPS] = [None; MAX_SHIPS];

const AI_PERSONALITIES: [AIPersonality; MAX_AI_SHIPS] = [
    AIPersonality::VANGUARD,
    AIPersonality::GUNSHIP,
    AIPersonality::SNIPER,
    AIPersonality::FLANKER,
    AIPersonality::GUARDIAN,
    AIPersonality::TACTICIAN,
    AIPersonality::GUNSHIP,
    AIPersonality::FLANKER,
    AIPersonality::SNIPER,
];

/// Returns the linear memory backing the packed render snapshot.
#[wasm_bindgen]
pub fn linear_memory() -> JsValue {
    wasm_bindgen::memory()
}

/// Owns the authoritative simulation and exposes packed render data without JSON serialization.
#[wasm_bindgen]
pub struct WasmGame {
    world: SimWorld,
    pilot: starsweep_core::EntityId,
    second_pilot: Option<starsweep_core::EntityId>,
    local_pilot_inputs: [Option<PilotInput>; 2],
    peer_ai_takeover: [bool; 2],
    render: Vec<f32>,
    coordinator: SquadCoordinator,
    perception: BattlefieldPerception,
    ai_decisions: Vec<PilotDecision>,
    personalities: [AIPersonality; MAX_AI_SHIPS],
    loadouts: [Option<ShipLoadout>; MAX_SHIPS],
    squad_size: u8,
    squad_configured: bool,
    ai_commander: bool,
    all_out_pending: bool,
    run_seed: u32,
    run_mode_code: u8,
    run_level: u16,
    run_mode: Option<RunMode>,
    save_data: SaveData,
    achievement_run: RunAchievementStats,
    achievement_last_tick: u64,
    run_reward_claimed: bool,
    run_start_tick: u64,
    encyclopedia_sandbox: bool,
    replay_progression_override: Option<ReplayProgression>,
    pointer: Vec2,
    pointer_active: bool,
    overdrive: bool,
    recording: Replay,
    recorded_input: FrameInput,
    draft_choice_for_replay: Option<u8>,
    replay_playback: Option<ReplayPlayback>,
    replay_error_tick: u64,
}

#[derive(Clone, Copy)]
struct ShipLoadout {
    primary: WeaponId,
    support: Option<WeaponId>,
    evolved: [bool; 2],
}

#[derive(Clone, Copy, Default)]
struct RunAchievementStats {
    weapon_mask: u32,
    boss_kills: u16,
    boss_parts: u16,
    boss_phase_mask: u8,
    element_reaction_mask: u8,
    overdrives: u16,
    fusion_triggered: bool,
}

struct ReplayPlayback {
    frames: Vec<ReplayFrame>,
    next_frame: usize,
    active_input: FrameInput,
    expected_checkpoint: Option<u64>,
    active_draft_choice: Option<u8>,
    error_tick: u64,
    keyframes: Vec<ReplayKeyframe>,
}

#[derive(Clone)]
struct ReplayKeyframe {
    tick: u64,
    world: SimWorld,
    next_frame: usize,
    active_input: FrameInput,
}

const REPLAY_KEYFRAME_INTERVAL: u64 = 300;
const MAX_REPLAY_KEYFRAMES: usize = 12;

#[wasm_bindgen]
impl WasmGame {
    #[wasm_bindgen(constructor)]
    pub fn new(seed: u32) -> Result<WasmGame, JsValue> {
        let mut world = SimWorld::new(seed);
        let save_data = SaveData::default();
        let pilot = world
            .spawn_ship(ShipSpec {
                main_power: save_data.main_power,
                main_rate: save_data.main_rate,
                wing_power: save_data.wing_power,
                wing_rate: save_data.wing_rate as u8,
                ..ShipSpec::default()
            })
            .map_err(|_| JsValue::from_str("unable to allocate player ship"))?;
        let mut game = Self {
            world,
            pilot,
            second_pilot: None,
            local_pilot_inputs: [None; 2],
            peer_ai_takeover: [false; 2],
            render: vec![0.0; RENDER_FLOATS],
            coordinator: SquadCoordinator::default(),
            perception: BattlefieldPerception::default(),
            ai_decisions: Vec::with_capacity(MAX_AI_SHIPS),
            personalities: AI_PERSONALITIES,
            loadouts: [None; MAX_SHIPS],
            squad_size: 1,
            squad_configured: false,
            ai_commander: false,
            all_out_pending: false,
            run_seed: seed,
            run_mode_code: 0,
            run_level: 1,
            run_mode: None,
            save_data,
            achievement_run: RunAchievementStats::default(),
            achievement_last_tick: 0,
            run_reward_claimed: false,
            run_start_tick: 0,
            encyclopedia_sandbox: false,
            replay_progression_override: None,
            pointer: Vec2::ZERO,
            pointer_active: false,
            overdrive: false,
            recording: Replay::new(0, 1, u64::from(seed)),
            recorded_input: FrameInput::IDLE,
            draft_choice_for_replay: None,
            replay_playback: None,
            replay_error_tick: 0,
        };
        game.refresh_render_data(game.world.state_hash(), &NO_TARGETS, None);
        Ok(game)
    }

    /// Restores the compact browser save before applying a run configuration.
    #[allow(clippy::too_many_arguments)]
    pub fn load_progression(
        &mut self,
        credits: &str,
        campaign_level: u16,
        main_power: u16,
        main_rate: u16,
        wing_power: u16,
        wing_rate: u16,
        tech_mask: u32,
        prestige: u8,
        star_core_shards: &str,
        campaign_completed: bool,
        achievements: &str,
        encyclopedia: &str,
    ) -> bool {
        if self.world.tick() != 0 || self.squad_configured || self.second_pilot.is_some() {
            return false;
        }
        let Ok(credits) = credits.parse::<u64>() else {
            return false;
        };
        let Ok(star_core_shards) = star_core_shards.parse::<u64>() else {
            return false;
        };
        let Ok(achievements) = achievements.parse::<u64>() else {
            return false;
        };
        let Ok(encyclopedia) = encyclopedia.parse::<u64>() else {
            return false;
        };
        self.save_data.restore_progression(
            credits,
            campaign_level,
            main_power,
            main_rate,
            wing_power,
            wing_rate,
            tech_mask,
            prestige,
            star_core_shards,
            campaign_completed,
            achievements,
            encyclopedia,
        );
        self.sync_recording_setup();
        true
    }

    pub fn credits(&self) -> String {
        self.save_data.credits.to_string()
    }

    pub fn campaign_level(&self) -> u16 {
        self.save_data.campaign_level
    }

    pub fn main_power_level(&self) -> u16 {
        self.save_data.main_power
    }

    pub fn main_rate_level(&self) -> u16 {
        self.save_data.main_rate
    }

    pub fn wing_power_level(&self) -> u16 {
        self.save_data.wing_power
    }

    pub fn wing_rate_level(&self) -> u16 {
        self.save_data.wing_rate
    }

    /// Upgrade indices are main power, main rate, wing power, and wing rate.
    pub fn upgrade_cost(&self, index: u8) -> String {
        let Some(track) = upgrade_track(index) else {
            return String::from("0");
        };
        EconomyCurve::default()
            .upgrade_cost(track, self.upgrade_level(index))
            .map_or_else(|| String::from("0"), |cost| cost.to_string())
    }

    pub fn upgrade_level(&self, index: u8) -> u16 {
        match index {
            0 => self.save_data.main_power,
            1 => self.save_data.main_rate,
            2 => self.save_data.wing_power,
            3 => self.save_data.wing_rate,
            _ => 0,
        }
    }

    pub fn purchase_upgrade(&mut self, index: u8) -> bool {
        if self.world.tick() != 0 {
            return false;
        }
        let Some(level) = upgrade_level(index) else {
            return false;
        };
        EconomyCurve::default()
            .purchase_upgrade(&mut self.save_data, level)
            .map(|_| self.sync_recording_setup())
            .is_ok()
    }

    pub fn tech_count(&self) -> u8 {
        TechNode::ALL.len() as u8
    }

    pub fn tech_cost(&self, index: u8) -> u32 {
        TechNode::ALL
            .get(usize::from(index))
            .map_or(0, |node| node.cost().min(u64::from(u32::MAX)) as u32)
    }

    pub fn tech_unlocked(&self, index: u8) -> bool {
        TechNode::ALL
            .get(usize::from(index))
            .is_some_and(|node| self.save_data.meta.is_unlocked(*node))
    }

    pub fn purchase_tech(&mut self, index: u8) -> bool {
        if self.world.tick() != 0 {
            return false;
        }
        let Some(node) = TechNode::ALL.get(usize::from(index)).copied() else {
            return false;
        };
        self.save_data
            .purchase_tech(node)
            .map(|_| self.sync_recording_setup())
            .is_ok()
    }

    pub fn tech_mask(&self) -> u32 {
        self.save_data.tech_mask()
    }

    pub fn prestige(&self) -> u8 {
        self.save_data.meta.prestige
    }

    pub fn star_core_shards(&self) -> String {
        self.save_data.meta.star_core_shards.to_string()
    }

    pub fn campaign_completed(&self) -> bool {
        self.save_data.meta.campaign_completed
    }

    /// Returns whether the current campaign sortie has claimed its clear reward.
    pub fn campaign_level_cleared(&self) -> bool {
        self.run_reward_claimed && matches!(self.run_mode, Some(RunMode::Campaign { .. }))
    }

    pub fn achievements(&self) -> String {
        self.save_data.achievements.to_string()
    }

    pub fn achievement_count(&self) -> u8 {
        ACHIEVEMENT_COUNT as u8
    }

    pub fn achievement_title(&self, index: u8) -> String {
        achievement(index).map_or_else(String::new, |entry| entry.title.to_owned())
    }

    pub fn achievement_description(&self, index: u8) -> String {
        achievement(index).map_or_else(String::new, |entry| entry.description.to_owned())
    }

    pub fn achievement_category(&self, index: u8) -> String {
        achievement(index).map_or_else(String::new, |entry| entry.category.name().to_owned())
    }

    pub fn achievement_shard_reward(&self, index: u8) -> u16 {
        achievement(index).map_or(0, |entry| entry.star_shards)
    }

    pub fn achievement_unlocked(&self, index: u8) -> bool {
        self.save_data.has_achievement(index)
    }

    pub fn encyclopedia(&self) -> String {
        self.save_data.encyclopedia.to_string()
    }

    pub fn last_offline_claim_ms(&self) -> String {
        self.save_data.last_offline_claim_ms.to_string()
    }

    pub fn load_offline_claim_timestamp(&mut self, timestamp_ms: &str) -> bool {
        if self.world.tick() != 0 || self.squad_configured {
            return false;
        }
        let Ok(timestamp_ms) = timestamp_ms.parse::<u64>() else {
            return false;
        };
        self.save_data.last_offline_claim_ms = timestamp_ms;
        true
    }

    pub fn claim_offline_earnings(&mut self, now_ms: &str) -> String {
        let Ok(now_ms) = now_ms.parse::<u64>() else {
            return String::from("0");
        };
        let hourly = EconomyCurve::default()
            .level_income(self.save_data.campaign_level)
            .saturating_add(self.save_data.meta.effects().daily_reward_credits);
        self.save_data
            .claim_offline_earnings(now_ms, hourly, 8 * 3_600_000)
            .to_string()
    }

    pub fn ascend(&mut self) -> bool {
        if self.world.tick() != 0 || self.save_data.meta.ascend().is_err() {
            return false;
        }
        let _ = self.save_data.unlock_achievement(18);
        true
    }

    pub fn set_pointer(&mut self, x: f32, y: f32, active: bool) {
        if x.is_finite() && y.is_finite() {
            self.pointer = Vec2::new(x.clamp(0.0, 450.0), y.clamp(0.0, 800.0));
            self.pointer_active = active;
        }
    }

    /// Enables a second human-controlled ship before the first tick. Set this before
    /// `set_squad_size`; the squad size then includes both human pilots.
    pub fn enable_local_coop(&mut self) -> bool {
        if self.second_pilot.is_some() {
            return true;
        }
        if self.world.tick() != 0
            || self.squad_configured
            || self.squad_size != 1
            || self.ai_commander
        {
            return false;
        }
        let spec = self.progression_ship_spec(Vec2::new(ARENA_W * 0.36, ARENA_H * 0.82), true);
        let Ok(second_pilot) = self.world.spawn_ship(spec) else {
            return false;
        };
        self.second_pilot = Some(second_pilot);
        self.local_pilot_inputs = [None; 2];
        self.recording.setup.human_pilot_mask |= 1 << 1;
        self.refresh_render_data(self.world.state_hash(), &NO_TARGETS, None);
        true
    }

    /// Buffers a local or lockstep pilot command for slot 0 or 1.
    /// Movement kind is 0=hold, 1=normalized axis, or 2=arena pointer.
    /// Axis values are clamped to unit length; pointer coordinates must be in the arena.
    pub fn set_local_pilot_input(
        &mut self,
        slot: u8,
        movement_kind: u8,
        x: f32,
        y: f32,
        fire: bool,
        overdrive: bool,
    ) -> bool {
        if self.second_pilot.is_none()
            || self.replay_playback.is_some()
            || slot > 1
            || slot == 0 && self.peer_ai_takeover[0]
            || slot == 1 && self.peer_ai_takeover[1]
            || !x.is_finite()
            || !y.is_finite()
        {
            return false;
        }
        let movement = match movement_kind {
            0 => MoveIntent::Hold,
            1 => MoveIntent::Axis(
                Vec2::new(x.clamp(-1.0, 1.0), y.clamp(-1.0, 1.0)).clamp_length(1.0),
            ),
            2 if (0.0..=ARENA_W).contains(&x) && (0.0..=ARENA_H).contains(&y) => {
                MoveIntent::Pointer(Vec2::new(x, y))
            }
            _ => return false,
        };
        self.local_pilot_inputs[usize::from(slot)] = Some(PilotInput {
            movement,
            fire,
            overdrive,
        });
        true
    }

    pub fn local_coop_enabled(&self) -> bool {
        self.second_pilot.is_some()
    }

    pub fn set_overdrive(&mut self, active: bool) {
        self.overdrive = active;
    }

    /// Replaces the initial manual world with a director-backed campaign or challenge.
    /// Mode codes are campaign, endless, boss rush, and daily challenge in that order.
    pub fn set_run_mode(&mut self, mode: u8, level: u16, seed: u32, daily_seed: u64) -> bool {
        if self.world.tick() != 0
            || self.squad_configured
            || self.second_pilot.is_some()
            || mode > 3
        {
            return false;
        }
        let run_mode = match mode {
            0 if (1..=300).contains(&level) => RunMode::Campaign {
                level: u32::from(level),
            },
            0 => return false,
            1 => RunMode::Endless {
                tier: u32::from(level.max(1)),
                ascension: 0,
            },
            2 => RunMode::BossRush {
                difficulty: level.clamp(1, u16::from(u8::MAX)) as u8,
            },
            3 => RunMode::DailyChallenge {
                date_seed: daily_seed,
            },
            _ => return false,
        };
        let Some(mut world) = SimWorld::with_run_mode(seed, run_mode) else {
            return false;
        };
        let pilot_spec = self.progression_ship_spec(Vec2::new(ARENA_W * 0.5, ARENA_H * 0.82), true);
        let Ok(pilot) = world.spawn_ship(pilot_spec) else {
            return false;
        };
        self.world = world;
        self.clear_ai_buffers();
        self.pilot = pilot;
        self.run_seed = seed;
        self.run_mode_code = mode;
        self.run_mode = Some(run_mode);
        self.achievement_run = RunAchievementStats::default();
        self.achievement_last_tick = 0;
        self.run_reward_claimed = false;
        self.run_start_tick = 0;
        self.replay_progression_override = None;
        self.run_level = match run_mode {
            RunMode::Campaign { level } => level as u16,
            RunMode::Endless { tier, .. } => (301_u32 + tier.saturating_sub(1) * 25) as u16,
            RunMode::DailyChallenge { date_seed } => (date_seed % 300 + 1) as u16,
            RunMode::BossRush { .. } => 300,
        };
        self.squad_size = 1;
        self.second_pilot = None;
        self.local_pilot_inputs = [None; 2];
        self.loadouts = [None; MAX_SHIPS];
        self.personalities = AI_PERSONALITIES;
        self.recording = Replay::new(mode, self.run_level, u64::from(seed));
        self.recording.setup.run_parameter = run_parameter(run_mode);
        self.sync_recording_setup();
        self.recorded_input = FrameInput::IDLE;
        self.draft_choice_for_replay = None;
        self.replay_playback = None;
        self.replay_error_tick = 0;
        self.refresh_render_data(self.world.state_hash(), &NO_TARGETS, None);
        true
    }

    /// Starts a user-authored Studio wave or a selected Boss debut in the same SimWorld runtime.
    /// `scenario` is 1 for a custom wave or 2 for a Boss encounter, matching the Studio worker.
    #[allow(clippy::too_many_arguments)]
    pub fn start_studio_scenario(
        &mut self,
        scenario: u8,
        level: u16,
        seed: u32,
        boss_index: u8,
        virus_roster: Vec<u8>,
        enemy_count: u8,
        tier: u8,
        formation_index: u8,
        weapon_index: u8,
    ) -> bool {
        const CUSTOM_WAVE: u8 = 1;
        const BOSS_ENCOUNTER: u8 = 2;
        if self.world.tick() != 0
            || !self.squad_configured
            || !(1..=10).contains(&self.squad_size)
            || !matches!(scenario, CUSTOM_WAVE | BOSS_ENCOUNTER)
            || !(1..=300).contains(&level)
        {
            return false;
        }

        let Some(selected_weapon) = WeaponId::ALL.get(usize::from(weapon_index)).copied() else {
            return false;
        };
        let target_boss = if scenario == BOSS_ENCOUNTER {
            let Some(boss) = starsweep_content::BossId::ALL
                .get(usize::from(boss_index))
                .copied()
            else {
                return false;
            };
            let Some(spec) = boss_spec(boss) else {
                return false;
            };
            if !(1..=3).contains(&tier) {
                return false;
            }
            Some((
                boss,
                spec.unlock_level.saturating_add(u16::from(tier - 1) * 100),
            ))
        } else {
            if !(1..=20).contains(&tier)
                || usize::from(boss_index) >= starsweep_content::BossId::ALL.len()
            {
                return false;
            }
            None
        };
        let run_level = target_boss.map_or(level, |(_, boss_level)| boss_level);
        if !studio_weapon_available(weapon_index, level, scenario, boss_index, tier) {
            return false;
        }

        let mode = target_boss.map(|(_, boss_level)| RunMode::Campaign {
            level: u32::from(boss_level),
        });
        let mut world = if let Some(mode) = mode {
            let Some(world) = SimWorld::with_run_mode(seed, mode) else {
                return false;
            };
            world
        } else {
            SimWorld::new(seed)
        };

        let old_loadouts = self.loadouts;
        let old_personalities = self.personalities;
        let ai_commander = self.ai_commander;
        let mut replay_setup = self.recording.setup;
        let old_replay_ships = replay_setup.ships;
        replay_setup.configured_ship_mask = 0;
        replay_setup.ships = [ReplayShipSetup::default(); MAX_SHIPS];
        let squad_size = self.squad_size;
        let mut new_loadouts = [None; MAX_SHIPS];
        let mut pilot = None;
        for slot in 0..squad_size {
            let wing_slot = usize::from(slot.saturating_sub(1));
            let wing_count = usize::from(squad_size.saturating_sub(1));
            let spread = wing_slot as f32 - (wing_count.saturating_sub(1) as f32 * 0.5);
            let position = if slot == 0 {
                Vec2::new(225.0, 660.0)
            } else {
                Vec2::new(225.0 + spread * 38.0, 708.0)
            };
            let Ok(ship) = world.spawn_ship(self.progression_ship_spec(position, slot == 0)) else {
                return false;
            };
            if slot == 0 {
                pilot = Some(ship);
            }
            let loadout = if slot == 0 {
                ShipLoadout {
                    primary: selected_weapon,
                    support: None,
                    evolved: [false; 2],
                }
            } else {
                old_loadouts[usize::from(slot)].unwrap_or(ShipLoadout {
                    primary: selected_weapon,
                    support: None,
                    evolved: [false; 2],
                })
            };
            if !world.configure_weapon_loadout(
                ship,
                loadout.primary,
                loadout.support,
                loadout.evolved,
            ) {
                return false;
            }
            new_loadouts[usize::from(slot)] = Some(loadout);
            replay_setup.configured_ship_mask |= 1 << slot;
            replay_setup.ships[usize::from(slot)] = ReplayShipSetup {
                primary_weapon: loadout.primary as u8,
                support_weapon: loadout.support.map_or(u8::MAX, |weapon| weapon as u8),
                evolutions: u8::from(loadout.evolved[0]) | (u8::from(loadout.evolved[1]) << 1),
                personality: if slot == 0 {
                    u8::MAX
                } else {
                    old_replay_ships[usize::from(slot)].personality
                },
            };
        }
        let Some(pilot) = pilot else {
            return false;
        };

        if scenario == CUSTOM_WAVE
            && studio::spawn_studio_custom_wave(
                &mut world,
                &virus_roster,
                enemy_count,
                tier,
                formation_index,
            )
            .is_err()
        {
            return false;
        }

        self.world = world;
        self.clear_ai_buffers();
        self.pilot = pilot;
        self.second_pilot = None;
        self.local_pilot_inputs = [None; 2];
        self.peer_ai_takeover = [false, false];
        self.loadouts = new_loadouts;
        self.coordinator = SquadCoordinator::default();
        self.personalities = old_personalities;
        self.ai_commander = ai_commander;
        self.all_out_pending = false;
        self.run_seed = seed;
        self.run_mode_code = 0;
        self.run_level = run_level;
        self.run_mode = mode;
        self.squad_size = squad_size;
        self.squad_configured = true;
        self.achievement_run = RunAchievementStats::default();
        self.achievement_last_tick = 0;
        self.run_reward_claimed = true;
        self.run_start_tick = 0;
        self.encyclopedia_sandbox = false;
        self.replay_progression_override = None;
        self.pointer = Vec2::new(ARENA_W * 0.5, ARENA_H * 0.82);
        self.pointer_active = true;
        self.overdrive = false;
        self.recording = Replay::new(0, run_level, u64::from(seed));
        replay_setup.squad_size = squad_size;
        replay_setup.human_pilot_mask = 1;
        replay_setup.run_parameter = mode.map_or(0, run_parameter);
        self.recording.setup = replay_setup;
        self.sync_recording_setup();
        self.recorded_input = FrameInput::IDLE;
        self.draft_choice_for_replay = None;
        self.replay_playback = None;
        self.replay_error_tick = 0;
        self.refresh_render_data(self.world.state_hash(), &NO_TARGETS, None);
        true
    }

    /// Sets total squad size (including human pilots) before the first simulation tick.
    pub fn set_squad_size(&mut self, squad_size: u8) -> bool {
        let minimum_size = if self.second_pilot.is_some() { 2 } else { 1 };
        if !(minimum_size..=MAX_SHIPS as u8).contains(&squad_size) || self.world.tick() != 0 {
            return false;
        }
        if self.squad_configured {
            return self.squad_size == squad_size;
        }

        let human_pilots = 1 + usize::from(self.second_pilot.is_some());
        let wingmen = usize::from(squad_size).saturating_sub(human_pilots);
        for wing_index in 0..wingmen {
            let spread = wing_index as f32 - (wingmen.saturating_sub(1) as f32 * 0.5);
            let spec = self.progression_ship_spec(Vec2::new(225.0 + spread * 38.0, 708.0), false);
            if self.world.spawn_ship(spec).is_err() {
                return false;
            }
        }
        self.squad_size = squad_size;
        self.squad_configured = true;
        self.recording.setup.squad_size = squad_size;
        self.recording.setup.human_pilot_mask = 1 | (u16::from(self.second_pilot.is_some()) << 1);
        self.refresh_render_data(self.world.state_hash(), &NO_TARGETS, None);
        true
    }

    /// Configures one ship's primary/support weapons and AI personality before combat begins.
    /// A support index of 255 means that the support slot is empty.
    pub fn configure_ship(
        &mut self,
        slot: u8,
        primary_weapon: u8,
        support_weapon: u8,
        primary_evolved: bool,
        support_evolved: bool,
        personality: u8,
    ) -> bool {
        if self.world.tick() != 0 || slot >= self.squad_size {
            return false;
        }
        let ai_personality_index = self.ai_personality_index(slot);
        let profile = if ai_personality_index.is_some() {
            personality_profile(personality)
        } else {
            Some(AIPersonality::default())
        };
        let Some(profile) = profile else {
            return false;
        };
        let Some(primary) = WeaponId::ALL.get(usize::from(primary_weapon)).copied() else {
            return false;
        };
        let support = if support_weapon == u8::MAX {
            None
        } else {
            let Some(weapon) = WeaponId::ALL.get(usize::from(support_weapon)).copied() else {
                return false;
            };
            Some(weapon)
        };
        let Some(ship) = self.world.ship_id_at(usize::from(slot)) else {
            return false;
        };
        if !self.world.configure_weapon_loadout(
            ship,
            primary,
            support,
            [primary_evolved, support_evolved],
        ) {
            return false;
        }
        if let Some(index) = ai_personality_index {
            self.personalities[index] = profile;
        }
        self.loadouts[usize::from(slot)] = Some(ShipLoadout {
            primary,
            support,
            evolved: [primary_evolved, support_evolved],
        });
        let setup = &mut self.recording.setup;
        setup.configured_ship_mask |= 1 << slot;
        setup.ships[usize::from(slot)] = ReplayShipSetup {
            primary_weapon,
            support_weapon,
            evolutions: u8::from(primary_evolved) | (u8::from(support_evolved) << 1),
            personality: if ai_personality_index.is_some() {
                personality
            } else {
                u8::MAX
            },
        };
        self.sync_recording_setup();
        true
    }

    /// Sets one of the live squad commands. Codes follow Free Hunt, Focus Fire, Spread, Escort, All-Out.
    pub fn set_squad_command(&mut self, command: u8) -> bool {
        let Some(command) = squad_command(command) else {
            return false;
        };
        self.coordinator.issue(command);
        self.all_out_pending = command == SquadCommand::AllOutOverdrive;
        self.render[5] = f32::from(command_code(command));
        true
    }

    /// Lets the tactical planner fly the lead ship while the player issues squad commands.
    /// Configure this before the first simulation tick. AI Commander cannot share the lead
    /// cockpit with local co-op because both modes assign control of pilot slot zero.
    pub fn set_ai_commander(&mut self, enabled: bool) -> bool {
        if self.world.tick() != 0 || self.second_pilot.is_some() {
            return false;
        }
        self.ai_commander = enabled;
        true
    }

    pub fn ai_commander_enabled(&self) -> bool {
        self.ai_commander
    }

    /// Hands a disconnected remote second pilot to the tactical planner.
    /// The ship remains a replay-recorded human slot so deterministic replays
    /// reproduce the exact AI takeover inputs from the recorded frames.
    pub fn set_peer_ai_takeover(&mut self, slot: u8, enabled: bool) -> bool {
        if slot > 1 || slot == 1 && self.second_pilot.is_none() || self.ai_commander {
            return false;
        }
        let slot = usize::from(slot);
        self.peer_ai_takeover[slot] = enabled;
        self.local_pilot_inputs[slot] = None;
        true
    }

    pub fn step(&mut self) -> u64 {
        if self.encyclopedia_sandbox {
            let (input, targets) = self.live_input();
            self.world.step(input);
            let state_hash = self.world.state_hash();
            self.all_out_pending = false;
            self.refresh_render_data(state_hash, &targets, Some(self.perception.ships.len()));
            return state_hash;
        }

        let replaying = self.replay_playback.is_some();
        let (input, targets, draft_choice, perception_ship_count) = if replaying {
            let tick = self.world.tick().saturating_add(1);
            let playback = self.replay_playback.as_mut().expect("playback was checked");
            playback.expected_checkpoint = None;
            playback.active_draft_choice = None;
            while let Some(frame) = playback.frames.get(playback.next_frame) {
                if frame.tick > tick {
                    break;
                }
                if frame.tick == tick {
                    playback.active_input = frame.input;
                    playback.expected_checkpoint = frame.checkpoint;
                    playback.active_draft_choice = frame.roguelike_choice;
                }
                playback.next_frame += 1;
            }
            (
                playback.active_input,
                NO_TARGETS,
                playback.active_draft_choice,
                None,
            )
        } else {
            let (input, targets) = self.live_input();
            (input, targets, None, Some(self.perception.ships.len()))
        };
        let tick_result = self.world.step(input);
        self.award_campaign_clear(tick_result);
        if !replaying && tick_result.simulated && self.run_mode.is_some() {
            self.update_achievement_progress();
        }
        self.all_out_pending = false;
        let mut state_hash = self.world.state_hash();
        if replaying {
            if self
                .replay_playback
                .as_ref()
                .and_then(|playback| playback.expected_checkpoint)
                .is_some_and(|expected| expected != state_hash)
            {
                if let Some(playback) = self.replay_playback.as_mut() {
                    if playback.error_tick == 0 {
                        playback.error_tick = self.world.tick();
                    }
                }
            }
            if let Some(choice) = draft_choice {
                let Some(card) = CardId::ALL.get(usize::from(choice)).copied() else {
                    if let Some(playback) = self.replay_playback.as_mut() {
                        if playback.error_tick == 0 {
                            playback.error_tick = self.world.tick();
                        }
                    }
                    return state_hash;
                };
                let offered = self
                    .world
                    .roguelike_draft_offers()
                    .is_some_and(|offers| offers.contains(&card));
                if !offered {
                    if let Some(playback) = self.replay_playback.as_mut() {
                        if playback.error_tick == 0 {
                            playback.error_tick = self.world.tick();
                        }
                    }
                } else {
                    let _ = self.world.choose_roguelike_card(card);
                    state_hash = self.world.state_hash();
                }
            }
        } else {
            self.recorded_input = input;
            let _ = self.recording.record_with_choice(
                self.world.tick(),
                input,
                state_hash,
                self.draft_choice_for_replay.take(),
            );
        }
        if replaying && self.world.tick() % REPLAY_KEYFRAME_INTERVAL == 0 {
            if let Some(playback) = self.replay_playback.as_mut() {
                if playback.error_tick == 0
                    && !playback
                        .keyframes
                        .iter()
                        .any(|keyframe| keyframe.tick == self.world.tick())
                {
                    playback.keyframes.push(ReplayKeyframe {
                        tick: self.world.tick(),
                        world: self.world.clone(),
                        next_frame: playback.next_frame,
                        active_input: playback.active_input,
                    });
                    playback.keyframes.sort_by_key(|keyframe| keyframe.tick);
                    while playback.keyframes.len() > MAX_REPLAY_KEYFRAMES {
                        playback.keyframes.remove(1);
                    }
                }
            }
        }
        self.refresh_render_data(state_hash, &targets, perception_ship_count);
        state_hash
    }

    fn progression_ship_spec(&self, position: Vec2, pilot: bool) -> ShipSpec {
        let progression = self
            .replay_progression_override
            .unwrap_or(ReplayProgression {
                main_power: self.save_data.main_power,
                main_rate: self.save_data.main_rate,
                wing_power: self.save_data.wing_power,
                wing_rate: self.save_data.wing_rate,
            });
        ShipSpec {
            position,
            main_power: progression.main_power,
            main_rate: progression.main_rate,
            wing_power: progression.wing_power,
            wing_rate: progression.wing_rate as u8,
            pilot,
            ..ShipSpec::default()
        }
    }

    fn award_campaign_clear(&mut self, result: TickResult) {
        if self.run_reward_claimed
            || !result.simulated
            || !matches!(self.run_mode, Some(RunMode::Campaign { .. }))
        {
            return;
        }
        let Some(director_state) = self.world.director_state() else {
            return;
        };
        if !campaign_level_is_cleared(result.living_viruses, director_state) {
            return;
        }

        let level = self.run_level.clamp(1, CAMPAIGN_LEVELS);
        let combo_rank = self.world.combo_rank(self.pilot).unwrap_or_default().min(6);
        let combo_permille = 1_000 + u16::from(combo_rank) * 100;
        let elapsed_ticks = self.world.tick().saturating_sub(self.run_start_tick);
        let time_permille = if elapsed_ticks <= 4_500 {
            1_000
        } else if elapsed_ticks <= 7_200 {
            850
        } else {
            700
        };
        let health_permille = self.world.ship(self.pilot).map_or(0, |ship| {
            (ship.hit_points / ship.max_hit_points.max(1.0) * 1_000.0).clamp(0.0, 1_000.0) as u16
        });
        let lives_permille = self.world.ship(self.pilot).map_or(0, |ship| {
            if ship.lives >= 3 {
                1_000
            } else if ship.lives >= 1 {
                700
            } else {
                0
            }
        });
        let medal_permille = time_permille.min(health_permille).min(lives_permille);
        let reward = EconomyCurve::default().reward_with_meta(
            level,
            1_000,
            combo_permille,
            medal_permille,
            self.save_data.meta.effects(),
        );
        self.save_data.apply_reward(reward);
        self.save_data.campaign_level = self
            .save_data
            .campaign_level
            .max(level.saturating_add(1).min(CAMPAIGN_LEVELS));
        if level == CAMPAIGN_LEVELS {
            self.save_data.meta.campaign_completed = true;
        }
        self.run_reward_claimed = true;
    }

    fn update_achievement_progress(&mut self) {
        if self.world.tick() == self.achievement_last_tick {
            return;
        }
        self.achievement_last_tick = self.world.tick();
        for event in self.world.fx_events() {
            match event.kind {
                FxKind::Fire if event.weapon_id < 18 => {
                    self.achievement_run.weapon_mask |= 1_u32 << event.weapon_id;
                    if fusion_trigger_matches(&self.loadouts, event.variant, event.weapon_id) {
                        self.achievement_run.fusion_triggered = true;
                    }
                }
                FxKind::BossFinisher if event.variant == 1 => {
                    self.achievement_run.boss_kills =
                        self.achievement_run.boss_kills.saturating_add(1);
                }
                FxKind::BossPartBroken => {
                    self.achievement_run.boss_parts =
                        self.achievement_run.boss_parts.saturating_add(1);
                }
                FxKind::BossPhaseChanged if event.variant == 2 || event.variant == 3 => {
                    self.achievement_run.boss_phase_mask |= 1_u8 << event.variant;
                }
                FxKind::Reaction if event.variant < 6 => {
                    self.achievement_run.element_reaction_mask |= 1_u8 << event.variant;
                }
                // Explicit activation emits the exact unit marker. Nuke and
                // capture effects also use Overdrive FX with radius/charge
                // magnitudes and must not count as another activation.
                FxKind::Overdrive if event.magnitude.to_bits() == 1.0_f32.to_bits() => {
                    self.achievement_run.overdrives =
                        self.achievement_run.overdrives.saturating_add(1);
                }
                _ => {}
            }
        }

        for entry in ACHIEVEMENTS {
            if !self.save_data.has_achievement(entry.id) && self.achievement_goal_met(entry.goal) {
                let _ = self.save_data.unlock_achievement(entry.id);
            }
        }
    }

    fn achievement_goal_met(&self, goal: AchievementGoal) -> bool {
        let tick = self.world.tick();
        let campaign_clear =
            self.run_reward_claimed && matches!(self.run_mode, Some(RunMode::Campaign { .. }));
        let ship = self.world.ship(self.pilot);
        match goal {
            AchievementGoal::FirstSortie => tick > self.run_start_tick,
            AchievementGoal::CampaignClear(level) => campaign_clear && self.run_level >= level,
            AchievementGoal::Prestige => self.save_data.meta.prestige > 0,
            AchievementGoal::BossKills(count) => self.achievement_run.boss_kills >= count,
            AchievementGoal::BossParts(count) => self.achievement_run.boss_parts >= count,
            AchievementGoal::BossPhase(phase) => {
                phase < 8 && self.achievement_run.boss_phase_mask & (1_u8 << phase) != 0
            }
            AchievementGoal::SurvivalTicks(ticks) => {
                tick.saturating_sub(self.run_start_tick) >= ticks
            }
            AchievementGoal::LivesAtCampaignClear(lives) => {
                campaign_clear && ship.is_some_and(|pilot| pilot.lives >= lives)
            }
            AchievementGoal::WeaponFired(weapon) => {
                weapon < 18 && self.achievement_run.weapon_mask & (1_u32 << weapon) != 0
            }
            AchievementGoal::AllWeaponsFired => {
                (20..=37).all(|id| self.save_data.has_achievement(id))
            }
            AchievementGoal::FusionTriggered => self.achievement_run.fusion_triggered,
            AchievementGoal::ElementReaction(reaction) => {
                reaction < 8 && self.achievement_run.element_reaction_mask & (1_u8 << reaction) != 0
            }
            AchievementGoal::ShotsFired(count) => self.world.shots_fired() >= count,
            AchievementGoal::Eliminations(count) => self.world.eliminations() >= count,
            AchievementGoal::Grazes(count) => {
                self.world.grazes(self.pilot).unwrap_or_default() >= count
            }
            AchievementGoal::ComboRank(rank) => {
                self.world.combo_rank(self.pilot).unwrap_or_default() >= rank
            }
            AchievementGoal::Overdrives(count) => self.achievement_run.overdrives >= count,
            AchievementGoal::SquadSize(count) => {
                tick > self.run_start_tick && self.squad_configured && self.squad_size >= count
            }
            AchievementGoal::FullHullCampaignClear => {
                campaign_clear && ship.is_some_and(|pilot| pilot.hit_points >= pilot.max_hit_points)
            }
        }
    }

    fn live_input(&mut self) -> (FrameInput, [Option<Vec2>; MAX_SHIPS]) {
        self.perception.capture_into(&self.world);
        let commander_pilot_id = self.ai_commander.then_some(u32::from(self.pilot.index));
        let takeover_pilot_ids = [
            self.peer_ai_takeover[0].then_some(u32::from(self.pilot.index)),
            self.peer_ai_takeover[1]
                .then(|| self.second_pilot.map(|pilot| u32::from(pilot.index)))
                .flatten(),
        ];
        for pilot_id in [
            commander_pilot_id,
            takeover_pilot_ids[0],
            takeover_pilot_ids[1],
        ]
        .into_iter()
        .flatten()
        {
            if let Some(pilot) = self
                .perception
                .ships
                .iter_mut()
                .find(|ship| ship.id == pilot_id)
            {
                pilot.pilot = false;
            }
        }
        self.coordinator.plan_into(
            &self.perception,
            &self.personalities,
            &mut self.ai_decisions,
        );
        let mut input = FrameInput::IDLE;
        let mut targets = NO_TARGETS;
        if !self.peer_ai_takeover[0] {
            if let Some(pilot) = self.world.ship(self.pilot) {
                let default_input = PilotInput {
                    movement: if self.pointer_active {
                        MoveIntent::Pointer(self.pointer)
                    } else {
                        MoveIntent::Hold
                    },
                    fire: true,
                    overdrive: self.overdrive || self.all_out_pending,
                };
                let mut pilot_input = self.local_pilot_inputs[0].unwrap_or(default_input);
                pilot_input.overdrive |= self.all_out_pending;
                input.pilots[pilot.id.index()] = pilot_input;
            }
        }
        if !self.peer_ai_takeover[1] {
            if let Some(second_pilot) = self.second_pilot.and_then(|id| self.world.ship(id)) {
                let mut second_input = self.local_pilot_inputs[1].unwrap_or(PilotInput::IDLE);
                second_input.overdrive |= self.all_out_pending;
                input.pilots[second_pilot.id.index()] = second_input;
            }
        }
        for (ship, decision) in self
            .perception
            .ships
            .iter()
            .filter(|ship| !ship.pilot)
            .zip(self.ai_decisions.iter())
        {
            let slot = ship.id as usize;
            if slot >= MAX_SHIPS {
                continue;
            }
            targets[slot] = decision
                .target_id
                .and_then(|target_id| {
                    self.perception
                        .viruses
                        .iter()
                        .find(|target| target.id == target_id)
                        .map(|target| target.position)
                })
                .or_else(|| {
                    decision.rescue_target.and_then(|target_id| {
                        self.perception
                            .ships
                            .iter()
                            .find(|ally| ally.id == target_id)
                            .map(|ally| ally.position)
                    })
                });
            input.pilots[slot] = PilotInput {
                movement: MoveIntent::Axis(decision.movement),
                fire: true,
                overdrive: self.all_out_pending,
            };
        }
        for pilot_id in [
            commander_pilot_id,
            takeover_pilot_ids[0],
            takeover_pilot_ids[1],
        ]
        .into_iter()
        .flatten()
        {
            if let Some(pilot) = self
                .perception
                .ships
                .iter_mut()
                .find(|ship| ship.id == pilot_id)
            {
                pilot.pilot = true;
            }
        }
        (input, targets)
    }

    /// Encodes the current run as a deterministic SSRP replay byte array.
    pub fn replay_bytes(&self) -> Vec<u8> {
        let mut replay = self.recording.clone();
        let tick = self.world.tick();
        if tick > replay.frames.last().map_or(0, |frame| frame.tick) {
            replay.frames.push(ReplayFrame {
                tick,
                input: self.recorded_input,
                checkpoint: Some(self.world.state_hash()),
                roguelike_choice: None,
            });
        }
        replay.encode()
    }

    /// Loads a replay that matches this game's seed, mode, and initial level.
    pub fn load_replay(&mut self, bytes: &[u8]) -> bool {
        if self.world.tick() != 0 {
            return false;
        }
        let Ok(replay) = Replay::decode(bytes) else {
            return false;
        };
        if replay.mode != self.run_mode_code
            || replay.level != self.run_level
            || replay.seed != u64::from(self.run_seed)
            || replay.setup_present
                && replay.setup.run_parameter != self.run_mode.map_or(0, run_parameter)
        {
            return false;
        }
        self.recording = replay.clone();
        self.recorded_input = FrameInput::IDLE;
        self.draft_choice_for_replay = None;
        self.replay_error_tick = 0;
        if replay.setup_present {
            self.replay_progression_override = Some(replay.setup.progression);
            if !self.reset_world_for_replay() {
                return false;
            }
        }
        let initial_keyframe = ReplayKeyframe {
            tick: self.world.tick(),
            world: self.world.clone(),
            next_frame: 0,
            active_input: FrameInput::IDLE,
        };
        self.replay_playback = Some(ReplayPlayback {
            frames: replay.frames,
            next_frame: 0,
            active_input: FrameInput::IDLE,
            expected_checkpoint: None,
            active_draft_choice: None,
            error_tick: 0,
            keyframes: vec![initial_keyframe],
        });
        true
    }

    /// Rebuilds the original configured world and advances the loaded replay to `tick`.
    pub fn seek_replay(&mut self, tick: u64) -> bool {
        let Some(playback) = self.replay_playback.take() else {
            return false;
        };
        let end_tick = playback.frames.last().map_or(0, |frame| frame.tick);
        if tick > end_tick {
            self.replay_playback = Some(playback);
            return false;
        }

        let Some(keyframe) = playback
            .keyframes
            .iter()
            .filter(|keyframe| keyframe.tick <= tick)
            .max_by_key(|keyframe| keyframe.tick)
            .cloned()
        else {
            self.replay_playback = Some(playback);
            return false;
        };
        let keyframe_tick = keyframe.tick;
        self.world = keyframe.world;
        self.clear_ai_buffers();
        self.recorded_input = FrameInput::IDLE;
        self.draft_choice_for_replay = None;
        self.replay_error_tick = 0;
        let mut playback = playback;
        playback.next_frame = keyframe.next_frame;
        playback.active_input = keyframe.active_input;
        playback.expected_checkpoint = None;
        playback.active_draft_choice = None;
        playback.error_tick = 0;
        self.replay_playback = Some(playback);
        for _ in keyframe_tick..tick {
            self.step();
            if self.replay_error_tick() != 0 {
                return false;
            }
        }
        true
    }

    /// Stops replay input and leaves the world at its current authoritative state.
    pub fn take_over_replay(&mut self) -> bool {
        if self.replay_playback.take().is_none() {
            return false;
        }
        self.achievement_last_tick = self.world.tick();
        self.coordinator.issue(SquadCommand::FreeHunt);
        self.pointer_active = true;
        true
    }

    pub fn replay_tick(&self) -> u64 {
        self.world.tick()
    }

    pub fn replay_end_tick(&self) -> u64 {
        self.replay_playback
            .as_ref()
            .and_then(|playback| playback.frames.last())
            .map_or(0, |frame| frame.tick)
    }

    pub fn replay_error_tick(&self) -> u64 {
        self.replay_playback
            .as_ref()
            .map_or(self.replay_error_tick, |playback| playback.error_tick)
    }

    pub fn replay_is_complete(&self) -> bool {
        self.replay_playback.as_ref().is_some_and(|playback| {
            self.world.tick() >= playback.frames.last().map_or(0, |frame| frame.tick)
        })
    }

    /// Float layout retains the original header, pilot, virus, and AI offsets. Fixed metadata and
    /// flat rows for friendly/hostile ordnance, boss attacks/parts, clouds, and FX follow them.
    /// Projectile rows contain x/y, vx/vy, radius, owner, weapon index, and element index.
    pub fn render_data(&self) -> *const f32 {
        self.render.as_ptr()
    }
    pub fn render_data_len(&self) -> usize {
        self.render.len()
    }
    pub fn render_data_ptr(&self) -> u32 {
        self.render.as_ptr() as usize as u32
    }
    pub fn tick(&self) -> u64 {
        self.world.tick()
    }

    /// Test-only browser soak snapshot for diagnosing stalled campaign director work.
    ///
    /// Float64 values keep the browser-facing shape compact while preserving every
    /// integer used here exactly. The order is: tick, mode code, level, live viruses,
    /// queued spawns, deferred spawns, in-flight spawns, budget wave, remaining wave
    /// budget, remaining planned enemies, remaining threat budget, replay active,
    /// replay error tick, and replay complete.
    pub fn campaign_debug_snapshot(&self) -> Vec<f64> {
        let mut live_viruses = 0_u32;
        self.world.for_each_virus(|_| live_viruses += 1);
        let director = self.world.director_state();
        let (
            spawn_queue,
            deferred_queue,
            in_flight,
            budget_wave,
            remaining_wave_budget,
            remaining_planned_enemies,
            remaining_threat_budget,
        ) = director.map_or((0, 0, 0, 0, 0, 0, 0), |state| {
            (
                u32::from(state.spawn_queue_len),
                u32::from(state.deferred_queue_len),
                u32::from(state.in_flight_len),
                u32::from(state.current_budget_wave),
                state.remaining_wave_budget,
                state.remaining_planned_enemies,
                u32::from(state.remaining_threat_budget),
            )
        });
        vec![
            self.world.tick() as f64,
            f64::from(self.run_mode_code),
            f64::from(self.run_level),
            f64::from(live_viruses),
            f64::from(spawn_queue),
            f64::from(deferred_queue),
            f64::from(in_flight),
            f64::from(budget_wave),
            f64::from(remaining_wave_budget),
            f64::from(remaining_planned_enemies),
            f64::from(remaining_threat_budget),
            f64::from(u8::from(self.replay_playback.is_some())),
            self.replay_error_tick() as f64,
            f64::from(u8::from(self.replay_is_complete())),
        ]
    }

    pub fn state_hash(&self) -> u64 {
        self.world.state_hash()
    }
    pub fn squad_size(&self) -> u8 {
        self.squad_size
    }

    /// Number of cards currently offered by the deterministic roguelike draft.
    pub fn draft_card_count(&self) -> u8 {
        self.world
            .roguelike_draft_offers()
            .map_or(0, |offers| offers.len() as u8)
    }

    /// Stable card catalogue index for one current offer, or `u8::MAX` when absent.
    pub fn draft_card_id(&self, index: u8) -> u8 {
        self.world
            .roguelike_draft_offers()
            .and_then(|offers| offers.get(usize::from(index)).copied())
            .map_or(u8::MAX, |card| card as u8)
    }

    /// Localized title for one current draft offer.
    pub fn draft_card_name(&self, index: u8) -> String {
        let Some(card) = self
            .world
            .roguelike_draft_offers()
            .and_then(|offers| offers.get(usize::from(index)).copied())
        else {
            return String::new();
        };
        card_spec(card).name_zh.to_owned()
    }

    /// Localized effect description for one current draft offer.
    pub fn draft_card_description(&self, index: u8) -> String {
        let Some(card) = self
            .world
            .roguelike_draft_offers()
            .and_then(|offers| offers.get(usize::from(index)).copied())
        else {
            return String::new();
        };
        card_spec(card).description.to_owned()
    }

    /// Rarity tier (`0` common through `3` legendary) for one current offer.
    pub fn draft_card_rarity(&self, index: u8) -> u8 {
        self.world
            .roguelike_draft_offers()
            .and_then(|offers| offers.get(usize::from(index)).copied())
            .map_or(u8::MAX, |card| card_spec(card).rarity as u8)
    }

    /// Stable effect-stat code from the roguelike card catalogue.
    pub fn draft_card_stat(&self, index: u8) -> u8 {
        self.world
            .roguelike_draft_offers()
            .and_then(|offers| offers.get(usize::from(index)).copied())
            .map_or(u8::MAX, |card| card_spec(card).effect.stat as u8)
    }

    /// Authored effect magnitude for one current offer.
    pub fn draft_card_effect_amount(&self, index: u8) -> i16 {
        self.world
            .roguelike_draft_offers()
            .and_then(|offers| offers.get(usize::from(index)).copied())
            .map_or(0, |card| card_spec(card).effect.amount)
    }

    /// Applies one offered card and clears the active draft on success.
    pub fn choose_draft_card(&mut self, index: u8) -> bool {
        if self.replay_playback.is_some() {
            return false;
        }
        let Some(card) = self
            .world
            .roguelike_draft_offers()
            .and_then(|offers| offers.get(usize::from(index)).copied())
        else {
            return false;
        };
        let state_hash = self.world.state_hash();
        if self
            .recording
            .record_draft_choice(
                self.world.tick(),
                self.recorded_input,
                state_hash,
                card as u8,
            )
            .is_err()
        {
            return false;
        }
        let _ = self.world.choose_roguelike_card(card);
        self.world.roguelike_draft_offers().is_none()
    }

    pub fn second_pilot_slot(&self) -> u8 {
        self.second_pilot.map_or(u8::MAX, |pilot| pilot.index as u8)
    }

    /// Number of presentation events from the most recent authoritative tick.
    pub fn audio_event_count(&self) -> usize {
        self.world.fx_events().len()
    }

    /// Stable `FxKind` discriminant for the event at `index`, or 255 when absent.
    pub fn audio_event_code(&self, index: usize) -> u8 {
        self.world
            .fx_events()
            .get(index)
            .map_or(u8::MAX, |event| event.kind as u8)
    }

    pub fn audio_event_x(&self, index: usize) -> f32 {
        self.world
            .fx_events()
            .get(index)
            .map_or(0.0, |event| event.position.x)
    }

    pub fn audio_event_variant(&self, index: usize) -> u8 {
        self.world
            .fx_events()
            .get(index)
            .map_or(u8::MAX, |event| event.variant)
    }

    /// Zero-based weapon catalog index for an event emitted by a weapon, or 255 otherwise.
    pub fn audio_event_weapon_id(&self, index: usize) -> u8 {
        self.world
            .fx_events()
            .get(index)
            .map_or(u8::MAX, |event| event.weapon_id)
    }

    /// Returns the active Boss phase as 1–3, or 0 when no phase is active.
    pub fn audio_boss_phase(&self) -> u8 {
        let mut phase = 0;
        self.world.for_each_virus(|virus| {
            if virus.rank != EnemyRank::Boss || phase != 0 {
                return;
            }
            phase = self
                .world
                .boss_hud(virus.id)
                .map_or(0, |hud| match hud.phase as u8 {
                    1..=3 => hud.phase as u8,
                    _ => 0,
                });
        });
        phase
    }

    pub fn audio_director_tension(&self) -> f32 {
        self.world
            .director_state()
            .map_or(0.0, |state| f32::from(state.tension_permille) / 1_000.0)
    }

    pub fn audio_combo_rank(&self) -> u8 {
        self.world.combo_rank(self.pilot).unwrap_or_default()
    }

    pub fn combo_score(&self) -> u32 {
        self.world.combo_score(self.pilot).unwrap_or_default()
    }

    /// Reports the active overdrive window from simulation state, independent of held input.
    pub fn audio_overdrive_active(&self) -> bool {
        self.world.any_overdrive_active()
    }

    pub fn spawn_demo_virus(&mut self, species: u8, x: f32, y: f32) -> bool {
        let Some(kind) = starsweep_content::VirusId::ALL
            .get(usize::from(species))
            .copied()
        else {
            return false;
        };
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        let spawned = self
            .world
            .spawn_virus(starsweep_core::VirusSpec::normal(
                kind,
                Vec2::new(x.clamp(0.0, 450.0), y.clamp(0.0, 800.0)),
            ))
            .is_ok();
        if spawned {
            self.refresh_render_data(self.world.state_hash(), &NO_TARGETS, None);
        }
        spawned
    }

    /// Replaces this runtime with a configured live encyclopedia sandbox.
    /// The resulting scene uses the same authoritative `SimWorld` stepping,
    /// Boss scripts, and weapon pipeline as a normal sortie.
    #[allow(clippy::too_many_arguments)]
    pub fn start_encyclopedia_sandbox(
        &mut self,
        species: u8,
        rank: u8,
        boss_index: u8,
        phase: u8,
        primary_weapon: u8,
        support_weapon: u8,
        primary_evolved: bool,
        support_evolved: bool,
    ) -> bool {
        let Some(species) = starsweep_content::VirusId::ALL
            .get(usize::from(species))
            .copied()
        else {
            return false;
        };
        let Some(primary) = WeaponId::ALL.get(usize::from(primary_weapon)).copied() else {
            return false;
        };
        let support = if support_weapon == u8::MAX {
            None
        } else {
            let Some(weapon) = WeaponId::ALL.get(usize::from(support_weapon)).copied() else {
                return false;
            };
            Some(weapon)
        };
        let subject = match rank {
            0 => SandboxSubject::Virus {
                species,
                rank: EnemyRank::Normal,
            },
            1 => SandboxSubject::Virus {
                species,
                rank: EnemyRank::Elite,
            },
            2 => SandboxSubject::Virus {
                species,
                rank: EnemyRank::MiniBoss,
            },
            3 => {
                let Some(id) = starsweep_content::BossId::ALL
                    .get(usize::from(boss_index))
                    .copied()
                else {
                    return false;
                };
                SandboxSubject::Boss { id, phase }
            }
            _ => return false,
        };
        let Ok(sandbox) = VirusSandbox::with_config(SandboxConfig {
            seed: self.run_seed,
            subject,
            loadout: SandboxLoadout {
                primary,
                support,
                evolved: [primary_evolved, support_evolved],
            },
        }) else {
            return false;
        };
        let (world, pilot, _) = sandbox.into_parts();
        self.world = world;
        self.clear_ai_buffers();
        self.pilot = pilot;
        self.second_pilot = None;
        self.local_pilot_inputs = [None; 2];
        self.peer_ai_takeover = [true, false];
        self.render.fill(0.0);
        self.coordinator = SquadCoordinator::default();
        self.personalities = AI_PERSONALITIES;
        self.loadouts = [None; MAX_SHIPS];
        self.loadouts[0] = Some(ShipLoadout {
            primary,
            support,
            evolved: [primary_evolved, support_evolved],
        });
        self.squad_size = 1;
        self.squad_configured = true;
        self.ai_commander = false;
        self.all_out_pending = false;
        self.run_mode_code = 0;
        self.run_level = 1;
        self.run_mode = None;
        self.achievement_run = RunAchievementStats::default();
        self.achievement_last_tick = self.world.tick();
        self.run_reward_claimed = true;
        self.run_start_tick = self.world.tick();
        self.replay_progression_override = None;
        self.pointer = Vec2::new(ARENA_W * 0.5, ARENA_H * 0.82);
        self.pointer_active = true;
        self.overdrive = false;
        self.recording = Replay::new(0, 1, u64::from(self.run_seed));
        self.recorded_input = FrameInput::IDLE;
        self.draft_choice_for_replay = None;
        self.replay_playback = None;
        self.replay_error_tick = 0;
        self.encyclopedia_sandbox = true;
        self.refresh_render_data(self.world.state_hash(), &NO_TARGETS, None);
        true
    }

    /// Enables tactical AI preview or hands the sandbox pilot to direct input.
    pub fn set_encyclopedia_sandbox_ai(&mut self, enabled: bool) -> bool {
        if !self.encyclopedia_sandbox {
            return false;
        }
        self.peer_ai_takeover[0] = enabled;
        self.local_pilot_inputs[0] = None;
        true
    }

    pub fn encyclopedia_sandbox_active(&self) -> bool {
        self.encyclopedia_sandbox
    }
}

impl WasmGame {
    fn clear_ai_buffers(&mut self) {
        self.perception.ships.clear();
        self.perception.viruses.clear();
        self.perception.threats.clear();
        self.perception.boost_lines.clear();
        self.ai_decisions.clear();
    }

    fn reset_world_for_replay(&mut self) -> bool {
        let setup = self.recording.setup;
        let has_recorded_setup = self.recording.setup_present;
        let second_pilot_enabled = if has_recorded_setup {
            setup.human_pilot_mask & (1 << 1) != 0
        } else {
            self.second_pilot.is_some()
        };
        let squad_size = if has_recorded_setup {
            setup.squad_size
        } else {
            self.squad_size
        };
        let mut loadouts = self.loadouts;
        let mut personalities = self.personalities;
        if has_recorded_setup {
            loadouts = [None; MAX_SHIPS];
            personalities = AI_PERSONALITIES;
            for slot in 0..usize::from(setup.squad_size) {
                if setup.configured_ship_mask & (1 << slot) == 0 {
                    continue;
                }
                let ship_setup = setup.ships[slot];
                let Some(primary) = WeaponId::ALL
                    .get(usize::from(ship_setup.primary_weapon))
                    .copied()
                else {
                    return false;
                };
                let support = if ship_setup.support_weapon == u8::MAX {
                    None
                } else {
                    let Some(weapon) = WeaponId::ALL
                        .get(usize::from(ship_setup.support_weapon))
                        .copied()
                    else {
                        return false;
                    };
                    Some(weapon)
                };
                loadouts[slot] = Some(ShipLoadout {
                    primary,
                    support,
                    evolved: [
                        ship_setup.evolutions & 1 != 0,
                        ship_setup.evolutions & 2 != 0,
                    ],
                });
                if let Some(index) = replay_ai_personality_index(slot, setup.human_pilot_mask) {
                    let Some(profile) = personality_profile(ship_setup.personality) else {
                        return false;
                    };
                    personalities[index] = profile;
                }
            }
        }
        let mut world = self.run_mode.map_or_else(
            || Some(SimWorld::new(self.run_seed)),
            |mode| SimWorld::with_run_mode(self.run_seed, mode),
        );
        let Some(mut world) = world.take() else {
            return false;
        };
        let pilot_spec = self.progression_ship_spec(Vec2::new(ARENA_W * 0.5, ARENA_H * 0.82), true);
        let Ok(pilot) = world.spawn_ship(pilot_spec) else {
            return false;
        };

        self.world = world;
        self.clear_ai_buffers();
        self.pilot = pilot;
        self.second_pilot = None;
        self.local_pilot_inputs = [None; 2];
        self.peer_ai_takeover = [false; 2];
        self.squad_size = 1;
        self.squad_configured = false;
        self.loadouts = [None; MAX_SHIPS];
        self.personalities = AI_PERSONALITIES;
        self.coordinator = SquadCoordinator::default();
        self.all_out_pending = false;
        if second_pilot_enabled && !self.enable_local_coop() {
            return false;
        }
        if !self.set_squad_size(squad_size) {
            return false;
        }
        for (slot, loadout) in loadouts
            .iter()
            .copied()
            .enumerate()
            .take(usize::from(squad_size))
        {
            let Some(loadout) = loadout else {
                continue;
            };
            let Some(ship) = self.world.ship_id_at(slot) else {
                return false;
            };
            if !self.world.configure_weapon_loadout(
                ship,
                loadout.primary,
                loadout.support,
                loadout.evolved,
            ) {
                return false;
            }
        }
        self.loadouts = loadouts;
        self.personalities = personalities;
        self.recorded_input = FrameInput::IDLE;
        self.draft_choice_for_replay = None;
        self.replay_error_tick = 0;
        self.refresh_render_data(self.world.state_hash(), &NO_TARGETS, None);
        true
    }

    fn sync_recording_setup(&mut self) {
        let progression = self
            .replay_progression_override
            .unwrap_or(ReplayProgression {
                main_power: self.save_data.main_power,
                main_rate: self.save_data.main_rate,
                wing_power: self.save_data.wing_power,
                wing_rate: self.save_data.wing_rate,
            });
        self.recording.setup.progression = progression;
    }

    fn ai_personality_index(&self, slot: u8) -> Option<usize> {
        if slot == 0 {
            return None;
        }
        let slot_index = usize::from(slot);
        let second_pilot_slot = self.second_pilot.map(|pilot| usize::from(pilot.index));
        if second_pilot_slot == Some(slot_index) {
            return None;
        }
        let human_slots_before =
            1 + usize::from(second_pilot_slot.is_some_and(|p2| p2 < slot_index));
        Some(slot_index.saturating_sub(human_slots_before))
    }

    fn refresh_render_data(
        &mut self,
        state_hash: u64,
        targets: &[Option<Vec2>; MAX_SHIPS],
        perception_ship_count: Option<usize>,
    ) {
        let world = &self.world;
        let render = &mut self.render;
        render[0] = world.tick() as f32;
        render[1] = state_hash as u32 as f32;
        render[2] = 0.0;
        render[3] = 0.0;
        render[4] = 0.0;
        render[5] = f32::from(command_code(self.coordinator.command));
        render[6] = f32::from(self.squad_size);
        render[7] = 0.0;
        render[VIRUS_RENDER_START..AI_SHIP_RENDER_START].fill(0.0);
        render[AI_SHIP_RENDER_START..].fill(0.0);

        let pilot = world.ship(self.pilot);
        let mut live_ship_count = 0;
        world.for_each_ship(|_| live_ship_count += 1);
        render[2] = perception_ship_count.unwrap_or(live_ship_count) as f32;
        if let Some(ship) = pilot.as_ref() {
            render[HEADER_FLOATS..HEADER_FLOATS + SHIP_FLOATS].copy_from_slice(&[
                ship.position.x,
                ship.position.y,
                ship.velocity.x,
                ship.velocity.y,
                ship.radius,
                ship.hit_points as f32,
                ship.shield as f32,
                ship.lives as f32,
            ]);
        }

        let mut virus_count = 0;
        let mut virus_offset = VIRUS_RENDER_START;
        world.for_each_virus(|virus| {
            if virus_count >= MAX_RENDER_VIRUSES {
                return;
            }
            let rank = match virus.rank {
                EnemyRank::Normal => 0.0,
                EnemyRank::Elite => 1.0,
                EnemyRank::MiniBoss => 2.0,
                EnemyRank::Boss => 3.0,
            };
            render[virus_offset..virus_offset + VIRUS_FLOATS].copy_from_slice(&[
                virus.position.x,
                virus.position.y,
                virus.velocity.x,
                virus.velocity.y,
                virus.radius,
                virus.hit_points as f32,
                virus.max_hit_points as f32,
                rank,
                virus.kind as u8 as f32,
                virus.stagger as f32,
            ]);
            virus_offset += VIRUS_FLOATS;
            virus_count += 1;
        });
        render[3] = virus_count as f32;

        let mut ai_ship_count = 0;
        world.for_each_ship(|ship| {
            if ship.pilot || ai_ship_count >= MAX_AI_SHIPS {
                return;
            }
            let target = targets.get(ship.id.index()).copied().flatten();
            let row = AI_SHIP_RENDER_START + ai_ship_count * AI_SHIP_FLOATS;
            render[row..row + AI_SHIP_FLOATS].copy_from_slice(&[
                ship.position.x,
                ship.position.y,
                ship.velocity.x,
                ship.velocity.y,
                ship.radius,
                ship.hit_points as f32,
                ship.shield as f32,
                ship.lives as f32,
                target.map_or(0.0, |position| position.x),
                target.map_or(0.0, |position| position.y),
                0.0,
                f32::from(target.is_some()),
            ]);
            ai_ship_count += 1;
        });
        render[4] = ai_ship_count as f32;

        let mut projectile_count = 0;
        world.for_each_projectile(|projectile| {
            if projectile_count >= MAX_PROJECTILES {
                return;
            }
            let row = PROJECTILE_RENDER_START + projectile_count * PROJECTILE_FLOATS;
            render[row..row + PROJECTILE_FLOATS].copy_from_slice(&[
                projectile.position.x,
                projectile.position.y,
                projectile.velocity.x,
                projectile.velocity.y,
                projectile.radius,
                f32::from(projectile.owner),
                projectile.weapon_id.map_or(-1.0, f32::from),
                projectile
                    .element
                    .map_or(-1.0, |element| element as u8 as f32),
            ]);
            projectile_count += 1;
        });
        render[7] = projectile_count as f32;

        let mut enemy_orb_count = 0;
        world.for_each_enemy_orb(|orb| {
            if enemy_orb_count >= MAX_ENEMY_ORBS {
                return;
            }
            let row = ENEMY_ORB_RENDER_START + enemy_orb_count * ENEMY_ORB_FLOATS;
            render[row..row + ENEMY_ORB_FLOATS].copy_from_slice(&[
                orb.position.x,
                orb.position.y,
                orb.velocity.x,
                orb.velocity.y,
                orb.radius,
            ]);
            enemy_orb_count += 1;
        });
        render[RENDER_META_START] = enemy_orb_count as f32;
        render[RENDER_META_START + 1] = f32::from(self.run_level);

        let mut attack_count = 0;
        for attack in world.boss_attacks() {
            if attack_count >= MAX_RENDER_ATTACKS {
                break;
            }
            let row = BOSS_ATTACK_RENDER_START + attack_count * BOSS_ATTACK_FLOATS;
            render[row..row + BOSS_ATTACK_FLOATS].copy_from_slice(&boss_attack_row(attack));
            attack_count += 1;
        }
        render[RENDER_META_START + 2] = attack_count as f32;

        let mut boss_count = 0;
        let mut part_count = 0;
        world.for_each_virus(|virus| {
            if virus.rank != EnemyRank::Boss || boss_count >= MAX_RENDER_BOSSES {
                return;
            }
            let Some(hud) = world.boss_hud(virus.id) else {
                return;
            };
            let boss_index = boss_count;
            let row = BOSS_RENDER_START + boss_index * BOSS_FLOATS;
            let phase = match hud.phase as u8 {
                1..=3 => hud.phase as u8,
                _ => 0,
            };
            render[row..row + BOSS_FLOATS].copy_from_slice(&[
                virus.position.x,
                virus.position.y,
                finite_ratio(virus.hit_points, virus.max_hit_points),
                finite_ratio(virus.shield, virus.max_shield),
                finite_ratio(virus.stagger, virus.max_stagger),
                f32::from(phase),
                f32::from(hud.part_count),
                hud.boss as u8 as f32,
                hud.damage_multiplier,
                virus.radius,
            ]);
            boss_count += 1;

            for part in hud.parts.into_iter().flatten() {
                if part_count >= MAX_RENDER_PARTS {
                    break;
                }
                let part_row = BOSS_PART_RENDER_START + part_count * BOSS_PART_FLOATS;
                render[part_row..part_row + BOSS_PART_FLOATS].copy_from_slice(&[
                    boss_index as f32,
                    f32::from(part.id),
                    part.position.x,
                    part.position.y,
                    part.hit_points,
                    part.max_hit_points,
                    part.weakness.map_or(-1.0, |element| element as u8 as f32),
                    part_effect_code(part.effect) as f32,
                    part.mount as u8 as f32,
                ]);
                part_count += 1;
            }
        });
        render[RENDER_META_START + 3] = boss_count as f32;
        render[RENDER_META_START + 4] = part_count as f32;

        let mut cloud_count = 0;
        for cloud in world.spore_clouds() {
            if cloud_count >= MAX_RENDER_CLOUDS {
                break;
            }
            let row = CLOUD_RENDER_START + cloud_count * CLOUD_FLOATS;
            render[row..row + CLOUD_FLOATS].copy_from_slice(&[
                cloud.position.x,
                cloud.position.y,
                cloud.radius,
                cloud.expires_at_tick.saturating_sub(world.tick()) as f32,
            ]);
            cloud_count += 1;
        }
        render[RENDER_META_START + 5] = cloud_count as f32;

        let events = world.fx_events();
        let fx_count = events.len().min(MAX_FX_EVENTS);
        for (index, event) in events.iter().take(fx_count).enumerate() {
            let row = FX_RENDER_START + index * FX_FLOATS;
            render[row..row + FX_FLOATS].copy_from_slice(&[
                event.kind as u8 as f32,
                event.position.x,
                event.position.y,
                event.magnitude,
                f32::from(event.variant),
            ]);
        }
        render[RENDER_META_START + 6] = fx_count as f32;
        render[RENDER_META_START + 7] = world
            .director_state()
            .map_or(0.0, |state| f32::from(state.tension_permille) / 1_000.0);
        render[RENDER_META_START + 8] = world
            .overdrive_charge(self.pilot)
            .map_or(0.0, |charge| charge.clamp(0.0, 1.0) as f32);
        render[RENDER_META_START + 9] = world.score().min(u64::from(u32::MAX)) as u32 as f32;
        render[RENDER_META_START + 10] = f32::from(self.run_mode_code);
        render[RENDER_META_START + 11] = (world.tick() % 60) as f32 / 60.0;
        render[RENDER_META_START + 12] = pilot.as_ref().map_or(0.0, |ship| {
            finite_ratio(ship.hit_points, ship.max_hit_points)
        });
        render[RENDER_META_START + 13] = pilot
            .as_ref()
            .map_or(0.0, |ship| finite_ratio(ship.shield, ship.max_shield));
        let director_state = world.director_state();
        render[RENDER_META_START + 14] = director_state.map_or(1.0, |state| {
            f32::from(state.current_budget_wave.saturating_add(1))
        });
        render[RENDER_META_START + 15] =
            director_state.map_or(0.0, |state| state.remaining_planned_enemies as f32);
    }
}

fn upgrade_track(index: u8) -> Option<UpgradeTrack> {
    match index {
        0 => Some(UpgradeTrack::MainPower),
        1 => Some(UpgradeTrack::MainRate),
        2 => Some(UpgradeTrack::WingPower),
        3 => Some(UpgradeTrack::WingRate),
        _ => None,
    }
}

fn upgrade_level(index: u8) -> Option<UpgradeLevel> {
    match index {
        0 => Some(UpgradeLevel::MainPower),
        1 => Some(UpgradeLevel::MainRate),
        2 => Some(UpgradeLevel::WingPower),
        3 => Some(UpgradeLevel::WingRate),
        _ => None,
    }
}

fn run_parameter(mode: RunMode) -> u64 {
    match mode {
        RunMode::Campaign { .. } => 0,
        RunMode::Endless { tier, .. } => u64::from(tier),
        RunMode::BossRush { difficulty } => u64::from(difficulty),
        RunMode::DailyChallenge { date_seed } => date_seed,
    }
}

fn replay_ai_personality_index(slot: usize, human_pilot_mask: u16) -> Option<usize> {
    let slot_mask = 1_u16.checked_shl(slot as u32)?;
    if human_pilot_mask & slot_mask != 0 {
        return None;
    }
    let prior_humans = (0..slot)
        .filter(|&prior| human_pilot_mask & (1 << prior) != 0)
        .count();
    Some(slot.saturating_sub(prior_humans).saturating_sub(1))
}

fn campaign_level_is_cleared(living_viruses: usize, state: DirectorState) -> bool {
    living_viruses == 0
        && state.remaining_planned_enemies == 0
        && state.remaining_wave_budget == 0
        && state.spawn_queue_len == 0
        && state.deferred_queue_len == 0
        && state.in_flight_len == 0
        && state.effective_boss_count == 0
}

fn finite_ratio(value: f64, maximum: f64) -> f32 {
    if value.is_finite() && maximum.is_finite() && maximum > 0.0 {
        (value / maximum).clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}

fn part_effect_code(effect: PartEffect) -> u8 {
    match effect {
        PartEffect::ReduceSpeed { .. } => 0,
        PartEffect::DisablePattern { .. } => 1,
        PartEffect::DisableHealing => 2,
        PartEffect::DisableSummons => 3,
        PartEffect::OpenWeakPoint { .. } => 4,
        PartEffect::ReduceHazardRadius { .. } => 5,
    }
}

fn boss_attack_row(view: BossAttackView) -> [f32; BOSS_ATTACK_FLOATS] {
    let (x1, y1, x2, y2, radius, extent_x, extent_y, lane) = match view.geometry() {
        BossAttackGeometry::Projectile {
            position,
            velocity,
            radius,
            lane,
        } => (
            position.x,
            position.y,
            position.x + velocity.x * 0.15,
            position.y + velocity.y * 0.15,
            radius,
            0.0,
            0.0,
            lane,
        ),
        BossAttackGeometry::Laser {
            start,
            end,
            half_width,
            lane,
        } => (start.x, start.y, end.x, end.y, half_width, 0.0, 0.0, lane),
        BossAttackGeometry::HazardCircle {
            center,
            radius,
            lane,
        }
        | BossAttackGeometry::BlackHolePull {
            center,
            reach: radius,
            lane,
            ..
        } => (
            center.x, center.y, center.x, center.y, radius, 0.0, 0.0, lane,
        ),
        BossAttackGeometry::HazardArc {
            vertex,
            axis,
            reach,
            lane,
            ..
        } => (vertex.x, vertex.y, axis.x, axis.y, reach, 0.0, 0.0, lane),
        BossAttackGeometry::SafeCorridor {
            center,
            half_extents,
            lane,
        } => (
            center.x,
            center.y,
            center.x,
            center.y,
            0.0,
            half_extents.x,
            half_extents.y,
            lane,
        ),
    };
    [
        view.shape as u8 as f32,
        view.stage as u8 as f32,
        view.kind as u8 as f32,
        x1,
        y1,
        x2,
        y2,
        radius,
        extent_x,
        extent_y,
        lane.center_x,
        lane.half_width,
        view.damage,
        f32::from(view.telegraph_ticks),
        f32::from(view.active_ticks),
        view.stage_tick as f32,
    ]
}

const fn squad_command(code: u8) -> Option<SquadCommand> {
    match code {
        0 => Some(SquadCommand::FreeHunt),
        1 => Some(SquadCommand::FocusFire),
        2 => Some(SquadCommand::Spread),
        3 => Some(SquadCommand::EscortMe),
        4 => Some(SquadCommand::AllOutOverdrive),
        _ => None,
    }
}

const fn command_code(command: SquadCommand) -> u8 {
    match command {
        SquadCommand::FreeHunt => 0,
        SquadCommand::FocusFire => 1,
        SquadCommand::Spread => 2,
        SquadCommand::EscortMe => 3,
        SquadCommand::AllOutOverdrive => 4,
    }
}

fn fusion_trigger_matches(
    loadouts: &[Option<ShipLoadout>; MAX_SHIPS],
    owner: u8,
    fired_weapon: u8,
) -> bool {
    const PAIRS_AND_TRIGGERS: [(u8, u8, u8); 12] = [
        (0, 15, 0),
        (0, 6, 0),
        (1, 8, 1),
        (2, 16, 16),
        (3, 12, 3),
        (4, 5, 5),
        (7, 14, 7),
        (9, 13, 9),
        (10, 8, 10),
        (11, 15, 15),
        (13, 0, 13),
        (17, 9, 17),
    ];
    let Some(Some(loadout)) = loadouts.get(usize::from(owner)) else {
        return false;
    };
    let first = loadout.primary as u8;
    let second = loadout.support.map_or(u8::MAX, |weapon| weapon as u8);
    PAIRS_AND_TRIGGERS.iter().any(|&(a, b, trigger)| {
        ((first == a && second == b) || (first == b && second == a)) && fired_weapon == trigger
    })
}

const fn personality_profile(code: u8) -> Option<AIPersonality> {
    match code {
        0 => Some(AIPersonality::VANGUARD),
        1 => Some(AIPersonality::GUNSHIP),
        2 => Some(AIPersonality::SNIPER),
        3 => Some(AIPersonality::FLANKER),
        4 => Some(AIPersonality::GUARDIAN),
        5 => Some(AIPersonality::TACTICIAN),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persistent_economy_purchases_affect_the_next_configured_squad() {
        let mut game = WasmGame::new(0xEC0_0001).unwrap();
        assert!(game.load_progression("100000", 12, 12, 8, 3, 4, 1, 0, "0", false, "5", "9",));
        assert_eq!(game.campaign_level(), 12);
        assert_eq!(game.credits(), "100000");
        assert_eq!(game.upgrade_level(0), 12);
        assert!(game.tech_unlocked(0));
        assert_eq!(game.tech_count(), 24);
        assert!(!game.purchase_tech(0));

        let upgrade_cost = game.upgrade_cost(0).parse::<u64>().unwrap();
        assert!(game.purchase_upgrade(0));
        assert_eq!(game.upgrade_level(0), 13);
        assert_eq!(
            game.credits().parse::<u64>().unwrap(),
            100_000 - upgrade_cost
        );
        assert!(game.purchase_tech(1));
        assert!(game.tech_unlocked(1));

        assert!(game.set_run_mode(0, 30, 0xEC0_0001, 0));
        assert!(game.set_squad_size(2));
        for slot in 0..2 {
            let ship = game.world.ship_id_at(slot).unwrap();
            let view = game.world.ship(ship).unwrap();
            assert_eq!(view.wing_power, 3);
            assert_eq!(view.wing_rate, 4);
        }
        assert!(game.step() > 0);
        assert!(!game.load_progression("0", 1, 1, 1, 1, 1, 0, 0, "0", false, "0", "0",));
    }

    #[test]
    fn studio_launch_rebuilds_the_selected_wave_with_the_authored_formation() {
        let seed = 0x571D_1001;
        let mut game = WasmGame::new(seed).unwrap();
        assert!(game.set_run_mode(0, 90, seed, 0));
        assert!(game.set_squad_size(3));
        for slot in 0..3 {
            assert!(game.configure_ship(slot, 0, u8::MAX, false, false, slot.saturating_sub(1)));
        }
        assert!(game.start_studio_scenario(1, 90, seed, 0, vec![0, 13, 20], 12, 3, 17, 8));
        assert_eq!(game.squad_size(), 3);
        assert_eq!(game.run_mode, None);
        assert_eq!(game.run_level, 90);
        assert_eq!(game.loadouts[0].unwrap().primary, WeaponId::W09Acid);

        let mut expected = SimWorld::new(seed);
        studio::spawn_studio_custom_wave(&mut expected, &[0, 13, 20], 12, 3, 17).unwrap();
        let mut expected_positions = Vec::new();
        expected.for_each_virus(|virus| expected_positions.push(virus.position));
        let mut actual_positions = Vec::new();
        game.world
            .for_each_virus(|virus| actual_positions.push(virus.position));
        assert_eq!(actual_positions, expected_positions);
    }

    #[test]
    fn studio_boss_launch_uses_the_selected_authored_debut_level() {
        let seed = 0x571D_1002;
        let mut game = WasmGame::new(seed).unwrap();
        assert!(game.set_run_mode(0, 5, seed, 0));
        assert!(game.set_squad_size(2));
        assert!(game.configure_ship(0, 0, u8::MAX, false, false, u8::MAX));
        assert!(game.configure_ship(1, 0, u8::MAX, false, false, 0));
        assert!(game.start_studio_scenario(2, 5, seed, 0, vec![0, 1], 12, 1, 30, 0));
        assert_eq!(game.run_level, 5);
        assert_eq!(game.run_mode, Some(RunMode::Campaign { level: 5 }));
        assert!(game.world.director_state().is_some());
    }

    #[test]
    fn live_combat_unlocks_career_achievements_and_awards_shards_once() {
        let mut game = WasmGame::new(0xAC41_E001).unwrap();
        assert_eq!(game.achievement_count(), 60);
        assert_eq!(game.achievement_title(0), "初次出击");
        assert_eq!(game.achievement_category(0), "战役");
        assert!(!game.achievement_description(0).is_empty());
        assert_eq!(game.achievement_shard_reward(0), 1);
        assert!(game.set_run_mode(0, 1, 0xAC41_E001, 0));
        assert!(game.set_squad_size(5));
        assert!(game.configure_ship(0, WeaponId::W01Ricochet as u8, u8::MAX, false, false, 0));

        for _ in 0..120 {
            game.step();
        }

        assert!(game.achievement_unlocked(0));
        assert!(game.achievement_unlocked(20));
        assert!(game.achievement_unlocked(46));
        assert!(game.achievement_unlocked(57));
        let earned_shards = game.star_core_shards();
        game.update_achievement_progress();
        assert_eq!(game.star_core_shards(), earned_shards);
    }

    #[test]
    fn prestige_unlocks_its_career_record_and_awards_the_catalog_reward() {
        let mut game = WasmGame::new(0xAC41_E002).unwrap();
        assert!(game.load_progression("0", 300, 1, 8, 1, 1, 0, 0, "0", true, "0", "0"));
        assert!(!game.achievement_unlocked(18));
        assert!(game.ascend());
        assert_eq!(game.prestige(), 1);
        assert!(game.achievement_unlocked(18));
        assert_eq!(game.star_core_shards(), "20");
    }

    #[test]
    fn clear_reward_requires_all_director_and_live_enemy_work_to_be_empty() {
        let empty = DirectorState {
            level: 1,
            tick: 0,
            beat: starsweep_director::PacingBeat::Warmup,
            threat_budget: 0,
            remaining_threat_budget: 0,
            alive_soft_cap: 0,
            tension_permille: 0,
            effective_boss_count: 0,
            spawn_queue_len: 0,
            deferred_queue_len: 0,
            in_flight_len: 0,
            current_budget_wave: 0,
            remaining_wave_budget: 0,
            remaining_planned_enemies: 0,
        };
        assert!(campaign_level_is_cleared(0, empty));
        assert!(!campaign_level_is_cleared(1, empty));
        assert!(!campaign_level_is_cleared(
            0,
            DirectorState {
                deferred_queue_len: 1,
                ..empty
            }
        ));
        assert!(!campaign_level_is_cleared(
            0,
            DirectorState {
                effective_boss_count: 1,
                ..empty
            }
        ));
    }

    #[test]
    fn render_bridge_exposes_recent_presentation_events_and_music_state() {
        let mut game = WasmGame::new(0xA0D1_0001).unwrap();
        assert_eq!(game.audio_boss_phase(), 0);
        assert_eq!(game.audio_director_tension(), 0.0);
        assert!(!game.audio_overdrive_active());

        let pilot = game.world.ship(game.pilot).unwrap();
        let graze_position = Vec2::new(pilot.position.x + pilot.radius + 9.0, pilot.position.y);
        for _ in 0..40 {
            game.world
                .spawn_enemy_orb(starsweep_core::EnemyOrbSpec {
                    position: graze_position,
                    velocity: Vec2::ZERO,
                    radius: 1.0,
                    lifespan: None,
                    ..starsweep_core::EnemyOrbSpec::default()
                })
                .unwrap();
        }
        game.step();
        assert_eq!(game.world.grazes(game.pilot), Some(40));
        assert_eq!(game.world.overdrive_charge(game.pilot), Some(1.0));
        game.set_overdrive(true);
        game.step();
        assert!(game.audio_overdrive_active());
        game.set_overdrive(false);
        game.step();
        assert!(game.audio_overdrive_active());

        let mut last_fire = None;
        for _ in 0..12 {
            game.step();
            last_fire = (0..game.audio_event_count())
                .find(|&index| game.audio_event_code(index) == 0)
                .map(|index| (game.audio_event_x(index), game.audio_event_variant(index)));
            if last_fire.is_some() {
                break;
            }
        }
        let (x, variant) = last_fire.expect("primary-fire FX event must cross the WASM bridge");
        assert!((0.0..=450.0).contains(&x));
        assert_eq!(variant, 0);
    }

    #[test]
    fn weapon_fire_publishes_unambiguous_wasm_audio_identity() {
        let seed = 0xA0D1_0002;
        let mut game = WasmGame::new(seed).unwrap();
        assert!(game.set_run_mode(0, 1, seed, 0));
        assert!(game.set_squad_size(1));
        assert!(game.configure_ship(0, WeaponId::W01Ricochet as u8, u8::MAX, false, false, 0));

        let mut weapon_event = None;
        for _ in 0..180 {
            game.step();
            weapon_event = (0..game.audio_event_count()).find_map(|index| {
                (game.audio_event_code(index) == starsweep_core::FxKind::Fire as u8
                    && game.audio_event_weapon_id(index) == WeaponId::W01Ricochet as u8)
                    .then_some((game.audio_event_variant(index), game.audio_event_x(index)))
            });
            if weapon_event.is_some() {
                break;
            }
        }

        let (ship_slot, x) = weapon_event.expect("subweapon fire retains its Rust weapon identity");
        assert_eq!(ship_slot, 0);
        assert!((0.0..=450.0).contains(&x));
    }

    #[test]
    fn configured_wingmen_run_tactical_plans_and_publish_targets() {
        let mut game = WasmGame::new(7).unwrap();
        assert!(game.set_squad_size(4));
        assert_eq!(game.squad_size(), 4);
        assert!(!game.set_squad_size(6));
        assert!(game.spawn_demo_virus(0, 225.0, 120.0));
        assert!(game.set_squad_command(1));

        game.step();

        assert_eq!(game.render[2], 4.0);
        assert_eq!(game.render[3], 1.0);
        assert_eq!(game.render[4], 3.0);
        assert_eq!(game.render[5], 1.0);
        for wingman in 0..3 {
            let row = AI_SHIP_RENDER_START + wingman * AI_SHIP_FLOATS;
            assert_eq!(game.render[row + 11], 1.0);
            assert!(game.render[row + 8].is_finite());
            assert!(game.render[row + 9].is_finite());
        }
    }

    #[test]
    fn ten_ship_live_ai_reuses_perception_and_decision_buffers_through_campaign_waves() {
        let seed = 0xA1B3_2050;
        let mut game = WasmGame::new(seed).unwrap();
        assert!(game.set_run_mode(0, 1, seed, 0));
        assert!(game.set_squad_size(10));

        // Warm the retained Vec capacities before measuring steady-state work.
        for _ in 0..12 {
            game.step();
        }
        assert_eq!(game.perception.ships.len(), 10);
        assert_eq!(game.ai_decisions.len(), 9);
        let ship_buffer = game.perception.ships.as_ptr();
        let virus_buffer = game.perception.viruses.as_ptr();
        let threat_buffer = game.perception.threats.as_ptr();
        let decision_buffer = game.ai_decisions.as_ptr();
        let capacities = (
            game.perception.ships.capacity(),
            game.perception.viruses.capacity(),
            game.perception.threats.capacity(),
            game.ai_decisions.capacity(),
        );

        for _ in 0..120 {
            game.step();
            assert_eq!(game.perception.ships.as_ptr(), ship_buffer);
            assert_eq!(game.perception.viruses.as_ptr(), virus_buffer);
            assert_eq!(game.perception.threats.as_ptr(), threat_buffer);
            assert_eq!(game.ai_decisions.as_ptr(), decision_buffer);
            assert_eq!(
                (
                    game.perception.ships.capacity(),
                    game.perception.viruses.capacity(),
                    game.perception.threats.capacity(),
                    game.ai_decisions.capacity(),
                ),
                capacities,
            );
        }
        assert_eq!(game.world.tick(), 132);
        assert_eq!(game.perception.ships.len(), 10);
        assert_eq!(game.ai_decisions.len(), 9);
        assert!(
            !game.perception.viruses.is_empty(),
            "the test must pass through an authored campaign wave"
        );
    }

    #[test]
    fn ai_commander_uses_the_tactical_planner_for_the_lead_ship() {
        let mut game = WasmGame::new(0xA1C0_0001).unwrap();
        assert!(game.set_squad_size(4));
        assert!(game.spawn_demo_virus(0, 225.0, 120.0));
        assert!(game.set_ai_commander(true));
        assert!(game.ai_commander_enabled());
        assert!(!game.enable_local_coop());
        assert!(game.set_squad_command(1));

        game.step();

        assert!(game.recorded_input.pilots[0].fire);
        assert!(matches!(
            game.recorded_input.pilots[0].movement,
            MoveIntent::Axis(_)
        ));
        assert_eq!(game.render[2], 4.0);
        assert_eq!(game.render[3], 1.0);
        assert_eq!(game.render[4], 3.0);
        assert!(!game.set_ai_commander(false));
    }

    #[test]
    fn local_two_player_setup_buffers_bounded_inputs_and_leaves_only_wingmen_to_ai() {
        let mut game = WasmGame::new(0x2A11_0002).unwrap();
        assert!(!game.set_local_pilot_input(1, 1, 1.0, 0.0, true, false));
        assert!(game.enable_local_coop());
        assert!(game.local_coop_enabled());
        assert_eq!(game.second_pilot_slot(), 1);
        assert!(game.enable_local_coop());
        assert!(!game.set_run_mode(0, 30, 0x2A11_0002, 0));
        assert!(!game.set_squad_size(1));
        assert!(game.set_squad_size(4));
        assert_eq!(game.squad_size(), 4);
        assert!(game.configure_ship(1, 0, u8::MAX, false, false, 255));
        assert!(!game.configure_ship(4, 0, u8::MAX, false, false, 0));

        let p1_before = game.world.ship(game.pilot).unwrap().position;
        let p2_id = game.second_pilot.unwrap();
        let p2_before = game.world.ship(p2_id).unwrap().position;
        assert!(game.set_local_pilot_input(0, 1, -2.0, 0.0, true, false));
        assert!(game.set_local_pilot_input(1, 1, 2.0, 2.0, true, true));
        let accepted_p2_input = game.local_pilot_inputs[1].unwrap();
        let MoveIntent::Axis(axis) = accepted_p2_input.movement else {
            panic!("axis input should be buffered as an axis");
        };
        assert!(axis.is_finite());
        assert!(axis.length() <= 1.0);
        assert!(!game.set_local_pilot_input(1, 1, f32::NAN, 0.0, false, false));
        assert_eq!(game.local_pilot_inputs[1], Some(accepted_p2_input));
        assert!(!game.set_local_pilot_input(1, 2, 450.1, 400.0, false, false));
        assert!(!game.set_local_pilot_input(1, 3, 0.0, 0.0, false, false));
        assert!(!game.set_local_pilot_input(2, 1, 0.0, 0.0, false, false));
        assert!(game.set_local_pilot_input(1, 2, 450.0, 800.0, false, false));
        assert!(game.set_local_pilot_input(1, 1, 1.0, 0.0, true, true));

        let perception = BattlefieldPerception::capture(&game.world);
        assert_eq!(perception.ships.iter().filter(|ship| ship.pilot).count(), 2);
        assert_eq!(
            game.coordinator
                .plan(&perception, &game.personalities)
                .len(),
            2,
            "both human ships must be excluded from autonomous decisions"
        );
        assert!(game.world.ship(p2_id).unwrap().pilot);

        game.step();
        let p1_after = game.world.ship(game.pilot).unwrap().position;
        let p2_after = game.world.ship(p2_id).unwrap().position;
        assert!(p1_after.x < p1_before.x);
        assert!(p2_after.x > p2_before.x);
        assert!(game.recorded_input.pilots[1].fire);
        assert!(game.recorded_input.pilots[1].overdrive);
        assert_eq!(game.state_hash(), game.world.state_hash());
    }

    #[test]
    fn disconnected_second_pilot_is_flown_by_ai_and_recorded_as_that_input() {
        let mut game = WasmGame::new(0xD15C_0001).unwrap();
        assert!(game.enable_local_coop());
        assert!(game.set_squad_size(3));
        assert!(game.spawn_demo_virus(0, 225.0, 120.0));
        assert!(!game.set_peer_ai_takeover(2, true));
        assert!(game.set_peer_ai_takeover(1, true));
        assert!(!game.set_local_pilot_input(1, 1, 1.0, 0.0, true, false));

        game.step();

        assert!(game.recorded_input.pilots[1].fire);
        assert!(matches!(
            game.recorded_input.pilots[1].movement,
            MoveIntent::Axis(_)
        ));
        assert!(game.world.ship(game.second_pilot.unwrap()).unwrap().pilot);
        assert!(game.set_peer_ai_takeover(1, false));
        assert!(game.set_local_pilot_input(1, 1, 1.0, 0.0, true, false));
    }

    #[test]
    fn disconnected_lead_pilot_is_flown_by_ai_and_recorded_as_that_input() {
        let mut game = WasmGame::new(0xD15C_0002).unwrap();
        assert!(game.enable_local_coop());
        assert!(game.set_squad_size(2));
        assert!(game.set_peer_ai_takeover(0, true));
        assert!(!game.set_local_pilot_input(0, 1, 1.0, 0.0, true, false));
        assert!(game.set_local_pilot_input(1, 0, 0.0, 0.0, true, false));

        game.step();

        assert!(game.recorded_input.pilots[0].fire);
        assert!(matches!(
            game.recorded_input.pilots[0].movement,
            MoveIntent::Axis(_)
        ));
        assert!(game.world.ship(game.pilot).unwrap().pilot);
        assert!(game.set_peer_ai_takeover(0, false));
        assert!(game.set_local_pilot_input(0, 1, 1.0, 0.0, true, false));
    }

    #[test]
    fn local_two_player_replay_round_trips_both_pilots_and_can_seek() {
        fn configured(seed: u32) -> WasmGame {
            let mut game = WasmGame::new(seed).unwrap();
            assert!(game.set_run_mode(0, 30, seed, 0));
            assert!(game.enable_local_coop());
            assert!(game.set_squad_size(3));
            assert!(game.configure_ship(0, 0, u8::MAX, false, false, 0));
            assert!(game.configure_ship(1, 1, u8::MAX, false, false, 255));
            assert!(game.configure_ship(2, 2, u8::MAX, false, false, 4));
            game
        }

        let seed = 0x2A11_0060;
        let mut source = configured(seed);
        let mut hash_at_sixty = 0;
        for tick in 1..=120 {
            let horizontal = if tick % 40 < 20 { 1.0 } else { -1.0 };
            let vertical = if tick % 30 < 15 { 0.35 } else { -0.35 };
            assert!(source.set_local_pilot_input(0, 1, horizontal, 0.0, true, tick % 60 == 0));
            assert!(source.set_local_pilot_input(
                1,
                1,
                -horizontal,
                vertical,
                true,
                tick % 45 == 0
            ));
            let hash = source.step();
            if tick == 60 {
                hash_at_sixty = hash;
            }
        }
        let share_data = source.replay_bytes();
        let replay = Replay::decode(&share_data).unwrap();
        assert!(replay.frames.iter().any(|frame| {
            frame.input.pilots[1].fire
                && matches!(frame.input.pilots[1].movement, MoveIntent::Axis(_))
        }));

        let mut replay_player = configured(seed);
        assert!(replay_player.load_replay(&share_data));
        for _ in 0..120 {
            replay_player.step();
        }
        assert_eq!(replay_player.state_hash(), source.state_hash());
        assert_eq!(replay_player.replay_error_tick(), 0);
        assert!(replay_player.seek_replay(60));
        assert_eq!(replay_player.state_hash(), hash_at_sixty);
        assert!(replay_player.local_coop_enabled());
    }

    #[test]
    fn squad_configuration_and_command_codes_are_bounded() {
        let mut game = WasmGame::new(19).unwrap();
        assert!(!game.set_squad_size(0));
        assert!(!game.set_squad_size(11));
        assert!(game.set_squad_size(10));
        assert_eq!(game.squad_size(), 10);
        assert_eq!(game.render[2], 10.0);

        for command in 0..=4 {
            assert!(game.set_squad_command(command));
            assert_eq!(game.render[5], f32::from(command));
        }
        assert!(!game.set_squad_command(5));
        game.step();
        assert!(!game.all_out_pending);
        assert_eq!(game.coordinator.command, SquadCommand::AllOutOverdrive);
        assert!(!game.set_squad_size(1));
    }

    #[test]
    fn campaign_hangar_configuration_applies_loadouts_and_personalities() {
        let mut game = WasmGame::new(0xCAFE_002A).unwrap();
        assert!(game.set_run_mode(0, 30, 0xCAFE_002A, 0));
        assert_eq!(game.world.run_mode(), Some(RunMode::Campaign { level: 30 }));
        assert!(game.set_squad_size(2));
        assert!(game.configure_ship(0, 0, 1, false, false, 1));
        assert!(game.configure_ship(1, 0, u8::MAX, true, false, 4));
        assert_eq!(
            game.world.weapon_loadout(game.world.ship_id_at(0).unwrap()),
            Some([Some(WeaponId::W01Ricochet), Some(WeaponId::W02Flame)])
        );
        assert_eq!(game.personalities[0], AIPersonality::GUARDIAN);
        assert!(!game.configure_ship(2, 0, u8::MAX, false, false, 0));
        assert!(!game.set_run_mode(0, 31, 0xCAFE_002A, 0));
    }

    #[test]
    fn render_snapshot_contains_live_friendly_and_hostile_ordnance() {
        let mut game = WasmGame::new(0x00B0_1137).unwrap();
        game.world
            .spawn_enemy_orb(starsweep_core::EnemyOrbSpec {
                position: Vec2::new(64.0, 88.0),
                ..starsweep_core::EnemyOrbSpec::default()
            })
            .unwrap();
        for _ in 0..12 {
            game.step();
        }
        assert!(
            game.render[7] > 0.0,
            "main-weapon projectiles must be packed"
        );
        assert_eq!(game.render[RENDER_META_START], 1.0);
        assert_eq!(game.render[RENDER_META_START + 1], 1.0);
        let enemy_orb = ENEMY_ORB_RENDER_START;
        assert!(game.render[enemy_orb].is_finite());
        assert!(game.render[enemy_orb + 1].is_finite());
        let projectile = PROJECTILE_RENDER_START;
        assert!(game.render[projectile].is_finite());
        assert!(game.render[projectile + 4] > 0.0);
    }

    #[test]
    fn render_snapshot_reports_campaign_level_and_director_wave_progress_separately() {
        let mut game = WasmGame::new(0xD1EC_7001).unwrap();
        assert!(game.set_run_mode(0, 24, 0xD1EC_7001, 0));
        let state = game.world.director_state().unwrap();

        assert_eq!(game.render[RENDER_META_START + 1], 24.0);
        assert_eq!(
            game.render[RENDER_META_START + 14],
            f32::from(state.current_budget_wave) + 1.0
        );
        assert_eq!(
            game.render[RENDER_META_START + 15],
            state.remaining_planned_enemies as f32
        );
        assert!(game.render[RENDER_META_START + 15] > 0.0);
    }

    #[test]
    fn configured_squad_replay_round_trips_checkpoints_and_supports_takeover() {
        fn configured(seed: u32) -> WasmGame {
            let mut game = WasmGame::new(seed).unwrap();
            assert!(game.set_run_mode(0, 30, seed, 0));
            assert!(game.set_squad_size(2));
            assert!(game.configure_ship(0, 0, 1, false, false, 1));
            assert!(game.configure_ship(1, 0, u8::MAX, false, false, 4));
            game
        }

        let seed = 0x51A7_0001;
        let mut source = configured(seed);
        let mut hash_at_sixty = 0;
        for tick in 1..=120 {
            let hash = source.step();
            if tick == 60 {
                hash_at_sixty = hash;
            }
        }
        let share_data = source.replay_bytes();
        let replay = Replay::decode(&share_data).unwrap();
        assert_eq!(replay.seed, u64::from(seed));
        assert_eq!(replay.mode, 0);
        assert_eq!(replay.level, 30);

        let mut replay_player = configured(seed);
        assert!(replay_player.load_replay(&share_data));
        for _ in 0..120 {
            replay_player.step();
        }
        assert_eq!(replay_player.world.state_hash(), source.world.state_hash());
        assert_eq!(replay_player.replay_error_tick(), 0);
        assert!(replay_player.replay_is_complete());
        assert!(replay_player.seek_replay(60));
        assert_eq!(replay_player.world.state_hash(), hash_at_sixty);
        assert!(replay_player.take_over_replay());
        assert_eq!(replay_player.step(), replay_player.world.state_hash());
    }

    #[test]
    fn replay_seek_uses_periodic_keyframes_at_and_after_the_interval() {
        let seed = 0x51A7_0300;
        let mut source = WasmGame::new(seed).unwrap();
        assert!(source.configure_ship(0, 0, u8::MAX, false, false, u8::MAX));
        let mut expected_hashes = [0; 2];
        for tick in 1..=650 {
            let hash = source.step();
            if tick == 300 {
                expected_hashes[0] = hash;
            } else if tick == 650 {
                expected_hashes[1] = hash;
            }
        }

        let mut replay_player = WasmGame::new(seed).unwrap();
        assert!(replay_player.load_replay(&source.replay_bytes()));
        for _ in 0..650 {
            replay_player.step();
        }
        let playback = replay_player.replay_playback.as_ref().unwrap();
        assert_eq!(
            playback
                .keyframes
                .iter()
                .map(|keyframe| keyframe.tick)
                .collect::<Vec<_>>(),
            [0, 300, 600]
        );

        assert!(replay_player.seek_replay(300));
        assert_eq!(replay_player.state_hash(), expected_hashes[0]);
        assert!(replay_player.seek_replay(650));
        assert_eq!(replay_player.state_hash(), expected_hashes[1]);
        assert_eq!(replay_player.replay_error_tick(), 0);
    }

    #[test]
    fn encyclopedia_sandbox_uses_the_selected_rank_loadout_and_handoff() {
        let mut game = WasmGame::new(0xEC0_0002).unwrap();
        assert!(game.start_encyclopedia_sandbox(
            6,
            1,
            0,
            1,
            WeaponId::W01Ricochet as u8,
            WeaponId::W16ChainLightning as u8,
            true,
            false,
        ));
        assert!(game.encyclopedia_sandbox_active());
        assert!(game.peer_ai_takeover[0]);
        let ship = game.world.ship_id_at(0).unwrap();
        let virus = game.world.virus_id_at(0).unwrap();
        assert_eq!(game.world.virus(virus).unwrap().rank, EnemyRank::Elite);
        assert_eq!(
            game.world.weapon_loadout(ship),
            Some([
                Some(WeaponId::W01Ricochet),
                Some(WeaponId::W16ChainLightning)
            ])
        );
        assert!(game.set_encyclopedia_sandbox_ai(false));
        assert!(!game.peer_ai_takeover[0]);
        game.set_pointer(300.0, 500.0, true);
        let position_before = game.world.ship(ship).unwrap().position;
        let tick_before = game.tick();
        game.step();
        assert!(game.tick() > tick_before);
        assert_ne!(game.world.ship(ship).unwrap().position, position_before);
        assert!(game.set_encyclopedia_sandbox_ai(true));
        assert!(game.peer_ai_takeover[0]);
    }

    #[test]
    fn encyclopedia_sandbox_reaches_each_selected_boss_phase() {
        for phase in 1..=3 {
            let mut game = WasmGame::new(0xEC0_0003).unwrap();
            assert!(game.start_encyclopedia_sandbox(
                1,
                3,
                0,
                phase,
                WeaponId::W01Ricochet as u8,
                u8::MAX,
                false,
                false,
            ));
            assert_eq!(game.audio_boss_phase(), phase);
            assert!(game.tick() > 0);
            assert!(game.render_data_len() > 0);
        }
    }

    #[test]
    fn encyclopedia_sandbox_rejects_invalid_catalog_indices() {
        let mut game = WasmGame::new(0xEC0_0004).unwrap();
        assert!(!game.start_encyclopedia_sandbox(
            21,
            0,
            0,
            1,
            WeaponId::W01Ricochet as u8,
            u8::MAX,
            false,
            false,
        ));
        assert!(!game.start_encyclopedia_sandbox(
            0,
            3,
            20,
            1,
            WeaponId::W01Ricochet as u8,
            u8::MAX,
            false,
            false,
        ));
        assert!(!game.encyclopedia_sandbox_active());
    }
}
