use super::*;

impl GameState {
    /// The line of the immediate superior, including a delegated Corps sector.
    pub fn operation_source_for(&self, id: FormationId) -> Option<FrontLineOrderId> {
        let parent = self.oob.effective_parent(id, self.clock.elapsed())?;
        let kind = self.oob.formation(id)?.kind();
        match (parent.kind(), kind) {
            (FormationKind::Army, FormationKind::ArmyCorps)
            | (
                FormationKind::ArmyCorps,
                FormationKind::Division | FormationKind::Brigade | FormationKind::Regiment,
            ) => self
                .front_line_order_for_formation(parent.id())
                .map(FrontLineOrder::id),
            _ => None,
        }
    }

    pub(super) fn admitted(&self, source: FrontLineOrderId, id: FormationId) -> bool {
        self.army_delegation(source).map_or_else(
            || {
                self.front_line_order(source)
                    .is_some_and(|l| l.participating_formations().contains(&id))
            },
            |d| d.children.contains_key(&id),
        )
    }

    /// Whether an amendment would change this roster. Review also checks safety.
    pub fn can_amend_operation(&self, id: FormationId, join: bool) -> bool {
        let Some(source) = self.operation_source_for(id) else {
            return false;
        };
        let listed = self.admitted(source, id);
        if !join || !listed || self.army_delegation(source).is_some() {
            return join != listed;
        }
        let units = self.effective_operational_manoeuvre_battalion_ids(id);
        self.defensive_operation(source)
            .is_some_and(|d| units.iter().any(|u| !d.participants.contains(u)))
            || self.offensive_plan_for_source(source).is_some_and(|p| {
                matches!(p.execution.phase, Phase::Active | Phase::Paused)
                    && units.iter().any(|u| {
                        !p.execution.participants.iter().any(|m| {
                            m.unit_id == *u && m.status != OffensiveParticipantStatus::Removed
                        })
                    })
            })
    }

    /// Distinct physical members in each role, including paused snapshots.
    pub fn operation_participation(&self, id: FormationId) -> HandoffDuties {
        self.handoff_duties(&self.effective_operational_manoeuvre_battalion_ids(id))
    }

    fn handoff_duties(&self, members: &[UnitId]) -> HandoffDuties {
        let mut d = HandoffDuties::default();
        for &u in members {
            d.frontage += usize::from(self.front_line_assignment_by_unit.contains_key(&u));
            d.offensive +=
                usize::from(self.offensive_plans().any(|plan| {
                    matches!(plan.execution.phase, Phase::Active | Phase::Paused)
                        && plan.execution.participants.iter().any(|m| {
                            m.unit_id == u && m.status != OffensiveParticipantStatus::Removed
                        })
                }));
            d.defensive += usize::from(
                self.defensive
                    .records
                    .values()
                    .any(|r| r.participants.contains(&u)),
            );
            d.fallback += usize::from(
                self.fallback_plans()
                    .any(|p| self.fallback_holds_unit(p.source, u)),
            );
            d.reserve += usize::from(self.command.reserve_by_unit.contains_key(&u));
            let relocating = self.relocation_owner(u).is_some();
            d.relocation += usize::from(relocating);
            d.manual += usize::from(!relocating && self.defensive_manual(u));
            d.engaged += usize::from(self.engagement_for_unit(u).is_some());
            d.loan += usize::from(
                self.battle_groups()
                    .any(|g| g.loans.iter().any(|l| l.unit_id == u)),
            );
        }
        d
    }

    pub(super) fn handoff_targets(
        &self,
        action: Action,
        ids: &[FormationId],
    ) -> Result<Vec<Option<FormationId>>, Reject> {
        match action {
            Action::ReportTo(target)
            | Action::ReportAndJoin {
                superior: target, ..
            } => Ok(vec![Some(target); ids.len()]),
            Action::ReportToArmy { army, destinations } => {
                if !self.is_army(army)
                    || ids.len() > MAX_SELECTED
                    || destinations[ids.len()..].iter().any(|&id| id != army)
                {
                    return Err(Reject::Selection);
                }
                let now = self.clock.elapsed();
                for (&id, &target) in ids.iter().zip(&destinations) {
                    let kind = self.oob.formation(id).ok_or(Reject::Selection)?.kind();
                    let legal = if kind == FormationKind::ArmyCorps {
                        target == army
                    } else {
                        matches!(
                            kind,
                            FormationKind::Division
                                | FormationKind::Brigade
                                | FormationKind::Regiment
                        ) && self
                            .oob
                            .formation(target)
                            .is_some_and(|f| f.kind() == FormationKind::ArmyCorps)
                            && self
                                .oob
                                .effective_parent(target, now)
                                .is_some_and(|f| f.id() == army)
                    };
                    if !legal {
                        return Err(Reject::Echelon);
                    }
                }
                Ok(destinations[..ids.len()]
                    .iter()
                    .copied()
                    .map(Some)
                    .collect())
            }
            Action::Organic => {
                let target = ids
                    .first()
                    .and_then(|&id| self.oob.administrative_parent(id))
                    .ok_or(Reject::Selection)?
                    .id();
                if ids.iter().any(|&id| {
                    self.oob.administrative_parent(id).map(FormationRecord::id) != Some(target)
                }) {
                    return Err(Reject::Geometry(
                        "Select formations with the same organic superior.".into(),
                    ));
                }
                Ok(vec![Some(target); ids.len()])
            }
            _ => Ok(vec![None; ids.len()]),
        }
    }

    /// Pure admission review. No movement, geometry solvers or allocator mutations.
    pub fn preview_handoff(
        &self,
        country: CountryId,
        ids: &[FormationId],
        action: Action,
    ) -> Result<HandoffPreview, Reject> {
        self.review_handoff(country, ids, action, None)
    }

    pub(super) fn review_handoff(
        &self,
        country: CountryId,
        ids: &[FormationId],
        action: Action,
        retry: Option<u64>,
    ) -> Result<HandoffPreview, Reject> {
        if !self.command_personnel.enabled {
            return Err(Reject::Authority);
        }
        let faction = self.country(country).ok_or(Reject::Authority)?.faction;
        if ids.is_empty() || ids.len() > MAX_SELECTED {
            return Err(Reject::Selection);
        }
        let now = self.clock.elapsed();
        let formations = self.oob.canonicalise_formation_selection(ids, now);
        if formations.len() != ids.len() {
            return Err(Reject::Selection);
        }
        let targets = self.handoff_targets(action, &formations)?;
        if formations
            .iter()
            .chain(targets.iter().flatten())
            .any(|&owner| self.mission_conflicts_with_formation(owner))
        {
            return Err(Reject::Conflict);
        }
        let operation = matches!(
            action,
            Action::Join(_) | Action::Withdraw(_) | Action::LeaveOwned(_)
        );
        // A whole command can carry its own operations through a reporting
        // change. Joining a superior's line is an additional operational act.
        let reporting_only = !operation && !matches!(action, Action::ReportAndJoin { .. });
        let joining = match action {
            Action::ReportAndJoin { superior, source } => {
                let line = self
                    .front_line_order(source)
                    .filter(|line| {
                        line.commanding_formation() == superior
                            && line.owning_faction() == faction
                            && line.is_active()
                    })
                    .ok_or(Reject::Conflict)?;
                if line.deployment().is_unresolved()
                    || self
                        .objective_for_source(source)
                        .is_some_and(|o| o.phase != crate::FrontLineObjectivePhase::Cleared)
                    || self
                        .command
                        .army_by_child_source
                        .get(&source)
                        .and_then(|s| self.army_delegation(*s))
                        .is_some_and(|d| d.overrides.contains_key(&superior))
                {
                    return Err(Reject::Geometry(
                        "Resolve the selected sector or finish its local objective first.".into(),
                    ));
                }
                Some(source)
            }
            _ => None,
        };
        let below = |root, id| root == id || self.oob.is_effective_ancestor_of(root, id, now);
        let owns = |id| -> Result<&FormationRecord, Reject> {
            let f = self
                .oob
                .formation(id)
                .filter(|f| f.is_active())
                .ok_or(Reject::Selection)?;
            if f.faction() != faction || self.command_formation_country(id) != Some(country) {
                return Err(Reject::Authority);
            }
            Ok(f)
        };
        if let Action::ReportToArmy { army, .. } = action {
            owns(army)?;
        }
        let mut arrivals = BTreeMap::<FormationId, Vec<FormationId>>::new();
        for (&id, target) in formations.iter().zip(&targets) {
            if let Some(target) = target
                && !(joining.is_some()
                    && self.oob.effective_parent(id, now).map(FormationRecord::id) == Some(*target))
            {
                arrivals.entry(*target).or_default().push(id);
            }
        }
        for (&target, incoming) in &arrivals {
            let parent = owns(target)?;
            // A new reporting edge changes the receiver's reviewed roster.
            // Preserve pending requests at both ends, while allowing their own
            // scheduled retry (and explicit operational replacements).
            if reporting_only && self.pending_handoff_overlaps_branch(target, retry) {
                return Err(Reject::Pending);
            }
            if incoming.iter().any(|&id| {
                id == parent.id()
                    || self
                        .oob
                        .permanent_attachment_creates_cycle(id, parent.id(), now)
            }) {
                return Err(Reject::Cycle);
            }
            if !self.command_has_capacity(parent.id(), incoming.len()) {
                return Err(Reject::Capacity);
            }
            if self
                .command
                .reserves
                .keys()
                .any(|&group| below(group, parent.id()))
            {
                return Err(Reject::Reserve);
            }
            if self.battle_groups().any(|g| below(g.host, parent.id())) {
                return Err(Reject::Temporary);
            }
        }
        let mut members = Vec::new();
        let mut parents = Vec::new();
        let mut sources = BTreeSet::new();
        let mut allowed = BTreeSet::new();
        let mut released_sectors = BTreeSet::new();
        let mut retained_sources = BTreeSet::new();
        let mut donors = BTreeMap::<FrontLineOrderId, BTreeSet<UnitId>>::new();
        let mut combat_requires_release = false;
        if let Action::LeaveOwned(source) = action {
            let [owner] = formations.as_slice() else {
                return Err(Reject::Selection);
            };
            if self
                .front_line_order_for_formation(*owner)
                .map(FrontLineOrder::id)
                != Some(source)
                || self.command.army_by_child_source.contains_key(&source)
                || self.can_amend_operation(*owner, false)
            {
                return Err(Reject::Conflict);
            }
            allowed.insert(source);
            if let Some(army) = self.army_delegation(source) {
                allowed.extend(army.children.values().copied());
            }
            for &sector in &allowed {
                let line = self.front_line_order(sector).ok_or(Reject::Conflict)?;
                owns(line.commanding_formation())?;
                if self
                    .objective_for_source(sector)
                    .is_some_and(|o| o.phase != crate::FrontLineObjectivePhase::Cleared)
                {
                    return Err(Reject::Geometry(
                        "Clear the capture or hold objective first.".into(),
                    ));
                }
            }
            released_sectors.extend(allowed.iter().copied());
            sources.extend(allowed.iter().copied());
        }
        for (&id, &target) in formations.iter().zip(&targets) {
            let parent = target.map(owns).transpose()?;
            let child = owns(id)?;
            let old = self.oob.effective_parent(id, now).map(FormationRecord::id);
            if let Some(old) = old {
                owns(old)?;
            }
            parents.push(old);
            let pending = if reporting_only {
                self.pending_handoff_overlaps_branch(id, retry)
            } else {
                self.pending_handoffs().any(|record| {
                    Some(record.id) != retry
                        && record
                            .preview
                            .formations
                            .iter()
                            .any(|&other| below(id, other) || below(other, id))
                })
            };
            if pending {
                return Err(Reject::Pending);
            }
            if !matches!(
                child.kind(),
                FormationKind::ArmyGroup
                    | FormationKind::Army
                    | FormationKind::ArmyCorps
                    | FormationKind::Division
                    | FormationKind::Brigade
                    | FormationKind::Regiment
                    | FormationKind::BattalionFormation
                    | FormationKind::AdHocGroup
            ) {
                return Err(Reject::Echelon);
            }
            if child.kind() != FormationKind::BattalionFormation
                && (!self.command_hq_live(id) || child.hq_unit().is_none())
            {
                return Err(Reject::SharedHeadquarters);
            }
            let retained_command = reporting_only
                && child.kind() != FormationKind::BattalionFormation
                && child.capabilities().is_independently_commandable()
                && child.hq_unit().is_some();
            if self
                .command_personnel
                .indexes
                .future_assignments
                .contains(&id)
                || self
                    .oob
                    .active_operational_assignment(id, now)
                    .is_some_and(|a| a.expiry_tick.is_some())
                || self.battle_groups().any(|group| {
                    let affected = below(id, group.host)
                        || below(group.host, id)
                        || group
                            .loans
                            .iter()
                            .any(|loan| below(id, loan.formation) || below(id, loan.source_parent));
                    let retained = retained_command
                        && below(id, group.host)
                        && group
                            .loans
                            .iter()
                            .all(|loan| below(id, loan.formation) && below(id, loan.source_parent));
                    affected && !retained
                })
            {
                return Err(Reject::Temporary);
            }
            if !operation {
                if old == target && joining.is_none() {
                    return Err(Reject::Selection);
                }
                if let Some(parent) = parent {
                    if joining.is_some()
                        && (!matches!(
                            (parent.kind(), child.kind()),
                            (FormationKind::Army, FormationKind::ArmyCorps)
                                | (
                                    FormationKind::ArmyCorps,
                                    FormationKind::Division
                                        | FormationKind::Brigade
                                        | FormationKind::Regiment
                                )
                        ) || (old == target && !self.can_amend_operation(id, true)))
                    {
                        return Err(Reject::Geometry("Choose an eligible subordinate that has not already joined this front.".into()));
                    }
                    let organic =
                        self.oob.administrative_parent(id).map(FormationRecord::id) == target;
                    if !legal_command_attachment(parent.kind(), child.kind()) && !organic {
                        return Err(Reject::Echelon);
                    }
                    if !organic && !self.command_hq_live(parent.id()) {
                        return Err(Reject::SharedHeadquarters);
                    }
                }
            }
            let units = self.effective_operational_manoeuvre_battalion_ids(id);
            if units.is_empty() {
                return Err(Reject::Selection);
            }
            if units.iter().any(|&u| self.unit_country(u) != Some(country)) {
                return Err(Reject::Authority);
            }
            members.extend_from_slice(&units);
            let source = self.operation_source_for(id);
            if !combat_requires_release
                && units.iter().any(|&u| self.engagement_for_unit(u).is_some())
            {
                // Manual combat can have displaced the engaged Battalion's
                // march lease. Other participants and HQs still belong to the
                // superior's shared march until the reviewed reporting change.
                combat_requires_release = !retained_command
                    || matches!(action, Action::Organic)
                    || source.is_some_and(|line| self.admitted(line, id))
                    || self.handoff_releases_superior_march(id, target);
            }
            if let Action::Join(line) | Action::Withdraw(line) = action
                && (source != Some(line)
                    || !self.can_amend_operation(id, matches!(action, Action::Join(_))))
            {
                return Err(Reject::Conflict);
            }
            let mut delegated = None;
            if let Some(line) = source {
                sources.insert(line);
                if (operation || self.admitted(line, id))
                    && self
                        .command
                        .army_by_child_source
                        .get(&line)
                        .and_then(|s| self.army_delegation(*s))
                        .is_some_and(|d| d.overrides.contains_key(&old.unwrap_or(id)))
                {
                    return Err(Reject::Geometry(
                        "Finish the local Corps attack before changing this Army sector.".into(),
                    ));
                }
                if (operation || self.admitted(line, id))
                    && self
                        .objective_for_source(line)
                        .is_some_and(|o| o.phase != crate::FrontLineObjectivePhase::Cleared)
                {
                    return Err(Reject::Geometry(
                        "Clear the point objective on this front before changing its participants."
                            .into(),
                    ));
                }
                if self.admitted(line, id) {
                    delegated = self
                        .army_delegation(line)
                        .and_then(|d| d.children.get(&id).copied());
                    allowed.insert(delegated.unwrap_or(line));
                    released_sectors.extend(delegated);
                    if !matches!(action, Action::Join(_))
                        && joining != Some(line)
                        && delegated.is_none()
                    {
                        if self.front_line_order(line).is_none_or(|l| {
                            l.participating_formations()
                                .iter()
                                .all(|f| formations.contains(f))
                        }) {
                            return Err(Reject::Geometry(
                                "Admit a replacement before withdrawing the last formation.".into(),
                            ));
                        }
                        donors.entry(line).or_default().extend(units);
                    }
                }
            }
            for line in self.front_line_orders() {
                if matches!(action, Action::LeaveOwned(_)) && allowed.contains(&line.id()) {
                    continue;
                }
                let owner = line.commanding_formation();
                if below(id, owner) && Some(line.id()) != delegated {
                    if !retained_command {
                        return Err(Reject::Conflict);
                    }
                    // A retained branch's internal frontage is unchanged. A
                    // delegated sector from an old superior is handled by the
                    // explicit release logic above instead.
                    retained_sources.insert(line.id());
                    allowed.insert(line.id());
                    sources.insert(line.id());
                    continue;
                }
                if below(owner, id) || target.is_some_and(|dest| below(owner, dest)) {
                    sources.insert(line.id());
                    // A dynamic owner must never silently gain or lose members.
                    if self.army_delegation(line.id()).is_none()
                        && (self
                            .oob
                            .formation(owner)
                            .is_none_or(|f| f.kind() != FormationKind::ArmyCorps)
                            || (below(owner, id)
                                && old != Some(owner)
                                && self.line_includes_branch(line, id))
                            || target.is_some_and(|dest| {
                                owner != dest
                                    && below(owner, dest)
                                    && self.line_includes_branch(line, dest)
                            }))
                    {
                        return Err(Reject::Conflict);
                    }
                }
            }
        }
        members.sort_unstable();
        if members.windows(2).any(|v| v[0] == v[1]) {
            return Err(Reject::Conflict);
        }
        let duties = self.handoff_duties(&members);
        // Deleting a delegated sector releases just the automatic reserves created
        // by that sector. Player designations continue to require explicit release.
        if members
            .iter()
            .filter_map(|u| self.command.reserve_by_unit.get(u))
            .any(|group| {
                self.reserve_formation(*group).is_none_or(|r| {
                    let retained = reporting_only
                        && formations
                            .iter()
                            .any(|&root| below(root, r.owner) && below(root, r.formation))
                        && r.automatic_source
                            .is_none_or(|s| !released_sectors.contains(&s));
                    !retained
                        && r.automatic_source
                            .is_none_or(|s| !released_sectors.contains(&s))
                })
            })
        {
            return Err(Reject::Reserve);
        }
        if self.fallback_plans().any(|plan| {
            !retained_sources.contains(&plan.source)
                && plan.phase.holds_responsibility()
                && (sources.contains(&plan.source)
                    || members
                        .iter()
                        .any(|&u| self.fallback_holds_unit(plan.source, u)))
        }) {
            return Err(Reject::Fallback);
        }
        if members.iter().any(|u| {
            self.front_line_assignment_by_unit
                .get(u)
                .is_some_and(|s| !allowed.contains(s))
        }) || self.defensive.records.iter().any(|(s, r)| {
            !allowed.contains(s) && members.iter().any(|u| r.participants.contains(u))
        }) || self.offensive_plans().any(|plan| {
            !allowed.contains(&plan.source)
                && matches!(plan.execution.phase, Phase::Active | Phase::Paused)
                && plan.execution.participants.iter().any(|m| {
                    m.status != OffensiveParticipantStatus::Removed
                        && members.binary_search(&m.unit_id).is_ok()
                })
        }) {
            return Err(Reject::Conflict);
        }
        let waiting = if combat_requires_release {
            Some(HandoffWait::Combat)
        } else if matches!(action, Action::Join(_) | Action::ReportAndJoin { .. })
            && formations
                .iter()
                .any(|&id| self.review_frontline_marches(id).is_err())
        {
            Some(HandoffWait::Relocation)
        } else if donors
            .iter()
            .any(|(&source, units)| !self.coverage_donors_are_safe(source, units))
        {
            Some(HandoffWait::Coverage)
        } else {
            None
        };
        let responsibilities = sources
            .into_iter()
            .filter_map(|source| {
                let line = self.front_line_order(source)?;
                let plan = self.offensive_plan_for_source(source);
                Some(Responsibility {
                    source,
                    participation: line.participation_revision(),
                    revision: line.revision(),
                    plan: plan.map(|p| AttackIntent {
                        id: p.id,
                        objectives: p.objective_cells.clone(),
                        phase: p.execution.phase,
                        posture: p.execution.posture,
                        reserve: p.execution.reserve_policy,
                        exploitation: p.execution.exploitation_policy,
                        handling: p.enemy_handling,
                    }),
                    defence: self.defensive_operation(source).map(|d| d.intent),
                    sectors: self
                        .army_delegation(source)
                        .map(|d| d.children.iter().map(|(&c, &s)| (c, s)).collect())
                        .unwrap_or_default(),
                })
            })
            .collect();
        Ok(HandoffPreview {
            country,
            faction,
            formations,
            action,
            battalions: members.len(),
            duties,
            waiting,
            // The existing persisted review stamp also covers new march identities
            // for explicit joins. A later march with the same participant count
            // must not be released by an older review. Both revisions advance
            // monotonically, and the legacy serialized field layout stays intact.
            membership: self.operational_membership_revision().saturating_add(
                if matches!(action, Action::Join(_) | Action::ReportAndJoin { .. }) {
                    self.relocations.next_id
                } else {
                    0
                },
            ),
            generation: self.handoffs.generation,
            responsibilities,
            members,
            parents,
        })
    }

    fn line_includes_branch(&self, line: &FrontLineOrder, id: FormationId) -> bool {
        line.participating_formations().iter().any(|&f| {
            f == id
                || self
                    .oob
                    .is_effective_ancestor_of(f, id, self.clock.elapsed())
        })
    }
}
