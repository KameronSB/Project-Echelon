//! Local, reversible edits. Only confirmation crosses the command boundary.
use super::*;
use ech_sim::{FrontLineRejection as Rejection, GameState};

const HISTORY: usize = 32;
const MAX_SKIP: usize = 96;
pub(super) const SEARCH_LIMIT: usize = MAX_SKIP * 2 + 4;

#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) enum FrontLineAuthoringMode {
    Automatic,
    Endpoints,
    #[default]
    Freehand,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) enum DraftAction {
    Mode(FrontLineAuthoringMode),
    Start,
    End,
    Replace,
    Undo,
    Redo,
}

#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    edges: Vec<FrontLineEdge>,
    waiting: bool,
    mode: FrontLineAuthoringMode,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Draft {
    mode: FrontLineAuthoringMode,
    original: Vec<FrontLineEdge>,
    revisions: Option<(u64, u64)>,
    before: Option<Snapshot>,
    undo: VecDeque<Snapshot>,
    redo: Vec<Snapshot>,
    waiting: bool,
    armed: Option<DraftAction>,
    handle: Option<DraftAction>,
    handle_origin: Option<Vec2>,
    hint: Option<&'static str>,
    sampled: bool,
    submitted: bool,
    invalid: bool,
    checked_at: Option<(u64, u64)>,
}

type Graph = BTreeMap<BoundaryEndpoint, Vec<FrontLineEdge>>;

impl FrontLineToolState {
    pub(crate) fn authoring_mode(&self) -> FrontLineAuthoringMode {
        self.draft.mode
    }

    pub(super) fn seed_edit(&mut self, state: &GameState, order: &ech_sim::FrontLineOrder) {
        self.preview = match state.committed_effective_front_line_result(order.id()) {
            Some(EffectiveFrontLineResult::Resolved { edges, .. }) => edges.clone(),
            _ => order.reference_edges().to_vec(),
        };
        self.draft = Draft {
            original: self.preview.clone(),
            revisions: Some((order.revision(), order.participation_revision())),
            ..default()
        };
        self.refresh_draft(state);
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            edges: self.preview.clone(),
            waiting: self.draft.waiting,
            mode: self.draft.mode,
        }
    }

    pub(crate) fn draft_action_enabled(&self, action: DraftAction) -> bool {
        self.blocks_map_orders()
            && !self.stroke_active
            && !self.draft.submitted
            && match action {
                DraftAction::Mode(_) => true,
                DraftAction::Undo => !self.draft.undo.is_empty(),
                DraftAction::Redo => !self.draft.redo.is_empty(),
                DraftAction::Start | DraftAction::End => {
                    !self.preview.is_empty() && !self.draft.waiting
                }
                DraftAction::Replace => !self.preview.is_empty(),
            }
    }

    pub(crate) fn draft_action_selected(&self, action: DraftAction) -> bool {
        match action {
            DraftAction::Mode(mode) => self.authoring_mode() == mode,
            _ => self.draft.armed == Some(action) || self.draft.handle == Some(action),
        }
    }

    pub(crate) fn draft_action(&mut self, action: DraftAction) -> bool {
        if !self.draft_action_enabled(action) {
            return false;
        }
        let current = self.snapshot();
        let armed = self.draft.armed.take();
        self.draft.hint = None;
        self.invalid_edge = None;
        match action {
            DraftAction::Undo | DraftAction::Redo => {
                let undo = action == DraftAction::Undo;
                let Some(saved) = (if undo {
                    self.draft.undo.pop_back()
                } else {
                    self.draft.redo.pop()
                }) else {
                    return false;
                };
                if undo {
                    self.draft.redo.push(current);
                } else {
                    self.draft.undo.push_back(current);
                }
                self.preview = saved.edges;
                self.draft.mode = saved.mode;
                self.draft.waiting = saved.waiting;
                self.draft.invalid = false;
                self.draft.checked_at = None;
            }
            DraftAction::Mode(mode) => {
                self.draft.armed = armed.filter(|action| *action == DraftAction::Replace);
                if self.draft.mode != mode {
                    self.draft.mode = mode;
                    if self.draft.waiting {
                        // A single pending point is never promoted by switching tools.
                        self.draft.armed = Some(DraftAction::Replace);
                    }
                }
            }
            _ => self.draft.armed = (armed != Some(action)).then_some(action),
        }
        self.update_readiness();
        true
    }

    fn update_readiness(&mut self) {
        self.proposal_ready = !self.draft.submitted
            && !self.stroke_active
            && !self.preview.is_empty()
            && !self.draft.waiting
            && !self.draft.invalid
            && self.preview != self.draft.original
            && self.draft.armed.is_none();
        self.revision = self.revision.saturating_add(1);
    }

    pub(crate) fn draft_hint(&self) -> String {
        use FrontLineAuthoringMode::*;
        let hint = if let Some(hint) = self.draft.hint {
            hint
        } else if let Some(adjust) = self.draft.handle.or(self.draft.armed) {
            match adjust {
                DraftAction::Start => "Pick the new start to shorten or extend",
                DraftAction::End => "Pick the new end to shorten or extend",
                _ => "Replace on next valid stroke · Undo restores",
            }
        } else if self.draft.waiting {
            "Pick the end · shortest connected path"
        } else if self.stroke_active {
            "Release to review"
        } else if self.proposal_ready {
            match self.draft.mode {
                Automatic => "Local front · adjust handles or confirm",
                Endpoints => "Shortest path · adjust handles or confirm",
                Freehand => "Adjust handles or confirm",
            }
        } else if !self.preview.is_empty() {
            "Drag either handle or choose Replace"
        } else {
            match self.draft.mode {
                Automatic => "Click a boundary for a local preview",
                Endpoints => "Pick the first boundary point",
                Freehand => "Drag along the boundary",
            }
        };
        match self.preview.len() {
            0 => hint.into(),
            1 => format!("1 edge · {hint}"),
            count => format!("{count} edges · {hint}"),
        }
    }

    pub(super) fn begin_boundary_stroke(&mut self) {
        if self.stroke_active || self.draft.submitted {
            return;
        }
        self.draft.before = Some(self.snapshot());
        self.draft.handle = self
            .draft
            .armed
            .filter(|a| matches!(a, DraftAction::Start | DraftAction::End));
        self.draft.sampled = false;
        self.draft.hint = None;
        self.invalid_edge = None;
        self.stroke_active = true;
        self.update_readiness();
    }

    pub(super) fn handle_at_rest(&self, position: Vec2, tolerance: f32) -> bool {
        self.draft
            .handle_origin
            .is_some_and(|p| p.distance(position) < tolerance)
    }

    pub(super) fn grab_handle(&mut self, handle: DraftAction, position: Vec2) {
        if !self.draft.waiting && self.draft.armed.is_none() {
            self.draft.handle = Some(handle);
            self.draft.handle_origin = Some(position);
            self.draft.sampled = true;
            self.update_readiness();
        }
    }

    pub(super) fn sample_edge(
        &mut self,
        state: &GameState,
        edge: FrontLineEdge,
        incident: &Graph,
    ) -> bool {
        use FrontLineAuthoringMode::*;
        let (Some(faction), Some(owner)) = (self.faction, self.commanding_formation) else {
            return false;
        };
        if !self.stroke_active {
            return false;
        }
        self.draft.handle_origin = None;
        let replace = self.draft.armed == Some(DraftAction::Replace);
        let handle = self.draft.handle;
        let mode = self.draft.mode;
        if self.draft.sampled && handle.is_none() && mode != Freehand {
            return true;
        }
        let mut waiting = false;
        let candidate = if let Some(handle) = handle {
            // Recompute relative to the press. Reversing a drag can restore the removed prefix.
            let Some(base) = self.draft.before.as_ref() else {
                return false;
            };
            bounded_extension(state, faction, &base.edges, edge, incident, Some(handle))
        } else if !replace
            && !self.preview.is_empty()
            && !self.draft.waiting
            && (mode != Freehand || (self.is_editing() && self.preview == self.draft.original))
        {
            Err("Choose Replace or move a handle")
        } else if mode == Automatic {
            let size = state
                .effective_operational_manoeuvre_battalion_ids(owner)
                .len();
            if size == 0 {
                Err("No manoeuvre battalions in this command")
            } else {
                automatic_span(edge, incident, size.saturating_mul(2).clamp(2, 32))
            }
        } else if mode == Endpoints && (!self.draft.waiting || replace) {
            waiting = true;
            Ok(vec![edge])
        } else {
            let base = if replace { &[][..] } else { &self.preview };
            bounded_extension(state, faction, base, edge, incident, None)
        };
        let candidate = candidate.and_then(|edges| {
            ech_sim::validate_front_line_edges(state, faction, &edges).map_err(rejection_hint)?;
            Ok(edges)
        });
        match candidate {
            Ok(edges) => {
                let changed = self.preview != edges
                    || self.draft.waiting != waiting
                    || self.invalid_edge.is_some()
                    || self.draft.hint.is_some();
                self.preview = edges;
                self.draft.invalid = false;
                self.draft.waiting = waiting;
                self.draft.sampled = true;
                self.draft.armed = None;
                self.invalid_edge = None;
                self.draft.hint = None;
                if changed {
                    self.update_readiness();
                }
                true
            }
            Err(hint) => {
                let invalid = (!self.preview.contains(&edge)).then_some(edge);
                if self.invalid_edge != invalid || self.draft.hint != Some(hint) {
                    self.invalid_edge = invalid;
                    self.draft.hint = Some(hint);
                    self.update_readiness();
                }
                false
            }
        }
    }

    pub(super) fn finish_boundary_stroke(&mut self, state: &GameState, valid: bool) {
        if !self.stroke_active {
            return;
        }
        self.stroke_active = false;
        self.draft.handle = None;
        self.draft.handle_origin = None;
        if let Some(before) = self.draft.before.take()
            && before != self.snapshot()
        {
            if self.draft.undo.len() >= HISTORY {
                self.draft.undo.pop_front();
            }
            self.draft.undo.push_back(before);
            self.draft.redo.clear();
            self.draft.armed = None;
        }
        if !valid && self.draft.hint.is_none() {
            self.draft.hint = Some(if self.preview.is_empty() {
                "Pick closer to a controlled boundary"
            } else if self.draft.waiting {
                "Start kept · pick a connected end"
            } else {
                "Off boundary · kept the last valid draft"
            });
        }
        self.refresh_draft(state);
    }

    fn validate_draft(&self, state: &GameState) -> Result<(), &'static str> {
        let (Some(faction), Some(owner)) = (self.faction, self.commanding_formation) else {
            return Err("Choose a command first");
        };
        if !state
            .oob()
            .formation(owner)
            .is_some_and(|f| f.faction() == faction && formation_is_eligible(f))
        {
            return Err("Command changed · reselect formation");
        }
        if let ToolMode::Edit(id) = self.mode {
            let order = state
                .front_line_order(id)
                .ok_or("Line removed · select another")?;
            if order.commanding_formation() != owner
                || !order.is_active()
                || self.draft.revisions != Some((order.revision(), order.participation_revision()))
            {
                return Err("Order changed · reopen Edit");
            }
            state
                .check_front_line_edit(faction, id, &self.preview)
                .map_err(rejection_hint)
        } else {
            if state.front_line_order_for_formation(owner).is_some() {
                return Err("Already assigned · open Edit");
            }
            ech_sim::validate_front_line_edges(state, faction, &self.preview)
                .map(drop)
                .map_err(rejection_hint)
        }
    }

    pub(super) fn refresh_if_needed(&mut self, state: &GameState) {
        if !self.stroke_active
            && !self.preview.is_empty()
            && self.draft.checked_at
                != Some((state.control_revision(), state.front_line_revision()))
        {
            self.refresh_draft(state);
        }
    }

    fn refresh_draft(&mut self, state: &GameState) {
        self.draft.checked_at = Some((state.control_revision(), state.front_line_revision()));
        if self.draft.invalid {
            self.draft.hint = None;
        }
        self.draft.invalid = false;
        if !self.preview.is_empty()
            && !self.draft.waiting
            && let Err(reason) = self.validate_draft(state)
        {
            self.draft.hint = Some(reason);
            self.draft.invalid = true;
        }
        self.update_readiness();
    }

    pub(super) fn preview_invalid(&self) -> bool {
        self.draft.invalid
    }

    pub(crate) fn confirm_checked(
        &mut self,
        state: &GameState,
        queue: &mut CommandQueue,
    ) -> Result<(), String> {
        if let Err(reason) = self.validate_draft(state) {
            self.draft.hint = Some(reason);
            self.draft.invalid = true;
            self.update_readiness();
            return Err(reason.into());
        }
        if !self.proposal_ready {
            return Err(self.draft_hint());
        }
        confirm_front_line(self, queue);
        self.draft.submitted = true;
        self.proposal_ready = false;
        Ok(())
    }
}

/// Resolve the exact submitted gesture even if another command produces the
/// last HUD receipt that frame. A late rejection keeps the whole undo stack.
#[derive(SystemParam)]
pub(crate) struct DraftAdmission<'w> {
    tool: Option<ResMut<'w, FrontLineToolState>>,
    active: Option<ResMut<'w, crate::toolbar::ActiveMapTool>>,
}

impl DraftAdmission<'_> {
    pub(crate) fn record(
        &mut self,
        command: &GameCommand,
        result: Option<&ech_sim::CommandResult>,
    ) {
        let Some(tool) = self.tool.as_deref_mut().filter(|t| t.draft.submitted) else {
            return;
        };
        let matches = match command {
            GameCommand::ReplaceFrontLineGeometry {
                issuing_faction,
                order_id,
                edges,
            } => {
                tool.mode == ToolMode::Edit(*order_id)
                    && tool.faction == Some(*issuing_faction)
                    && tool.preview == *edges
            }
            GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction,
                commanding_formation,
                edges,
            } => {
                tool.mode == ToolMode::Create
                    && tool.commanding_formation == Some(*commanding_formation)
                    && tool.faction == Some(*issuing_faction)
                    && tool.preview == *edges
            }
            _ => false,
        };
        if !matches {
            return;
        }
        use ech_sim::{CommandResult::FrontLineOrder, FrontLineCommandResult::*};
        let hint = match result {
            Some(FrontLineOrder(Created { order_id, .. } | Replaced { order_id, .. })) => {
                tool.cancel();
                tool.select_order(Some(*order_id));
                return;
            }
            Some(FrontLineOrder(Rejected(reason))) => rejection_hint(*reason),
            None => "Command authority changed · reselect",
            _ => "Order rejected · review command duties",
        };
        tool.draft.submitted = false;
        tool.draft.invalid = true;
        tool.draft.hint = Some(hint);
        tool.update_readiness();
        if let Some(active) = self.active.as_deref_mut() {
            *active = if tool.is_editing() {
                crate::toolbar::ActiveMapTool::FrontLineEdit
            } else {
                crate::toolbar::ActiveMapTool::FrontLineDraw
            };
        }
    }
}

fn bounded_extension(
    state: &GameState,
    faction: FactionId,
    current: &[FrontLineEdge],
    edge: FrontLineEdge,
    incident: &Graph,
    handle: Option<DraftAction>,
) -> Result<Vec<FrontLineEdge>, &'static str> {
    let mut base = current.to_vec();
    let start = handle == Some(DraftAction::Start);
    if start {
        base.reverse();
    }
    if handle.is_none() && base.last() != Some(&edge) && base.contains(&edge) {
        return Err("Kept draft · use a handle to shorten");
    }
    let mut line = extend_front_line_stroke(state, faction, &base, edge, incident)
        .ok_or("No nearby path · try a closer point")?;
    let direct = base
        .last()
        .map_or(0, |last| last.friendly().distance_to(edge.friendly()));
    let extra = line.len().saturating_sub(base.len());
    if line.is_empty()
        || (!line.starts_with(&base) && !(handle.is_some() && base.starts_with(&line)))
    {
        return Err("Loop or reversal · kept draft");
    }
    if extra > MAX_SKIP || extra as u64 > direct.saturating_mul(4) + 6 {
        return Err("Detour too long · add a nearer point");
    }
    if start {
        line.reverse();
    }
    Ok(line)
}

/// Grow alternately from the two exact ends. A fork stops that side and the
/// closing edge of a ring stays out of the open reference.
fn automatic_span(
    seed: FrontLineEdge,
    incident: &Graph,
    limit: usize,
) -> Result<Vec<FrontLineEdge>, &'static str> {
    let [a, b] = seed
        .physical_edge()
        .ok_or("Invalid boundary edge")?
        .endpoints();
    let mut ends = [Some(a), Some(b)];
    let mut seen = BTreeSet::from([a, b]);
    let mut span = VecDeque::from([seed]);
    while span.len() < limit && ends.iter().any(Option::is_some) {
        for (side, end) in ends.iter_mut().enumerate() {
            let Some(vertex) = end.take() else { continue };
            let mut options = incident
                .get(&vertex)
                .into_iter()
                .flatten()
                .filter_map(|&edge| {
                    let next = other_boundary_endpoint(edge, vertex)?;
                    (!seen.contains(&next)).then_some((edge, next))
                });
            let Some((edge, next)) = options.next() else {
                continue;
            };
            if options.next().is_some() {
                continue;
            }
            if side == 0 {
                span.push_front(edge);
            } else {
                span.push_back(edge);
            }
            seen.insert(next);
            *end = Some(next);
            if span.len() == limit {
                break;
            }
        }
    }
    Ok(span.into_iter().collect())
}

pub(crate) fn rejection_hint(reason: Rejection) -> &'static str {
    use Rejection::*;
    match reason {
        EditArmyMaster => "Edit the Army master for this sector",
        InsufficientDelegatedScope => "Extend the line to give every Corps a sector",
        UnsafeFrontageChange => "Edit would break coverage or split responsibility",
        ActiveFrontlineDuty => "Review the sector’s objective or fallback first",
        EmptyGeometry => "Draw a boundary first",
        AbsentCoordinate
        | NonAdjacentCoordinates
        | DirectionMismatch
        | FriendlySideNotControlled
        | OpposingSideControlledByOwner => "Boundary changed · replace the draft",
        DuplicateEdge | DisconnectedChain | ClosedLoop => "Choose a connected, open boundary",
        UnknownOrder => "Order removed · reselect formation",
        FormationAlreadyHasOrder => "Already assigned · open Edit",
        ConflictingResponsibility => "Review current duties in Organise",
        ConflictingRelocation => {
            "Review protected duties in Organise. For a shared march select its owner, then Relocate → Cancel move."
        }
        WrongFaction
        | InactiveFormation
        | FormationNotIndependentlyCommandable
        | UnknownFormation
        | MissingCommandNode => "Select an active command you control",
        ParticipationRequiresCorps
        | FormationNotDirectOperationalSubordinate
        | UnsupportedParticipantKind
        | ParticipantHasNoManoeuvreUnits => "Choose a direct eligible Corps subordinate",
    }
}
