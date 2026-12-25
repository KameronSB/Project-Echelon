//! A compact derived cache on each physical unit. Neither the order graph nor
//! the catalogue needs a lookup in the combat and pathfinding inner loops.
use crate::{BattalionType as B, EquipmentFamily as F, GameState, UnitId};

impl GameState {
    pub(in crate::state) fn refresh_equipment_capability(&mut self, id: UnitId) {
        let Some(kind) = self.unit(id).and_then(|unit| unit.battalion_type()) else {
            return;
        };
        let availability = |family| {
            let q = self.unit_equipment(id, family);
            if q.authorised == 0 {
                10_000
            } else {
                u32::from(q.operational) * 10_000 / u32::from(q.authorised)
            }
        };
        // The limiting input caps direct power. It never multiplies the
        // existing personnel/Strength penalty for the same casualties.
        let weapons = match kind {
            B::Infantry | B::MotorisedInfantry => {
                (7 * availability(F::InfantryEquipment)
                    + 2 * availability(F::MachineGun)
                    + availability(F::Mortar))
                    / 10
            }
            B::MotorisedRecon | B::CavalryRecon => {
                (4 * availability(F::InfantryEquipment) + availability(F::MachineGun)) / 5
            }
            B::LightArmour => availability(F::LightTank),
            B::ArmouredCarRecon => availability(F::ArmouredCar),
            _ => kind
                .dedicated_equipment()
                .map_or(10_000, |(family, _)| availability(family)),
        };
        let vehicles = match kind {
            B::MotorisedInfantry | B::MotorisedRecon => availability(F::Truck),
            B::LightArmour | B::ArmouredCarRecon => weapons,
            _ => 10_000,
        };
        if let Some(unit) = self.units.get_mut(&id) {
            unit.set_equipment_capability(weapons as u16, vehicles < 7_500);
        }
    }
}
