use starsweep_content::{
    boss_at_level, boss_spec, sector_for_level, virus_spec, BossId, FormationId, SectorId, VirusId,
    VirusRole, BOSS_SPECS, VIRUS_SPECS,
};
use starsweep_economy::EconomyCurve;

pub const TICKS_PER_SECOND: u64 = 60;
pub const GLOBAL_BOSS_CAP: u8 = 4;
pub const SPAWN_QUEUE_CAPACITY: usize = 32;
pub const DEFERRED_QUEUE_CAPACITY: usize = 32;
pub const IN_FLIGHT_CAPACITY: usize = 32;
pub const MAX_EVENTS_PER_TICK: usize = 16;
pub const MAX_BOSSES_PER_PACK: u8 = 12;
pub const MAX_ALIVE_SOFT_CAP: u16 = 24;
pub const BOSS_PHASE_COOLDOWN_TICKS: u64 = 108;
pub const BOSS_WARNING_TICKS: u64 = 72;
pub const BOSS_ENTRY_DEADLINE_TICKS: u64 = 14 * TICKS_PER_SECOND;
pub const EMPTY_SCREEN_FALLBACK_TICKS: u64 = 12 * TICKS_PER_SECOND;
pub const BOSS_PRESSURE_TIMEOUT_TICKS: u64 = 8 * TICKS_PER_SECOND;
pub const BOSS_PRESSURE_HP_PERMILLE: u16 = 700;
pub const LEADING_WAVE_CLEAR_EHP_PERMILLE: u16 = 150;
pub const DEBUT_HINT_TICKS: u16 = 150;
pub const CAMPAIGN_WAVE_COUNT: usize = 6;
const SPECIES_BUDGET_WIDTH: usize = 21;
const CAMPAIGN_WAVE_DURATIONS: [u64; CAMPAIGN_WAVE_COUNT] = [300, 600, 600, 180, 1_920, 600];
const CAMPAIGN_ENEMY_HEALTH_PERMILLE: u16 = 1_600;
const CAMPAIGN_BOSS_HEALTH_PERMILLE: u16 = 2_200;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum SpawnKind {
    Regular,
    Elite,
    Tutorial,
    Debut,
    Boss,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct SpawnRequest {
    pub virus: VirusId,
    pub kind: SpawnKind,
    pub boss: Option<BossId>,
    pub threat_cost: u8,
    pub health_scale_permille: u16,
    pub formation: Option<FormationId>,
    pub formation_slot: u8,
    pub formation_group: u32,
}

impl SpawnRequest {
    #[must_use]
    pub fn regular(virus: VirusId) -> Self {
        Self::virus(virus, SpawnKind::Regular)
    }

    #[must_use]
    pub fn elite(virus: VirusId) -> Self {
        Self::virus(virus, SpawnKind::Elite)
    }

    #[must_use]
    pub fn tutorial(virus: VirusId) -> Self {
        Self::virus(virus, SpawnKind::Tutorial)
    }

    #[must_use]
    pub fn debut(virus: VirusId) -> Self {
        Self::virus(virus, SpawnKind::Debut)
    }

    #[must_use]
    pub fn boss(id: BossId) -> Option<Self> {
        let spec = boss_spec(id)?;
        Some(Self {
            virus: spec.virus,
            kind: SpawnKind::Boss,
            boss: Some(id),
            threat_cost: 0,
            health_scale_permille: 1_000,
            formation: None,
            formation_slot: 0,
            formation_group: 0,
        })
    }

    #[must_use]
    pub const fn in_formation(mut self, formation: FormationId, group: u32, slot: u8) -> Self {
        self.formation = Some(formation);
        self.formation_group = group;
        self.formation_slot = slot;
        self
    }

    fn virus(virus: VirusId, kind: SpawnKind) -> Self {
        let health_scale_permille = match kind {
            SpawnKind::Tutorial | SpawnKind::Debut => 350,
            SpawnKind::Elite => 1_500,
            SpawnKind::Regular | SpawnKind::Boss => 1_000,
        };
        Self {
            virus,
            kind,
            boss: None,
            threat_cost: 1,
            health_scale_permille,
            formation: None,
            formation_slot: 0,
            formation_group: 0,
        }
    }

    fn normalized(self) -> Option<Self> {
        if self.kind == SpawnKind::Boss {
            let boss = self.boss?;
            let spec = boss_spec(boss)?;
            if self.virus != spec.virus {
                return None;
            }
            return Some(Self {
                virus: spec.virus,
                kind: SpawnKind::Boss,
                boss: Some(boss),
                threat_cost: 0,
                health_scale_permille: 1_000,
                formation: self.formation,
                formation_slot: self.formation_slot,
                formation_group: self.formation_group,
            });
        }
        if self.boss.is_some() {
            return None;
        }
        let spec = virus_spec(self.virus)?;
        let (threat_cost, health_scale_permille) = match self.kind {
            SpawnKind::Regular => (threat_weight(spec.role), 1_000),
            SpawnKind::Elite => (threat_weight(spec.role).saturating_mul(2), 1_500),
            SpawnKind::Tutorial | SpawnKind::Debut => (1, 350),
            SpawnKind::Boss => unreachable!(),
        };
        Some(Self {
            virus: self.virus,
            kind: self.kind,
            boss: None,
            threat_cost,
            health_scale_permille,
            formation: self.formation,
            formation_slot: self.formation_slot,
            formation_group: self.formation_group,
        })
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum QueueError {
    UnknownVirus,
    UnknownBoss,
    InvalidRequest,
    LockedVirus { unlock_level: u16 },
    TutorialOutsideWindow { unlock_level: u16 },
    BossNotUnlocked { unlock_level: u16 },
    BossCapReached,
    SpawnQueueFull,
    DeferredQueueFull,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum SpawnReportError {
    UnknownTicket,
    RequeueFull,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum PacingBeat {
    Warmup,
    Skirmish,
    Surge,
    Breather,
    Climax,
    BossEncounter,
    Encore,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum BossEntryReason {
    LeadingWaveCleared,
    Deadline,
    Immediate,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum BossPressureTrigger {
    HpThreshold,
    Timeout,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum DirectorEvent {
    BeatChanged {
        from: PacingBeat,
        to: PacingBeat,
    },
    BossWarning {
        boss: BossId,
        reason: BossEntryReason,
    },
    BossActStarted {
        act: u8,
        roster: [BossId; 5],
    },
    DebutHint {
        virus: VirusId,
        duration_ticks: u16,
    },
    EmptyScreenFallback {
        virus: VirusId,
    },
    BossPressureWave {
        trigger: BossPressureTrigger,
    },
    Spawn {
        ticket: u32,
        request: SpawnRequest,
    },
}

#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
pub struct DirectorFrame {
    pub alive_non_bosses: u16,
    pub alive_bosses: u8,
    pub live_non_boss_threat: u16,
    pub leading_wave_ehp_permille: u16,
    pub boss_hp_permille: Option<u16>,
    pub enemy_projectiles: u16,
    pub downed_allies: u8,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct DirectorState {
    pub level: u16,
    pub tick: u64,
    pub beat: PacingBeat,
    pub threat_budget: u16,
    pub remaining_threat_budget: u16,
    pub alive_soft_cap: u16,
    pub tension_permille: u16,
    pub effective_boss_count: u16,
    pub spawn_queue_len: u8,
    pub deferred_queue_len: u8,
    pub in_flight_len: u8,
    pub current_budget_wave: u8,
    pub remaining_wave_budget: u32,
    pub remaining_planned_enemies: u32,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct TickEvents {
    state: DirectorState,
    items: [Option<DirectorEvent>; MAX_EVENTS_PER_TICK],
    len: u8,
}

impl TickEvents {
    fn new(state: DirectorState) -> Self {
        Self {
            state,
            items: [None; MAX_EVENTS_PER_TICK],
            len: 0,
        }
    }

    fn push(&mut self, event: DirectorEvent) -> bool {
        if usize::from(self.len) >= MAX_EVENTS_PER_TICK {
            return false;
        }
        self.items[usize::from(self.len)] = Some(event);
        self.len += 1;
        true
    }

    fn remaining_capacity(&self) -> usize {
        MAX_EVENTS_PER_TICK - usize::from(self.len)
    }

    #[must_use]
    pub const fn state(&self) -> DirectorState {
        self.state
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.len as usize
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[must_use]
    pub fn get(&self, index: usize) -> Option<DirectorEvent> {
        self.items.get(index).copied().flatten()
    }

    pub fn iter(&self) -> impl Iterator<Item = DirectorEvent> + '_ {
        self.items[..usize::from(self.len)]
            .iter()
            .filter_map(|event| *event)
    }

    pub fn into_events(self) -> impl Iterator<Item = DirectorEvent> {
        let len = usize::from(self.len);
        self.items.into_iter().take(len).flatten()
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct VirusPool {
    ids: [Option<VirusId>; 21],
    len: u8,
}

impl VirusPool {
    fn empty() -> Self {
        Self {
            ids: [None; 21],
            len: 0,
        }
    }

    fn push(&mut self, id: VirusId) {
        self.ids[usize::from(self.len)] = Some(id);
        self.len += 1;
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.len as usize
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[must_use]
    pub fn get(&self, index: usize) -> Option<VirusId> {
        if index >= usize::from(self.len) {
            return None;
        }
        self.ids[index]
    }

    #[must_use]
    pub fn contains(&self, id: VirusId) -> bool {
        self.ids[..usize::from(self.len)].contains(&Some(id))
    }

    pub fn iter(&self) -> impl Iterator<Item = VirusId> + '_ {
        self.ids[..usize::from(self.len)]
            .iter()
            .filter_map(|id| *id)
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct BossPhasePlan {
    pub boss_count: u16,
    pub phase_count: u16,
}

impl BossPhasePlan {
    #[must_use]
    pub const fn bosses_in_phase(self, phase_index: u16) -> Option<u8> {
        if phase_index >= self.phase_count {
            return None;
        }
        let already_assigned = phase_index * GLOBAL_BOSS_CAP as u16;
        let remaining = self.boss_count - already_assigned;
        Some(if remaining > GLOBAL_BOSS_CAP as u16 {
            GLOBAL_BOSS_CAP
        } else {
            remaining as u8
        })
    }
}

#[must_use]
pub fn boss_act_roster(level: u16, act: u8) -> Option<[BossId; 5]> {
    if !is_endgame_boss_level(level) || act >= 4 {
        return None;
    }
    let plan = crate::campaign::budget_for_level(u32::from(level))?;
    let wave = plan
        .waves
        .iter()
        .filter(|wave| wave.boss_count > 0)
        .nth(usize::from(act))?;
    (wave.boss_count == 5).then(|| {
        core::array::from_fn(|slot| wave.bosses[slot].expect("five-Boss act roster is complete"))
    })
}

#[must_use]
pub const fn build_pure_boss_phases(boss_count: u16) -> BossPhasePlan {
    let cap = GLOBAL_BOSS_CAP as u16;
    let phase_count = boss_count.div_ceil(cap);
    BossPhasePlan {
        boss_count,
        phase_count,
    }
}

#[must_use]
pub const fn boss_pack_size(level: u16) -> u8 {
    if level < 200 {
        1
    } else if level < 250 {
        3
    } else {
        let growth = (level - 250) / 25;
        let pack = 4 + growth;
        if pack > MAX_BOSSES_PER_PACK as u16 {
            MAX_BOSSES_PER_PACK
        } else {
            pack as u8
        }
    }
}

#[must_use]
pub fn eligible_regular_viruses(level: u16) -> VirusPool {
    let mut pool = VirusPool::empty();
    for spec in VIRUS_SPECS {
        if spec.unlock_level <= level {
            pool.push(spec.id);
        }
    }
    pool
}

#[must_use]
pub fn eligible_tutorial_viruses(level: u16) -> VirusPool {
    let mut pool = VirusPool::empty();
    for spec in VIRUS_SPECS {
        if spec.unlock_level > level && spec.unlock_level.saturating_sub(level) <= 5 {
            pool.push(spec.id);
        }
    }
    pool
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum QueueOrigin {
    Spawn,
    Deferred,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
struct QueuedSpawn {
    request: SpawnRequest,
    automatic_boss: bool,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
struct Reservation {
    ticket: u32,
    queued: QueuedSpawn,
    origin: QueueOrigin,
}

#[derive(Clone)]
struct FixedQueue<T: Copy, const N: usize> {
    entries: [Option<T>; N],
    head: usize,
    len: usize,
}

impl<T: Copy, const N: usize> FixedQueue<T, N> {
    fn new() -> Self {
        Self {
            entries: [None; N],
            head: 0,
            len: 0,
        }
    }

    fn push_back(&mut self, item: T) -> bool {
        if self.len == N {
            return false;
        }
        let index = (self.head + self.len) % N;
        self.entries[index] = Some(item);
        self.len += 1;
        true
    }

    fn push_front(&mut self, item: T) -> bool {
        if self.len == N {
            return false;
        }
        self.head = (self.head + N - 1) % N;
        self.entries[self.head] = Some(item);
        self.len += 1;
        true
    }

    fn pop_front(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        let item = self.entries[self.head].take();
        self.head = (self.head + 1) % N;
        self.len -= 1;
        item
    }

    fn remove(&mut self, offset: usize) -> Option<T> {
        if offset >= self.len {
            return None;
        }
        let index = (self.head + offset) % N;
        let item = self.entries[index].take()?;
        for shift in offset..self.len - 1 {
            let from = (self.head + shift + 1) % N;
            let to = (self.head + shift) % N;
            self.entries[to] = self.entries[from].take();
        }
        self.len -= 1;
        Some(item)
    }

    fn front(&self) -> Option<T> {
        self.entries[self.head]
    }

    fn len(&self) -> usize {
        self.len
    }

    fn iter(&self) -> impl Iterator<Item = T> + '_ {
        (0..self.len).filter_map(|offset| self.entries[(self.head + offset) % N])
    }
}

#[derive(Clone)]
pub struct SpawnDirector {
    level: u16,
    seed: u64,
    tick: u64,
    frame: DirectorFrame,
    beat: PacingBeat,
    spawn_queue: FixedQueue<QueuedSpawn, SPAWN_QUEUE_CAPACITY>,
    deferred_queue: FixedQueue<QueuedSpawn, DEFERRED_QUEUE_CAPACITY>,
    in_flight: [Option<Reservation>; IN_FLIGHT_CAPACITY],
    next_ticket: u32,
    tutorial_spawn_scheduled: bool,
    debut_spawn_scheduled: bool,
    leading_wave_spawned: bool,
    boss_warning_tick: Option<u64>,
    boss_warning_reason: Option<BossEntryReason>,
    auto_bosses_spawned: u8,
    auto_bosses_spawned_this_act: u8,
    finale_current_act: Option<u8>,
    finale_act_warning_tick: Option<u64>,
    pressure_wave_sent: bool,
    first_boss_spawn_tick: Option<u64>,
    last_boss_activation_tick: Option<u64>,
    last_successful_spawn_tick: u64,
    last_empty_fallback_tick: Option<u64>,
    recent_regular_viruses: [Option<VirusId>; 2],
    campaign_wave_budgets: [u32; CAMPAIGN_WAVE_COUNT],
    remaining_species_budget: [[u32; SPECIES_BUDGET_WIDTH]; CAMPAIGN_WAVE_COUNT],
    active_campaign_wave: usize,
    campaign_wave_started_tick: u64,
    tension_permille: u16,
}

impl SpawnDirector {
    #[must_use]
    pub fn new(level: u16) -> Self {
        Self::with_seed(level, 0)
    }

    #[must_use]
    pub fn with_seed(level: u16, seed: u64) -> Self {
        Self::with_recent_species(level, seed, [None; 2])
    }

    /// Creates a director with the last two mechanisms inherited from prior levels.
    #[must_use]
    pub fn with_recent_species(
        level: u16,
        seed: u64,
        recent_regular_viruses: [Option<VirusId>; 2],
    ) -> Self {
        let plan_level = u32::from(level.max(1)).min(500);
        let plan = crate::campaign::budget_for_level(plan_level)
            .expect("the director plan covers campaign and endless levels through 500");
        let campaign_wave_budgets = plan.waves.map(|wave| wave.total_species_budget());
        let remaining_species_budget = plan.waves.map(|wave| wave.species_counts);
        Self {
            level: level.max(1),
            seed,
            tick: 0,
            frame: DirectorFrame::default(),
            beat: PacingBeat::Warmup,
            spawn_queue: FixedQueue::new(),
            deferred_queue: FixedQueue::new(),
            in_flight: [None; IN_FLIGHT_CAPACITY],
            next_ticket: 1,
            tutorial_spawn_scheduled: false,
            debut_spawn_scheduled: false,
            leading_wave_spawned: false,
            boss_warning_tick: None,
            boss_warning_reason: None,
            auto_bosses_spawned: 0,
            auto_bosses_spawned_this_act: 0,
            finale_current_act: None,
            finale_act_warning_tick: None,
            pressure_wave_sent: false,
            first_boss_spawn_tick: None,
            last_boss_activation_tick: None,
            last_successful_spawn_tick: 0,
            last_empty_fallback_tick: None,
            recent_regular_viruses,
            campaign_wave_budgets,
            remaining_species_budget,
            active_campaign_wave: 0,
            campaign_wave_started_tick: 0,
            tension_permille: 0,
        }
    }

    #[must_use]
    pub const fn level(&self) -> u16 {
        self.level
    }

    #[must_use]
    pub const fn tick_count(&self) -> u64 {
        self.tick
    }

    #[must_use]
    pub const fn threat_budget(&self) -> u16 {
        threat_budget_for_level(self.level)
    }

    #[must_use]
    pub fn remaining_planned_enemies(&self) -> u32 {
        self.remaining_species_budget
            .iter()
            .flat_map(|wave| wave.iter())
            .copied()
            .sum()
    }

    #[must_use]
    pub const fn alive_soft_cap(&self) -> u16 {
        alive_soft_cap_for_level(self.level)
    }

    #[must_use]
    pub fn spawn_queue_len(&self) -> usize {
        self.spawn_queue.len()
    }

    #[must_use]
    pub fn deferred_queue_len(&self) -> usize {
        self.deferred_queue.len()
    }

    #[must_use]
    pub fn in_flight_len(&self) -> usize {
        self.in_flight.iter().flatten().count()
    }

    #[must_use]
    pub fn effective_boss_count(&self) -> u16 {
        u16::from(self.frame.alive_bosses)
            .saturating_add(self.queued_boss_count())
            .saturating_add(self.in_flight_boss_count())
    }

    /// Current deterministic pacing snapshot after all spawn reports for the tick.
    #[must_use]
    pub fn snapshot(&self) -> DirectorState {
        self.state()
    }

    /// Hashes all director state that can affect a later spawn decision.
    #[must_use]
    pub fn state_fingerprint(&self) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325;
        for value in [
            u64::from(self.level),
            self.seed,
            self.tick,
            self.beat as u64,
            u64::from(self.frame.alive_non_bosses),
            u64::from(self.frame.alive_bosses),
            u64::from(self.frame.live_non_boss_threat),
            u64::from(self.frame.leading_wave_ehp_permille),
            u64::from(self.frame.boss_hp_permille.unwrap_or(u16::MAX)),
            u64::from(self.frame.enemy_projectiles),
            u64::from(self.frame.downed_allies),
            u64::from(self.next_ticket),
            self.tutorial_spawn_scheduled as u64,
            self.debut_spawn_scheduled as u64,
            self.leading_wave_spawned as u64,
            u64::from(self.auto_bosses_spawned),
            u64::from(self.auto_bosses_spawned_this_act),
            u64::from(self.finale_current_act.unwrap_or(u8::MAX)),
            self.pressure_wave_sent as u64,
            self.boss_warning_tick.unwrap_or(u64::MAX),
            self.finale_act_warning_tick.unwrap_or(u64::MAX),
            self.first_boss_spawn_tick.unwrap_or(u64::MAX),
            self.last_boss_activation_tick.unwrap_or(u64::MAX),
            self.last_successful_spawn_tick,
            self.last_empty_fallback_tick.unwrap_or(u64::MAX),
            self.active_campaign_wave as u64,
            self.campaign_wave_started_tick,
            u64::from(self.tension_permille),
        ] {
            hash_word(&mut hash, value);
        }
        hash_word(
            &mut hash,
            self.boss_warning_reason
                .map_or(u64::MAX, |reason| reason as u64),
        );
        for virus in self.recent_regular_viruses {
            hash_word(
                &mut hash,
                virus.map_or(u64::MAX, |id| {
                    VIRUS_SPECS
                        .iter()
                        .position(|spec| spec.id == id)
                        .unwrap_or_default() as u64
                }),
            );
        }
        for wave in &self.remaining_species_budget {
            for remaining in wave {
                hash_word(&mut hash, u64::from(*remaining));
            }
        }
        hash_word(&mut hash, self.spawn_queue.len() as u64);
        for queued in self.spawn_queue.iter() {
            hash_queued_spawn(&mut hash, queued);
        }
        hash_word(&mut hash, self.deferred_queue.len() as u64);
        for queued in self.deferred_queue.iter() {
            hash_queued_spawn(&mut hash, queued);
        }
        for (index, reservation) in self.in_flight.iter().enumerate() {
            hash_word(&mut hash, index as u64);
            let Some(reservation) = reservation else {
                hash_word(&mut hash, 0);
                continue;
            };
            hash_word(&mut hash, 1);
            hash_word(&mut hash, u64::from(reservation.ticket));
            hash_word(&mut hash, reservation.origin as u64);
            hash_queued_spawn(&mut hash, reservation.queued);
        }
        hash
    }

    #[must_use]
    pub const fn tension_permille(&self) -> u16 {
        self.tension_permille
    }

    /// Most recently successful regular or elite species, newest first.
    #[must_use]
    pub const fn recent_regular_viruses(&self) -> [Option<VirusId>; 2] {
        self.recent_regular_viruses
    }

    pub fn enqueue(&mut self, request: SpawnRequest) -> Result<(), QueueError> {
        let normalized = self.validate_request(request)?;
        self.enqueue_to(QueueOrigin::Spawn, normalized, false)
    }

    pub fn enqueue_deferred(&mut self, request: SpawnRequest) -> Result<(), QueueError> {
        let normalized = self.validate_request(request)?;
        self.enqueue_to(QueueOrigin::Deferred, normalized, false)
    }

    pub fn report_spawn_result(
        &mut self,
        ticket: u32,
        spawned: bool,
    ) -> Result<(), SpawnReportError> {
        let Some(index) = self
            .in_flight
            .iter()
            .position(|slot| slot.is_some_and(|reservation| reservation.ticket == ticket))
        else {
            return Err(SpawnReportError::UnknownTicket);
        };
        let reservation = self.in_flight[index]
            .take()
            .expect("reservation index checked");
        if !spawned {
            if self
                .queue_mut(reservation.origin)
                .push_front(reservation.queued)
            {
                return Ok(());
            }
            self.in_flight[index] = Some(reservation);
            return Err(SpawnReportError::RequeueFull);
        }

        self.last_successful_spawn_tick = self.tick;
        match reservation.queued.request.kind {
            SpawnKind::Boss => {
                self.frame.alive_bosses = self.frame.alive_bosses.saturating_add(1);
                if reservation.queued.automatic_boss {
                    self.auto_bosses_spawned = self.auto_bosses_spawned.saturating_add(1);
                    if is_endgame_boss_level(self.level) {
                        self.auto_bosses_spawned_this_act =
                            self.auto_bosses_spawned_this_act.saturating_add(1);
                    }
                }
                if self.frame.alive_bosses == 0 {
                    self.first_boss_spawn_tick = Some(self.tick);
                    self.pressure_wave_sent = false;
                }
                self.first_boss_spawn_tick.get_or_insert(self.tick);
            }
            SpawnKind::Regular | SpawnKind::Elite | SpawnKind::Tutorial | SpawnKind::Debut => {
                self.frame.alive_non_bosses = self.frame.alive_non_bosses.saturating_add(1);
                self.frame.live_non_boss_threat = self
                    .frame
                    .live_non_boss_threat
                    .saturating_add(u16::from(reservation.queued.request.threat_cost));
                self.leading_wave_spawned = true;
                if matches!(
                    reservation.queued.request.kind,
                    SpawnKind::Regular | SpawnKind::Elite
                ) {
                    self.recent_regular_viruses[1] = self.recent_regular_viruses[0];
                    self.recent_regular_viruses[0] = Some(reservation.queued.request.virus);
                }
            }
        }
        Ok(())
    }

    pub fn advance(&mut self, frame: DirectorFrame) -> TickEvents {
        self.tick = self.tick.saturating_add(1);
        self.frame = frame;
        self.frame.leading_wave_ehp_permille = self.frame.leading_wave_ehp_permille.min(1_000);
        self.frame.boss_hp_permille = self.frame.boss_hp_permille.map(|hp| hp.min(1_000));
        self.advance_completed_campaign_waves();

        let previous_beat = self.beat;
        self.beat = self.beat_for_tick();
        let mut events = TickEvents::new(self.state());
        if previous_beat != self.beat {
            events.push(DirectorEvent::BeatChanged {
                from: previous_beat,
                to: self.beat,
            });
        }

        self.schedule_tutorial_spawn();
        self.schedule_debut_spawn();
        self.schedule_boss_warning(&mut events);
        self.schedule_next_finale_act(&mut events);
        self.schedule_pressure_wave(&mut events);
        self.schedule_regular_wave();
        self.schedule_empty_screen_fallback(&mut events);
        self.dispatch_spawns(&mut events);
        self.update_tension();
        events.state = self.state();
        events
    }

    fn validate_request(&self, request: SpawnRequest) -> Result<SpawnRequest, QueueError> {
        let mut normalized = request.normalized().ok_or_else(|| {
            if request.kind == SpawnKind::Boss {
                QueueError::UnknownBoss
            } else {
                QueueError::InvalidRequest
            }
        })?;
        if normalized.kind == SpawnKind::Boss {
            let boss = normalized.boss.ok_or(QueueError::InvalidRequest)?;
            let spec = boss_spec(boss).ok_or(QueueError::UnknownBoss)?;
            if spec.unlock_level > self.level {
                return Err(QueueError::BossNotUnlocked {
                    unlock_level: spec.unlock_level,
                });
            }
            if self.effective_boss_count() >= u16::from(GLOBAL_BOSS_CAP) {
                return Err(QueueError::BossCapReached);
            }
        } else {
            let spec = virus_spec(normalized.virus).ok_or(QueueError::UnknownVirus)?;
            match normalized.kind {
                SpawnKind::Tutorial => {
                    if spec.unlock_level <= self.level
                        || spec.unlock_level.saturating_sub(self.level) > 5
                    {
                        return Err(QueueError::TutorialOutsideWindow {
                            unlock_level: spec.unlock_level,
                        });
                    }
                }
                SpawnKind::Debut => {
                    if spec.unlock_level != self.level {
                        return Err(QueueError::LockedVirus {
                            unlock_level: spec.unlock_level,
                        });
                    }
                }
                SpawnKind::Regular | SpawnKind::Elite => {
                    if spec.unlock_level > self.level {
                        return Err(QueueError::LockedVirus {
                            unlock_level: spec.unlock_level,
                        });
                    }
                }
                SpawnKind::Boss => return Err(QueueError::InvalidRequest),
            }
        }
        normalized.health_scale_permille = self.campaign_health_scale(normalized);
        Ok(normalized)
    }

    fn campaign_health_scale(&self, request: SpawnRequest) -> u16 {
        if matches!(request.kind, SpawnKind::Tutorial | SpawnKind::Debut) {
            return request.health_scale_permille;
        }

        // These anchors match SimWorld::spawn_directed_virus. The curve is
        // multiplicative so regular, elite, and boss health retain their
        // authored level-one values. Tutorial and debut spawns keep fixed
        // reduced health for safe previews.
        let authored_health = match request.kind {
            SpawnKind::Boss => 4_000.0 + f64::from(self.level) * 25.0,
            SpawnKind::Elite => 90.0,
            SpawnKind::Regular | SpawnKind::Tutorial | SpawnKind::Debut => 30.0,
        };
        let adjusted_health = EconomyCurve::default().enemy_health(self.level, authored_health);
        let progression_scale = adjusted_health / authored_health;
        let encounter_scale = match request.kind {
            SpawnKind::Boss => CAMPAIGN_BOSS_HEALTH_PERMILLE,
            SpawnKind::Regular | SpawnKind::Elite => CAMPAIGN_ENEMY_HEALTH_PERMILLE,
            SpawnKind::Tutorial | SpawnKind::Debut => unreachable!(),
        };
        (f64::from(request.health_scale_permille) * f64::from(encounter_scale) / 1_000.0
            * progression_scale)
            .round()
            .clamp(1.0, f64::from(u16::MAX)) as u16
    }

    fn enqueue_to(
        &mut self,
        origin: QueueOrigin,
        request: SpawnRequest,
        automatic_boss: bool,
    ) -> Result<(), QueueError> {
        if request.kind == SpawnKind::Boss
            && self.effective_boss_count() >= u16::from(GLOBAL_BOSS_CAP)
        {
            return Err(QueueError::BossCapReached);
        }
        let queued = QueuedSpawn {
            request,
            automatic_boss,
        };
        if self.queue_mut(origin).push_back(queued) {
            Ok(())
        } else {
            Err(match origin {
                QueueOrigin::Spawn => QueueError::SpawnQueueFull,
                QueueOrigin::Deferred => QueueError::DeferredQueueFull,
            })
        }
    }

    fn queue_mut(
        &mut self,
        origin: QueueOrigin,
    ) -> &mut FixedQueue<QueuedSpawn, SPAWN_QUEUE_CAPACITY> {
        match origin {
            QueueOrigin::Spawn => &mut self.spawn_queue,
            QueueOrigin::Deferred => &mut self.deferred_queue,
        }
    }

    fn queued_boss_count(&self) -> u16 {
        self.spawn_queue
            .iter()
            .chain(self.deferred_queue.iter())
            .filter(|queued| queued.request.kind == SpawnKind::Boss)
            .count() as u16
    }

    fn in_flight_boss_count(&self) -> u16 {
        self.in_flight
            .iter()
            .flatten()
            .filter(|reservation| reservation.queued.request.kind == SpawnKind::Boss)
            .count() as u16
    }

    fn pending_auto_boss_count(&self) -> u16 {
        self.spawn_queue
            .iter()
            .chain(self.deferred_queue.iter())
            .filter(|queued| queued.automatic_boss && queued.request.kind == SpawnKind::Boss)
            .count() as u16
            + self
                .in_flight
                .iter()
                .flatten()
                .filter(|reservation| {
                    reservation.queued.automatic_boss
                        && reservation.queued.request.kind == SpawnKind::Boss
                })
                .count() as u16
    }

    fn pending_non_boss_count(&self) -> usize {
        self.spawn_queue
            .iter()
            .chain(self.deferred_queue.iter())
            .filter(|queued| queued.request.kind != SpawnKind::Boss)
            .count()
            + self
                .in_flight
                .iter()
                .flatten()
                .filter(|reservation| reservation.queued.request.kind != SpawnKind::Boss)
                .count()
    }

    fn pending_threat_cost(&self) -> u16 {
        self.in_flight
            .iter()
            .flatten()
            .filter(|reservation| reservation.queued.request.kind != SpawnKind::Boss)
            .map(|reservation| u16::from(reservation.queued.request.threat_cost))
            .sum()
    }

    fn pending_entity_count(&self) -> u16 {
        self.spawn_queue
            .len()
            .saturating_add(self.deferred_queue.len())
            .saturating_add(self.in_flight_len())
            .min(usize::from(u16::MAX)) as u16
    }

    fn active_entity_count(&self) -> u16 {
        self.frame
            .alive_non_bosses
            .saturating_add(u16::from(self.frame.alive_bosses))
    }

    fn regular_pool(&self) -> VirusPool {
        eligible_regular_viruses(self.level)
    }

    fn choose_regular_virus(&self, salt: u64) -> Option<VirusId> {
        let pool = self.regular_pool();
        if pool.is_empty() {
            return None;
        }
        let recent_roles = self
            .recent_regular_viruses
            .map(|id| id.and_then(virus_spec).map(|spec| spec.role));
        let sector = sector_for_level(u32::from(self.level)).map(|spec| spec.id);
        let mut weights = [0_u16; 21];
        let mut total_weight = 0_u32;
        for (index, virus) in pool.iter().enumerate() {
            let Some(spec) = virus_spec(virus) else {
                continue;
            };
            let sector_bonus = u16::from(sector_favors_role(sector, spec.role)) * 250;
            let counter_bonus = if recent_roles.contains(&Some(spec.role)) {
                0
            } else {
                400
            };
            let recent_discount = if self.recent_regular_viruses.contains(&Some(virus)) {
                2
            } else {
                1
            };
            let weight = (1_000 + sector_bonus + counter_bonus) / recent_discount;
            weights[index] = weight;
            total_weight = total_weight.saturating_add(u32::from(weight));
        }
        if total_weight == 0 {
            return None;
        }
        let mut ticket = deterministic_mix(self.seed ^ (u64::from(self.level) << 32) ^ salt)
            % u64::from(total_weight);
        for (index, weight) in weights.iter().copied().enumerate().take(pool.len()) {
            if ticket < u64::from(weight) {
                return pool.get(index);
            }
            ticket -= u64::from(weight);
        }
        None
    }

    fn schedule_tutorial_spawn(&mut self) {
        if self.tutorial_spawn_scheduled {
            return;
        }
        let Some(spec) = VIRUS_SPECS.iter().find(|spec| {
            spec.unlock_level > self.level && tutorial_start_level(spec.unlock_level) == self.level
        }) else {
            return;
        };
        let request = SpawnRequest::tutorial(spec.id).in_formation(
            formation_for_level(self.level),
            (u32::from(self.level) << 16) | 0x7000,
            0,
        );
        if let Ok(request) = self.validate_request(request) {
            if self.enqueue_to(QueueOrigin::Spawn, request, false).is_ok() {
                self.tutorial_spawn_scheduled = true;
            }
        }
    }

    fn schedule_debut_spawn(&mut self) {
        if self.debut_spawn_scheduled {
            return;
        }
        let Some(spec) = VIRUS_SPECS
            .iter()
            .find(|spec| spec.unlock_level == self.level && spec.unlock_level > 1)
        else {
            return;
        };
        let request = SpawnRequest::debut(spec.id).in_formation(
            debut_formation(spec.id),
            (u32::from(self.level) << 16) | 0x7000,
            1,
        );
        if let Ok(request) = self.validate_request(request) {
            if self.enqueue_to(QueueOrigin::Spawn, request, false).is_ok() {
                self.debut_spawn_scheduled = true;
            }
        }
    }

    fn schedule_boss_warning(&mut self, events: &mut TickEvents) {
        if !is_boss_level(self.level) || self.boss_warning_tick.is_some() {
            return;
        }
        let reason = if self.level >= 250 {
            Some(BossEntryReason::Immediate)
        } else if self.leading_wave_spawned
            && self.frame.leading_wave_ehp_permille <= LEADING_WAVE_CLEAR_EHP_PERMILLE
        {
            Some(BossEntryReason::LeadingWaveCleared)
        } else if self.elapsed_ticks() >= BOSS_ENTRY_DEADLINE_TICKS {
            Some(BossEntryReason::Deadline)
        } else {
            None
        };
        let Some(reason) = reason else {
            return;
        };
        let Some(boss) = boss_for_index(self.level, 0) else {
            return;
        };
        let finale_act = is_endgame_boss_level(self.level).then_some(0);
        if events.remaining_capacity() < 1 + usize::from(finale_act.is_some()) {
            return;
        }
        if events.push(DirectorEvent::BossWarning { boss, reason }) {
            self.boss_warning_tick = Some(self.tick);
            self.boss_warning_reason = Some(reason);
            self.beat = PacingBeat::BossEncounter;
            if let Some(act) = finale_act {
                let roster = boss_act_roster(self.level, act).expect("act zero is valid");
                events.push(DirectorEvent::BossActStarted { act, roster });
                self.finale_current_act = Some(act);
                self.finale_act_warning_tick = Some(self.tick);
                self.auto_bosses_spawned_this_act = 0;
            }
        }
    }

    fn schedule_next_finale_act(&mut self, events: &mut TickEvents) {
        if !is_endgame_boss_level(self.level)
            || self.auto_bosses_spawned_this_act < 5
            || self.effective_boss_count() != 0
            || events.remaining_capacity() < 2
        {
            return;
        }
        let Some(current_act) = self.finale_current_act else {
            return;
        };
        let next_act = current_act + 1;
        if next_act >= 4 {
            return;
        }
        let Some(roster) = boss_act_roster(self.level, next_act) else {
            return;
        };
        let boss = roster[0];
        events.push(DirectorEvent::BossWarning {
            boss,
            reason: BossEntryReason::Immediate,
        });
        events.push(DirectorEvent::BossActStarted {
            act: next_act,
            roster,
        });
        self.finale_current_act = Some(next_act);
        self.finale_act_warning_tick = Some(self.tick);
        self.auto_bosses_spawned_this_act = 0;
    }

    fn schedule_pressure_wave(&mut self, events: &mut TickEvents) {
        if self.pressure_wave_sent || self.frame.alive_bosses == 0 {
            return;
        }
        let Some(first_spawn_tick) = self.first_boss_spawn_tick else {
            return;
        };
        let trigger = if self
            .frame
            .boss_hp_permille
            .is_some_and(|hp| hp <= BOSS_PRESSURE_HP_PERMILLE)
        {
            Some(BossPressureTrigger::HpThreshold)
        } else if self.tick.saturating_sub(first_spawn_tick) >= BOSS_PRESSURE_TIMEOUT_TICKS {
            Some(BossPressureTrigger::Timeout)
        } else {
            None
        };
        let Some(trigger) = trigger else {
            return;
        };
        if events.push(DirectorEvent::BossPressureWave { trigger }) {
            self.pressure_wave_sent = true;
            self.enqueue_pressure_elites();
        }
    }

    fn enqueue_pressure_elites(&mut self) {
        for offset in 0_u64..3 {
            let Some(virus) =
                self.choose_regular_virus(self.tick.wrapping_add(offset.wrapping_mul(0x9e37_79b9)))
            else {
                break;
            };
            let Ok(request) = self.validate_request(SpawnRequest::elite(virus)) else {
                continue;
            };
            let available_threat = self
                .threat_budget()
                .saturating_sub(self.active_threat_with_inflight());
            if u16::from(request.threat_cost) > available_threat {
                continue;
            }
            if self.enqueue_to(QueueOrigin::Spawn, request, false).is_err() {
                if self.deferred_queue.push_back(QueuedSpawn {
                    request,
                    automatic_boss: false,
                }) {
                    continue;
                }
                break;
            }
        }
    }

    fn schedule_regular_wave(&mut self) {
        let wave_index = self.budget_wave_index();
        let remaining = self.remaining_species_budget[wave_index]
            .iter()
            .copied()
            .sum::<u32>();
        if remaining == 0 {
            return;
        }
        let wave_budget = self.campaign_wave_budgets[wave_index];
        let scheduled = wave_budget.saturating_sub(remaining);
        let group_index = scheduled / 6;
        // Authored deadlines establish a steady pacing floor, but a cleared
        // encounter should not leave the player alone until a distant group
        // timestamp. Preserve the authored group size and release the next
        // group as soon as the prior non-boss pressure and its spawn requests
        // are gone. `scheduled > 0` keeps the first group on its authored
        // opening beat rather than making a new wave spawn immediately.
        let previous_pressure_cleared =
            scheduled > 0 && self.frame.alive_non_bosses == 0 && self.pending_non_boss_count() == 0;
        let wave_started_this_tick =
            wave_index > 0 && self.campaign_wave_started_tick == self.tick && group_index == 0;
        if self.tick < self.wave_spawn_deadline(wave_index, group_index)
            && !wave_started_this_tick
            && !previous_pressure_cleared
        {
            return;
        }
        if self
            .active_entity_count()
            .saturating_add(self.pending_entity_count())
            >= self.alive_soft_cap()
        {
            return;
        }
        let group = (u32::from(self.level) << 20)
            | ((wave_index as u32) << 16)
            | (group_index.saturating_add(1));
        let formation = formation_for_level(self.level);
        let group_slots = wave_budget
            .saturating_sub(group_index.saturating_mul(6))
            .min(6) as u8;
        let first_unscheduled_slot = (scheduled % 6) as u8;
        for slot in first_unscheduled_slot..group_slots {
            let salt = self
                .tick
                .wrapping_add(u64::from(slot).wrapping_mul(0x9e37_79b9));
            let Some(member) = self.choose_planned_virus(wave_index, salt) else {
                break;
            };
            let request = SpawnRequest::regular(member).in_formation(formation, group, slot);
            let Ok(request) = self.validate_request(request) else {
                continue;
            };
            if self.enqueue_to(QueueOrigin::Spawn, request, false).is_ok() {
                let species = VIRUS_SPECS
                    .iter()
                    .position(|spec| spec.id == member)
                    .expect("planned virus must be in the static unlock table");
                self.remaining_species_budget[wave_index][species] =
                    self.remaining_species_budget[wave_index][species].saturating_sub(1);
            }
        }
    }

    fn choose_planned_virus(&self, wave_index: usize, salt: u64) -> Option<VirusId> {
        let recent_roles = self
            .recent_regular_viruses
            .map(|id| id.and_then(virus_spec).map(|spec| spec.role));
        let sector = sector_for_level(u32::from(self.level)).map(|spec| spec.id);
        let mut weights = [0_u64; SPECIES_BUDGET_WIDTH];
        let mut total_weight = 0_u64;
        for (index, remaining) in self.remaining_species_budget[wave_index]
            .iter()
            .copied()
            .enumerate()
        {
            if remaining == 0 {
                continue;
            }
            let spec = &VIRUS_SPECS[index];
            let sector_bonus = u64::from(sector_favors_role(sector, spec.role)) * 250;
            let counter_bonus = if recent_roles.contains(&Some(spec.role)) {
                0
            } else {
                400
            };
            let recent_discount = if self.recent_regular_viruses.contains(&Some(spec.id)) {
                2
            } else {
                1
            };
            weights[index] = (u64::from(remaining)
                .saturating_mul(1_000 + sector_bonus + counter_bonus)
                / recent_discount)
                .max(1);
            total_weight = total_weight.saturating_add(weights[index]);
        }
        if total_weight == 0 {
            return None;
        }
        let mut ticket = deterministic_mix(
            self.seed ^ (u64::from(self.level) << 32) ^ salt ^ (wave_index as u64).rotate_left(17),
        ) % total_weight;
        for (index, weight) in weights.iter().copied().enumerate() {
            if ticket < weight {
                return Some(VIRUS_SPECS[index].id);
            }
            ticket -= weight;
        }
        None
    }

    fn advance_completed_campaign_waves(&mut self) {
        while self.active_campaign_wave + 1 < CAMPAIGN_WAVE_COUNT {
            let wave_remaining = self.remaining_species_budget[self.active_campaign_wave]
                .iter()
                .copied()
                .sum::<u32>();
            if wave_remaining > 0
                || self.frame.alive_non_bosses > 0
                || self.pending_non_boss_count() > 0
            {
                break;
            }
            self.active_campaign_wave += 1;
            self.campaign_wave_started_tick = self.tick;
        }
    }

    fn budget_wave_index(&self) -> usize {
        self.active_campaign_wave
    }

    fn wave_spawn_deadline(&self, wave_index: usize, group_index: u32) -> u64 {
        let wave_budget = self.campaign_wave_budgets[wave_index];
        if wave_budget == 0 {
            return u64::MAX;
        }
        let group_count = wave_budget.div_ceil(6);
        let wave_start_elapsed = CAMPAIGN_WAVE_DURATIONS[..wave_index]
            .iter()
            .copied()
            .sum::<u64>();
        let group_interval = CAMPAIGN_WAVE_DURATIONS[wave_index] / u64::from(group_count);
        let group_offset = if group_index == 0 {
            group_interval.min(59)
        } else {
            u64::from(group_index).saturating_mul(CAMPAIGN_WAVE_DURATIONS[wave_index])
                / u64::from(group_count)
        };
        wave_start_elapsed
            .saturating_add(group_offset)
            .saturating_add(1)
    }

    fn automatic_boss_encounter_active(&self) -> bool {
        if self.boss_warning_tick.is_none() {
            return false;
        }
        if is_endgame_boss_level(self.level) {
            return self.auto_bosses_spawned_this_act < 5 || self.effective_boss_count() > 0;
        }
        let target = u16::from(boss_pack_size(self.level));
        u16::from(self.auto_bosses_spawned).saturating_add(self.pending_auto_boss_count()) < target
            || self.effective_boss_count() > 0
    }

    fn schedule_empty_screen_fallback(&mut self, events: &mut TickEvents) {
        if self.remaining_planned_enemies() == 0 && !self.automatic_boss_encounter_active() {
            return;
        }
        let no_live_enemies = self.active_entity_count() == 0;
        let no_normal_requests = self.pending_non_boss_count() == 0;
        let elapsed_since_spawn = self.tick.saturating_sub(self.last_successful_spawn_tick);
        let fallback_is_due = self
            .last_empty_fallback_tick
            .is_none_or(|last| self.tick.saturating_sub(last) >= EMPTY_SCREEN_FALLBACK_TICKS);
        if !no_live_enemies
            || !no_normal_requests
            || !fallback_is_due
            || elapsed_since_spawn < EMPTY_SCREEN_FALLBACK_TICKS
        {
            return;
        }
        let Some(virus) = self.choose_regular_virus(self.tick ^ 0xfab0_0001) else {
            return;
        };
        let Ok(request) = self.validate_request(SpawnRequest::regular(virus)) else {
            return;
        };
        let added = self.enqueue_to(QueueOrigin::Spawn, request, false).is_ok()
            || self.deferred_queue.push_back(QueuedSpawn {
                request,
                automatic_boss: false,
            });
        if added && events.push(DirectorEvent::EmptyScreenFallback { virus }) {
            self.last_empty_fallback_tick = Some(self.tick);
        }
    }

    fn schedule_automatic_boss(&mut self) {
        let is_finale = is_endgame_boss_level(self.level);
        let warning_tick = if is_finale {
            self.finale_act_warning_tick
        } else {
            self.boss_warning_tick
        };
        let Some(warning_tick) = warning_tick else {
            return;
        };
        if self.tick.saturating_sub(warning_tick) < BOSS_WARNING_TICKS {
            return;
        }
        let target = if is_finale {
            5
        } else {
            u16::from(boss_pack_size(self.level))
        };
        let already_spawned = if is_finale {
            self.auto_bosses_spawned_this_act
        } else {
            self.auto_bosses_spawned
        };
        let accounted = u16::from(already_spawned).saturating_add(self.pending_auto_boss_count());
        if accounted >= target
            || self.effective_boss_count() >= u16::from(GLOBAL_BOSS_CAP)
            || !self.boss_cooldown_elapsed()
        {
            return;
        }
        let boss_index = if is_finale {
            u16::from(self.finale_current_act.unwrap_or(0))
                .saturating_mul(5)
                .saturating_add(accounted)
        } else {
            u16::from(self.auto_bosses_spawned)
                .saturating_add(accounted.saturating_sub(u16::from(already_spawned)))
        };
        let boss = if is_finale {
            finale_boss_id(self.level, usize::from(boss_index))
        } else {
            boss_for_index(self.level, boss_index.min(u16::from(u8::MAX)) as u8)
        };
        let Some(boss) = boss else {
            return;
        };
        let Some(request) = SpawnRequest::boss(boss) else {
            return;
        };
        let request = request.in_formation(
            boss_formation(self.level, boss_index as u8),
            (u32::from(self.level) << 16)
                | (u32::from(self.finale_current_act.unwrap_or(0)) + 0xb055),
            (boss_index % 6) as u8,
        );
        let Ok(request) = self.validate_request(request) else {
            return;
        };
        let queued = QueuedSpawn {
            request,
            automatic_boss: true,
        };
        // A Boss that has completed its authored warning and cooldown should
        // not sit behind a backlog of regular wave members. Keep the regular
        // waves running around Boss encounters, but make the scheduled Boss
        // dispatchable at its target tick.
        if self.spawn_queue.push_front(queued) {
            return;
        }
        let _ = self.deferred_queue.push_back(queued);
    }

    fn dispatch_spawns(&mut self, events: &mut TickEvents) {
        self.schedule_automatic_boss();
        let mut issued = 0;
        while issued < 4 {
            let Some((origin, queue_index, queued)) = self.dispatchable_spawn() else {
                self.defer_over_budget_spawn_front();
                break;
            };
            if self.in_flight.iter().all(Option::is_some) {
                break;
            }
            let ticket = self.next_ticket;
            let mut event_count = 1;
            if queued.request.kind == SpawnKind::Debut {
                event_count += 1;
            }
            if events.remaining_capacity() < event_count {
                break;
            }
            if queued.request.kind == SpawnKind::Debut {
                events.push(DirectorEvent::DebutHint {
                    virus: queued.request.virus,
                    duration_ticks: DEBUT_HINT_TICKS,
                });
            }
            if !events.push(DirectorEvent::Spawn {
                ticket,
                request: queued.request,
            }) {
                break;
            }
            let removed = match origin {
                QueueOrigin::Spawn => self.spawn_queue.remove(queue_index),
                QueueOrigin::Deferred => self.deferred_queue.remove(queue_index),
            };
            debug_assert_eq!(removed, Some(queued));
            let Some(slot) = self.in_flight.iter().position(Option::is_none) else {
                break;
            };
            self.in_flight[slot] = Some(Reservation {
                ticket,
                queued,
                origin,
            });
            self.next_ticket = self.next_ticket.wrapping_add(1).max(1);
            if queued.request.kind == SpawnKind::Boss {
                self.last_boss_activation_tick = Some(self.tick);
            }
            issued += 1;
        }
    }

    fn defer_over_budget_spawn_front(&mut self) {
        let Some(queued) = self.spawn_queue.front() else {
            return;
        };
        if queued.request.kind == SpawnKind::Boss
            || self
                .active_threat_with_inflight()
                .saturating_add(u16::from(queued.request.threat_cost))
                <= self.threat_budget()
        {
            return;
        }

        if let Some(moved) = self.spawn_queue.pop_front() {
            if !self.deferred_queue.push_back(moved) {
                let _ = self.spawn_queue.push_front(moved);
            }
        }
    }

    fn dispatchable_spawn(&self) -> Option<(QueueOrigin, usize, QueuedSpawn)> {
        // Deferred requests may have been queued while threat budget, the alive
        // cap, or Boss capacity was exhausted. Skip requests that still cannot
        // fit so one expensive front entry cannot starve cheaper requests behind
        // it indefinitely.
        let spawn = self
            .spawn_queue
            .iter()
            .enumerate()
            .find_map(|(index, queued)| self.can_dispatch(queued).then_some((index, queued)));
        let deferred = self
            .deferred_queue
            .iter()
            .enumerate()
            .find_map(|(index, queued)| self.can_dispatch(queued).then_some((index, queued)));
        let spawn_ok = spawn.is_some();
        let deferred_ok = deferred.is_some();
        match (spawn_ok, deferred_ok) {
            (true, true) => {
                let (spawn_index, spawn_queued) = spawn.expect("checked");
                let (deferred_index, deferred_queued) = deferred.expect("checked");
                let spawn_request = spawn_queued.request;
                let deferred_request = deferred_queued.request;
                if spawn_request.kind == SpawnKind::Boss {
                    Some((QueueOrigin::Deferred, deferred_index, deferred_queued))
                } else if deferred_request.kind == SpawnKind::Boss {
                    Some((QueueOrigin::Spawn, spawn_index, spawn_queued))
                } else if deferred_request.threat_cost < spawn_request.threat_cost {
                    Some((QueueOrigin::Deferred, deferred_index, deferred_queued))
                } else {
                    Some((QueueOrigin::Spawn, spawn_index, spawn_queued))
                }
            }
            (true, false) => {
                let (index, queued) = spawn.expect("checked");
                Some((QueueOrigin::Spawn, index, queued))
            }
            (false, true) => {
                let (index, queued) = deferred.expect("checked");
                Some((QueueOrigin::Deferred, index, queued))
            }
            (false, false) => None,
        }
    }

    fn can_dispatch(&self, queued: QueuedSpawn) -> bool {
        if queued.request.kind == SpawnKind::Boss {
            // The front request is already counted in a queue; reserve it while
            // comparing the other live, pending, and in-flight Bosses.
            return self.effective_boss_count().saturating_sub(1) < u16::from(GLOBAL_BOSS_CAP)
                && self.boss_cooldown_elapsed();
        }
        if self
            .active_entity_count()
            .saturating_add(self.in_flight_len() as u16)
            >= self.alive_soft_cap()
        {
            return false;
        }
        self.active_threat_with_inflight()
            .saturating_add(u16::from(queued.request.threat_cost))
            <= self.threat_budget()
    }

    fn active_threat_with_inflight(&self) -> u16 {
        self.frame
            .live_non_boss_threat
            .saturating_add(self.pending_threat_cost())
    }

    fn boss_cooldown_elapsed(&self) -> bool {
        self.last_boss_activation_tick
            .is_none_or(|last| self.tick.saturating_sub(last) >= BOSS_PHASE_COOLDOWN_TICKS)
    }

    fn beat_for_tick(&self) -> PacingBeat {
        if self.boss_warning_tick.is_some() {
            return PacingBeat::BossEncounter;
        }
        match self.elapsed_ticks() {
            0..=299 => PacingBeat::Warmup,
            300..=899 => PacingBeat::Skirmish,
            900..=1_499 => PacingBeat::Surge,
            1_500..=1_679 => PacingBeat::Breather,
            1_680..=3_599 => PacingBeat::Climax,
            _ => PacingBeat::Encore,
        }
    }

    fn elapsed_ticks(&self) -> u64 {
        self.tick.saturating_sub(1)
    }

    fn update_tension(&mut self) {
        let base: u32 = match self.beat {
            PacingBeat::Warmup => 180,
            PacingBeat::Skirmish => 420,
            PacingBeat::Surge => 820,
            PacingBeat::Breather => 220,
            PacingBeat::Climax => 950,
            PacingBeat::BossEncounter => 1_000,
            PacingBeat::Encore => 80,
        };
        let budget = self.threat_budget().max(1);
        let live_threat = self.active_threat_with_inflight();
        let threat_ratio =
            (u32::from(live_threat).saturating_mul(1_000) / u32::from(budget)).min(1_000);
        let bullet_pressure = (u32::from(self.frame.enemy_projectiles) / 8).min(180);
        let downed_pressure = (u32::from(self.frame.downed_allies) * 100).min(300);
        let pressure = (threat_ratio * 650
            + bullet_pressure.saturating_add(downed_pressure).min(350) * 1_000)
            / 1_000;
        self.tension_permille = ((base * 650 + pressure * 350) / 1_000) as u16;
    }

    fn state(&self) -> DirectorState {
        let live_and_pending_threat = self.active_threat_with_inflight();
        DirectorState {
            level: self.level,
            tick: self.tick,
            beat: self.beat,
            threat_budget: self.threat_budget(),
            remaining_threat_budget: self.threat_budget().saturating_sub(live_and_pending_threat),
            alive_soft_cap: self.alive_soft_cap(),
            tension_permille: self.tension_permille,
            effective_boss_count: self.effective_boss_count(),
            spawn_queue_len: self.spawn_queue.len().min(usize::from(u8::MAX)) as u8,
            deferred_queue_len: self.deferred_queue.len().min(usize::from(u8::MAX)) as u8,
            in_flight_len: self.in_flight_len().min(usize::from(u8::MAX)) as u8,
            current_budget_wave: self.budget_wave_index() as u8,
            remaining_wave_budget: self.remaining_species_budget[self.budget_wave_index()]
                .iter()
                .copied()
                .sum(),
            remaining_planned_enemies: self.remaining_planned_enemies(),
        }
    }
}

fn hash_word(hash: &mut u64, value: u64) {
    for byte in value.to_le_bytes() {
        *hash ^= u64::from(byte);
        *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

fn hash_queued_spawn(hash: &mut u64, queued: QueuedSpawn) {
    let request = queued.request;
    hash_word(
        hash,
        VIRUS_SPECS
            .iter()
            .position(|spec| spec.id == request.virus)
            .unwrap_or_default() as u64,
    );
    hash_word(hash, request.kind as u64);
    hash_word(
        hash,
        request.boss.map_or(u64::MAX, |id| {
            BOSS_SPECS
                .iter()
                .position(|spec| spec.id == id)
                .unwrap_or_default() as u64
        }),
    );
    hash_word(hash, u64::from(request.threat_cost));
    hash_word(hash, u64::from(request.health_scale_permille));
    hash_word(
        hash,
        request.formation.map_or(u64::MAX, |formation| {
            starsweep_content::FORMATION_SPECS
                .iter()
                .position(|spec| spec.id == formation)
                .unwrap_or_default() as u64
        }),
    );
    hash_word(hash, u64::from(request.formation_slot));
    hash_word(hash, u64::from(request.formation_group));
    hash_word(hash, queued.automatic_boss as u64);
}

const fn threat_weight(role: VirusRole) -> u8 {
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

const fn sector_favors_role(sector: Option<SectorId>, role: VirusRole) -> bool {
    matches!(
        (sector, role),
        (
            Some(SectorId::OrbitalBastion),
            VirusRole::Baseline | VirusRole::Assault
        ) | (
            Some(SectorId::AmberNebula),
            VirusRole::Hazard | VirusRole::Support
        ) | (
            Some(SectorId::CryoExpanse),
            VirusRole::Control | VirusRole::Phase
        ) | (
            Some(SectorId::MiasmaRift),
            VirusRole::Hazard | VirusRole::Breeder
        ) | (
            Some(SectorId::SolarCrucible),
            VirusRole::Assault | VirusRole::Hazard
        ) | (
            Some(SectorId::VoidSingularity),
            VirusRole::Phase | VirusRole::Support | VirusRole::Breeder
        )
    )
}

fn formation_for_level(level: u16) -> FormationId {
    let family = match sector_for_level(u32::from(level)).map(|sector| sector.id) {
        Some(SectorId::OrbitalBastion) => 0,
        Some(SectorId::AmberNebula) => 1,
        Some(SectorId::CryoExpanse) => 2,
        Some(SectorId::MiasmaRift) => 3,
        Some(SectorId::SolarCrucible) => 4,
        Some(SectorId::VoidSingularity) | None => 5,
    };
    let variant = usize::from((level / 5) % 6);
    FormationId::ALL[family * 6 + variant]
}

fn debut_formation(species: VirusId) -> FormationId {
    let species_index = VIRUS_SPECS
        .iter()
        .position(|spec| spec.id == species)
        .unwrap_or_default();
    FormationId::ALL[(species_index % 6) * 6 + species_index % 6]
}

fn boss_formation(level: u16, ordinal: u8) -> FormationId {
    const FORMATIONS: [FormationId; 6] = [
        FormationId::BossSoloGuardDiamond,
        FormationId::BossTwinMirror,
        FormationId::BossFinalePentagram,
        FormationId::BossRiftArrival,
        FormationId::BossMeteorCover,
        FormationId::BossFinalProcession,
    ];
    let act = if is_endgame_boss_level(level) {
        usize::from(ordinal / 5)
    } else {
        usize::from(level / 5) % FORMATIONS.len()
    };
    FORMATIONS[act % FORMATIONS.len()]
}

const fn threat_budget_for_level(level: u16) -> u16 {
    let growth = level.saturating_sub(1) / 20;
    let budget = 18 + growth;
    if budget > 36 {
        36
    } else {
        budget
    }
}

const fn alive_soft_cap_for_level(level: u16) -> u16 {
    let cap = 8 + level / 10;
    if cap > MAX_ALIVE_SOFT_CAP {
        MAX_ALIVE_SOFT_CAP
    } else {
        cap
    }
}

const fn tutorial_start_level(unlock_level: u16) -> u16 {
    let start = unlock_level.saturating_sub(5);
    if start == 0 {
        1
    } else {
        start
    }
}

fn is_boss_level(level: u16) -> bool {
    level >= 5 && matches!(level.checked_rem(5), Some(0))
}

fn is_endgame_boss_level(level: u16) -> bool {
    level >= 300 && matches!(level.checked_rem(100), Some(0))
}

fn finale_boss_id(level: u16, roster_index: usize) -> Option<BossId> {
    if !is_endgame_boss_level(level) || roster_index >= BOSS_SPECS.len() {
        return None;
    }
    let act = u8::try_from(roster_index / 5).ok()?;
    let slot = roster_index % 5;
    boss_act_roster(level, act).map(|roster| roster[slot])
}

fn boss_for_index(level: u16, ordinal: u8) -> Option<BossId> {
    if let Some(spec) = boss_at_level(level) {
        if ordinal == 0 {
            return Some(spec.id);
        }
    }
    if BOSS_SPECS.is_empty() {
        return None;
    }
    let encounter = level.saturating_div(5).saturating_sub(1) as usize;
    let index = encounter.saturating_add(usize::from(ordinal)) % BOSS_SPECS.len();
    Some(BOSS_SPECS[index].id)
}

fn deterministic_mix(mut value: u64) -> u64 {
    value ^= value >> 30;
    value = value.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value ^= value >> 27;
    value = value.wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_frame() -> DirectorFrame {
        DirectorFrame {
            leading_wave_ehp_permille: 1_000,
            ..DirectorFrame::default()
        }
    }

    fn spawn_events(events: TickEvents) -> impl Iterator<Item = (u32, SpawnRequest)> {
        events.into_events().filter_map(|event| match event {
            DirectorEvent::Spawn { ticket, request } => Some((ticket, request)),
            _ => None,
        })
    }

    fn expected_health_scale(
        level: u16,
        base_health: f64,
        base_scale: u16,
        encounter_scale: u16,
    ) -> u16 {
        let adjusted_health = EconomyCurve::default().enemy_health(level, base_health);
        (f64::from(base_scale) * f64::from(encounter_scale) / 1_000.0 * adjusted_health
            / base_health)
            .round() as u16
    }

    fn contains_event(events: TickEvents, predicate: impl Fn(DirectorEvent) -> bool) -> bool {
        events.iter().any(predicate)
    }

    #[test]
    fn constructor_clamps_level_and_budget_bounds() {
        let director = SpawnDirector::new(0);
        assert_eq!(director.level(), 1);
        assert_eq!(director.threat_budget(), 18);
        assert_eq!(SpawnDirector::new(20_000).threat_budget(), 36);
    }

    #[test]
    fn regular_pool_never_contains_locked_species() {
        for level in 1..=500 {
            for virus in eligible_regular_viruses(level).iter() {
                assert!(virus_spec(virus).is_some_and(|spec| spec.unlock_level <= level));
            }
        }
    }

    #[test]
    fn regular_pool_adds_fast_only_at_its_debut() {
        assert!(!eligible_regular_viruses(4).contains(VirusId::Fast));
        assert!(eligible_regular_viruses(5).contains(VirusId::Fast));
    }

    #[test]
    fn level_pool_weights_are_seeded_theme_aware_and_counter_coverage_oriented() {
        let baseline = SpawnDirector::with_seed(75, 0x5eed);
        let cooled = SpawnDirector::with_recent_species(
            75,
            0x5eed,
            [Some(VirusId::Fast), Some(VirusId::Fast)],
        );
        assert_eq!(
            cooled.recent_regular_viruses(),
            [Some(VirusId::Fast), Some(VirusId::Fast)]
        );
        let mut baseline_fast = 0;
        let mut cooled_fast = 0;
        for salt in 0..4_096 {
            baseline_fast +=
                usize::from(baseline.choose_regular_virus(salt) == Some(VirusId::Fast));
            cooled_fast += usize::from(cooled.choose_regular_virus(salt) == Some(VirusId::Fast));
            assert_eq!(
                baseline.choose_regular_virus(salt),
                SpawnDirector::with_seed(75, 0x5eed).choose_regular_virus(salt)
            );
        }
        assert!(cooled_fast < baseline_fast);
        assert!(sector_favors_role(
            Some(SectorId::CryoExpanse),
            VirusRole::Control
        ));
        assert!(sector_favors_role(
            Some(SectorId::MiasmaRift),
            VirusRole::Breeder
        ));
        assert!(!sector_favors_role(
            Some(SectorId::CryoExpanse),
            VirusRole::Assault
        ));
    }

    #[test]
    fn successful_regular_spawns_rotate_the_two_species_cooldown_history() {
        let mut director = SpawnDirector::new(10);
        for virus in [VirusId::Normal, VirusId::Fast, VirusId::Mid] {
            director.enqueue(SpawnRequest::regular(virus)).unwrap();
            let events = director.advance(test_frame());
            let ticket = spawn_events(events)
                .find(|(_, request)| request.kind == SpawnKind::Regular)
                .map(|(ticket, _)| ticket)
                .unwrap();
            director.report_spawn_result(ticket, true).unwrap();
        }
        assert_eq!(
            director.recent_regular_viruses(),
            [Some(VirusId::Mid), Some(VirusId::Fast)]
        );
    }

    #[test]
    fn tutorial_pool_only_exposes_species_within_five_levels() {
        let pool = eligible_tutorial_viruses(4);
        assert!(pool.contains(VirusId::Fast));
        assert!(!pool.contains(VirusId::Mid));
        assert!(eligible_tutorial_viruses(5).contains(VirusId::Mid));
    }

    #[test]
    fn tutorial_request_gets_safe_health_scale() {
        let request = SpawnRequest::tutorial(VirusId::Fast).normalized().unwrap();
        assert_eq!(request.health_scale_permille, 350);
    }

    #[test]
    fn campaign_health_curve_scales_directed_spawns_at_authored_health_anchors() {
        let levels = [1, 47, 48, 62, 63, 180, 181, 250, 300];
        let mut regular_scales = Vec::with_capacity(levels.len());
        for level in levels {
            let director = SpawnDirector::new(level);
            let request = director
                .validate_request(SpawnRequest::regular(VirusId::Normal))
                .unwrap();
            let expected =
                expected_health_scale(level, 30.0, 1_000, CAMPAIGN_ENEMY_HEALTH_PERMILLE);
            assert_eq!(request.health_scale_permille, expected, "level {level}");
            regular_scales.push(request.health_scale_permille);
        }
        assert!(regular_scales.windows(2).all(|pair| pair[1] > pair[0]));

        let elite = SpawnDirector::new(180)
            .validate_request(SpawnRequest::elite(VirusId::Normal))
            .unwrap();
        assert_eq!(
            elite.health_scale_permille,
            expected_health_scale(180, 90.0, 1_500, CAMPAIGN_ENEMY_HEALTH_PERMILLE,)
        );

        let tutorial = SpawnDirector::new(4)
            .validate_request(SpawnRequest::tutorial(VirusId::Fast))
            .unwrap();
        assert_eq!(tutorial.health_scale_permille, 350);

        let debut = SpawnDirector::new(5)
            .validate_request(SpawnRequest::debut(VirusId::Fast))
            .unwrap();
        assert_eq!(debut.health_scale_permille, 350);

        let boss = SpawnDirector::new(180)
            .validate_request(SpawnRequest::boss(BossId::Apex01).unwrap())
            .unwrap();
        assert_eq!(
            boss.health_scale_permille,
            expected_health_scale(
                180,
                4_000.0 + 180.0 * 25.0,
                1_000,
                CAMPAIGN_BOSS_HEALTH_PERMILLE,
            )
        );
    }

    #[test]
    fn automatic_boss_spawn_carries_campaign_health_scaling() {
        let level = 55;
        let mut director = SpawnDirector::new(level);
        director
            .remaining_species_budget
            .fill([0; SPECIES_BUDGET_WIDTH]);
        director.tutorial_spawn_scheduled = true;
        director.debut_spawn_scheduled = true;
        director.boss_warning_tick = Some(0);
        let boss_request = (0..=BOSS_WARNING_TICKS)
            .find_map(|_| {
                spawn_events(director.advance(test_frame()))
                    .find(|(_, request)| request.kind == SpawnKind::Boss)
                    .map(|(_, request)| request)
            })
            .expect("automatic boss should dispatch after its warning");
        let authored_boss_health = 4_000.0 + f64::from(level) * 25.0;
        assert_eq!(
            boss_request.health_scale_permille,
            expected_health_scale(
                level,
                authored_boss_health,
                1_000,
                CAMPAIGN_BOSS_HEALTH_PERMILLE,
            )
        );
    }

    #[test]
    fn pre_debut_tutorial_is_allowed_but_regular_spawn_is_rejected() {
        let mut director = SpawnDirector::new(4);
        assert_eq!(
            director.enqueue(SpawnRequest::regular(VirusId::Fast)),
            Err(QueueError::LockedVirus { unlock_level: 5 })
        );
        assert_eq!(
            director.enqueue(SpawnRequest::tutorial(VirusId::Fast)),
            Ok(())
        );
    }

    #[test]
    fn tutorial_window_rejects_species_more_than_five_levels_early() {
        let mut director = SpawnDirector::new(4);
        assert_eq!(
            director.enqueue(SpawnRequest::tutorial(VirusId::Mid)),
            Err(QueueError::TutorialOutsideWindow { unlock_level: 10 })
        );
    }

    #[test]
    fn debut_spawn_is_exactly_at_unlock_and_uses_reduced_health() {
        let mut director = SpawnDirector::new(5);
        assert_eq!(director.enqueue(SpawnRequest::debut(VirusId::Fast)), Ok(()));
        assert_eq!(
            director.enqueue(SpawnRequest::debut(VirusId::Mid)),
            Err(QueueError::LockedVirus { unlock_level: 10 })
        );
        let events = director.advance(test_frame());
        assert!(contains_event(events, |event| matches!(
            event,
            DirectorEvent::DebutHint {
                virus: VirusId::Fast,
                duration_ticks: DEBUT_HINT_TICKS
            }
        )));
        assert!(spawn_events(events).any(|(_, request)| {
            request.kind == SpawnKind::Debut && request.health_scale_permille == 350
        }));
    }

    #[test]
    fn boss_cannot_be_queued_before_its_debut_level() {
        let mut director = SpawnDirector::new(4);
        assert_eq!(
            director.enqueue(SpawnRequest::boss(BossId::Apex01).unwrap()),
            Err(QueueError::BossNotUnlocked { unlock_level: 5 })
        );
    }

    #[test]
    fn spawn_queue_has_fixed_capacity_and_reports_overflow() {
        let mut director = SpawnDirector::new(1);
        for _ in 0..SPAWN_QUEUE_CAPACITY {
            assert_eq!(
                director.enqueue(SpawnRequest::regular(VirusId::Normal)),
                Ok(())
            );
        }
        assert_eq!(director.spawn_queue_len(), SPAWN_QUEUE_CAPACITY);
        assert_eq!(
            director.enqueue(SpawnRequest::regular(VirusId::Normal)),
            Err(QueueError::SpawnQueueFull)
        );
    }

    #[test]
    fn deferred_queue_has_fixed_capacity_and_reports_overflow() {
        let mut director = SpawnDirector::new(1);
        for _ in 0..DEFERRED_QUEUE_CAPACITY {
            assert_eq!(
                director.enqueue_deferred(SpawnRequest::regular(VirusId::Normal)),
                Ok(())
            );
        }
        assert_eq!(director.deferred_queue_len(), DEFERRED_QUEUE_CAPACITY);
        assert_eq!(
            director.enqueue_deferred(SpawnRequest::regular(VirusId::Normal)),
            Err(QueueError::DeferredQueueFull)
        );
    }

    #[test]
    fn boss_cap_counts_alive_bosses() {
        let mut director = SpawnDirector::new(250);
        director.advance(DirectorFrame {
            alive_bosses: GLOBAL_BOSS_CAP,
            ..test_frame()
        });
        assert_eq!(director.effective_boss_count(), 4);
        assert_eq!(
            director.enqueue(SpawnRequest::boss(BossId::Apex01).unwrap()),
            Err(QueueError::BossCapReached)
        );
    }

    #[test]
    fn boss_cap_counts_spawn_and_deferred_queues() {
        let mut director = SpawnDirector::new(250);
        for (index, spec) in BOSS_SPECS.iter().take(3).enumerate() {
            let boss = spec.id;
            if index < 2 {
                director.enqueue(SpawnRequest::boss(boss).unwrap()).unwrap();
            } else {
                director
                    .enqueue_deferred(SpawnRequest::boss(boss).unwrap())
                    .unwrap();
            }
        }
        assert_eq!(director.effective_boss_count(), 3);
        director
            .enqueue_deferred(SpawnRequest::boss(BOSS_SPECS[3].id).unwrap())
            .unwrap();
        assert_eq!(director.effective_boss_count(), 4);
        assert_eq!(
            director.enqueue(SpawnRequest::boss(BOSS_SPECS[4].id).unwrap()),
            Err(QueueError::BossCapReached)
        );
    }

    #[test]
    fn inactive_endgame_roster_does_not_reserve_global_boss_slots() {
        let director = SpawnDirector::new(300);
        assert_eq!(boss_act_roster(300, 0).unwrap().len(), 5);
        assert_eq!(director.effective_boss_count(), 0);
    }

    #[test]
    fn boss_cap_counts_in_flight_spawn_reservations() {
        let mut director = SpawnDirector::new(250);
        director
            .enqueue(SpawnRequest::boss(BossId::Apex01).unwrap())
            .unwrap();
        let events = director.advance(test_frame());
        let ticket = spawn_events(events).next().unwrap().0;
        assert_eq!(director.effective_boss_count(), 1);
        for id in [BossId::Titan02, BossId::Chrono03, BossId::Brood04] {
            director.enqueue(SpawnRequest::boss(id).unwrap()).unwrap();
        }
        assert_eq!(director.effective_boss_count(), 4);
        assert_eq!(
            director.enqueue(SpawnRequest::boss(BossId::Cyclone05).unwrap()),
            Err(QueueError::BossCapReached)
        );
        director.report_spawn_result(ticket, false).unwrap();
        assert_eq!(director.effective_boss_count(), 4);
    }

    #[test]
    fn global_boss_cap_is_four_even_when_more_are_alive() {
        let mut director = SpawnDirector::new(250);
        director.advance(DirectorFrame {
            alive_bosses: 5,
            ..test_frame()
        });
        assert_eq!(director.effective_boss_count(), 5);
        assert_eq!(
            director.enqueue(SpawnRequest::boss(BossId::Apex01).unwrap()),
            Err(QueueError::BossCapReached)
        );
    }

    #[test]
    fn pure_boss_phase_builder_splits_without_a_four_phase_limit() {
        let plan = build_pure_boss_phases(20);
        assert_eq!(plan.phase_count, 5);
        assert_eq!(plan.bosses_in_phase(0), Some(4));
        assert_eq!(plan.bosses_in_phase(4), Some(4));
        assert_eq!(plan.bosses_in_phase(5), None);
    }

    #[test]
    fn boss_pack_sizes_obey_throw_and_endless_limits() {
        assert_eq!(boss_pack_size(199), 1);
        assert_eq!(boss_pack_size(200), 3);
        assert_eq!(boss_pack_size(249), 3);
        assert_eq!(boss_pack_size(250), 4);
        assert_eq!(boss_pack_size(u16::MAX), MAX_BOSSES_PER_PACK);
    }

    #[test]
    fn endgame_boss_rosters_cover_twenty_ids_across_four_acts() {
        for level in [300, 400, 500] {
            let mut roster = Vec::with_capacity(20);
            for act in 0..4 {
                let act_roster = boss_act_roster(level, act).unwrap();
                assert_eq!(act_roster.len(), 5);
                roster.extend(act_roster);
            }
            roster.sort_unstable();
            roster.dedup();
            assert_eq!(roster.len(), 20);
        }
        assert_eq!(boss_act_roster(299, 0), None);
        assert_eq!(boss_act_roster(300, 4), None);
    }

    #[test]
    fn endgame_schedule_spawns_all_twenty_bosses_in_four_acts_under_global_cap() {
        let mut director = SpawnDirector::new(300);
        let mut spawned = Vec::with_capacity(20);
        let mut acts = Vec::with_capacity(4);

        for _ in 0..5_000 {
            let events = director.advance(test_frame());
            assert!(events.state().effective_boss_count <= u16::from(GLOBAL_BOSS_CAP));
            for event in events.iter() {
                if let DirectorEvent::BossActStarted { act, .. } = event {
                    assert_eq!(events.state().effective_boss_count, 0);
                    acts.push(act);
                }
            }
            for (ticket, request) in spawn_events(events) {
                if request.kind == SpawnKind::Boss {
                    spawned.push(request.boss.unwrap());
                    assert!(director.effective_boss_count() <= u16::from(GLOBAL_BOSS_CAP));
                    director.report_spawn_result(ticket, true).unwrap();
                }
            }
            if spawned.len() == 20 && acts.len() == 4 {
                break;
            }
        }

        assert_eq!(spawned.len(), 20);
        assert_eq!(acts, [0, 1, 2, 3]);
        assert_eq!(
            spawned,
            (0..20)
                .map(|index| finale_boss_id(300, index).unwrap())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn next_finale_act_waits_for_all_five_successes_and_zero_alive_bosses() {
        let mut director = SpawnDirector::new(300);
        let mut successful_bosses = 0;
        let mut fifth_ticket = None;

        for _ in 0..2_000 {
            let events = director.advance(test_frame());
            for (ticket, request) in spawn_events(events) {
                if request.kind != SpawnKind::Boss {
                    continue;
                }
                successful_bosses += 1;
                director.report_spawn_result(ticket, true).unwrap();
                if successful_bosses == 5 {
                    fifth_ticket = Some(ticket);
                    break;
                }
            }
            if fifth_ticket.is_some() {
                break;
            }
        }
        assert!(fifth_ticket.is_some());
        assert_eq!(director.auto_bosses_spawned_this_act, 5);

        for _ in 0..200 {
            let events = director.advance(DirectorFrame {
                alive_bosses: 1,
                boss_hp_permille: Some(900),
                ..test_frame()
            });
            assert!(!contains_event(events, |event| matches!(
                event,
                DirectorEvent::BossActStarted { act: 1, .. }
            )));
        }

        let events = director.advance(test_frame());
        assert!(contains_event(events, |event| matches!(
            event,
            DirectorEvent::BossActStarted { act: 1, .. }
        )));
        assert_eq!(events.state().effective_boss_count, 0);
    }

    #[test]
    fn boss_spawn_spacing_blocks_107_ticks_and_allows_at_108() {
        let mut director = SpawnDirector::new(250);
        let mut first_ticket = None;
        for _ in 0..=BOSS_WARNING_TICKS {
            let events = director.advance(test_frame());
            for (ticket, request) in spawn_events(events) {
                if first_ticket.is_none() && request.kind == SpawnKind::Boss {
                    first_ticket = Some(ticket);
                }
                director.report_spawn_result(ticket, true).unwrap();
            }
        }
        assert!(
            first_ticket.is_some(),
            "first Boss should arrive after its warning"
        );
        for _ in 0..BOSS_PHASE_COOLDOWN_TICKS - 1 {
            let events = director.advance(test_frame());
            for (ticket, request) in spawn_events(events) {
                assert_ne!(request.kind, SpawnKind::Boss);
                director.report_spawn_result(ticket, true).unwrap();
            }
        }
        let events = director.advance(test_frame());
        assert!(spawn_events(events).any(|(_, request)| request.kind == SpawnKind::Boss));
    }

    #[test]
    fn boss_warning_waits_for_front_wave_clear_before_deadline() {
        let mut director = SpawnDirector::new(5);
        let events = director.advance(test_frame());
        assert!(!contains_event(events, |event| matches!(
            event,
            DirectorEvent::BossWarning { .. }
        )));
        let Some((ticket, _)) = spawn_events(events).next() else {
            panic!("debut virus should be dispatched in the leading wave");
        };
        director.report_spawn_result(ticket, true).unwrap();
        assert!(director.leading_wave_spawned);
        let events = director.advance(DirectorFrame {
            leading_wave_ehp_permille: LEADING_WAVE_CLEAR_EHP_PERMILLE,
            ..DirectorFrame::default()
        });
        assert!(contains_event(events, |event| matches!(
            event,
            DirectorEvent::BossWarning {
                reason: BossEntryReason::LeadingWaveCleared,
                ..
            }
        )));
    }

    #[test]
    fn boss_entry_deadline_fires_at_fourteen_seconds() {
        let mut director = SpawnDirector::new(5);
        let mut warning_seen = false;
        for _ in 0..=(BOSS_ENTRY_DEADLINE_TICKS + BOSS_WARNING_TICKS) {
            let events = director.advance(test_frame());
            warning_seen |= contains_event(events, |event| {
                matches!(
                    event,
                    DirectorEvent::BossWarning {
                        reason: BossEntryReason::Deadline,
                        ..
                    }
                )
            });
        }
        assert!(warning_seen);
        assert!(director
            .boss_warning_tick
            .is_some_and(|tick| tick > BOSS_ENTRY_DEADLINE_TICKS));
    }

    #[test]
    fn throw_level_200_uses_the_same_clear_or_fourteen_second_gate() {
        let mut director = SpawnDirector::new(200);
        let mut spawned_ticket = None;
        for _ in 0..100 {
            let events = director.advance(test_frame());
            assert!(!contains_event(events, |event| matches!(
                event,
                DirectorEvent::BossWarning { .. }
            )));
            spawned_ticket = spawned_ticket.or_else(|| spawn_events(events).next().map(|x| x.0));
        }
        director
            .report_spawn_result(spawned_ticket.expect("leading wave should spawn"), true)
            .unwrap();
        let events = director.advance(DirectorFrame {
            leading_wave_ehp_permille: 100,
            ..test_frame()
        });
        assert!(contains_event(events, |event| matches!(
            event,
            DirectorEvent::BossWarning {
                reason: BossEntryReason::LeadingWaveCleared,
                ..
            }
        )));
    }

    #[test]
    fn l250_plus_boss_stage_starts_without_a_fourteen_second_stall() {
        let mut director = SpawnDirector::new(250);
        let events = director.advance(test_frame());
        assert!(contains_event(events, |event| matches!(
            event,
            DirectorEvent::BossWarning {
                reason: BossEntryReason::Immediate,
                ..
            }
        )));
    }

    #[test]
    fn empty_screen_fallback_fires_after_twelve_seconds() {
        let mut director = SpawnDirector::new(250);
        director
            .remaining_species_budget
            .fill([0; SPECIES_BUDGET_WIDTH]);
        director.boss_warning_tick = Some(0);
        let mut fallback = false;
        for _ in 0..EMPTY_SCREEN_FALLBACK_TICKS {
            let events = director.advance(test_frame());
            fallback |= contains_event(events, |event| {
                matches!(event, DirectorEvent::EmptyScreenFallback { .. })
            });
        }
        assert!(fallback);
    }

    #[test]
    fn exhausted_l70_and_l75_runs_clear_after_their_queued_boss_spawns() {
        for level in [70, 75] {
            let mut director = SpawnDirector::new(level);
            director
                .remaining_species_budget
                .fill([0; SPECIES_BUDGET_WIDTH]);
            director.tutorial_spawn_scheduled = true;
            director.debut_spawn_scheduled = true;
            director.boss_warning_tick = Some(0);

            let mut bosses_spawned = 0;
            for _ in 0..=BOSS_WARNING_TICKS {
                let events = director.advance(test_frame());
                assert!(!contains_event(events, |event| matches!(
                    event,
                    DirectorEvent::EmptyScreenFallback { .. }
                )));
                for (ticket, request) in spawn_events(events) {
                    if request.kind == SpawnKind::Boss {
                        bosses_spawned += 1;
                    }
                    director.report_spawn_result(ticket, true).unwrap();
                }
            }
            assert_eq!(bosses_spawned, 1, "level {level}");
            assert!(!director.automatic_boss_encounter_active());

            for _ in 0..=EMPTY_SCREEN_FALLBACK_TICKS {
                let events = director.advance(test_frame());
                assert!(!contains_event(events, |event| matches!(
                    event,
                    DirectorEvent::EmptyScreenFallback { .. }
                )));
                assert_eq!(spawn_events(events).count(), 0, "level {level}");
            }

            assert_eq!(director.remaining_planned_enemies(), 0);
            assert_eq!(director.spawn_queue_len(), 0);
            assert_eq!(director.deferred_queue_len(), 0);
            assert_eq!(director.in_flight_len(), 0);
            assert_eq!(director.effective_boss_count(), 0);
        }
    }

    #[test]
    fn campaign_regular_waves_continue_during_high_level_boss_encounters() {
        for level in [250, 300] {
            let mut director = SpawnDirector::new(level);
            let initial_planned_enemies = director.remaining_planned_enemies();
            let expected_bosses = if is_endgame_boss_level(level) {
                20
            } else {
                usize::from(boss_pack_size(level))
            };
            let mut bosses_spawned = 0;
            let mut regular_spawns = 0_u32;
            let mut regulars_overlapped_boss_encounter = false;

            for _ in 0..10_000 {
                let events = director.advance(test_frame());
                assert!(
                    events.state().effective_boss_count <= u16::from(GLOBAL_BOSS_CAP),
                    "level {level} exceeded the global Boss cap"
                );
                for (ticket, request) in spawn_events(events) {
                    if request.kind == SpawnKind::Boss {
                        bosses_spawned += 1;
                    } else if request.kind == SpawnKind::Regular {
                        regular_spawns += 1;
                        regulars_overlapped_boss_encounter |= bosses_spawned < expected_bosses;
                    }
                    director.report_spawn_result(ticket, true).unwrap();
                    assert!(director.effective_boss_count() <= u16::from(GLOBAL_BOSS_CAP));
                }
                if bosses_spawned == expected_bosses && regular_spawns > 0 {
                    break;
                }
            }

            assert_eq!(bosses_spawned, expected_bosses, "level {level}");
            assert!(
                regular_spawns > 0,
                "level {level} did not schedule regular waves"
            );
            assert!(
                regulars_overlapped_boss_encounter,
                "level {level} paused regular-wave scheduling until its Boss pack finished"
            );
            let pending_regular_spawns = director
                .spawn_queue
                .iter()
                .chain(director.deferred_queue.iter())
                .chain(
                    director
                        .in_flight
                        .iter()
                        .flatten()
                        .map(|reservation| reservation.queued),
                )
                .filter(|queued| queued.request.kind == SpawnKind::Regular)
                .count() as u32;
            assert_eq!(
                initial_planned_enemies,
                director.remaining_planned_enemies() + regular_spawns + pending_regular_spawns,
                "level {level} regular-wave scheduling must conserve its campaign budget"
            );
        }
    }

    #[test]
    fn l1_climax_next_group_spawns_promptly_after_the_arena_clears() {
        let climax_wave = 4;
        let mut director = SpawnDirector::new(1);
        assert_eq!(director.campaign_wave_budgets[climax_wave], 10);
        for wave_budget in director
            .remaining_species_budget
            .iter_mut()
            .take(climax_wave)
        {
            wave_budget.fill(0);
        }
        director.tutorial_spawn_scheduled = true;
        director.debut_spawn_scheduled = true;
        director.tick = 1_680;
        director.last_successful_spawn_tick = director.tick;

        let mut first_group_spawns = 0;
        while first_group_spawns < 6 {
            let frame = DirectorFrame {
                alive_non_bosses: first_group_spawns,
                live_non_boss_threat: first_group_spawns,
                ..test_frame()
            };
            let events = director.advance(frame);
            for (ticket, _) in spawn_events(events) {
                first_group_spawns += 1;
                director.report_spawn_result(ticket, true).unwrap();
            }
        }
        let first_group_tick = director.tick_count();
        let next_authored_deadline = director.wave_spawn_deadline(climax_wave, 1);
        assert_eq!(
            director.remaining_species_budget[climax_wave]
                .iter()
                .copied()
                .sum::<u32>(),
            4,
            "the first authored group should retain its six-virus budget"
        );

        // Keep the first group alive until well before its second authored
        // deadline. It must not be followed by another group while pressure
        // remains, but the second group must not leave a long empty-screen gap
        // after the arena is cleared.
        let clear_tick = next_authored_deadline - 512;
        assert!(clear_tick > first_group_tick);
        while director.tick_count().saturating_add(1) < clear_tick {
            let events = director.advance(DirectorFrame {
                alive_non_bosses: 6,
                live_non_boss_threat: 6,
                ..test_frame()
            });
            assert_eq!(
                spawn_events(events).count(),
                0,
                "the next authored group must wait while the previous pressure remains"
            );
            assert_eq!(
                director.remaining_species_budget[climax_wave]
                    .iter()
                    .copied()
                    .sum::<u32>(),
                4
            );
        }
        assert!(
            next_authored_deadline.saturating_sub(clear_tick) >= 500,
            "the test should exercise a substantial gap before the authored deadline"
        );

        let clear_events = director.advance(test_frame());
        let mut second_group_spawns = 0;
        for (ticket, request) in spawn_events(clear_events) {
            assert_eq!(request.kind, SpawnKind::Regular);
            second_group_spawns += 1;
            director.report_spawn_result(ticket, true).unwrap();
        }
        assert_eq!(director.tick_count(), clear_tick);
        assert_eq!(
            second_group_spawns, 4,
            "the complete final group should begin on the first empty-arena tick"
        );
        assert_eq!(
            director.remaining_species_budget[climax_wave]
                .iter()
                .copied()
                .sum::<u32>(),
            0,
            "the final four-virus group must retain its authored budget"
        );
        assert_eq!(first_group_spawns + second_group_spawns, 10);
    }

    #[test]
    fn boss_pressure_wave_triggers_at_seventy_percent_hp() {
        let mut director = SpawnDirector::new(5);
        director.boss_warning_tick = Some(0);
        director.last_boss_activation_tick = Some(0);
        director.first_boss_spawn_tick = Some(0);
        let events = director.advance(DirectorFrame {
            alive_bosses: 1,
            boss_hp_permille: Some(BOSS_PRESSURE_HP_PERMILLE),
            ..test_frame()
        });
        assert!(contains_event(events, |event| matches!(
            event,
            DirectorEvent::BossPressureWave {
                trigger: BossPressureTrigger::HpThreshold
            }
        )));
    }

    #[test]
    fn boss_pressure_wave_uses_eight_second_timeout() {
        let mut director = SpawnDirector::new(5);
        director.first_boss_spawn_tick = Some(1);
        director.tick = 1;
        let frame = DirectorFrame {
            alive_bosses: 1,
            boss_hp_permille: Some(900),
            ..test_frame()
        };
        for _ in 0..BOSS_PRESSURE_TIMEOUT_TICKS - 1 {
            let events = director.advance(frame);
            assert!(!contains_event(events, |event| matches!(
                event,
                DirectorEvent::BossPressureWave { .. }
            )));
        }
        let events = director.advance(frame);
        assert!(contains_event(events, |event| matches!(
            event,
            DirectorEvent::BossPressureWave {
                trigger: BossPressureTrigger::Timeout
            }
        )));
    }

    #[test]
    fn threat_budget_holds_expensive_spawn_until_pressure_drops() {
        let mut director = SpawnDirector::new(1);
        director
            .enqueue(SpawnRequest::elite(VirusId::Normal))
            .unwrap();
        let events = director.advance(DirectorFrame {
            live_non_boss_threat: director.threat_budget(),
            ..test_frame()
        });
        assert!(!spawn_events(events).any(|(_, request)| request.kind == SpawnKind::Elite));
        assert_eq!(director.deferred_queue_len(), 1);
        let events = director.advance(test_frame());
        assert!(spawn_events(events).any(|(_, request)| request.kind == SpawnKind::Elite));
    }

    #[test]
    fn blocked_deferred_front_does_not_starve_affordable_requests() {
        for level in [70, 75] {
            let mut director = SpawnDirector::new(level);
            director
                .enqueue_deferred(SpawnRequest::elite(VirusId::Normal))
                .unwrap();
            director
                .enqueue_deferred(SpawnRequest::regular(VirusId::Normal))
                .unwrap();
            director.frame = DirectorFrame {
                live_non_boss_threat: director.threat_budget() - 1,
                ..test_frame()
            };

            let mut events = TickEvents::new(director.state());
            director.dispatch_spawns(&mut events);
            let mut first_spawns = spawn_events(events);
            let (ticket, request) = first_spawns
                .next()
                .expect("affordable regular request behind the elite should dispatch");
            assert_eq!(request.kind, SpawnKind::Regular);
            assert!(first_spawns.next().is_none());
            assert_eq!(
                director
                    .deferred_queue
                    .front()
                    .map(|queued| queued.request.kind),
                Some(SpawnKind::Elite),
                "skipping a blocked request must preserve its place for a later tick"
            );
            director.report_spawn_result(ticket, true).unwrap();

            director.frame = test_frame();
            let mut events = TickEvents::new(director.state());
            director.dispatch_spawns(&mut events);
            assert!(spawn_events(events).any(|(_, request)| request.kind == SpawnKind::Elite));
        }
    }

    #[test]
    fn tension_is_bounded_and_responds_to_live_threat() {
        let mut low = SpawnDirector::new(30);
        let low_state = low.advance(test_frame()).state();
        let mut high = SpawnDirector::new(30);
        let high_state = high
            .advance(DirectorFrame {
                live_non_boss_threat: high.threat_budget(),
                enemy_projectiles: 1_000,
                downed_allies: 5,
                ..test_frame()
            })
            .state();
        assert!(high_state.tension_permille > low_state.tension_permille);
        assert!(high_state.tension_permille <= 1_000);
    }

    #[test]
    fn same_seed_and_frame_sequence_produce_identical_events() {
        let mut left = SpawnDirector::with_seed(24, 0x1234_5678);
        let mut right = SpawnDirector::with_seed(24, 0x1234_5678);
        for _ in 0..400 {
            let left_events = left.advance(test_frame());
            let right_events = right.advance(test_frame());
            assert_eq!(left_events, right_events);
        }
    }

    #[test]
    fn state_fingerprint_tracks_queues_reservations_and_recent_species() {
        let base = SpawnDirector::with_seed(40, 17);
        let mut queued = SpawnDirector::with_seed(40, 17);
        queued
            .enqueue(SpawnRequest::regular(VirusId::Fast))
            .unwrap();
        assert_ne!(base.state_fingerprint(), queued.state_fingerprint());

        let mut inherited = SpawnDirector::with_recent_species(
            40,
            17,
            [Some(VirusId::Fast), Some(VirusId::Normal)],
        );
        assert_ne!(base.state_fingerprint(), inherited.state_fingerprint());
        inherited
            .enqueue(SpawnRequest::regular(VirusId::Fast))
            .unwrap();
        let before = inherited.state_fingerprint();
        let ticket = spawn_events(inherited.advance(test_frame()))
            .find(|(_, request)| request.kind == SpawnKind::Regular)
            .map(|(ticket, _)| ticket)
            .unwrap();
        assert_ne!(before, inherited.state_fingerprint());
        inherited.report_spawn_result(ticket, true).unwrap();
        assert_ne!(before, inherited.state_fingerprint());
    }

    #[test]
    fn spawn_failure_requeues_the_same_request_without_losing_boss_reservation() {
        let mut director = SpawnDirector::new(250);
        director
            .enqueue(SpawnRequest::boss(BossId::Apex01).unwrap())
            .unwrap();
        let event = director.advance(test_frame());
        let (ticket, request) = spawn_events(event).next().unwrap();
        director.report_spawn_result(ticket, false).unwrap();
        assert_eq!(director.effective_boss_count(), 1);
        assert_eq!(director.spawn_queue_len(), 1);
        assert_eq!(director.in_flight_len(), 0);
        assert_eq!(request.kind, SpawnKind::Boss);
    }

    #[test]
    fn tick_event_storage_is_fixed_and_iterates_only_written_entries() {
        let mut director = SpawnDirector::new(250);
        let events = director.advance(test_frame());
        assert!(events.len() <= MAX_EVENTS_PER_TICK);
        assert_eq!(events.iter().count(), events.len());
        assert_eq!(events.get(events.len()), None);
    }
}
