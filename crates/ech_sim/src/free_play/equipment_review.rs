//! Equipment lessons use the existing Northern Italy support roster, country
//! commands and supply network. The opening is assembled before publication.
use super::{MicroHexMap, RiverCrossings, build_support_northern_italy_free_play};
use crate::{
    CommandResult, CompanyAllocation, CompanyKind, CountryId, EquipmentFamily as Family,
    EquipmentSetup, FactionId, FormationId, FormationKind, GameCommand, GameState, MarchReview,
    ProductionOrder, ProductionResult, SupportCompany, TemplateBattalion, TemplateChange,
    TemplateDraft, TemplateGroup, TemplateKey, TemplateSlotId, UnitId,
};

/// Developer openings of the canonical Free Play scenario.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EquipmentReview {
    Line,
    Factories,
    Switch,
    Steel,
    Guns,
    Infantry,
    Army,
    Company,
    Opponent,
    Reload,
}

impl EquipmentReview {
    pub const fn tick(self) -> u64 {
        match self {
            Self::Opponent => 32,
            Self::Reload => 4,
            _ => 0,
        }
    }

    /// Build an independent opening. The industrial controller
    /// is granted normally and retired before the player sees its books.
    pub fn build(
        self,
        map: MicroHexMap,
        crossings: RiverCrossings,
    ) -> Result<(GameState, FormationId), String> {
        use EquipmentReview::*;
        let mut game = build_support_northern_italy_free_play(map, crossings)?;
        let country = game
            .unique_country_for_faction(FactionId::SideA)
            .ok_or("Missing A")?;
        let mut focus = FormationId::new(110);
        let mut setup = EquipmentSetup::default();
        let mut line = None;
        match self {
            Line => {}
            Factories => line = Some((Family::InfantryEquipment, 0)),
            Switch | Reload => line = Some((Family::InfantryEquipment, 1)),
            Steel => {
                setup.steel.push((country, 0));
                line = Some((Family::LightArtillery, 2));
            }
            Guns => {
                setup
                    .shortages
                    .push((UnitId::new(1061), Family::LightArtillery, 1, 1));
                line = Some((Family::LightArtillery, 2));
                focus = FormationId::new(170);
            }
            Infantry => {
                setup
                    .shortages
                    .push((UnitId::new(1001), Family::InfantryEquipment, 12, 0));
                setup.stock.push((country, Family::InfantryEquipment, 8));
                line = Some((Family::InfantryEquipment, 2));
            }
            Army => {
                focus = game.prepare_march_review(MarchReview::TacticalGroup)?;
                for id in [1001, 1041] {
                    setup
                        .shortages
                        .push((UnitId::new(id), Family::InfantryEquipment, 12, 0));
                }
                setup.stock.push((country, Family::InfantryEquipment, 8));
            }
            Company => {
                focus = FormationId::new(112);
                let key = regiment(&mut game, country)?;
                setup.regiments.push((focus, key));
                setup
                    .shortages
                    .push((UnitId::new(1010), Family::LightAntiTank, 2, 0));
                setup.stock.push((country, Family::LightAntiTank, 2));
            }
            Opponent => {
                setup
                    .shortages
                    .push((UnitId::new(1001), Family::InfantryEquipment, 80, 0));
            }
        }
        game.enable_equipment(&setup)?;
        if let Some((family, factories)) = line {
            let result = game
                .apply_country_command(
                    country,
                    &GameCommand::SetSupplyFactories {
                        issuing_faction: FactionId::SideA,
                        assigned: 4 - factories,
                    },
                )
                .map_err(|e| format!("Supply authority {e:?}"))?;
            if !matches!(
                result,
                CommandResult::SupplyFactories(crate::AllocationResult::Applied(_))
            ) {
                return Err(format!("Supply allocation refused {result:?}"));
            }
            let result = game
                .apply_country_command(
                    country,
                    &GameCommand::EquipmentProduction {
                        issuing_faction: FactionId::SideA,
                        order: ProductionOrder::Create {
                            model: family.model(),
                            factories,
                            priority: 5,
                        },
                    },
                )
                .map_err(|e| format!("Production authority {e:?}"))?;
            if !matches!(
                result,
                CommandResult::EquipmentProduction(ProductionResult::Applied(_))
            ) {
                return Err(format!("Line refused {result:?}"));
            }
        }
        if self == Opponent {
            game.enable_free_play_opponent_v31(FactionId::SideB, crate::ForcePosture::Balanced)?;
        }
        game.advance_ticks(self.tick());
        if self == Opponent {
            let human = game
                .unique_country_for_faction(FactionId::SideB)
                .ok_or("Missing B")?;
            game.take_over_opponent(human, FactionId::SideA)?;
        }
        Ok((game, focus))
    }
}

fn regiment(game: &mut GameState, owner: CountryId) -> Result<TemplateKey, String> {
    let mut battalions = Vec::new();
    for (i, id) in [1010, 1011, 1012].into_iter().enumerate() {
        let kind = game
            .unit(UnitId::new(id))
            .and_then(crate::Unit::battalion_type)
            .ok_or("Missing organic Battalion")?;
        battalions.push(TemplateBattalion {
            id: TemplateSlotId(i as u32 + 2),
            kind,
        });
    }
    let draft = TemplateDraft {
        name: "Independent support Regiment".into(),
        groups: vec![TemplateGroup {
            id: TemplateSlotId(1),
            kind: FormationKind::Regiment,
            parent: None,
            battalions,
            companies: vec![
                SupportCompany {
                    kind: CompanyKind::AntiTank,
                    allocation: CompanyAllocation::Distributed,
                },
                SupportCompany {
                    kind: CompanyKind::Signals,
                    allocation: CompanyAllocation::Central,
                },
            ],
        }],
    };
    match game.apply_country_command(
        owner,
        &GameCommand::ChangeTemplate {
            issuing_faction: FactionId::SideA,
            change: TemplateChange::Create(draft),
        },
    ) {
        Ok(CommandResult::TemplateChanged(key)) => Ok(key),
        result => Err(format!("Template publication refused {result:?}")),
    }
}
