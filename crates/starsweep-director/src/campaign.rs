use starsweep_content::{
    boss_spec, sector_for_level, virus_spec, BossId, SectorId, VirusId, VirusRole, BOSS_SPECS,
    VIRUS_UNLOCK_SPEC,
};

pub const CAMPAIGN_FIRST_LEVEL: u32 = 1;
pub const CAMPAIGN_LAST_LEVEL: u32 = 300;
pub const ENDLESS_FIRST_LEVEL: u32 = 301;
pub const ENDLESS_BUDGET_LAST_LEVEL: u32 = 500;
pub const LEVEL_BEAT_COUNT: usize = 6;
pub const GLOBAL_BOSS_CAP: usize = 4;
pub const FINALE_WAVE_COUNT: usize = 4;
pub const FINALE_BOSSES_PER_WAVE: usize = 5;
pub const FINALE_LEVELS: [u32; 3] = [300, 400, 500];

const WAVE_BUDGET_WEIGHTS: [u32; LEVEL_BEAT_COUNT] = [10, 16, 24, 12, 24, 14];
const BOSS_WAVE_INDICES: [usize; FINALE_WAVE_COUNT] = [1, 2, 4, 5];
const VIRUSES_PER_POOL: usize = VIRUS_UNLOCK_SPEC.len();
const BOSSES_PER_FINALE: usize = FINALE_WAVE_COUNT * FINALE_BOSSES_PER_WAVE;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum ModeKind {
    Campaign,
    Endless,
    DailyChallenge,
    BossRush,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum SeedPolicy {
    RunSeed,
    DateSeed,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct ModeMetadata {
    pub kind: ModeKind,
    pub first_level: Option<u32>,
    pub last_level: Option<u32>,
    pub seed_policy: SeedPolicy,
    pub fixed_boss_count: Option<u8>,
}

pub const MODE_METADATA: [ModeMetadata; 4] = [
    ModeMetadata {
        kind: ModeKind::Campaign,
        first_level: Some(CAMPAIGN_FIRST_LEVEL),
        last_level: Some(CAMPAIGN_LAST_LEVEL),
        seed_policy: SeedPolicy::RunSeed,
        fixed_boss_count: None,
    },
    ModeMetadata {
        kind: ModeKind::Endless,
        first_level: Some(ENDLESS_FIRST_LEVEL),
        last_level: None,
        seed_policy: SeedPolicy::RunSeed,
        fixed_boss_count: None,
    },
    ModeMetadata {
        kind: ModeKind::DailyChallenge,
        first_level: None,
        last_level: None,
        seed_policy: SeedPolicy::DateSeed,
        fixed_boss_count: None,
    },
    ModeMetadata {
        kind: ModeKind::BossRush,
        first_level: None,
        last_level: None,
        seed_policy: SeedPolicy::RunSeed,
        fixed_boss_count: Some(BOSS_SPECS.len() as u8),
    },
];

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum RunMode {
    Campaign { level: u32 },
    Endless { tier: u32, ascension: u8 },
    DailyChallenge { date_seed: u64 },
    BossRush { difficulty: u8 },
}

impl RunMode {
    #[must_use]
    pub const fn metadata(self) -> &'static ModeMetadata {
        match self {
            Self::Campaign { .. } => &MODE_METADATA[0],
            Self::Endless { .. } => &MODE_METADATA[1],
            Self::DailyChallenge { .. } => &MODE_METADATA[2],
            Self::BossRush { .. } => &MODE_METADATA[3],
        }
    }

    #[must_use]
    pub const fn is_valid(self) -> bool {
        match self {
            Self::Campaign { level } => {
                level >= CAMPAIGN_FIRST_LEVEL && level <= CAMPAIGN_LAST_LEVEL
            }
            Self::Endless { tier, .. } => tier > 0,
            Self::DailyChallenge { .. } | Self::BossRush { .. } => true,
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum BudgetBand {
    Campaign,
    Endless { tier: u32 },
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Beat {
    Warmup,
    Skirmish,
    Surge,
    Breather,
    Climax,
    Encore,
}

impl Beat {
    pub const ALL: [Self; LEVEL_BEAT_COUNT] = [
        Self::Warmup,
        Self::Skirmish,
        Self::Surge,
        Self::Breather,
        Self::Climax,
        Self::Encore,
    ];
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct SpeciesPool {
    pub ids: [Option<VirusId>; VIRUSES_PER_POOL],
    pub len: u8,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct DebutTutorial {
    pub species: VirusId,
    pub unlock_level: u16,
    pub first_wave_hp_permille: u16,
    pub disable_split: bool,
    pub hint_duration_ms: u16,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct WaveBudget {
    pub beat: Beat,
    pub enemy_budget: u32,
    pub species_counts: [u32; VIRUSES_PER_POOL],
    pub bosses: [Option<BossId>; FINALE_BOSSES_PER_WAVE],
    pub boss_count: u8,
    pub max_simultaneous_bosses: u8,
    pub breeder_boss_count: u8,
}

impl WaveBudget {
    const fn empty(beat: Beat) -> Self {
        Self {
            beat,
            enemy_budget: 0,
            species_counts: [0; VIRUSES_PER_POOL],
            bosses: [None; FINALE_BOSSES_PER_WAVE],
            boss_count: 0,
            max_simultaneous_bosses: 0,
            breeder_boss_count: 0,
        }
    }

    #[must_use]
    pub fn total_species_budget(self) -> u32 {
        self.species_counts.iter().copied().sum()
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct LevelBudget {
    pub level: u32,
    pub band: BudgetBand,
    pub total_enemy_budget: u32,
    pub waves: [WaveBudget; LEVEL_BEAT_COUNT],
    pub species_pool: SpeciesPool,
    pub teaching_preview: Option<VirusId>,
    pub debut_tutorial: Option<DebutTutorial>,
    pub total_bosses: u8,
    pub boss_wave_count: u8,
}

impl LevelBudget {
    #[must_use]
    pub fn summed_wave_budget(self) -> u32 {
        self.waves.iter().map(|wave| wave.enemy_budget).sum()
    }

    #[must_use]
    pub fn summed_species_budget(self) -> u32 {
        self.waves
            .iter()
            .map(|wave| wave.total_species_budget())
            .sum()
    }
}

#[must_use]
pub fn mode_metadata(kind: ModeKind) -> &'static ModeMetadata {
    match kind {
        ModeKind::Campaign => &MODE_METADATA[0],
        ModeKind::Endless => &MODE_METADATA[1],
        ModeKind::DailyChallenge => &MODE_METADATA[2],
        ModeKind::BossRush => &MODE_METADATA[3],
    }
}

#[must_use]
pub fn sector_for_budget_level(level: u32) -> Option<SectorId> {
    sector_for_level(level).map(|sector| sector.id)
}

/// Hamilton's largest-remainder method with stable, lowest-index tie breaking.
#[must_use]
pub fn apportion<const N: usize>(total: u32, weights: &[u32; N]) -> Option<[u32; N]> {
    if N == 0 {
        return None;
    }

    let weight_sum = weights
        .iter()
        .try_fold(0_u64, |sum, weight| sum.checked_add(u64::from(*weight)))?;
    if weight_sum == 0 {
        return (total == 0).then_some([0; N]);
    }

    let mut shares = [0_u32; N];
    let mut remainders = [0_u64; N];
    let mut allocated = 0_u64;
    for (index, weight) in weights.iter().enumerate() {
        let numerator = u64::from(total) * u64::from(*weight);
        let share = numerator / weight_sum;
        shares[index] = u32::try_from(share).ok()?;
        remainders[index] = numerator % weight_sum;
        allocated = allocated.checked_add(share)?;
    }

    let remainder_count = usize::try_from(u64::from(total).checked_sub(allocated)?).ok()?;
    let mut awarded = [false; N];
    for _ in 0..remainder_count {
        let mut best_index = None;
        for index in 0..N {
            if awarded[index] {
                continue;
            }
            if best_index.is_none_or(|best| remainders[index] > remainders[best]) {
                best_index = Some(index);
            }
        }
        let index = best_index?;
        shares[index] = shares[index].checked_add(1)?;
        awarded[index] = true;
    }

    Some(shares)
}

#[must_use]
pub fn endless_tier_for_level(level: u32) -> Option<u32> {
    if level < ENDLESS_FIRST_LEVEL {
        None
    } else {
        Some((level - ENDLESS_FIRST_LEVEL) / 25 + 1)
    }
}

#[must_use]
pub fn campaign_total_budget(level: u32) -> Option<u32> {
    if !(CAMPAIGN_FIRST_LEVEL..=CAMPAIGN_LAST_LEVEL).contains(&level) {
        return None;
    }
    Some(40 + level * 3)
}

#[must_use]
pub fn endless_total_budget(level: u32) -> Option<u32> {
    let tier = endless_tier_for_level(level)?;
    if level > ENDLESS_BUDGET_LAST_LEVEL {
        return None;
    }
    Some(940 + (level - CAMPAIGN_LAST_LEVEL) * 9 + tier * 12)
}

#[must_use]
#[allow(clippy::manual_is_multiple_of)]
pub fn boss_pack_count(level: u32) -> u8 {
    if level == 0 || level % 5 != 0 {
        return 0;
    }
    if FINALE_LEVELS.contains(&level) {
        return BOSSES_PER_FINALE as u8;
    }
    (1 + (level - 1) / 100).min(12) as u8
}

#[must_use]
pub fn campaign_budget(level: u32) -> Option<LevelBudget> {
    let total = campaign_total_budget(level)?;
    Some(build_level_budget(level, BudgetBand::Campaign, total))
}

#[must_use]
pub fn endless_budget(level: u32) -> Option<LevelBudget> {
    let total = endless_total_budget(level)?;
    let tier = endless_tier_for_level(level)?;
    Some(build_level_budget(
        level,
        BudgetBand::Endless { tier },
        total,
    ))
}

#[must_use]
pub fn budget_for_level(level: u32) -> Option<LevelBudget> {
    if level <= CAMPAIGN_LAST_LEVEL {
        campaign_budget(level)
    } else {
        endless_budget(level)
    }
}

fn build_level_budget(level: u32, band: BudgetBand, total: u32) -> LevelBudget {
    let mut waves = [
        WaveBudget::empty(Beat::Warmup),
        WaveBudget::empty(Beat::Skirmish),
        WaveBudget::empty(Beat::Surge),
        WaveBudget::empty(Beat::Breather),
        WaveBudget::empty(Beat::Climax),
        WaveBudget::empty(Beat::Encore),
    ];
    let wave_shares = apportion(total, &WAVE_BUDGET_WEIGHTS)
        .expect("the fixed wave weights always produce an exact apportionment");
    let species_weights = species_weights_for_level(level);

    for wave_index in 0..LEVEL_BEAT_COUNT {
        waves[wave_index].enemy_budget = wave_shares[wave_index];
        waves[wave_index].species_counts = apportion(wave_shares[wave_index], &species_weights)
            .expect("at least the baseline virus is unlocked at every supported level");
    }

    let total_bosses = boss_pack_count(level);
    assign_bosses(level, total_bosses, &mut waves);
    let species_pool = unlocked_species_pool(level);
    let debut_tutorial = debut_tutorial(level);

    LevelBudget {
        level,
        band,
        total_enemy_budget: total,
        waves,
        species_pool,
        teaching_preview: teaching_preview(level),
        debut_tutorial,
        total_bosses,
        boss_wave_count: waves.iter().filter(|wave| wave.boss_count > 0).count() as u8,
    }
}

fn species_weights_for_level(level: u32) -> [u32; VIRUSES_PER_POOL] {
    let mut weights = [0_u32; VIRUSES_PER_POOL];
    for (index, spec) in VIRUS_UNLOCK_SPEC.iter().enumerate() {
        if u32::from(spec.unlock_level) <= level {
            let role_weight = match spec.role {
                VirusRole::Baseline => 100,
                VirusRole::Assault => 88,
                VirusRole::Control => 82,
                VirusRole::Breeder => 68,
                VirusRole::Hazard => 84,
                VirusRole::Support => 76,
                VirusRole::Phase => 72,
            };
            weights[index] = role_weight + ((level + index as u32) % 7);
        }
    }
    weights
}

fn unlocked_species_pool(level: u32) -> SpeciesPool {
    let mut pool = SpeciesPool {
        ids: [None; VIRUSES_PER_POOL],
        len: 0,
    };
    for spec in VIRUS_UNLOCK_SPEC {
        if u32::from(spec.unlock_level) <= level {
            pool.ids[usize::from(pool.len)] = Some(spec.id);
            pool.len += 1;
        }
    }
    pool
}

fn teaching_preview(level: u32) -> Option<VirusId> {
    let next_unlock = level.checked_add(5)?;
    VIRUS_UNLOCK_SPEC
        .iter()
        .find(|spec| u32::from(spec.unlock_level) == next_unlock)
        .map(|spec| spec.id)
}

fn debut_tutorial(level: u32) -> Option<DebutTutorial> {
    if !(5..=100).contains(&level) {
        return None;
    }
    let spec = VIRUS_UNLOCK_SPEC
        .iter()
        .find(|spec| u32::from(spec.unlock_level) == level)?;
    Some(DebutTutorial {
        species: spec.id,
        unlock_level: spec.unlock_level,
        first_wave_hp_permille: 350,
        disable_split: true,
        hint_duration_ms: 2_500,
    })
}

fn is_breeder_boss(boss_id: BossId) -> bool {
    boss_spec(boss_id)
        .and_then(|boss| virus_spec(boss.virus))
        .is_some_and(|virus| virus.role == VirusRole::Breeder)
}

fn assign_bosses(level: u32, total: u8, waves: &mut [WaveBudget; LEVEL_BEAT_COUNT]) {
    if FINALE_LEVELS.contains(&level) {
        assign_finale_bosses(waves);
        return;
    }

    let breeder_limit = if level >= 200 { 2 } else { 1 };
    let first_boss_index = ((level / 5).saturating_sub(1) as usize) % BOSS_SPECS.len();
    let mut assigned = 0_u8;
    for offset in 0..BOSS_SPECS.len() {
        if assigned == total {
            break;
        }
        let boss_id = BOSS_SPECS[(first_boss_index + offset) % BOSS_SPECS.len()].id;
        let is_breeder = is_breeder_boss(boss_id);
        if let Some(wave_index) = least_loaded_boss_wave(waves, is_breeder, breeder_limit) {
            push_boss(&mut waves[wave_index], boss_id, is_breeder);
            assigned += 1;
        }
    }
}

fn least_loaded_boss_wave(
    waves: &[WaveBudget; LEVEL_BEAT_COUNT],
    is_breeder: bool,
    breeder_limit: u8,
) -> Option<usize> {
    let mut chosen = None;
    for wave_index in BOSS_WAVE_INDICES {
        let wave = &waves[wave_index];
        if usize::from(wave.boss_count) >= GLOBAL_BOSS_CAP
            || (is_breeder && wave.breeder_boss_count >= breeder_limit)
        {
            continue;
        }
        if chosen.is_none_or(|best: usize| wave.boss_count < waves[best].boss_count) {
            chosen = Some(wave_index);
        }
    }
    chosen
}

fn push_boss(wave: &mut WaveBudget, boss_id: BossId, is_breeder: bool) {
    let slot = usize::from(wave.boss_count);
    if slot < wave.bosses.len() {
        wave.bosses[slot] = Some(boss_id);
        wave.boss_count += 1;
        wave.max_simultaneous_bosses = wave.boss_count.min(GLOBAL_BOSS_CAP as u8);
        if is_breeder {
            wave.breeder_boss_count += 1;
        }
    }
}

fn assign_finale_bosses(waves: &mut [WaveBudget; LEVEL_BEAT_COUNT]) {
    let mut standard_bosses = [None; BOSS_SPECS.len() - 4];
    let mut breeder_bosses = [None; 4];
    let mut standard_count = 0;
    let mut breeder_count = 0;

    for boss in BOSS_SPECS {
        if is_breeder_boss(boss.id) {
            breeder_bosses[breeder_count] = Some(boss.id);
            breeder_count += 1;
        } else {
            standard_bosses[standard_count] = Some(boss.id);
            standard_count += 1;
        }
    }

    for finale_wave in 0..FINALE_WAVE_COUNT {
        let wave = &mut waves[BOSS_WAVE_INDICES[finale_wave]];
        for boss_slot in 0..FINALE_BOSSES_PER_WAVE - 1 {
            let boss_id = standard_bosses[finale_wave * (FINALE_BOSSES_PER_WAVE - 1) + boss_slot]
                .expect("the boss catalog has sixteen non-breeder bosses");
            push_boss(wave, boss_id, false);
        }
        let boss_id = breeder_bosses[finale_wave].expect("the catalog has four breeder bosses");
        push_boss(wave, boss_id, true);
    }
}

#[must_use]
pub fn daily_seed_for_date(year: u16, month: u8, day: u8) -> Option<u64> {
    if year == 0 || !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => return None,
    };
    if day > days_in_month {
        return None;
    }

    let date_key = (u64::from(year) << 16) | (u64::from(month) << 8) | u64::from(day);
    let mut value = date_key.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    Some(value ^ (value >> 31))
}

#[allow(clippy::manual_is_multiple_of)]
const fn is_leap_year(year: u16) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use starsweep_content::{boss_spec, virus_spec, BOSS_SPECS, VIRUS_UNLOCK_SPEC};

    fn boss_ids(plan: &LevelBudget) -> [Option<BossId>; BOSS_SPECS.len()] {
        let mut ids = [None; BOSS_SPECS.len()];
        let mut index = 0;
        for wave in plan.waves {
            for boss in wave.bosses.into_iter().flatten() {
                if index < ids.len() {
                    ids[index] = Some(boss);
                    index += 1;
                }
            }
        }
        ids
    }

    #[test]
    fn hamilton_apportionment_conserves_integer_totals() {
        for total in 0..=10_000 {
            let shares = apportion(total, &[10, 16, 24, 12, 24, 14]).unwrap();
            assert_eq!(shares.iter().sum::<u32>(), total);
        }
    }

    #[test]
    fn hamilton_uses_largest_remainders() {
        assert_eq!(apportion(10, &[1, 1, 1]), Some([4, 3, 3]));
        assert_eq!(apportion(10, &[1, 2, 3]), Some([2, 3, 5]));
    }

    #[test]
    fn hamilton_breaks_equal_remainders_by_lowest_index() {
        assert_eq!(apportion(1, &[1, 1, 1]), Some([1, 0, 0]));
        assert_eq!(apportion(2, &[1, 1, 1]), Some([1, 1, 0]));
    }

    #[test]
    fn hamilton_rejects_nonzero_totals_without_weights() {
        assert_eq!(apportion(1, &[0, 0]), None);
        assert_eq!(apportion(0, &[0, 0]), Some([0, 0]));
    }

    #[test]
    fn every_campaign_level_conserves_wave_and_species_budgets() {
        for level in CAMPAIGN_FIRST_LEVEL..=CAMPAIGN_LAST_LEVEL {
            let plan = campaign_budget(level).unwrap();
            assert_eq!(
                plan.summed_wave_budget(),
                plan.total_enemy_budget,
                "L{level}"
            );
            assert_eq!(
                plan.summed_species_budget(),
                plan.total_enemy_budget,
                "L{level}"
            );
        }
    }

    #[test]
    fn every_endless_budget_level_conserves_wave_and_species_budgets() {
        for level in ENDLESS_FIRST_LEVEL..=ENDLESS_BUDGET_LAST_LEVEL {
            let plan = endless_budget(level).unwrap();
            assert_eq!(
                plan.summed_wave_budget(),
                plan.total_enemy_budget,
                "L{level}"
            );
            assert_eq!(
                plan.summed_species_budget(),
                plan.total_enemy_budget,
                "L{level}"
            );
        }
    }

    #[test]
    fn campaign_total_budgets_strictly_rank_by_level() {
        let mut previous = 0;
        for level in CAMPAIGN_FIRST_LEVEL..=CAMPAIGN_LAST_LEVEL {
            let current = campaign_total_budget(level).unwrap();
            assert!(current > previous, "L{level} should exceed L{}", level - 1);
            previous = current;
        }
    }

    #[test]
    fn endless_total_budgets_strictly_rank_by_level() {
        let mut previous = campaign_total_budget(CAMPAIGN_LAST_LEVEL).unwrap();
        for level in ENDLESS_FIRST_LEVEL..=ENDLESS_BUDGET_LAST_LEVEL {
            let current = endless_total_budget(level).unwrap();
            assert!(current > previous, "L{level} should exceed L{}", level - 1);
            previous = current;
        }
    }

    #[test]
    fn campaign_and_endless_budget_ranges_are_closed_at_their_boundaries() {
        assert_eq!(campaign_budget(0), None);
        assert!(campaign_budget(1).is_some());
        assert!(campaign_budget(300).is_some());
        assert_eq!(campaign_budget(301), None);
        assert_eq!(endless_budget(300), None);
        assert!(endless_budget(301).is_some());
        assert!(endless_budget(500).is_some());
        assert_eq!(endless_budget(501), None);
    }

    #[test]
    fn endless_tiers_advance_every_twenty_five_levels() {
        assert_eq!(endless_tier_for_level(300), None);
        assert_eq!(endless_tier_for_level(301), Some(1));
        assert_eq!(endless_tier_for_level(325), Some(1));
        assert_eq!(endless_tier_for_level(326), Some(2));
        assert_eq!(endless_tier_for_level(500), Some(8));
    }

    #[test]
    fn campaign_species_pool_never_leaks_future_unlocks() {
        for level in CAMPAIGN_FIRST_LEVEL..=CAMPAIGN_LAST_LEVEL {
            let plan = campaign_budget(level).unwrap();
            let pool = plan.species_pool;
            for id in pool.ids.into_iter().flatten() {
                let spec = virus_spec(id).unwrap();
                assert!(
                    u32::from(spec.unlock_level) <= level,
                    "{id} leaked at L{level}"
                );
            }
            for (index, spec) in VIRUS_UNLOCK_SPEC.iter().enumerate() {
                if u32::from(spec.unlock_level) > level {
                    assert!(plan
                        .waves
                        .iter()
                        .all(|wave| wave.species_counts[index] == 0));
                }
            }
            assert_eq!(
                usize::from(pool.len),
                VIRUS_UNLOCK_SPEC
                    .iter()
                    .filter(|spec| { u32::from(spec.unlock_level) <= level })
                    .count()
            );
        }
    }

    #[test]
    fn endless_species_pool_never_leaks_future_unlocks() {
        for level in ENDLESS_FIRST_LEVEL..=ENDLESS_BUDGET_LAST_LEVEL {
            let pool = endless_budget(level).unwrap().species_pool;
            assert_eq!(usize::from(pool.len), VIRUS_UNLOCK_SPEC.len());
            assert!(pool.ids.into_iter().flatten().all(|id| {
                virus_spec(id).is_some_and(|spec| u32::from(spec.unlock_level) <= level)
            }));
        }
    }

    #[test]
    fn teaching_previews_are_isolated_from_the_unlocked_spawn_pool() {
        for level in CAMPAIGN_FIRST_LEVEL..100 {
            let plan = campaign_budget(level).unwrap();
            if let Some(preview) = plan.teaching_preview {
                let spec = virus_spec(preview).unwrap();
                assert_eq!(u32::from(spec.unlock_level), level + 5);
                assert!(!plan.species_pool.ids.contains(&Some(preview)));
            }
        }
    }

    #[test]
    fn p2c_debut_tutorials_follow_five_level_unlock_intervals() {
        for level in (5..=100).step_by(5) {
            let tutorial = campaign_budget(level).unwrap().debut_tutorial.unwrap();
            let spec = virus_spec(tutorial.species).unwrap();
            assert_eq!(u32::from(tutorial.unlock_level), level);
            assert_eq!(u32::from(spec.unlock_level), level);
            assert_eq!(tutorial.first_wave_hp_permille, 350);
            assert!(tutorial.disable_split);
            assert_eq!(tutorial.hint_duration_ms, 2_500);
        }
    }

    #[test]
    fn non_debut_levels_have_no_debut_tutorial() {
        for level in CAMPAIGN_FIRST_LEVEL..=CAMPAIGN_LAST_LEVEL {
            let expected = (5..=100).contains(&level) && level % 5 == 0;
            assert_eq!(
                campaign_budget(level).unwrap().debut_tutorial.is_some(),
                expected
            );
        }
    }

    #[test]
    fn boss_pack_counts_exist_only_on_five_level_encounters() {
        for level in CAMPAIGN_FIRST_LEVEL..=ENDLESS_BUDGET_LAST_LEVEL {
            let expected = if FINALE_LEVELS.contains(&level) {
                BOSSES_PER_FINALE as u8
            } else if level % 5 == 0 {
                (1 + (level - 1) / 100).min(12) as u8
            } else {
                0
            };
            let plan = budget_for_level(level).unwrap();
            assert_eq!(plan.total_bosses, expected, "L{level}");
            assert_eq!(
                plan.waves.iter().map(|wave| wave.boss_count).sum::<u8>(),
                expected
            );
        }
    }

    #[test]
    fn every_first_hundred_level_boss_debuts_at_its_content_unlock() {
        for boss in BOSS_SPECS {
            let plan = campaign_budget(u32::from(boss.unlock_level)).unwrap();
            assert_eq!(plan.total_bosses, 1);
            assert!(plan
                .waves
                .iter()
                .flat_map(|wave| wave.bosses)
                .any(|scheduled| scheduled == Some(boss.id)));
        }
    }

    #[test]
    fn all_twenty_catalog_bosses_appear_in_each_hundred_level_finale() {
        for level in FINALE_LEVELS {
            let plan = budget_for_level(level).unwrap();
            let actual = boss_ids(&plan);
            assert_eq!(actual.iter().flatten().count(), BOSS_SPECS.len());
            for boss in BOSS_SPECS {
                assert_eq!(actual.iter().filter(|id| **id == Some(boss.id)).count(), 1);
            }
        }
    }

    #[test]
    fn every_hundred_level_finale_has_four_waves_of_five_bosses() {
        for level in FINALE_LEVELS {
            let plan = budget_for_level(level).unwrap();
            let active: Vec<_> = plan
                .waves
                .iter()
                .filter(|wave| wave.boss_count > 0)
                .collect();
            assert_eq!(active.len(), FINALE_WAVE_COUNT);
            assert!(active
                .iter()
                .all(|wave| usize::from(wave.boss_count) == FINALE_BOSSES_PER_WAVE));
            assert!(active.iter().all(|wave| wave.breeder_boss_count <= 1));
            assert!(active
                .iter()
                .all(|wave| usize::from(wave.max_simultaneous_bosses) == GLOBAL_BOSS_CAP));
        }
    }

    #[test]
    fn ordinary_boss_waves_respect_capacity_and_breeder_limits() {
        for level in CAMPAIGN_FIRST_LEVEL..=ENDLESS_BUDGET_LAST_LEVEL {
            if FINALE_LEVELS.contains(&level) {
                continue;
            }
            let plan = budget_for_level(level).unwrap();
            let breeder_limit = if level >= 200 { 2 } else { 1 };
            for wave in plan.waves {
                assert!(usize::from(wave.boss_count) <= GLOBAL_BOSS_CAP, "L{level}");
                assert!(
                    usize::from(wave.max_simultaneous_bosses) <= GLOBAL_BOSS_CAP,
                    "L{level}"
                );
                assert!(wave.breeder_boss_count <= breeder_limit, "L{level}");
            }
        }
    }

    #[test]
    fn breeder_boss_counts_match_content_roles() {
        for level in CAMPAIGN_FIRST_LEVEL..=ENDLESS_BUDGET_LAST_LEVEL {
            let plan = budget_for_level(level).unwrap();
            for wave in plan.waves {
                let actual = wave
                    .bosses
                    .into_iter()
                    .flatten()
                    .filter(|boss| {
                        boss_spec(*boss)
                            .and_then(|spec| virus_spec(spec.virus))
                            .is_some_and(|virus| virus.role == VirusRole::Breeder)
                    })
                    .count();
                assert_eq!(usize::from(wave.breeder_boss_count), actual, "L{level}");
            }
        }
    }

    #[test]
    fn daily_seeds_are_stable_and_change_between_dates() {
        let seed = daily_seed_for_date(2026, 12, 1).unwrap();
        assert_eq!(daily_seed_for_date(2026, 12, 1), Some(seed));
        assert_ne!(daily_seed_for_date(2026, 12, 2), Some(seed));
        assert_ne!(daily_seed_for_date(2027, 12, 1), Some(seed));
    }

    #[test]
    fn daily_seed_date_validation_handles_month_ends_and_leap_years() {
        assert!(daily_seed_for_date(2024, 2, 29).is_some());
        assert_eq!(daily_seed_for_date(2023, 2, 29), None);
        assert_eq!(daily_seed_for_date(1900, 2, 29), None);
        assert!(daily_seed_for_date(2000, 2, 29).is_some());
        assert_eq!(daily_seed_for_date(2026, 4, 31), None);
        assert_eq!(daily_seed_for_date(2026, 0, 1), None);
    }

    #[test]
    fn mode_metadata_exposes_level_seed_and_boss_contracts() {
        assert_eq!(
            mode_metadata(ModeKind::Campaign).first_level,
            Some(CAMPAIGN_FIRST_LEVEL)
        );
        assert_eq!(
            mode_metadata(ModeKind::Campaign).last_level,
            Some(CAMPAIGN_LAST_LEVEL)
        );
        assert_eq!(
            mode_metadata(ModeKind::Endless).first_level,
            Some(ENDLESS_FIRST_LEVEL)
        );
        assert_eq!(mode_metadata(ModeKind::Endless).last_level, None);
        assert_eq!(
            mode_metadata(ModeKind::DailyChallenge).seed_policy,
            SeedPolicy::DateSeed
        );
        assert_eq!(
            mode_metadata(ModeKind::BossRush).fixed_boss_count,
            Some(BOSS_SPECS.len() as u8)
        );
    }

    #[test]
    fn run_mode_validation_enforces_campaign_and_endless_lower_bounds() {
        assert!(!RunMode::Campaign { level: 0 }.is_valid());
        assert!(RunMode::Campaign { level: 1 }.is_valid());
        assert!(RunMode::Campaign { level: 300 }.is_valid());
        assert!(!RunMode::Campaign { level: 301 }.is_valid());
        assert!(!RunMode::Endless {
            tier: 0,
            ascension: 0
        }
        .is_valid());
        assert!(RunMode::Endless {
            tier: 1,
            ascension: 0
        }
        .is_valid());
        assert!(RunMode::DailyChallenge { date_seed: 0 }.is_valid());
        assert!(RunMode::BossRush {
            difficulty: u8::MAX
        }
        .is_valid());
    }

    #[test]
    fn budget_plans_use_the_content_sector_boundaries() {
        let cases = [
            (1, SectorId::OrbitalBastion),
            (51, SectorId::AmberNebula),
            (101, SectorId::CryoExpanse),
            (151, SectorId::MiasmaRift),
            (201, SectorId::SolarCrucible),
            (251, SectorId::VoidSingularity),
            (500, SectorId::VoidSingularity),
        ];
        for (level, expected) in cases {
            assert_eq!(sector_for_budget_level(level), Some(expected));
        }
        assert_eq!(sector_for_budget_level(0), None);
    }

    #[test]
    fn level_plans_have_six_named_beats_and_fixed_species_storage() {
        let plan = budget_for_level(100).unwrap();
        assert_eq!(plan.waves.map(|wave| wave.beat), Beat::ALL);
        assert!(plan
            .waves
            .iter()
            .all(|wave| wave.species_counts.len() == 21));
    }
}
