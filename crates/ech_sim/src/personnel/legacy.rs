use super::*;

/// Original v6 wire layout. Converted at the persistence boundary only.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct LegacyPersonnelState {
    pub(crate) config: Option<PersonnelConfig>,
    pub(crate) reserves: [PersonnelPools; 2],
    pub(crate) automatic_conversion: [bool; 2],
    pub(crate) records: BTreeMap<UnitId, UnitPersonnel>,
    pub(crate) deficits: BTreeSet<UnitId>,
    pub(crate) allocation_debts: BTreeMap<(FactionId, PersonnelCategory, UnitId), i64>,
    pub(crate) raw_debts: [[i64; 3]; 2],
    pub(crate) ledger: PersonnelLedger,
    pub(crate) revision: u64,
    #[serde(skip)]
    pub(crate) summaries: PersonnelSummaryCache,
}

impl LegacyPersonnelState {
    pub(crate) fn from_current(current: &PersonnelState) -> Result<Self, String> {
        let accounts = [FactionId::SideA, FactionId::SideB]
            .map(|side| current.countries.get(&CountryId::legacy(side)));
        let [Some(a), Some(b)] = accounts else {
            return Err("legacy personnel requires both prototype countries".into());
        };
        if current.countries.len() != 2 {
            return Err("additional countries require a national-resource save".into());
        }
        Ok(Self {
            config: current.config.clone(),
            reserves: [a.reserves, b.reserves],
            automatic_conversion: [a.automatic_conversion, b.automatic_conversion],
            records: current.records.clone(),
            deficits: current.deficits.clone(),
            allocation_debts: current.allocation_debts.clone(),
            raw_debts: [a.raw_debts, b.raw_debts],
            ledger: current.ledger(),
            revision: current.revision,
            summaries: Default::default(),
        })
    }

    pub(crate) fn into_current(self) -> Result<PersonnelState, String> {
        if self.ledger.declared_sources != [0; 2] {
            return Err("unsupported personnel sources in legacy save".into());
        }
        let countries = [FactionId::SideA, FactionId::SideB]
            .map(|side| {
                let index = faction_index(side);
                (
                    CountryId::legacy(side),
                    CountryPersonnel {
                        reserves: self.reserves[index],
                        automatic_conversion: self.automatic_conversion[index],
                        raw_debts: self.raw_debts[index],
                        initial: self.ledger.initial[index],
                        losses: self.ledger.losses[index],
                    },
                )
            })
            .into_iter()
            .collect();
        let state = PersonnelState {
            config: self.config,
            countries,
            records: self.records,
            deficits: self.deficits,
            allocation_debts: self.allocation_debts,
            revision: self.revision,
            summaries: Default::default(),
        };
        state.validate_bounds()?;
        Ok(state)
    }

    pub(crate) fn enabled(&self) -> bool {
        self.config.is_some()
    }

    pub(crate) fn validate_bounds(&self) -> Result<(), String> {
        self.clone().into_current().map(|_| ())
    }
}
