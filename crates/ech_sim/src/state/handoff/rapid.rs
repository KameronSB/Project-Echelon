use super::*;
use std::cmp::Reverse;

impl GameState {
    /// Select the actual reporting destination for each command before sending
    /// one normal handoff command. An Army allocates lower formations to its
    /// existing Corps; it never creates HQs or admits an arriving formation to
    /// an operation. None detaches the roots to independence.
    pub fn preview_rapid_assignment(
        &self,
        country: CountryId,
        ids: &[FormationId],
        target: Option<FormationId>,
    ) -> Result<RapidAssignmentPreview, Reject> {
        if ids.is_empty() || ids.len() > MAX_SELECTED {
            return Err(Reject::Selection);
        }
        let formations = self
            .oob
            .canonicalise_formation_selection(ids, self.clock.elapsed());
        if formations.len() != ids.len() {
            return Err(Reject::Selection);
        }
        for &id in &formations {
            let record = self.oob.formation(id).ok_or(Reject::Selection)?;
            if self.command_formation_country(id) != Some(country) {
                return Err(Reject::Authority);
            }
            if !matches!(
                record.kind(),
                FormationKind::ArmyGroup
                    | FormationKind::Army
                    | FormationKind::ArmyCorps
                    | FormationKind::Division
                    | FormationKind::Brigade
                    | FormationKind::Regiment
                    | FormationKind::AdHocGroup
            ) {
                return Err(Reject::Echelon);
            }
            if !self.command_hq_live(id) || record.hq_unit().is_none() {
                return Err(Reject::SharedHeadquarters);
            }
        }
        let action = match target {
            None => Action::Independent,
            Some(parent) => {
                let kind = self.oob.formation(parent).ok_or(Reject::Selection)?.kind();
                if !matches!(
                    kind,
                    FormationKind::ArmyGroup | FormationKind::Army | FormationKind::ArmyCorps
                ) {
                    return Err(Reject::Echelon);
                }
                if self.command_formation_country(parent) != Some(country) {
                    return Err(Reject::Authority);
                }
                let direct = formations
                    .iter()
                    .filter(|&&id| {
                        self.oob
                            .effective_parent(id, self.clock.elapsed())
                            .is_some_and(|f| f.id() == parent)
                    })
                    .count();
                if direct == formations.len() {
                    Action::Independent
                } else if direct != 0 {
                    return Err(Reject::Selection);
                } else if kind == FormationKind::Army {
                    self.allocate_army(country, &formations, parent)?
                } else {
                    Action::ReportTo(parent)
                }
            }
        };
        let preview = self.preview_handoff(country, &formations, action)?;
        let requires_review = formations.len() > 1
            || preview.waiting.is_some()
            || preview.duties != HandoffDuties::default()
            || formations.iter().any(|&id| {
                self.operation_source_for(id)
                    .is_some_and(|source| self.admitted(source, id))
            });
        Ok(RapidAssignmentPreview {
            command: preview.command(),
            requires_review,
        })
    }

    /// Current physical manoeuvre strength, independent of HQs, readiness and
    /// selected presentation views. Stable integer scores avoid timing ties.
    fn allocation_strength(&self, id: FormationId) -> u64 {
        self.effective_operational_manoeuvre_battalion_ids(id)
            .iter()
            .filter_map(|&unit| self.unit(unit))
            .map(|unit| u64::from(unit.strength().value()))
            .sum()
    }

    /// Largest formations first, then choose the least projected strength of
    /// the eligible Corps, breaking equal loads by stable FormationId.
    fn allocate_army(
        &self,
        country: CountryId,
        formations: &[FormationId],
        army: FormationId,
    ) -> Result<Action, Reject> {
        if self.command_formation_country(army) != Some(country) {
            return Err(Reject::Authority);
        }
        let now = self.clock.elapsed();
        let mut loads: BTreeMap<_, _> = self
            .oob
            .effective_children(army, now)
            .into_iter()
            .filter(|f| {
                f.kind() == FormationKind::ArmyCorps
                    && f.is_active()
                    && self.command_formation_country(f.id()) == Some(country)
            })
            .map(|f| (f.id(), self.allocation_strength(f.id())))
            .collect();
        let mut destinations = [army; MAX_SELECTED];
        let mut lower = Vec::new();
        for (index, &id) in formations.iter().enumerate() {
            let record = self.oob.formation(id).ok_or(Reject::Selection)?;
            if self.command_formation_country(id) != Some(country) {
                return Err(Reject::Authority);
            }
            match record.kind() {
                FormationKind::ArmyCorps => {
                    // Confirm direct Corps admission through the same validator.
                    self.preview_handoff(country, &[id], Action::ReportTo(army))?;
                }
                FormationKind::Division | FormationKind::Brigade | FormationKind::Regiment => {
                    lower.push((Reverse(self.allocation_strength(id)), id, index));
                }
                _ => return Err(Reject::Echelon),
            }
        }
        lower.sort_unstable();
        let mut assigned = BTreeMap::<FormationId, Vec<FormationId>>::new();
        for (Reverse(strength), id, index) in lower {
            let mut candidates: Vec<_> = loads.iter().map(|(&id, &load)| (load, id)).collect();
            candidates.sort_unstable();
            let mut rejection = Reject::Geometry(
                "No eligible subordinate Corps. Choose an existing Corps or create one explicitly."
                    .into(),
            );
            let mut destination = None;
            for (_, corps) in candidates {
                let group = assigned.entry(corps).or_default();
                group.push(id);
                match self.preview_handoff(country, group, Action::ReportTo(corps)) {
                    Ok(_) => {
                        destination = Some(corps);
                        break;
                    }
                    Err(reason) => {
                        group.pop();
                        rejection = reason;
                    }
                }
            }
            let corps = destination.ok_or(rejection)?;
            destinations[index] = corps;
            if let Some(old) = self
                .oob
                .effective_parent(id, now)
                .and_then(|f| loads.get_mut(&f.id()))
            {
                *old = old.saturating_sub(strength);
            }
            if let Some(load) = loads.get_mut(&corps) {
                *load = load.saturating_add(strength);
            }
        }
        if formations.iter().all(|&id| {
            self.oob
                .formation(id)
                .is_some_and(|f| f.kind() == FormationKind::ArmyCorps)
        }) {
            return Ok(Action::ReportTo(army));
        }
        Ok(Action::ReportToArmy { army, destinations })
    }
}
