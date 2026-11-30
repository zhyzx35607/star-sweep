use crate::{
    ComboRank, ComboTracker, GrazeContact, GrazeTracker, Overdrive, ReactionBatch, ReactionKind,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShipCombat {
    combo: ComboTracker,
    overdrive: Overdrive,
    grazes: GrazeTracker,
}

impl ShipCombat {
    pub fn combo(&self) -> &ComboTracker {
        &self.combo
    }

    pub fn combo_mut(&mut self) -> &mut ComboTracker {
        &mut self.combo
    }

    pub fn overdrive(&self) -> &Overdrive {
        &self.overdrive
    }

    pub fn overdrive_mut(&mut self) -> &mut Overdrive {
        &mut self.overdrive
    }

    pub fn graze_tracker(&self) -> &GrazeTracker {
        &self.grazes
    }

    pub fn record_hit(&mut self, tick: u64) -> bool {
        self.combo.record_hit(tick)
    }

    pub fn record_kill(&mut self, tick: u64) -> bool {
        self.combo.record_kill(tick)
    }

    /// Awards one graze's authored +2.5% charge and combo refresh per hazard.
    pub fn record_graze(
        &mut self,
        ship_slot: u8,
        hazard_id: u64,
        contact: GrazeContact,
        tick: u64,
    ) -> bool {
        if !self.grazes.record(ship_slot, hazard_id, contact, tick) {
            return false;
        }
        self.combo.record_graze(tick);
        self.overdrive.charge(250);
        true
    }

    pub fn forget_hazard(&mut self, ship_slot: u8, hazard_id: u64) -> bool {
        self.grazes.forget(ship_slot, hazard_id)
    }

    /// Transfers fixed charge rewards from combat reaction events to the ship.
    pub fn apply_reactions(&mut self, reactions: &ReactionBatch) -> u16 {
        reactions
            .iter()
            .filter(|event| event.kind == ReactionKind::RadiantOvercharge)
            .map(|event| self.overdrive.charge(event.overdrive_charge_basis_points))
            .fold(0_u16, u16::saturating_add)
    }

    pub fn tick(&mut self, tick: u64) -> ComboRank {
        self.combo.tick(tick)
    }

    pub fn hash_into(&self, mut write: impl FnMut(u64)) {
        self.combo.hash_into(&mut write);
        self.overdrive.hash_into(&mut write);
        self.grazes.hash_into(&mut write);
    }
}

#[cfg(test)]
mod tests {
    use crate::{ComboRank, GrazeContact, ShipCombat};

    #[test]
    fn ship_combat_composes_graze_dedup_combo_and_charge() {
        let mut ship = ShipCombat::default();
        assert!(ship.record_graze(2, 42, GrazeContact::Grazed, 10));
        assert_eq!(ship.combo().score(), 5);
        assert_eq!(ship.combo().rank(10), ComboRank::D);
        assert_eq!(ship.overdrive().charge_basis_points(), 250);
        assert!(!ship.record_graze(2, 42, GrazeContact::Grazed, 11));
        assert_eq!(ship.overdrive().charge_basis_points(), 250);
    }

    #[test]
    fn hit_kill_and_overcharge_events_share_ship_level_trackers() {
        let mut ship = ShipCombat::default();
        assert!(ship.record_hit(0));
        assert!(ship.record_kill(6));
        assert_eq!(ship.combo().score(), 9);
        let mut states = crate::ElementalStates::default();
        states.apply(100.0, crate::Element::Radiant, 0);
        let reactions = states.apply(100.0, crate::Element::Volt, 1);
        assert_eq!(ship.apply_reactions(&reactions), 600);
        assert_eq!(ship.overdrive().charge_basis_points(), 600);
        assert_eq!(ship.tick(6), ComboRank::D);
    }
}
