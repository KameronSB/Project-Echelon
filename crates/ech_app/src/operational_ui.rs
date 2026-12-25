use crate::session::SessionAppExt;
use std::collections::BTreeSet;

use bevy::prelude::*;
use ech_sim::{
    AttackUnitFailureReason, FormationId, FormationKind, OrderOfBattle, OrderStatus, SimTick,
    UnitId,
};

use crate::{
    oob_panel::OobPanelState,
    readiness::{ReadinessSummary, derive_readiness, readiness_text},
    selection::{MapSelection, map_tool_owns_attack},
    simulation::{PresentationInvalidations, SimulationResource},
};

const INSPECTOR_LEFT: f32 = 12.0;
const INSPECTOR_BOTTOM: f32 = 12.0;
const INSPECTOR_WIDTH: f32 = 380.0;
const INSPECTOR_HEIGHT: f32 = 330.0;
/// Bounded rows fit the shared 216px membership viewport above its fixed footer.
pub(crate) const LOCAL_INSPECTOR_PAGE_SIZE: usize = 3;

pub(crate) mod dossier;
pub(crate) use dossier::fire_policy_button;
mod local_inspector;
mod unit_inspector;

pub(crate) struct OperationalUiPlugin;

pub(crate) fn control_help(
    target: &bevy::ecs::world::EntityRef,
) -> Option<crate::context_help::Help> {
    use crate::context_help::tip;
    use dossier::{Element as E, IntelligenceControl as I, Page};
    use local_inspector::Action as L;
    use unit_inspector::Action as U;
    if let Some(E::FirePolicy(policy)) = target.get::<E>() {
        use ech_sim::FireSupportPolicy::*;
        return Some(tip(
            match policy {
                Automatic => {
                    "Support eligible battles of the current command. Ctrl-right-click an HQ to arrange a temporary assignment."
                }
                Preparation => "Support only the opening pulse of an attack by this command.",
                Defensive => "Reserve these guns for battles defending friendly positions.",
                Priority => {
                    "Give this Battalion first claim on one of two fire support slots. Range, readiness and ammunition still apply."
                }
                HoldFire => {
                    "Stop indirect fire and conserve ammunition. Movement orders stay in place."
                }
            },
            "Select one artillery Battalion you control and open Overview.",
        ));
    }
    if let Some(action) = target.get::<U>() {
        return Some(tip(
            match action {
                U::Centre => "Centre the map on this unit. Its current orders continue.",
                U::Zoom => {
                    "Locate this unit at tactical zoom. Auto stays active if already selected."
                }
                U::Reveal => {
                    "Reveal this entry in the order of battle, including the reporting chain."
                }
                U::Formation | U::Command => {
                    "Inspect the current command responsible for this unit."
                }
                U::Orders => "Review this unit's existing orders, movement and contact status.",
                U::Details => "Inspect this unit's strength, organisation and current duties.",
                U::BackLocal => "Return to the local stack containing this physical unit.",
            },
            match action {
                U::BackLocal => "Open a local stack before inspecting one of its members.",
                U::Formation | U::Command => {
                    "This unit needs a current reporting command. Check its OOB entry."
                }
                _ => "Select a visible unit that is still on the map.",
            },
        ));
    }
    if let Some(action) = target.get::<L>() {
        return Some(tip(
            match action {
                L::Previous | L::Next => {
                    "Browse another page without changing the current selection."
                }
                L::Members => {
                    "List the individual units physically present here. HQs count separately."
                }
                L::Formations => {
                    "Group local members by effective command. A fraction shows local versus total on-map Battalions."
                }
                L::Overlaps | L::Overlap(_) => {
                    "Choose among overlapping locations. A location is separate from a command roster."
                }
                L::SelectLocal => {
                    "Select the physical units at this location. Other members of their commands stay unselected."
                }
                L::Centre => "Centre the map on this location without moving any unit.",
                L::Zoom => "Zoom to the local counters and inspect their exact positions.",
                L::Unit(_) => {
                    "Select this physical unit. Ctrl-click toggles membership in the selection."
                }
                L::Local(_) => "Inspect only the members present at this location.",
                L::Whole(_) => {
                    "Select the entire effective command, including members outside this area."
                }
                L::None => return None,
            },
            match action {
                L::Previous | L::Next => "At the edge of the list. Use the other page control.",
                L::Whole(_) => "Select a local group with a known, available command.",
                _ => "Choose a populated location with visible units.",
            },
        ));
    }
    if let Some(control) = target.get::<I>() {
        return Some(tip(
            match control {
                I::Open => "Review this commander's decisions, permissions and pending proposals.",
                I::Up | I::Down => "Scroll through the inspection panel.",
                I::Mode(_) => {
                    "Set this command's policy. Assisted needs approval. Delegated also needs the appropriate permissions."
                }
                I::Permissions => "Review what this commander may do without requesting approval.",
                I::Manage => "Manage this commander's decision policy and permissions.",
                I::Suspend => {
                    "Suspend local delegation while keeping the current command hierarchy."
                }
                I::Resume => {
                    "Restore the commander's suspended policy. Manual unit holds remain in effect."
                }
                I::Reserves => "Inspect the operational reserve and who can commit it.",
                I::Requests => "See proposed decisions awaiting a response.",
                I::Approve => {
                    "Authorise the specific displayed request. It will be checked again before execution."
                }
                I::Dismiss => "Dismiss this proposal without approving its suggested action.",
                I::Staff => "Inspect the commander's retained assessment of this command.",
            },
            match control {
                I::Up | I::Down => {
                    "The panel has reached its limit. Scroll in the opposite direction."
                }
                I::Approve | I::Dismiss => "Select a current request awaiting your decision.",
                _ => {
                    "Select a command you control with an eligible commander and an assigned operation."
                }
            },
        ));
    }
    Some(tip(
        match target.get::<E>()? {
            E::Tab(page) => match page {
                Page::Overview => {
                    "Summarise the selected command's current strength, readiness and duties."
                }
                Page::Operations => "Inspect active operations, assigned sectors and commitments.",
                Page::Personnel => {
                    "Inspect establishment, shortages and personnel in this command."
                }
                Page::Logistics => "Review current stock and supply access for this command.",
                Page::Command => {
                    "Inspect effective reporting lines and delegated responsibilities."
                }
                Page::Advanced => "Read additional command and readiness diagnostics.",
                Page::Equipment => {
                    "Inspect authorised, held and operational equipment. Set replacement priority for this unit or its organic command."
                }
                Page::Intelligence => "Inspect this commander's permissions and pending decisions.",
            },
            E::OperationLink(_) => "Follow this operation to its responsible command or objective.",
            E::Directive(_) => {
                "Review the displayed directive and its effect on the assigned subordinates."
            }
            E::ResponsibilityPage(_) => "Browse the command's other responsibilities.",
            E::Focus(_) => "Focus this assigned sector on the map without changing its orders.",
            E::InspectCorps(_) => "Inspect the Corps responsible for this sector.",
            E::ReviewMission(_) => {
                "Review this formation's mission and proposed change before confirming."
            }
            E::Primary => "Open the selection's indicated command or operation for review.",
            _ => return None,
        },
        "Select a friendly command with a current assignment for this panel.",
    ))
}

impl Plugin for OperationalUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<FormationSelection>()
            .init_session_resource::<InspectorState>()
            .init_session_resource::<FormationSummaryCache>()
            .init_session_resource::<SelectionReadinessCache>()
            .init_session_resource::<FrontLineInspectorCache>()
            .init_session_resource::<ReserveInspectorCache>()
            .init_session_resource::<DebugOverlayState>()
            .add_session_systems(Startup, setup_operational_ui)
            .add_session_systems(
                Update,
                (
                    toggle_debug_overlay,
                    toggle_ownership_details,
                    dossier::input,
                    unit_inspector::interact,
                    local_inspector::interact,
                ),
            )
            .add_session_systems(
                PostUpdate,
                (
                    update_summary_cache,
                    update_selection_readiness_cache,
                    dossier::prepare,
                    update_inspector,
                    update_inspector_bars,
                    update_inspector_layout,
                    unit_inspector::update,
                    local_inspector::update,
                    dossier::sync,
                    scroll_inspector,
                    dossier::scroll_buttons,
                )
                    .chain()
                    .after(crate::selection::SelectionResolved)
                    .before(crate::hud::HudApplied)
                    .before(bevy::ui::UiSystems::Layout),
            );
    }
}

/// Client-local formation selection, separate from authoritative and unit selection state.
///
/// The stable-ID set supports command-group selection while `primary` preserves
/// the existing single-formation focus used by inspectors and command tools.
#[derive(Clone, Debug, Default, Resource)]
pub(crate) struct FormationSelection {
    selected: BTreeSet<FormationId>,
    primary: Option<FormationId>,
    revision: u64,
}

impl FormationSelection {
    pub(crate) const fn selected(&self) -> Option<FormationId> {
        self.primary
    }

    pub(crate) fn iter(&self) -> impl ExactSizeIterator<Item = FormationId> + '_ {
        self.selected.iter().copied()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }

    pub(crate) fn contains(&self, id: FormationId) -> bool {
        self.selected.contains(&id)
    }

    pub(crate) fn select(&mut self, id: FormationId) {
        if self.primary != Some(id) || self.selected.len() != 1 || !self.selected.contains(&id) {
            self.selected.clear();
            self.selected.insert(id);
            self.primary = Some(id);
            self.revision = self.revision.saturating_add(1);
        }
    }

    /// Toggles one eligible command and canonicalises the
    /// whole client-local command selection. Ancestors take precedence over
    /// descendants, so the same manoeuvre roster cannot be represented twice.
    pub(crate) fn toggle_corps_candidate(
        &mut self,
        id: FormationId,
        oob: &OrderOfBattle,
        tick: SimTick,
    ) -> bool {
        if self.selected.remove(&id) {
            if self.primary == Some(id) {
                self.primary = self.selected.last().copied();
            }
            if self.selected.is_empty() {
                self.primary = None;
            }
            self.revision = self.revision.saturating_add(1);
            return true;
        }

        let Some(candidate) = oob.formation(id) else {
            return false;
        };
        if !formation_is_command_candidate(candidate) {
            return false;
        }
        if self.selected.iter().any(|selected| {
            oob.formation(*selected).is_none_or(|record| {
                !formation_is_command_candidate(record) || record.faction() != candidate.faction()
            })
        }) {
            return false;
        }

        let mut candidates = self.selected.iter().copied().collect::<Vec<_>>();
        candidates.push(id);
        let canonical = oob.canonicalise_operational_selection(&candidates, tick);
        let next = canonical.iter().copied().collect::<BTreeSet<_>>();
        let next_primary = next
            .contains(&id)
            .then_some(id)
            .or_else(|| next.last().copied());
        if self.selected == next && self.primary == next_primary {
            return false;
        }
        self.selected = next;
        self.primary = next_primary;
        self.revision = self.revision.saturating_add(1);
        true
    }

    pub(crate) fn clear(&mut self) {
        if !self.selected.is_empty() {
            self.selected.clear();
            self.primary = None;
            self.revision = self.revision.saturating_add(1);
        }
    }

    /// Accept an already canonicalised, country-filtered command range.
    pub(crate) fn replace_commands(&mut self, ids: &[FormationId], primary: Option<FormationId>) {
        let selected: BTreeSet<_> = ids.iter().copied().collect();
        let primary = primary
            .filter(|id| selected.contains(id))
            .or_else(|| selected.last().copied());
        if self.selected != selected || self.primary != primary {
            self.selected = selected;
            self.primary = primary;
            self.revision = self.revision.saturating_add(1);
        }
    }

    pub(crate) fn retain_existing(&mut self, oob: &OrderOfBattle) {
        let before = self.selected.len();
        self.selected.retain(|id| {
            oob.formation(*id)
                .is_some_and(ech_sim::FormationRecord::is_active)
        });
        if self.primary.is_some_and(|id| !self.selected.contains(&id)) {
            self.primary = self.selected.last().copied();
        }
        if before != self.selected.len() {
            self.revision = self.revision.saturating_add(1);
        }
    }

    pub(crate) const fn revision(&self) -> u64 {
        self.revision
    }
}

pub(crate) fn formation_is_command_candidate(record: &ech_sim::FormationRecord) -> bool {
    formation_is_corps_subordinate_candidate(record)
        || (matches!(
            record.kind(),
            FormationKind::ArmyCorps | FormationKind::Army | FormationKind::ArmyGroup
        ) && record.is_active()
            && record.capabilities().is_independently_commandable())
}

pub(crate) fn formation_is_corps_subordinate_candidate(record: &ech_sim::FormationRecord) -> bool {
    record.is_active()
        && record.capabilities().is_independently_commandable()
        && matches!(
            record.kind(),
            FormationKind::Division
                | FormationKind::Brigade
                | FormationKind::Regiment
                | FormationKind::AdHocGroup
        )
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum InspectorFocus {
    #[default]
    Unit,
    Formation,
    Local,
}

/// Client-local browse identity; it never defines command authority.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LocalInspection {
    Micro(crate::units::micro_stacks::StackFilter),
    Macro(crate::macro_units::MacroKey),
    Formation(crate::macro_units::LocalFormationKey),
}

#[derive(Clone, Copy, Debug, Default, Resource)]
pub(crate) struct InspectorState {
    focus: InspectorFocus,
    ownership_details: bool,
    dossier: dossier::Navigation,
    local: Option<LocalInspection>,
    local_page: usize,
    local_formations: bool,
    local_overlaps: bool,
    local_formation: Option<Option<FormationId>>,
}

impl InspectorState {
    pub(crate) fn local_inspection(&self) -> Option<LocalInspection> {
        self.local
    }
    pub(crate) fn focus_macro(&mut self, key: crate::macro_units::MacroKey) {
        self.open_local(LocalInspection::Macro(key));
    }
    pub(crate) fn focus_micro(&mut self, filter: crate::units::micro_stacks::StackFilter) {
        self.open_local(LocalInspection::Micro(filter));
    }
    pub(crate) fn focus_local_formation(&mut self, key: crate::macro_units::LocalFormationKey) {
        self.open_local(LocalInspection::Formation(key));
    }
    pub(crate) fn remember_local(&mut self, request: LocalInspection) {
        let focus = self.focus;
        self.open_local(request);
        self.focus = focus;
    }
    fn open_local(&mut self, request: LocalInspection) {
        if self.local != Some(request) {
            self.local_page = 0;
            self.local_formation = None;
            self.local_formations = false;
            self.local_overlaps = false;
        }
        self.local = Some(request);
        self.focus = InspectorFocus::Local;
    }
    fn back_to_local(&mut self) {
        if self.local.is_some() {
            self.focus = InspectorFocus::Local;
        }
    }

    pub(crate) const fn focus(&self) -> InspectorFocus {
        self.focus
    }

    pub(crate) fn focus_formation(&mut self) {
        self.focus = InspectorFocus::Formation;
    }

    pub(crate) fn focus_unit(&mut self) {
        self.focus = InspectorFocus::Unit;
    }
}

#[derive(Component)]
struct InspectorText;

#[derive(Component)]
pub(crate) struct InspectorViewport;

#[derive(Component)]
pub(crate) struct InspectorPanel;
#[derive(Component)]
struct InspectorBody;
const MIN_INSPECTOR_BODY_HEIGHT: f32 = 300.0;

#[derive(Component)]
struct InspectorStrengthFill;

#[derive(Component)]
struct InspectorOrganisationFill;

#[derive(Component)]
struct PortraitPlaceholder;

#[derive(Component)]
struct InspectorReadinessDecoration;

/// Marks optional development diagnostics controlled by F3.
#[derive(Component)]
pub(crate) struct DevelopmentReadout;

#[derive(Clone, Copy, Debug, Default, Resource)]
struct DebugOverlayState {
    visible: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct FormationSummary {
    formation: FormationId,
    label: String,
    kind: FormationKind,
    administrative_parent: Option<String>,
    operational_parent: Option<String>,
    command_chain: String,
    command_host: Option<String>,
    effective_battalions: usize,
    hq: Option<(UnitId, ech_core::MicroHexCoord, Option<OrderStatus>)>,
    organic_units: usize,
    attached_units: usize,
    detached_units: usize,
    operational_summary: String,
    effective: BTreeSet<UnitId>,
    physical: BTreeSet<UnitId>,
    children: Vec<String>,
    supply: Option<dossier::Stocks>,
    idle_units: usize,
    moving_units: usize,
    blocked_units: usize,
    engaged_units: usize,
    current_strength: u32,
    maximum_strength: u32,
    current_organisation: u32,
    maximum_organisation: u32,
    readiness: ReadinessSummary,
    organic: Vec<String>,
    attached: Vec<String>,
    detached: Vec<String>,
    dependencies: BTreeSet<UnitId>,
}

#[derive(Resource)]
pub(crate) struct FormationSummaryCache {
    selection_revision: u64,
    oob_version: u64,
    operational_revision: u64,
    supply_revision: u64,
    summary: Option<FormationSummary>,
    rebuild_count: u64,
    personnel_text: String,
}

impl FormationSummaryCache {
    /// Only reuse the roster for the same selected formation and membership generation.
    pub(crate) fn battalions(
        &self,
        simulation: &SimulationResource,
        id: FormationId,
    ) -> Option<usize> {
        self.summary
            .as_ref()
            .filter(|summary| {
                summary.formation == id
                    && self.oob_version == simulation.oob_version()
                    && self.operational_revision
                        == simulation.state().operational_membership_revision()
            })
            .map(|summary| summary.effective_battalions)
    }
}

#[derive(Default, Resource)]
struct SelectionReadinessCache {
    unit_ids: Vec<UnitId>,
    summary: ReadinessSummary,
    initialized: bool,
    rebuild_count: u64,
}

/// Rebuilt only for a selected reserve when its retained state or hierarchical
/// readiness changes; the ordinary frame path performs only keyed lookups.
#[derive(Default, Resource)]
struct ReserveInspectorCache {
    stamp: Option<(FormationId, FormationId, u64, u64, u64)>,
    output: String,
    #[cfg(test)]
    rebuild_count: usize,
}

fn reserve_inspector_text<'a>(
    state: &ech_sim::GameState,
    formation: FormationId,
    invalidations: &PresentationInvalidations,
    cache: &'a mut ReserveInspectorCache,
) -> Option<&'a str> {
    let Some(reserve) = state.reserve_formation(formation) else {
        cache.stamp = None;
        cache.output.clear();
        return None;
    };
    let revision = state
        .operational_summary(formation)
        .map_or(0, |s| s.revision);
    let stamp = (
        formation,
        reserve.owner,
        reserve.revision,
        revision,
        state.oob_structure_revision(),
    );
    let participant_changed = invalidations
        .changed_units()
        .iter()
        .any(|unit| reserve.participants.contains(unit));
    if cache.stamp != Some(stamp) || participant_changed {
        let owner = state.oob().formation(reserve.owner).map_or_else(
            || reserve.owner.to_string(),
            |record| format!("{} [{}]", record.technical_label(), record.id()),
        );
        // Read cached combat-derived leaf summaries for the explicit reserve
        // participant snapshot, never a world roster or a new combat estimate.
        let available_power: u64 = reserve
            .participants
            .difference(&reserve.committed)
            .filter_map(|unit| state.oob().battalion_formation_for_unit(*unit))
            .filter_map(|leaf| state.operational_summary(leaf.id()))
            .map(|summary| summary.ready_power)
            .sum();
        let phase = match reserve.state {
            ech_sim::ReserveFormationState::Staging => "Staging",
            ech_sim::ReserveFormationState::Coherent => "Coherent",
            ech_sim::ReserveFormationState::PartiallyCommitted => "Partially committed",
            ech_sim::ReserveFormationState::Committed => "Fully committed",
            ech_sim::ReserveFormationState::Reintegrating => "Reintegrating",
        };
        cache.output = format!(
            "Operational Reserve\nOwner: {owner}\nState: {phase}\nAvailable power: {available_power}\nCommitted subordinates: {}/{} Battalions",
            reserve.committed.len(),
            reserve.participants.len(),
        );
        cache.stamp = Some(stamp);
        #[cfg(test)]
        {
            cache.rebuild_count += 1;
        }
    }
    Some(&cache.output)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FrontLineInspectorStamp {
    order_id: ech_sim::FrontLineOrderId,
    selection_revision: u64,
    order_revision: u64,
    participation_revision: u64,
    projection_revision: Option<u64>,
    effective_generation: Option<u64>,
    deployment_revision: u64,
    operational_membership_revision: u64,
    manoeuvre_roster_revision: u64,
    defensive_revision: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct FrontLineSectorInspectorStamp {
    order_id: ech_sim::FrontLineOrderId,
    order_revision: u64,
    participation_revision: u64,
    projection_revision: Option<u64>,
    effective_generation: Option<u64>,
    projection_policy_version: ech_sim::FrontLineProjectionPolicyVersion,
    roster_signature: Option<Vec<(FormationId, Vec<UnitId>)>>,
}

#[derive(Default, Resource)]
struct FrontLineInspectorCache {
    physical: crate::frontline::army_sectors::CoverageWatch,
    stamp: Option<FrontLineInspectorStamp>,
    raw_stamp: Option<FrontLineInspectorStamp>,
    assigned_ids: Vec<UnitId>,
    /// Exact direct-Corps signal, including child exchanges that leave the
    /// aggregate Army readiness unchanged.
    delegated: Vec<(ech_sim::FrontLineOrderId, [u64; 10])>,
    output: String,
    player_output: String,
    sector_stamp: Option<FrontLineSectorInspectorStamp>,
    sector_text: Option<String>,
    #[cfg(test)]
    rebuild_count: u64,
    #[cfg(test)]
    sector_rebuild_count: u64,
}

fn update_selection_readiness_cache(
    simulation: Res<SimulationResource>,
    selection: Res<MapSelection>,
    invalidations: Res<PresentationInvalidations>,
    mut cache: ResMut<SelectionReadinessCache>,
) {
    let ids = selection.units().iter().collect::<Vec<_>>();
    if !selection_readiness_needs_rebuild(&cache, &ids, &invalidations) {
        return;
    }
    cache.summary = derive_readiness(simulation.state(), ids.iter().copied());
    cache.unit_ids = ids;
    cache.initialized = true;
    cache.rebuild_count = cache.rebuild_count.saturating_add(1);
}

fn selection_readiness_needs_rebuild(
    cache: &SelectionReadinessCache,
    ids: &[UnitId],
    invalidations: &PresentationInvalidations,
) -> bool {
    !cache.initialized
        || cache.unit_ids != ids
        || invalidations
            .changed_units()
            .iter()
            .any(|id| cache.unit_ids.binary_search(id).is_ok())
}

impl Default for FormationSummaryCache {
    fn default() -> Self {
        Self {
            selection_revision: u64::MAX,
            oob_version: u64::MAX,
            operational_revision: u64::MAX,
            supply_revision: u64::MAX,
            summary: None,
            rebuild_count: 0,
            personnel_text: String::new(),
        }
    }
}

pub(crate) fn cursor_over_inspector(
    cursor: Option<Vec2>,
    ui: crate::ui_theme::UiScaleContext,
) -> bool {
    ui.contains_bottom_left(
        cursor,
        INSPECTOR_LEFT,
        INSPECTOR_BOTTOM,
        INSPECTOR_WIDTH,
        INSPECTOR_HEIGHT,
    )
}

pub(crate) fn cursor_over_operational_ui(
    cursor: Option<Vec2>,
    panel: &OobPanelState,
    ui: crate::ui_theme::UiScaleContext,
) -> bool {
    crate::clock::cursor_over_clock_panel(cursor, ui)
        || crate::oob_panel::cursor_over_oob_panel(cursor, panel, ui)
        || cursor_over_inspector(cursor, ui)
}

fn setup_operational_ui(
    mut commands: Commands,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
    browser_font: Option<Res<crate::oob_panel::BrowserFont>>,
    hud: Option<Res<crate::hud::HudLayout>>,
) {
    commands
        .spawn((
            Name::new("Operational inspector panel"),
            InspectorPanel,
            crate::hud::HudPanel::Inspector,
            crate::ui_theme::UiPointerSurface,
            GlobalZIndex(crate::ui_theme::PERSISTENT_PANEL_Z),
            ZIndex(10),
            Node {
                position_type: PositionType::Absolute,
                left: px(INSPECTOR_LEFT),
                bottom: px(INSPECTOR_BOTTOM),
                width: px(INSPECTOR_WIDTH),
                height: px(INSPECTOR_HEIGHT),
                padding: UiRect::all(px(if hud.is_some() { 0.0 } else { theme.spacing })),
                border: UiRect::all(px(1.0)),
                overflow: if hud.is_some() {
                    Overflow::scroll_y()
                } else {
                    Overflow::DEFAULT
                },
                ..default()
            },
            theme.panel_border(),
            BackgroundColor(theme.panel_background),
            ScrollPosition::default(),
        ))
        .with_children(|root| {
            root.spawn((
                InspectorBody,
                Node {
                    position_type: PositionType::Relative,
                    flex_shrink: 0.0,
                    ..default()
                },
            ))
            .with_children(|panel| {
                panel
                    .spawn((
                        Name::new("Reusable neutral portrait placeholder"),
                        PortraitPlaceholder,
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(10.0),
                            top: px(12.0),
                            width: px(theme.portrait_size),
                            height: px(theme.portrait_size),
                            border: UiRect::all(px(1.0)),
                            ..default()
                        },
                        BorderColor::all(Color::srgb(0.42, 0.46, 0.52)),
                        BackgroundColor(Color::srgb(0.12, 0.14, 0.17)),
                    ))
                    .with_children(|portrait| {
                        portrait.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(18.0),
                                top: px(8.0),
                                width: px(18.0),
                                height: px(18.0),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.5, 0.52, 0.56)),
                        ));
                        portrait.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(10.0),
                                bottom: px(7.0),
                                width: px(34.0),
                                height: px(20.0),
                                border_radius: BorderRadius::top(px(12.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.5, 0.52, 0.56)),
                        ));
                    });
                panel
                    .spawn((
                        InspectorViewport,
                        ScrollPosition::default(),
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(76.0),
                            top: px(9.0),
                            width: px(INSPECTOR_WIDTH - 86.0),
                            height: px(245.0),
                            max_height: px(245.0),
                            overflow: Overflow::scroll_y(),
                            flex_direction: FlexDirection::Column,
                            ..default()
                        },
                    ))
                    .with_children(|viewport| {
                        if hud.is_some() {
                            dossier::spawn(viewport, &theme);
                        }
                        viewport.spawn((
                            InspectorText,
                            Text::new(
                                "INSPECTOR\n\nSelect a unit, formation, frontline, or combat",
                            ),
                            TextFont {
                                font: browser_font
                                    .as_ref()
                                    .map(|f| f.0.clone().into())
                                    .unwrap_or_default(),
                                font_size: FontSize::Px(15.0),
                                ..default()
                            },
                            TextColor(theme.text),
                            Node {
                                width: percent(100.0),
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));
                        unit_inspector::spawn_sections(viewport, &theme, browser_font.as_deref());
                        local_inspector::spawn_sections(viewport, &theme, browser_font.as_deref());
                        crate::personnel_ui::spawn_command_entry(viewport, &theme);
                    });
                panel.spawn((
                    unit_inspector::LegacyHint,
                    Text::new("Scroll for details"),
                    TextFont {
                        font_size: FontSize::Px(11.0),
                        ..default()
                    },
                    TextColor(theme.accent),
                    Node {
                        position_type: PositionType::Absolute,
                        right: px(10.0),
                        bottom: px(4.0),
                        ..default()
                    },
                ));
                spawn_inspector_bar(
                    panel,
                    "Personnel strength",
                    264.0,
                    Color::srgb(0.25, 0.72, 0.35),
                    InspectorStrengthFill,
                    &theme,
                );
                unit_inspector::spawn_controls(panel, &theme, browser_font.as_deref());
                if hud.is_some() {
                    dossier::spawn_scroll_buttons(panel, &theme);
                }
                local_inspector::spawn_controls(panel, &theme, browser_font.as_deref());
                crate::battle_groups::spawn_inspector_control(panel, &theme);
                spawn_inspector_bar(
                    panel,
                    "Organisation",
                    284.0,
                    Color::srgb(0.22, 0.58, 0.92),
                    InspectorOrganisationFill,
                    &theme,
                );
            });
        });
}

fn spawn_inspector_bar<M: Component>(
    panel: &mut ChildSpawnerCommands,
    label: &'static str,
    top: f32,
    colour: Color,
    marker: M,
    theme: &crate::ui_theme::OperationalUiTheme,
) {
    panel.spawn((
        InspectorReadinessDecoration,
        Text::new(label),
        TextFont {
            font_size: FontSize::Px(11.0),
            ..default()
        },
        TextColor(Color::srgb(0.75, 0.79, 0.84)),
        Node {
            position_type: PositionType::Absolute,
            left: px(10.0),
            top: px(top - 2.0),
            ..default()
        },
    ));
    panel
        .spawn((
            InspectorReadinessDecoration,
            Node {
                position_type: PositionType::Absolute,
                left: px(140.0),
                right: px(10.0),
                top: px(top),
                height: px(theme.bar_height),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(Color::srgb(0.08, 0.09, 0.11)),
        ))
        .with_child((
            marker,
            Node {
                width: percent(0.0),
                height: percent(100.0),
                ..default()
            },
            BackgroundColor(colour),
        ));
}

fn toggle_debug_overlay(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<DebugOverlayState>,
    mut readouts: Query<&mut Visibility, With<DevelopmentReadout>>,
    hud: Option<Res<crate::hud::HudLayout>>,
    capture: Option<Res<crate::ui_theme::UiInputCapture>>,
) {
    if hud.is_some()
        || capture
            .as_deref()
            .is_some_and(crate::ui_theme::UiInputCapture::keyboard_focused)
    {
        return;
    }
    if !keyboard.just_pressed(KeyCode::F3) {
        return;
    }
    state.visible = !state.visible;
    for mut visibility in &mut readouts {
        *visibility = if state.visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

pub(crate) fn select_descendant_units(
    formation: FormationId,
    additive: bool,
    simulation: &SimulationResource,
    selection: &mut MapSelection,
) {
    let ids = simulation
        .state()
        .oob()
        .effective_descendant_unit_ids(formation, simulation.clock().elapsed());
    selection.select_units(&ids, simulation, additive);
}

fn update_summary_cache(
    simulation: Res<SimulationResource>,
    selection: Res<FormationSelection>,
    invalidations: Res<PresentationInvalidations>,
    mut cache: ResMut<FormationSummaryCache>,
) {
    let tick = simulation.clock().elapsed();
    let operational_revision = simulation.state().operational_membership_revision();
    let supply_revision = simulation.state().supply_revision();
    let dependencies_changed = cache
        .summary
        .as_ref()
        .is_some_and(|summary| summary_dependencies_changed(summary, &invalidations));
    // The OOB walk is structural. Tick, order, supply and readiness changes only
    // revisit the selected command's retained members.
    let membership_changed = cache.selection_revision != selection.revision()
        || cache.oob_version != simulation.oob_version()
        || cache.operational_revision != operational_revision
        || simulation.is_added();
    let needs_rebuild = membership_changed
        || cache.supply_revision != supply_revision
        || dependencies_changed
        || simulation.is_changed();
    if !needs_rebuild {
        return;
    }
    cache.selection_revision = selection.revision();
    cache.oob_version = simulation.oob_version();
    cache.operational_revision = operational_revision;
    cache.supply_revision = supply_revision;
    if membership_changed {
        cache.summary = selection
            .selected()
            .and_then(|id| build_formation_summary(&simulation, id, tick));
    } else if let Some(summary) = cache.summary.as_mut() {
        refresh_formation_condition(summary, &simulation);
    }
    cache.personnel_text = selection.selected().and_then(|id| simulation.state().formation_personnel_summary(id)).map_or_else(String::new, |personnel| format!("\n\nPERSONNEL | Actual / Authorised\nRegular {} / {}\nNCO {} / {}\nOfficer {} / {}\n{} unique personnel containers", personnel.actual.regular, personnel.authorised.regular, personnel.actual.ncos, personnel.authorised.ncos, personnel.actual.officers, personnel.authorised.officers, personnel.containers));
    cache.rebuild_count = cache.rebuild_count.saturating_add(1);
}

fn summary_dependencies_changed(
    summary: &FormationSummary,
    invalidations: &PresentationInvalidations,
) -> bool {
    invalidations
        .changed_units()
        .iter()
        .any(|unit| summary.dependencies.contains(unit))
}

fn build_formation_summary(
    simulation: &SimulationResource,
    formation: FormationId,
    tick: SimTick,
) -> Option<FormationSummary> {
    let oob = simulation.state().oob();
    let record = oob
        .formation(formation)
        .filter(|record| record.is_active())?;
    let mut subtree = BTreeSet::new();
    let mut stack = vec![formation];
    while let Some(id) = stack.pop() {
        if subtree.insert(id) {
            stack.extend(oob.children(id).map(|child| child.id()));
        }
    }

    let organic_ids = oob
        .descendant_unit_ids(formation)
        .into_iter()
        .collect::<BTreeSet<_>>();
    let mut attached_ids = BTreeSet::new();
    let mut detached_ids = BTreeSet::new();
    let mut attached = Vec::new();
    let mut detached = Vec::new();
    for candidate in oob.formations() {
        let Some(assignment) = oob.active_operational_assignment(candidate.id(), tick) else {
            continue;
        };
        let assignee_inside = subtree.contains(&candidate.id());
        let parent_inside = subtree.contains(&assignment.operational_parent);
        if !assignee_inside && parent_inside {
            attached.push(candidate.technical_label().to_owned());
            attached_ids.extend(oob.descendant_unit_ids(candidate.id()));
        } else if assignee_inside && candidate.id() != formation && !parent_inside {
            detached.push(candidate.technical_label().to_owned());
            detached_ids.extend(oob.descendant_unit_ids(candidate.id()));
        }
    }
    attached.sort();
    detached.sort();

    // Build the selected effective roster once in display order. An HQ
    // shared by logical commands remains one physical supply consumer.
    let mut children_by_parent = std::collections::BTreeMap::<_, Vec<_>>::new();
    for node in oob.formations().filter(|node| node.is_active()) {
        if let Some(parent) = oob.effective_parent(node.id(), tick) {
            children_by_parent
                .entry(parent.id())
                .or_default()
                .push(node);
        }
    }
    let mut children = children_by_parent
        .get(&formation)
        .cloned()
        .unwrap_or_default();
    children.sort_by_key(|child| (child.display_slot(), child.id()));
    let mut physical = BTreeSet::new();
    let mut effective_ids = BTreeSet::new();
    let mut pending = vec![record];
    while let Some(node) = pending.pop() {
        if !node.is_active() {
            continue;
        }
        physical.extend(node.hq_unit());
        if let Some(unit) = node.unit() {
            physical.insert(unit);
            if simulation
                .unit(unit)
                .is_some_and(|u| u.role() == ech_sim::UnitRole::Battalion)
            {
                effective_ids.insert(unit);
            }
        }
        pending.extend(children_by_parent.remove(&node.id()).into_iter().flatten());
    }
    let effective_battalions = effective_ids.len();
    let mut path = vec![record.technical_label().to_owned()];
    let mut cursor = oob.effective_parent(formation, tick);
    while let Some(parent) = cursor {
        path.push(parent.technical_label().to_owned());
        cursor = oob.effective_parent(parent.id(), tick);
    }
    path.reverse();
    let command_chain = path.join(" > ");
    let administrative_parent = oob
        .administrative_parent(formation)
        .map(|parent| parent.technical_label().to_owned());
    let operational_parent = oob
        .active_operational_assignment(formation, tick)
        .filter(|assignment| record.administrative_parent() != Some(assignment.operational_parent))
        .and_then(|assignment| oob.formation(assignment.operational_parent))
        .map(|parent| parent.technical_label().to_owned());
    let command_host = oob
        .command_node_formation(formation)
        .map(|host| host.technical_label().to_owned());
    let mut dependencies = physical.clone();
    dependencies.extend(organic_ids.iter().copied());
    dependencies.extend(
        oob.command_node_formation(formation)
            .and_then(ech_sim::FormationRecord::hq_unit),
    );

    let mut summary = FormationSummary {
        formation,
        label: record.technical_label().to_owned(),
        kind: record.kind(),
        administrative_parent,
        operational_parent,
        command_chain,
        command_host,
        effective_battalions,
        hq: None,
        organic_units: organic_ids.len(),
        attached_units: attached_ids.len(),
        detached_units: detached_ids.len(),
        operational_summary: String::new(),
        effective: effective_ids,
        children: children
            .into_iter()
            .map(|child| child.technical_label().to_owned())
            .collect(),
        physical,
        supply: None,
        idle_units: 0,
        moving_units: 0,
        blocked_units: 0,
        engaged_units: 0,
        current_strength: 0,
        maximum_strength: 0,
        current_organisation: 0,
        maximum_organisation: 0,
        readiness: ReadinessSummary::default(),
        organic: oob
            .children(formation)
            .map(|child| child.technical_label().to_owned())
            .collect(),
        attached,
        detached,
        dependencies,
    };
    refresh_formation_condition(&mut summary, simulation);
    Some(summary)
}

fn refresh_formation_condition(summary: &mut FormationSummary, simulation: &SimulationResource) {
    let oob = simulation.state().oob();
    let formation = summary.formation;
    let effective_ids = &summary.effective;
    let mut operational_counts = [0_usize; 8];
    for id in effective_ids {
        if simulation
            .unit(*id)
            .is_none_or(|u| u.role() == ech_sim::UnitRole::Headquarters)
        {
            continue;
        }
        if let Some(d) = simulation.state().operational_unit_diagnostic(*id) {
            operational_counts[0] += usize::from(d.available);
            if d.role == "Reserve" {
                operational_counts[if d.available { 6 } else { 7 }] += 1;
            }
            let bucket = if d.role == "Manual" {
                Some(5)
            } else if d.role == "Hold/coverage" {
                Some(3)
            } else if d.role == "Reserve" {
                Some(4)
            } else if d.offensive.is_some() {
                Some(if d.hard { 1 } else { 2 })
            } else {
                None
            };
            if let Some(bucket) = bucket {
                operational_counts[bucket] += 1;
            }
        }
    }
    let operational_summary = format!(
        "Available within owner {}\nOffensive active {}  Waiting {}\nHold/coverage {}  Reserve {}  Manual {}\nReserve available {} / committed {}\nActivity and availability overlap. Idle is not reserve.",
        operational_counts[0],
        operational_counts[1],
        operational_counts[2],
        operational_counts[3],
        operational_counts[4],
        operational_counts[5],
        operational_counts[6],
        operational_counts[7]
    );
    let mut idle_units = 0;
    let mut moving_units = 0;
    let mut blocked_units = 0;
    let mut engaged_units = 0;
    let mut current_strength = 0_u32;
    let mut maximum_strength = 0_u32;
    let mut current_organisation = 0_u32;
    let mut maximum_organisation = 0_u32;
    for unit in effective_ids {
        if simulation.unit(*unit).is_none_or(|u| !u.is_on_map()) {
            continue;
        }
        if let Some(record) = simulation.unit(*unit) {
            current_strength =
                current_strength.saturating_add(u32::from(record.strength().value()));
            maximum_strength =
                maximum_strength.saturating_add(u32::from(record.maximum_strength().value()));
            current_organisation =
                current_organisation.saturating_add(u32::from(record.organisation().value()));
            maximum_organisation = maximum_organisation
                .saturating_add(u32::from(record.maximum_organisation().value()));
        }
        if simulation.state().engagement_for_unit(*unit).is_some() {
            engaged_units += 1;
            continue;
        }
        match simulation.order(*unit).map(|order| order.status()) {
            Some(OrderStatus::Waiting | OrderStatus::Moving) => moving_units += 1,
            Some(OrderStatus::Blocked) => blocked_units += 1,
            _ => idle_units += 1,
        }
    }

    let hq = oob
        .command_node_formation(formation)
        .and_then(ech_sim::FormationRecord::hq_unit)
        .and_then(|id| {
            simulation
                .unit(id)
                .filter(|unit| unit.is_on_map())
                .map(|unit| {
                    (
                        id,
                        unit.position(),
                        simulation.order(id).map(|order| order.status()),
                    )
                })
        });
    let readiness = derive_readiness(
        simulation.state(),
        effective_ids
            .iter()
            .copied()
            .chain(hq.map(|(unit_id, _, _)| unit_id)),
    );

    summary.supply = dossier::Stocks::read(simulation.state(), summary.physical.iter().copied());
    summary.hq = hq;
    summary.operational_summary = operational_summary;
    summary.idle_units = idle_units;
    summary.moving_units = moving_units;
    summary.blocked_units = blocked_units;
    summary.engaged_units = engaged_units;
    summary.current_strength = current_strength;
    summary.maximum_strength = maximum_strength;
    summary.current_organisation = current_organisation;
    summary.maximum_organisation = maximum_organisation;
    summary.effective_battalions = readiness.combat_unit_count;
    summary.readiness = readiness;
}

#[allow(clippy::too_many_arguments)]
#[derive(bevy::ecs::system::SystemParam)]
struct InspectorTools<'w> {
    toolbar: Option<Res<'w, crate::toolbar::ToolbarState>>,
    map_tool: Option<Res<'w, crate::toolbar::ActiveMapTool>>,
    hud: Option<Res<'w, crate::hud::HudLayout>>,
    policy: Option<Res<'w, crate::combat::CombatVisibilityPolicy>>,
}

#[derive(Default)]
struct PlayerOffensiveCache {
    stamp: Option<(Option<ech_sim::OffensivePlanId>, u64, Option<Entity>)>,
    text: String,
}

#[allow(clippy::too_many_arguments)]
fn update_inspector(
    cache: Res<FormationSummaryCache>,
    mut reserve_cache: ResMut<ReserveInspectorCache>,
    focus: Res<InspectorState>,
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    invalidations: Res<PresentationInvalidations>,
    readiness: Res<SelectionReadinessCache>,
    tools: InspectorTools,
    front_line: Option<Res<crate::frontline::FrontLineToolState>>,
    mut front_line_projections: Option<ResMut<crate::frontline::EffectiveFrontLineCache>>,
    mut front_line_cache: ResMut<FrontLineInspectorCache>,
    combat: Option<Res<crate::combat::CombatPanelState>>,
    offensive: Option<Res<crate::offensive::OffensiveTool>>,
    mut offensive_text: Local<PlayerOffensiveCache>,
    objective: Option<Res<crate::frontline_objective::ObjectiveTool>>,
    mut text: Query<(Entity, &mut Text), With<InspectorText>>,
) {
    let InspectorTools {
        toolbar,
        map_tool,
        hud,
        policy,
    } = tools;
    // Child duties, movement, supply and the progress window can change
    // while the Army plan and its geometry stay untouched. Invalidate
    // before the hidden-dock return so reopening cannot revive an old read.
    if simulation.is_changed() {
        offensive_text.stamp = None;
    }
    if hud
        .as_deref()
        .is_some_and(|hud| !hud.visible(crate::hud::HudPanel::Inspector))
    {
        return;
    }
    if focus.focus == InspectorFocus::Local {
        return;
    }
    let context = toolbar
        .as_deref()
        .map_or(crate::toolbar::ToolbarContext::Hidden, |state| {
            state.context()
        });
    // The player dossier owns the ordinary formation and unit views. The
    // full legacy readout remains reachable under Advanced and in standalone
    // tools. Active operation inspectors keep their existing dedicated route.
    if hud.is_some()
        && focus.dossier.subject.is_some()
        && (!focus.dossier.advanced() || focus.focus == InspectorFocus::Unit)
    {
        return;
    }
    if focus.focus == InspectorFocus::Formation
        && let Some(summary) = cache.summary.as_ref()
        && simulation
            .state()
            .oob()
            .formation(summary.formation)
            .is_some_and(|record| {
                policy
                    .as_ref()
                    .is_some_and(|policy| !policy.permits(record.faction()))
            })
    {
        if let Ok((_, mut current)) = text.single_mut() {
            current.set_if_neq(Text::new(
                "Formation details unavailable for this viewing policy.",
            ));
        }
        return;
    }
    let details = hud.is_none()
        && focus.ownership_details
        && focus.focus == InspectorFocus::Formation
        && !matches!(
            context,
            crate::toolbar::ToolbarContext::OffensivePlan
                | crate::toolbar::ToolbarContext::FrontLineObjective
                | crate::toolbar::ToolbarContext::FrontLineSelection
                | crate::toolbar::ToolbarContext::CombatSelection
        );
    let output = if details {
        if focus.focus == InspectorFocus::Formation {
            cache.summary.as_ref().map_or_else(|| "Select a formation".to_owned(), |summary|
                format!("OPERATIONAL OWNERSHIP | F10: back\n{} [{}]\n\nPhysically idle {}  Moving {}\nEngaged {}  Blocked {}\n{}\n\nAvailable means reusable by its current\noperational owner. Active manual orders\nremain absolute.", summary.label, summary.formation, summary.idle_units, summary.moving_units, summary.engaged_units, summary.blocked_units, summary.operational_summary))
        } else {
            selection.selected_unit().map_or_else(
                || "Select a combat unit".to_owned(),
                |id| ownership_inspector_text(simulation.state(), id),
            )
        }
    } else if context == crate::toolbar::ToolbarContext::FrontLineObjective {
        objective.as_deref().map_or_else(
            || "No frontline objective selected".into(),
            |tool| tool.inspector.clone(),
        )
    } else if context == crate::toolbar::ToolbarContext::OffensivePlan {
        offensive.as_deref().map_or_else(
            || "No objective selected".to_owned(),
            |tool| {
                if hud.is_some() {
                    if tool
                        .selected
                        .and_then(|id| simulation.state().offensive_plan(id))
                        .is_some_and(|plan| !simulation.can_command_faction(plan.faction))
                    {
                        return "Enemy operational details are unavailable.".into();
                    }
                    let retained = text.iter_mut().next().map(|(entity, _)| entity);
                    let stamp = (tool.selected, tool.revision, retained);
                    if offensive_text.stamp != Some(stamp) {
                        offensive_text.text = player_offensive_text(simulation.state(), tool);
                        offensive_text.stamp = Some(stamp);
                    }
                    offensive_text.text.clone()
                } else {
                    tool.inspector.clone()
                }
            },
        )
    } else if context == crate::toolbar::ToolbarContext::FrontLineSelection {
        let selected = front_line
            .as_deref()
            .and_then(crate::frontline::FrontLineToolState::selected_order);
        selected
            .and_then(|id| {
                simulation
                    .state()
                    .front_line_order(id)
                    .map(|order| (id, order))
            })
            .map_or_else(
                || "FRONTLINE INSPECTOR\n\nNo authoritative order selected".to_owned(),
                |(_, order)| {
                    if hud.is_none() {
                        return cached_front_line_inspector_text(
                            simulation.state(),
                            order,
                            front_line_projections.as_deref_mut(),
                            &invalidations,
                            front_line.as_deref().map_or(0, |tool| tool.revision()),
                            &mut front_line_cache,
                        );
                    }
                    if !simulation.can_command_faction(order.owning_faction()) {
                        return "Enemy operational details are unavailable.".into();
                    }
                    cached_front_line_inspector_text_with_mode(
                        simulation.state(),
                        order,
                        front_line_projections.as_deref_mut(),
                        &invalidations,
                        front_line.as_deref().map_or(0, |tool| tool.revision()),
                        &mut front_line_cache,
                        focus.dossier.advanced(),
                    )
                },
            )
    } else if context == crate::toolbar::ToolbarContext::CombatSelection {
        combat
            .as_deref()
            .and_then(|panel| panel.selected())
            .map_or_else(
                || "COMBAT INSPECTOR\n\nNo combat selected".to_owned(),
                |combat_id| format!("COMBAT INSPECTOR\n\nCombat {combat_id}\nOpen Battle details in the command dock for participants and progress."),
            )
    } else if focus.focus == InspectorFocus::Formation {
        cache.summary.as_ref().map_or_else(
            || "FORMATION INSPECTOR\n\nSelect a formation".to_owned(),
            |summary| {
                let private_details = simulation
                        .state()
                        .oob()
                        .formation(summary.formation)
                        .is_some_and(|record| simulation.can_command_faction(record.faction()));
                let state = simulation.state();
                let line = state.front_line_order_for_formation(summary.formation);
                let task = private_details.then(|| line.and_then(|line| state.objective_for_source(line.id()))).flatten()
                    .map(|objective| format!("Formation task | {} at ({}, {})\n{}\nOpen Front Line for task orders.",
                        match objective.objective.mode {
                            ech_sim::FrontLineObjectiveMode::Hold => "Hold",
                            ech_sim::FrontLineObjectiveMode::CaptureAndHold => "Capture and hold",
                        },
                        objective.objective.target.q(), objective.objective.target.r(),
                        crate::frontline_objective::objective_status(state, objective)));
                let mut text = formation_summary_text(summary, private_details, task.as_deref(), line.is_some());
                if private_details
                    && let Some(group) = simulation.state().battle_group_for_host(summary.formation)
                {
                    text.push_str(&format!("\n[BG] {} | {} owned loans\nManage battle group below; orders use this host.", group.name, group.loans.len()));
                }
                if private_details {
                    if simulation.strategic_country().is_some_and(|owner|state.command_formation_country(summary.formation)==Some(owner)) { text.push_str(&cache.personnel_text); }
                    let id = summary.formation;
                    if let Some(reserve) = reserve_inspector_text(
                        simulation.state(),
                        id,
                        &invalidations,
                        &mut reserve_cache,
                    ) {
                        text.push('\n');
                        text.push_str(reserve);
                    }
                    if let Some(s) = simulation.state().operational_summary(id) {
                        text.push_str(&format!(
                            "\nPower {} | ready {} | reserve {}\nFrontage {} | Critical {}",
                            s.power, s.ready_power, s.reserve_power, s.frontage, s.critical_gaps
                        ));
                    }
                }
                if hud.is_none() {
                    text.push_str(&crate::supply::formation_text(state, summary.formation, simulation.player_faction()));
                }
                text
            },
        )
    } else if let Some(id) = selection.selected_unit() {
        if let Some(unit) = simulation.unit(id) {
            let status = simulation.state().engagement_for_unit(id).map_or_else(
                || {
                    simulation.order(id).map_or("Idle".to_owned(), |order| {
                        order_status_label(order.status()).to_owned()
                    })
                },
                |combat_id| {
                    simulation.state().combat(combat_id).map_or_else(
                        || "Engaged".to_owned(),
                        |combat| {
                            format!(
                                "Engaged in {combat_id} at ({}, {})",
                                combat.target().q(),
                                combat.target().r()
                            )
                        },
                    )
                },
            );
            let commanded_formation = (unit.role() == ech_sim::UnitRole::Headquarters)
                .then(|| simulation.state().oob().hq_formation_for_unit(id))
                .flatten()
                .map_or_else(
                    || "None".to_owned(),
                    |formation| {
                        format!(
                            "{} [{}] {}",
                            formation.technical_label(),
                            formation.id(),
                            crate::military::symbol(formation.kind())
                        )
                    },
                );
            let attack_readiness = attack_readiness_text(
                &simulation,
                &selection,
                map_tool.as_deref().copied().unwrap_or_default(),
            );
            let hierarchy = crate::units::unit_hierarchy_text(unit, simulation.state());
            format!(
                "UNIT INSPECTOR | F10: ownership\n\n{} [{}]\nFaction: {:?}\nLocation: ({}, {})\nOrder: {status}\nStrength: {}/{}\nOrganisation: {}/{}\nDisposition: {:?}\nCommands: {commanded_formation}\n{hierarchy}\nAttack readiness: {attack_readiness}\nSelected units: {}\n{}",
                unit.technical_label(),
                id,
                unit.faction(),
                unit.position().q(),
                unit.position().r(),
                unit.strength().value(),
                unit.maximum_strength().value(),
                unit.organisation().value(),
                unit.maximum_organisation().value(),
                unit.disposition(),
                selection.units().len(),
                readiness_text(readiness.summary),
            )
        } else {
            "UNIT INSPECTOR\n\nSelected unit is unavailable".to_owned()
        }
    } else {
        "INSPECTOR\n\nSelect a unit or formation".to_owned()
    };
    if let Ok((_, mut current)) = text.single_mut()
        && current.as_str() != output
    {
        **current = output;
    }
}

fn toggle_ownership_details(
    keyboard: Option<Res<ButtonInput<KeyCode>>>,
    capture: Option<Res<crate::ui_theme::UiInputCapture>>,
    mut focus: ResMut<InspectorState>,
    mut hud: Option<ResMut<crate::hud::HudLayout>>,
) {
    if capture.is_some_and(|capture| capture.keyboard_focused()) {
        return;
    }
    if keyboard.is_some_and(|keys| keys.just_pressed(KeyCode::F10)) {
        if let Some(hud) = hud.as_deref_mut() {
            hud.toggle_ownership();
        } else {
            focus.ownership_details = !focus.ownership_details;
        }
    }
}

fn ownership_inspector_text(state: &ech_sim::GameState, unit: UnitId) -> String {
    let Some(d) = state.operational_unit_diagnostic(unit) else {
        return "Unit unavailable".to_owned();
    };
    let owner = d.owner.map_or("none".to_owned(), |id| id.to_string());
    let source = d.source.map_or("none".to_owned(), |id| id.to_string());
    let offensive = d.offensive.map_or("none".to_owned(), |id| id.to_string());
    let defence = d
        .defensive_response
        .map_or("none".to_owned(), |id| id.to_string());
    let fallback = d.fallback.map_or("none".to_owned(), |id| id.0.to_string());
    let task = d
        .temporary_task
        .map_or("none".to_owned(), |id| id.0.to_string());
    let ended = d
        .last_completed_task
        .map_or("none".to_owned(), |id| id.0.to_string());
    format!(
        "OPERATIONAL OWNERSHIP | F10: back\nUnit {unit} | {}\nOwner {owner} | source {source}\nOffensive {offensive} | Defence {defence}\nFallback {fallback} | task {task}\nRole: {} | {}\nLast ended task: {ended}\nNext: {}\nOrder reason: {}",
        d.physical,
        d.role,
        if d.hard { "active" } else { "waiting" },
        d.next,
        d.reason
    )
}

/// Development-only retained detail; the drawer controls its visibility and refresh stamp.
pub(crate) fn developer_inspector_text(
    state: &ech_sim::GameState,
    unit: Option<UnitId>,
    formation: Option<FormationId>,
) -> String {
    if let Some(unit) = unit {
        return state.unit_duty(unit).map_or_else(
            || "Selected unit unavailable".into(),
            |duty| {
                unit_inspector::section_text(
                    state,
                    unit,
                    &duty,
                    unit_inspector::Section::Details,
                    None,
                )
            },
        );
    }
    formation.and_then(|id| state.oob().formation(id)).map_or_else(|| "Select a unit or formation for ownership diagnostics.".into(), |record| {
        let summary = state.operational_summary(record.id());
        format!("OPERATIONAL OWNERSHIP\n{} [{}]\nAdministrative parent: {:?}\nEffective parent: {:?}\n{}", record.technical_label(), record.id(), record.administrative_parent(), state.oob().effective_parent(record.id(), state.clock().elapsed()).map(ech_sim::FormationRecord::id), summary.map_or_else(|| "Operational summary unavailable".into(), |summary| format!("{summary:?}")))
    })
}

/// Reads the selected line's committed state and retained inspector sectors.
/// Opening diagnostics never reconciles topology or runs an operational solver.
pub(crate) fn developer_frontline_text(world: &mut World) -> String {
    if !world.contains_resource::<FrontLineInspectorCache>() {
        return String::new();
    }
    world.resource_scope(|world, mut cache: Mut<FrontLineInspectorCache>| {
        let Some(state) = world
            .get_resource::<SimulationResource>()
            .map(SimulationResource::state)
        else {
            return String::new();
        };
        let Some(order) = world
            .get_resource::<crate::frontline::FrontLineToolState>()
            .and_then(crate::frontline::FrontLineToolState::selected_order)
            .and_then(|id| state.front_line_order(id))
        else {
            return String::new();
        };
        let empty = PresentationInvalidations::default();
        let invalidations = world
            .get_resource::<PresentationInvalidations>()
            .unwrap_or(&empty);
        let revision = world
            .get_resource::<crate::frontline::FrontLineToolState>()
            .map_or(0, |tool| tool.revision());
        cached_front_line_inspector_text(state, order, None, invalidations, revision, &mut cache)
    })
}

fn player_offensive_text(
    state: &ech_sim::GameState,
    tool: &crate::offensive::OffensiveTool,
) -> String {
    if tool.drawing {
        return tool
            .inspector
            .lines()
            .filter(|line| !line.starts_with("Source frontline:"))
            .collect::<Vec<_>>()
            .join("\n");
    }
    let Some(plan) = tool.selected.and_then(|id| state.offensive_plan(id)) else {
        return "No offensive objective selected".into();
    };
    let owner = state.oob().formation(plan.owner).map_or(
        "Unavailable formation",
        ech_sim::FormationRecord::technical_label,
    );
    let Some(progress) = state.operational_progress(plan.id) else {
        return "Offensive assessment unavailable.".into();
    };
    let mut text = format!(
        "OFFENSIVE | {}\n{owner}\n{}\nObjective   {} / {} hexes held\nPosture   {:?}\nEnemy handling   {}\nHold {} / Attack {} / Support {}\nReserve policy   {}",
        crate::offensive::plan_phase(state, plan),
        crate::offensive::progress_text(state, plan, &progress),
        progress.held,
        progress.objectives,
        plan.execution.posture,
        crate::offensive::enemy_handling_label(plan.enemy_handling),
        progress.holding,
        progress.attack,
        progress.support,
        crate::offensive::reserve_policy_label(plan.execution.reserve_policy),
    );
    if let Some(reason) = plan.execution.suspended {
        text.push_str(&format!(
            "\nSUSPENDED: {}",
            crate::offensive::block_reason_text(reason)
        ));
    }
    if let Some(reason) = plan.execution.reorganisation.reason {
        text.push_str(match reason {
            ech_sim::CulminationReason::InsufficientReadyPower => {
                "\nRecovering: insufficient ready combat power"
            }
            ech_sim::CulminationReason::FailedContactRequiresReactivation => {
                "\nFailed contact: explicit reactivation required"
            }
            ech_sim::CulminationReason::FrontageSafety => {
                "\nHolding gains while Critical frontage is repaired"
            }
        });
    }
    if plan.execution.safety.critical_deficit > 0 {
        text.push_str(&format!(
            "\nWARNING: {} Critical frontage gaps constrain the offensive",
            plan.execution.safety.critical_deficit
        ));
    }
    if let Some(ech_sim::OffensivePlanStatus::Blocked(reason)) =
        state.offensive_plan_status(plan.id)
    {
        text.push_str(&format!(
            "\nBLOCKED: {}",
            crate::offensive::block_reason_text(reason)
        ));
    }
    for line in tool
        .inspector
        .lines()
        .filter(|line| line.starts_with("Command: "))
    {
        text.push('\n');
        text.push_str(line);
    }
    text.push_str("\nDetails opens retained Hold, breach and reserve observations in Developer.");
    text
}

fn player_front_line_text(
    state: &ech_sim::GameState,
    order: &ech_sim::FrontLineOrder,
    effective: Option<&ech_sim::EffectiveFrontLineResult>,
) -> String {
    let owner = state.oob().formation(order.commanding_formation()).map_or(
        "Unavailable formation",
        ech_sim::FormationRecord::technical_label,
    );
    let phase = if order.is_active() {
        "Active"
    } else {
        "Inactive"
    };
    let mut text = format!("FRONTLINE | {phase}\n{owner}");
    let Some(effective) = effective else {
        text.push_str("\nPENDING: awaiting frontline reconciliation\nCoverage and sectors become available after the next simulation tick.");
        return text;
    };
    match effective {
        ech_sim::EffectiveFrontLineResult::Resolved { .. } => {
            text.push_str("\nEffective frontline: current")
        }
        ech_sim::EffectiveFrontLineResult::Unresolved { reason, .. } => {
            text.push_str(&format!(
                "\nUNRESOLVED: {}",
                crate::frontline::unresolved_reason_text(*reason)
            ));
        }
    }
    let scopes = state.frontage_responsibilities(order.id());
    if scopes.len() > 1 {
        text.push_str("\n[ / ] focus a boundary · amber marks closed contacts");
        for scope in scopes.iter().take(5) {
            text.push_str(&format!(
                "\n{} · {} edges · {}",
                dossier::component_name(scope.kind),
                scope.edges,
                scope.reason
            ));
        }
    }
    if state.army_delegation(order.id()).is_some() {
        for (label, detail) in dossier::delegated_rows(state, order.id()) {
            text.push_str(&format!("\n\n{label}\n{detail}"));
        }
        text.push_str("\n\nUse Edit or Delete in the command dock.");
        return text;
    }
    if let Some(actual) = state
        .physical_frontage_observation(order.id())
        .filter(|p| p.resolved)
    {
        text.push('\n');
        text.push_str(&crate::frontline::army_sectors::physical_summary(&actual));
    }
    if let Some(coverage) = state.front_line_coverage_for_effective(order.id(), effective) {
        text.push_str(&format!(
            "\nCoverage: staffing {}\nFrontage: {} hexes | Assigned {} / Usable {} / Aligned {}",
            coverage
                .level()
                .map_or("Unresolved", crate::frontline::coverage_level_label),
            coverage.frontage_hex_count(),
            coverage.assigned_unit_count(),
            coverage.usable_unit_count(),
            coverage.aligned_unit_count()
        ));
    }
    if let Some(topology) = state.last_committed_frontage_presentation(order.id()) {
        let uncovered = topology
            .components
            .iter()
            .filter(|c| !topology.responsibilities.values().any(|id| *id == c.id))
            .count();
        text.push_str(&format!(
            "\nComponents: {} | [ / ] inspect",
            topology.components.len()
        ));
        if uncovered > 0 {
            text.push_str(&format!(
                "\nWARNING: {uncovered} components have no assigned Battalions"
            ));
        }
        if state.committed_frontage_topology(order.id()).is_none() {
            text.push_str("\nPENDING: replacement geometry is being reconciled");
        }
    }
    if let Some(defence) = state.defensive_operation(order.id()) {
        text.push_str(&format!(
            "\n\nDefence   {:?}  ·  {} reserve\n{} responses  ·  Counterattacks {}{}",
            defence.intent.posture,
            crate::offensive::reserve_policy_label(defence.intent.reserve_policy),
            defence.responses.len(),
            if defence.intent.counterattacks {
                "allowed"
            } else {
                "disabled"
            },
            if defence.suspended {
                " | SUSPENDED"
            } else {
                ""
            }
        ));
    } else {
        text.push_str("\nF5 Enable defensive operations");
    }
    text.push_str("\n\nUse Edit or Delete in the command dock.");
    text
}

fn cached_front_line_inspector_text(
    state: &ech_sim::GameState,
    order: &ech_sim::FrontLineOrder,
    projections: Option<&mut crate::frontline::EffectiveFrontLineCache>,
    invalidations: &PresentationInvalidations,
    selection_revision: u64,
    cache: &mut FrontLineInspectorCache,
) -> String {
    cached_front_line_inspector_text_with_mode(
        state,
        order,
        projections,
        invalidations,
        selection_revision,
        cache,
        true,
    )
}

fn cached_front_line_inspector_text_with_mode(
    state: &ech_sim::GameState,
    order: &ech_sim::FrontLineOrder,
    projections: Option<&mut crate::frontline::EffectiveFrontLineCache>,
    invalidations: &PresentationInvalidations,
    selection_revision: u64,
    cache: &mut FrontLineInspectorCache,
    diagnostics: bool,
) -> String {
    let stamp = FrontLineInspectorStamp {
        order_id: order.id(),
        selection_revision,
        order_revision: order.revision(),
        participation_revision: order.participation_revision(),
        projection_revision: state.front_line_projection_revision(order.id()),
        effective_generation: state
            .committed_effective_front_line_result(order.id())
            .and_then(|_| state.front_line_effective_generation(order.id())),
        deployment_revision: order.deployment().revision(),
        operational_membership_revision: state.operational_membership_revision(),
        manoeuvre_roster_revision: state.manoeuvre_roster_revision(),
        defensive_revision: state.defensive_operation(order.id()).map(|d| d.revision),
    };
    let physical_changed = cache.physical.changed(state, invalidations);
    let relevant_unit_changed = invalidations
        .changed_units()
        .iter()
        .any(|id| cache.assigned_ids.binary_search(id).is_ok());
    let delegated = || {
        state
            .army_delegation(order.id())
            .into_iter()
            .flat_map(|d| d.children.values().copied())
            .map(|id| (id, crate::frontline::army_sectors::source_stamp(state, id)))
    };
    if cache.stamp != Some(stamp)
        || relevant_unit_changed
        || physical_changed
        || !delegated().eq(cache.delegated.iter().copied())
        || (diagnostics && cache.raw_stamp != Some(stamp))
    {
        cache.delegated.clear();
        cache.delegated.extend(delegated());
        cache.physical.refresh(state, [order.id()]);
        let effective = projections.map_or_else(
            || {
                state
                    .committed_effective_front_line_result(order.id())
                    .cloned()
            },
            |projections| projections.result(state, order.id()),
        );
        if let Some(effective) = effective {
            if diagnostics {
                let sector_text = cached_front_line_sector_text(state, order, &effective, cache);
                cache.output = front_line_inspector_text_with_sector_text(
                    state,
                    order,
                    &effective,
                    sector_text.as_deref(),
                );
            }
            cache.player_output = player_front_line_text(state, order, Some(&effective));
            cache.assigned_ids = order.deployment().unit_ids().to_vec();
        } else {
            if diagnostics {
                let owner = state
                    .oob()
                    .formation(order.commanding_formation())
                    .map_or("Unavailable", ech_sim::FormationRecord::technical_label);
                cache.output = format!(
                    "FRONTLINE INSPECTOR\nOwner: {owner} [{}] | Reference intent: {} edges\nPENDING: awaiting frontline reconciliation\nEffective coverage and sectors are unavailable until the next simulation tick.",
                    order.commanding_formation(),
                    order.reference_edges().len()
                );
            }
            cache.player_output = player_front_line_text(state, order, None);
            cache.assigned_ids.clear();
            cache.sector_stamp = None;
            cache.sector_text = None;
        }
        cache.assigned_ids.sort_unstable();
        cache.stamp = Some(stamp);
        cache.raw_stamp = diagnostics.then_some(stamp);
        #[cfg(test)]
        {
            cache.rebuild_count = cache.rebuild_count.saturating_add(1);
        }
    }
    if !diagnostics {
        return cache.player_output.clone();
    }
    if let Some(defence) = state.defensive_operation(order.id()) {
        let summary = cache.output.lines().take(7).collect::<Vec<_>>().join("\n");
        let threat = defence
            .threats
            .values()
            .max_by_key(|t| (t.severity, t.enemy_power));
        let threat_text = threat.map_or_else(
            || "Quiet".to_owned(),
            |t| {
                format!(
                    "{:?} {:?} | power {}/{} | component {}",
                    t.severity, t.kind, t.friendly_power, t.enemy_power, t.component
                )
            },
        );
        format!(
            "{summary}\nDefence: {:?} | reserve {:?} | counterattack {}\nReserve power {}/{} | {} responses{}\n{threat_text}\nCounterattack: {:?}\nF5 Defence off | F6 Posture | F7 Reserve | F8 Counterattack",
            defence.intent.posture,
            defence.intent.reserve_policy,
            if defence.intent.counterattacks {
                "allowed"
            } else {
                "disabled"
            },
            defence.reserve_available_power,
            defence.reserve_target_power,
            defence.responses.len(),
            if defence.suspended {
                " | SUSPENDED"
            } else {
                ""
            },
            defence.counterattack_reason
        )
    } else {
        format!("{}\nF5 Enable defensive operations", cache.output)
    }
}

#[cfg(test)]
fn front_line_inspector_text(
    state: &ech_sim::GameState,
    order: &ech_sim::FrontLineOrder,
    effective: &ech_sim::EffectiveFrontLineResult,
) -> String {
    let sector_text = derive_front_line_sector_text(state, order.id(), effective);
    front_line_inspector_text_with_sector_text(state, order, effective, sector_text.as_deref())
}

fn cached_front_line_sector_text(
    state: &ech_sim::GameState,
    order: &ech_sim::FrontLineOrder,
    effective: &ech_sim::EffectiveFrontLineResult,
    cache: &mut FrontLineInspectorCache,
) -> Option<String> {
    let stamp = FrontLineSectorInspectorStamp {
        order_id: order.id(),
        order_revision: order.revision(),
        participation_revision: order.participation_revision(),
        projection_revision: state.front_line_projection_revision(order.id()),
        effective_generation: state.front_line_effective_generation(order.id()),
        projection_policy_version: order.sector_intent().projection_policy_version(),
        roster_signature: state.front_line_subordinate_roster_signature(order.id()),
    };
    if cache.sector_stamp.as_ref() != Some(&stamp) {
        cache.sector_text = derive_front_line_sector_text(state, order.id(), effective);
        cache.sector_stamp = Some(stamp);
        #[cfg(test)]
        {
            cache.sector_rebuild_count = cache.sector_rebuild_count.saturating_add(1);
        }
    }
    cache.sector_text.clone()
}

#[allow(clippy::type_complexity)]
fn update_inspector_layout(
    focus: Option<Res<InspectorState>>,
    toolbar: Option<Res<crate::toolbar::ToolbarState>>,
    hud: Option<Res<crate::hud::HudLayout>>,
    mut text: Query<&mut Node, With<InspectorViewport>>,
    mut body: Query<&mut Node, (With<InspectorBody>, Without<InspectorViewport>)>,
    mut outer_scroll: Query<
        &mut ScrollPosition,
        (With<InspectorPanel>, Without<InspectorViewport>),
    >,
    mut decorations: Query<
        &mut Visibility,
        Or<(
            With<PortraitPlaceholder>,
            With<InspectorReadinessDecoration>,
        )>,
    >,
) {
    let offensive = toolbar.as_deref().is_some_and(|toolbar| {
        matches!(
            toolbar.context(),
            crate::toolbar::ToolbarContext::OffensivePlan
                | crate::toolbar::ToolbarContext::FrontLineObjective
        )
    });
    let unit_view = unit_inspector::is_unit_view(focus.as_deref(), toolbar.as_deref());
    let local_view = focus
        .as_deref()
        .is_some_and(|f| f.focus == InspectorFocus::Local);
    let formation_view = focus
        .as_deref()
        .is_some_and(|f| f.focus == InspectorFocus::Formation);
    let ownership = focus
        .is_some_and(|f| f.ownership_details && f.focus == InspectorFocus::Formation)
        && toolbar.as_deref().is_none_or(|t| {
            !matches!(
                t.context(),
                crate::toolbar::ToolbarContext::OffensivePlan
                    | crate::toolbar::ToolbarContext::FrontLineObjective
                    | crate::toolbar::ToolbarContext::FrontLineSelection
                    | crate::toolbar::ToolbarContext::CombatSelection
            )
        });
    let expanded = offensive || ownership || unit_view || local_view;
    let dock_rect = hud
        .as_deref()
        .and_then(|hud| hud.rect(crate::hud::HudPanel::Inspector));
    let body_height = dock_rect.map_or(INSPECTOR_HEIGHT, |rect| {
        rect.height().max(MIN_INSPECTOR_BODY_HEIGHT)
    });
    let body_width = dock_rect.map_or(INSPECTOR_WIDTH, |rect| rect.width());
    if let Some(rect) = dock_rect
        && let Ok(mut scroll) = outer_scroll.single_mut()
    {
        let maximum = (body_height - rect.height()).max(0.0);
        let value = scroll.y.clamp(0.0, maximum);
        if scroll.y != value {
            scroll.y = value;
        }
    }
    if let Ok(mut node) = body.single_mut() {
        if node.width != px(body_width) {
            node.width = px(body_width);
        }
        if node.height != px(body_height) {
            node.height = px(body_height);
        }
    }
    if let Ok(mut node) = text.single_mut() {
        let (left, width, height) = if let Some(rect) = dock_rect {
            (
                10.0,
                rect.width() - 20.0,
                (body_height
                    - if unit_view || local_view {
                        144.0
                    } else if formation_view {
                        70.0
                    } else {
                        40.0
                    })
                .max(40.0),
            )
        } else if unit_view || local_view {
            (10.0, INSPECTOR_WIDTH - 20.0, 216.0)
        } else if expanded {
            (10.0, INSPECTOR_WIDTH - 20.0, 310.0)
        } else {
            (76.0, INSPECTOR_WIDTH - 86.0, 245.0)
        };
        let top = if dock_rect.is_some() {
            if unit_view || local_view { 61.0 } else { 30.0 }
        } else if unit_view || local_view {
            40.0
        } else {
            9.0
        };
        if node.top != px(top) {
            node.top = px(top);
        }
        if node.left != px(left) {
            node.left = px(left);
        }
        if node.width != px(width) {
            node.width = px(width);
        }
        if node.max_height != px(height) {
            node.max_height = px(height);
            node.height = px(height);
        }
    }
    for mut visibility in &mut decorations {
        visibility.set_if_neq(if expanded || dock_rect.is_some() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
}

#[allow(clippy::type_complexity)]
fn scroll_inspector(
    wheel: Option<Res<bevy::input::mouse::AccumulatedMouseScroll>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    hud: Option<Res<crate::hud::HudLayout>>,
    mut viewports: Query<
        (&ComputedNode, &UiGlobalTransform, &mut ScrollPosition),
        With<InspectorViewport>,
    >,
    mut outer: Query<
        (&ComputedNode, &UiGlobalTransform, &mut ScrollPosition),
        (With<InspectorPanel>, Without<InspectorViewport>),
    >,
) {
    if hud
        .as_deref()
        .is_some_and(|hud| !hud.visible(crate::hud::HudPanel::Inspector))
    {
        return;
    }
    let Some(wheel) = wheel.filter(|wheel| wheel.delta.y != 0.0) else {
        return;
    };
    let Some(cursor) = windows
        .single()
        .ok()
        .and_then(Window::physical_cursor_position)
    else {
        return;
    };
    let step = match wheel.unit {
        bevy::input::mouse::MouseScrollUnit::Line => 36.0,
        bevy::input::mouse::MouseScrollUnit::Pixel => 1.0,
    };
    let delta = -wheel.delta.y * step;
    let short_rect = hud
        .as_deref()
        .and_then(|hud| hud.rect(crate::hud::HudPanel::Inspector))
        .filter(|rect| rect.height() < MIN_INSPECTOR_BODY_HEIGHT);
    if let Some(rect) = short_rect {
        let Ok((computed, transform, mut scroll)) = outer.single_mut() else {
            return;
        };
        if !computed.contains_point(*transform, cursor) {
            return;
        }
        // The short outer clip must still expose long command/condition text.
        // Scroll the inner viewport first when it can consume this direction;
        // its edges and the header/footer then scroll the whole retained body.
        for (computed, transform, mut inner) in &mut viewports {
            let max = ((computed.content_size().y - computed.size().y)
                * computed.inverse_scale_factor())
            .max(0.0);
            let next = (inner.y + delta).clamp(0.0, max);
            if computed.contains_point(*transform, cursor) && next != inner.y {
                inner.y = next;
                return;
            }
        }
        scroll.y = (scroll.y + delta).clamp(0.0, MIN_INSPECTOR_BODY_HEIGHT - rect.height());
        return;
    }
    for (computed, transform, mut scroll) in &mut viewports {
        if computed.contains_point(*transform, cursor) {
            let max = ((computed.content_size().y - computed.size().y)
                * computed.inverse_scale_factor())
            .max(0.0);
            scroll.0.y = (scroll.0.y + delta).clamp(0.0, max);
        }
    }
}

fn derive_front_line_sector_text(
    state: &ech_sim::GameState,
    order_id: ech_sim::FrontLineOrderId,
    effective: &ech_sim::EffectiveFrontLineResult,
) -> Option<String> {
    let order = state.front_line_order(order_id)?;
    let eligible = state.front_line_eligible_subordinates(order_id);
    let partition =
        state.front_line_subordinate_sector_partition_for_effective(order_id, effective);

    if eligible.is_empty() {
        return match partition {
            Some(Ok(partition)) => Some(
                partition
                    .sectors()
                    .iter()
                    .copied()
                    .map(|sector| sector_inspector_row(state, sector, "assigned"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            Some(Err(reason)) => Some(format!("Unavailable ({reason:?})")),
            None => None,
        };
    }

    let resolved_partition = partition.as_ref().and_then(|result| result.as_ref().ok());
    let mut rows = eligible
        .into_iter()
        .map(|formation| {
            let label = state
                .oob()
                .formation(formation)
                .map_or("unavailable", ech_sim::FormationRecord::technical_label);
            if !order.participating_formations().contains(&formation) {
                return format!("- {label} [{formation}]: unassigned");
            }
            resolved_partition
                .and_then(|partition| {
                    partition
                        .sectors()
                        .iter()
                        .copied()
                        .find(|sector| sector.direct_subordinate() == formation)
                })
                .map_or_else(
                    || format!("- {label} [{formation}]: assigned, sector unavailable"),
                    |sector| sector_inspector_row(state, sector, "assigned"),
                )
        })
        .collect::<Vec<_>>();
    if let Some(Err(reason)) = partition {
        rows.insert(0, format!("Sector partition unavailable ({reason:?})"));
    }
    Some(rows.join("\n"))
}

fn sector_inspector_row(
    state: &ech_sim::GameState,
    sector: ech_sim::FrontLineSubordinateSector,
    participation: &str,
) -> String {
    let label = state
        .oob()
        .formation(sector.direct_subordinate())
        .map_or("unavailable", ech_sim::FormationRecord::technical_label);
    let responsibility = if sector.is_reserve() {
        "reserve".to_owned()
    } else {
        format!("{} frontage hexes", sector.frontage_len())
    };
    format!(
        "- {} [{}]: {participation}, {} manoeuvre, {responsibility}",
        label,
        sector.direct_subordinate(),
        sector.manoeuvre_battalion_count(),
    )
}

fn front_line_topology_text(
    state: &ech_sim::GameState,
    order_id: ech_sim::FrontLineOrderId,
) -> String {
    let Some(topology) = state.last_committed_frontage_presentation(order_id) else {
        return "Topology pending".to_owned();
    };
    let pending = state.committed_frontage_topology(order_id).is_none();
    let mut rows = vec![format!(
        "Components: {} | Generation {}{} | [ / ] highlight",
        topology.components.len(),
        topology.generation,
        if pending {
            " (replacement pending)"
        } else {
            ""
        }
    )];
    for component in topology.components.iter().take(4) {
        let role = if Some(component.id) == topology.primary {
            "Main".to_owned()
        } else if component.boundary_anchors.iter().all(Option::is_some) {
            "Boundary containment".to_owned()
        } else {
            match component.interior {
                Some(ech_sim::FrontComponentInterior::Controlled(faction)) => {
                    if state
                        .front_line_order(order_id)
                        .is_some_and(|o| o.owning_faction() == faction)
                    {
                        "Friendly interior".to_owned()
                    } else {
                        "Hostile interior".to_owned()
                    }
                }
                Some(ech_sim::FrontComponentInterior::Neutral) => "Neutral interior".to_owned(),
                Some(ech_sim::FrontComponentInterior::Mixed) => "Mixed interior".to_owned(),
                None => "Contact".to_owned(),
            }
        };
        let count = topology
            .responsibilities
            .values()
            .filter(|id| **id == component.id)
            .count();
        rows.push(format!(
            "#{} {:?} | {role} | {} edges | {count} Bn{}",
            component.id.value(),
            component.kind,
            component.edges.len(),
            if count == 0 { " UNCOVERED" } else { "" }
        ));
    }
    if topology.components.len() > 4 {
        rows.push(format!(
            "+{} components (cycle to inspect)",
            topology.components.len() - 4
        ));
    }
    rows.join("\n")
}

fn front_line_inspector_text_with_sector_text(
    state: &ech_sim::GameState,
    order: &ech_sim::FrontLineOrder,
    effective: &ech_sim::EffectiveFrontLineResult,
    sector_text: Option<&str>,
) -> String {
    if let Some(delegation) = state.army_delegation(order.id()) {
        let summary = state.operational_summary(delegation.army);
        return format!(
            "Army frontage {} | Formation {}\nDelegated to {} Corps\nCoverageGap {} | Critical {}\nCorps own combat-unit execution.\nSelect Army/Corps for responsibility spans.",
            order.id(),
            delegation.army,
            delegation.children.len(),
            summary.map_or(0, |s| s.coverage_gaps),
            summary.map_or(0, |s| s.critical_gaps)
        );
    }
    let topology_text = front_line_topology_text(state, order.id());
    let effective_status = match effective {
        ech_sim::EffectiveFrontLineResult::Resolved { edges, .. } => {
            format!("Resolved ({} current boundary edges)", edges.len())
        }
        ech_sim::EffectiveFrontLineResult::Unresolved { reason, .. } => format!(
            "Unresolved ({})",
            crate::frontline::unresolved_reason_text(*reason)
        ),
    };
    let coverage = state.front_line_coverage_for_effective(order.id(), effective);
    let coverage_text = coverage.as_ref().map_or_else(
        || "Unresolved".to_owned(),
        |coverage| {
            coverage.level().map_or_else(
                || "Unresolved".to_owned(),
                |level| crate::frontline::coverage_level_label(level).to_owned(),
            )
        },
    );
    let deployments = state.front_line_deployment_units(order.id());
    let deployment_status = if order.deployment().is_unresolved()
        || matches!(
            effective,
            ech_sim::EffectiveFrontLineResult::Unresolved { .. }
        ) {
        "Unresolved"
    } else if order.deployment().unit_ids().is_empty() {
        "No deployment"
    } else if deployments.iter().all(|deployment| {
        matches!(
            deployment.status(),
            ech_sim::FrontLineUnitDeploymentStatus::Aligned
                | ech_sim::FrontLineUnitDeploymentStatus::Engaged
        )
    }) {
        "Current"
    } else {
        "Stale"
    };
    let coverage_counts = coverage.map_or_else(
        || "Frontage: -- | Assigned: -- | Usable: -- | Aligned: --".to_owned(),
        |coverage| {
            format!(
                "Frontage: {} hexes | Assigned: {} | Usable: {} | Aligned: {}",
                coverage.frontage_hex_count(),
                coverage.assigned_unit_count(),
                coverage.usable_unit_count(),
                coverage.aligned_unit_count(),
            )
        },
    );
    let active_status = if order.is_active() {
        "Active"
    } else {
        "Inactive"
    };
    let owner = state.oob().formation(order.commanding_formation());
    let owner_label = owner.map_or("Unavailable", ech_sim::FormationRecord::technical_label);
    let owner_kind = owner.map_or("Unknown", |record| {
        crate::frontline::formation_kind_label(record.kind())
    });
    if let Some(sector_text) = sector_text {
        let mut assigned_summary = deployments
            .iter()
            .take(6)
            .map(|deployment| deployment.unit_id().to_string())
            .collect::<Vec<_>>()
            .join(", ");
        if deployments.len() > 6 {
            assigned_summary.push_str(&format!(", +{} more", deployments.len() - 6));
        }
        if assigned_summary.is_empty() {
            assigned_summary.push_str("None");
        }
        return format!(
            "FRONTLINE INSPECTOR\nOrder {} | Owner: {owner_label} [{}] | {owner_kind} | {}\nState: {active_status} | Reference intent: {} edges | Effective geometry: {effective_status}\n{topology_text}\nCoverage: {coverage_text} | {coverage_counts}\nDeployment: {deployment_status} (revision {}) | Created tick {}\nCorps participation / derived sectors:\n{sector_text}\nAssigned units: {assigned_summary}\nReference changes only through Edit. Use Edit or Delete.",
            order.technical_label().unwrap_or("unlabelled"),
            order.commanding_formation(),
            order.owning_faction(),
            order.reference_edges().len(),
            order.deployment().revision(),
            order.created_at().value(),
        );
    }
    let mut assigned_rows = deployments
        .iter()
        .take(10)
        .map(|deployment| {
            let unit = state.unit(deployment.unit_id());
            let label = unit.map_or("unavailable", ech_sim::Unit::technical_label);
            let location = unit.map_or_else(
                || "off-map".to_owned(),
                |unit| format!("({}, {})", unit.position().q(), unit.position().r()),
            );
            let target = deployment.assigned_target().map_or_else(
                || "-- (no current target)".to_owned(),
                |target| format!("({}, {})", target.q(), target.r()),
            );
            format!(
                "\n- {} [{}]: {} at {} -> {}",
                label,
                deployment.unit_id(),
                crate::frontline::deployment_unit_status_label(deployment.status()),
                location,
                target,
            )
        })
        .collect::<String>();
    if deployments.len() > 10 {
        assigned_rows.push_str(&format!("\n- ... and {} more", deployments.len() - 10));
    }
    if assigned_rows.is_empty() {
        assigned_rows.push_str("\n- None");
    }
    format!(
        "FRONTLINE INSPECTOR\n\nOrder {}\nFormation: {}\nFaction: {}\nState: {active_status}\nReference intent: {} edges\nEffective geometry: {effective_status}\n{topology_text}\nCoverage: {coverage_text}\n{coverage_counts}\nDeployment: {deployment_status} (revision {})\nCreated: tick {}\n\nAssigned units:{assigned_rows}\n\nReference geometry changes only through Edit. Use Edit or Delete in the command bar.",
        order.technical_label().unwrap_or("unlabelled"),
        order.commanding_formation(),
        order.owning_faction(),
        order.reference_edges().len(),
        order.deployment().revision(),
        order.created_at().value(),
    )
}

fn update_inspector_bars(
    focus: Res<InspectorState>,
    cache: Res<FormationSummaryCache>,
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    toolbar: Option<Res<crate::toolbar::ToolbarState>>,
    mut strength: Query<
        &mut Node,
        (
            With<InspectorStrengthFill>,
            Without<InspectorOrganisationFill>,
        ),
    >,
    mut organisation: Query<
        &mut Node,
        (
            With<InspectorOrganisationFill>,
            Without<InspectorStrengthFill>,
        ),
    >,
) {
    let context = toolbar
        .as_deref()
        .map_or(crate::toolbar::ToolbarContext::Hidden, |state| {
            state.context()
        });
    let (strength_bps, organisation_bps) = if matches!(
        context,
        crate::toolbar::ToolbarContext::OffensivePlan
            | crate::toolbar::ToolbarContext::FrontLineObjective
            | crate::toolbar::ToolbarContext::FrontLineSelection
            | crate::toolbar::ToolbarContext::CombatSelection
            | crate::toolbar::ToolbarContext::Hidden
    ) {
        (0, 0)
    } else if focus.focus == InspectorFocus::Formation {
        cache.summary.as_ref().map_or((0, 0), |summary| {
            (
                summary.readiness.personnel_strength_bps,
                summary.readiness.organisation_bps,
            )
        })
    } else {
        selection
            .selected_unit()
            .and_then(|id| simulation.unit(id))
            .map_or((0, 0), |unit| {
                (
                    ratio_basis_points(unit.strength().value(), unit.maximum_strength().value()),
                    ratio_basis_points(
                        unit.organisation().value(),
                        unit.maximum_organisation().value(),
                    ),
                )
            })
    };
    if let Ok(mut node) = strength.single_mut()
        && node.width != percent(f32::from(strength_bps) / 100.0)
    {
        node.width = percent(f32::from(strength_bps) / 100.0);
    }
    if let Ok(mut node) = organisation.single_mut()
        && node.width != percent(f32::from(organisation_bps) / 100.0)
    {
        node.width = percent(f32::from(organisation_bps) / 100.0);
    }
}

fn ratio_basis_points(current: u16, maximum: u16) -> u16 {
    if maximum == 0 {
        return 0;
    }
    (u32::from(current)
        .saturating_mul(10_000)
        .saturating_div(u32::from(maximum))
        .min(10_000)) as u16
}

fn attack_readiness_text(
    simulation: &SimulationResource,
    selection: &MapSelection,
    map_tool: crate::toolbar::ActiveMapTool,
) -> String {
    let attack_mode = map_tool_owns_attack(map_tool);
    let target = attack_mode.then(|| selection.hovered()).flatten();
    let Some(target) = target else {
        return selection.selected_unit().map_or_else(
            || "No unit selected".to_owned(),
            |unit_id| {
                simulation.state().attack_readiness(unit_id).map_or_else(
                    attack_rejection_text,
                    |()| {
                        if attack_mode {
                            "Ready; hover a hostile target for validation".to_owned()
                        } else {
                            "Ready; choose Attack to validate a target".to_owned()
                        }
                    },
                )
            },
        );
    };
    let ids = selection.units().iter().collect::<Vec<_>>();
    let results = simulation.state().attack_eligibilities(&ids, target);
    let accepted = results.iter().filter(|(_, result)| result.is_ok()).count();
    if results.len() == 1 {
        return results[0]
            .1
            .map_or_else(attack_rejection_text, |_| "Ready".to_owned());
    }
    let mut routed = 0;
    let mut non_adjacent = 0;
    let mut other = 0;
    for (_, result) in &results {
        match result {
            Err(AttackUnitFailureReason::Routed { .. }) => routed += 1,
            Err(AttackUnitFailureReason::NotAdjacent) => non_adjacent += 1,
            Err(_) => other += 1,
            Ok(_) => {}
        }
    }
    format!(
        "{accepted} ready; {routed} routed; {non_adjacent} non-adjacent; {other} other rejected"
    )
}

pub(crate) fn attack_rejection_text(reason: AttackUnitFailureReason) -> String {
    match reason {
        AttackUnitFailureReason::UnknownUnit => "Cannot attack: Unknown unit".to_owned(),
        AttackUnitFailureReason::WrongFaction | AttackUnitFailureReason::AuthorityRejected => {
            "Cannot attack: Wrong faction or authority".to_owned()
        }
        AttackUnitFailureReason::NoOperationalWeapons => {
            "Cannot attack without operational weapons".to_owned()
        }
        AttackUnitFailureReason::NonCombatUnit => "Cannot attack: Non-combat unit".to_owned(),
        AttackUnitFailureReason::Defeated => "Cannot attack: Defeated".to_owned(),
        AttackUnitFailureReason::Routed { .. } => "Cannot attack: Routed".to_owned(),
        AttackUnitFailureReason::InsufficientOrganisation { current, required } => format!(
            "Cannot attack: Organisation {}/{} required",
            current.value(),
            required.value()
        ),
        AttackUnitFailureReason::AlreadyEngaged { combat_id } => {
            format!("Cannot attack: Already engaged in Combat {combat_id}")
        }
        AttackUnitFailureReason::IncompatibleTargetCombat { combat_id } => {
            format!("Cannot attack: Incompatible Combat {combat_id}")
        }
        AttackUnitFailureReason::NotAdjacent => "Cannot attack: Not adjacent".to_owned(),
        AttackUnitFailureReason::InvalidOrigin | AttackUnitFailureReason::InvalidTarget => {
            "Cannot attack: Invalid target".to_owned()
        }
        AttackUnitFailureReason::EmptyTarget => "Cannot attack: Empty target".to_owned(),
        AttackUnitFailureReason::FriendlyTarget => "Cannot attack: Friendly target".to_owned(),
        AttackUnitFailureReason::NoHostileCombatParticipant => {
            "Cannot attack: No hostile combat participant".to_owned()
        }
        AttackUnitFailureReason::ParticipationCapacityUnavailable => {
            "Cannot attack: Participation capacity unavailable".to_owned()
        }
    }
}

fn formation_summary_text(
    summary: &FormationSummary,
    private_details: bool,
    task: Option<&str>,
    owns_line: bool,
) -> String {
    let admin = summary
        .administrative_parent
        .as_deref()
        .unwrap_or("Independent root");
    let attachment = summary
        .operational_parent
        .as_deref()
        .unwrap_or("No separate operational assignment");
    let hq = summary.hq.map_or_else(
        || "Unavailable: no on-map command host".to_owned(),
        |(_, coordinate, status)| {
            format!(
                "({}, {}) - {}",
                coordinate.q(),
                coordinate.r(),
                status.map_or("Holding", order_status_label)
            )
        },
    );
    let host = summary.command_host.as_deref().unwrap_or("No command host");
    let routed = summary.readiness.routed_count;
    let defeated = summary.readiness.defeated_count;
    let condition = if summary.readiness.maximum_personnel == 0 {
        "Strength unavailable | Organisation unavailable".to_owned()
    } else {
        format!(
            "Strength {}% | Organisation {}%",
            summary.readiness.personnel_strength_bps / 100,
            summary.readiness.organisation_bps / 100
        )
    };
    let action = if !private_details {
        "Observed formation | outside your command"
    } else if let Some(task) = task {
        task
    } else if owns_line {
        "Owns a frontline | open Front Line to inspect its orders."
    } else if summary.blocked_units > 0 {
        "Inspect a blocked Battalion for its recorded delay."
    } else {
        "Select combat units for direct map orders."
    };
    format!(
        "FORMATION\n{} {}\n{action}\n{} unique battalions in effective command\nEngaged {} | moving {} | blocked {}\n{}\n\nCommand chain: {}\nAdministrative parent: {admin}\nOperational attachment: {attachment}\nHQ host: {host}\n{hq}\n\nOrganic {} | attached {} | detached {}\nPhysically idle {}\nRouted {routed} | defeated {defeated}\n{}\n{}\n\nCondition scope: surviving combat battalions in the full effective roster; physical HQs excluded.\nSTR = total current / maximum personnel.\nORG = individual ratios weighted by maximum personnel, not child averages.\n\nOrganic: {}\nAttached: {}\nDetached: {}\nDiagnostic formation ID: {}",
        crate::military::symbol(summary.kind),
        summary.label,
        summary.effective_battalions,
        summary.engaged_units,
        summary.moving_units,
        summary.blocked_units,
        condition,
        summary.command_chain,
        summary.organic_units,
        summary.attached_units,
        summary.detached_units,
        summary.idle_units,
        if private_details {
            summary.operational_summary.as_str()
        } else {
            ""
        },
        summary
            .supply
            .filter(|_| private_details)
            .map_or_else(String::new, |s| format!(
                "Supply held {} / {}",
                s.stock, s.capacity
            )),
        composition_label(&summary.organic),
        composition_label(&summary.attached),
        composition_label(&summary.detached),
        summary.formation
    )
}

fn composition_label(entries: &[String]) -> String {
    if entries.is_empty() {
        "None".to_owned()
    } else {
        entries.join(", ")
    }
}

fn order_status_label(status: OrderStatus) -> &'static str {
    match status {
        OrderStatus::Waiting => "Waiting",
        OrderStatus::Moving => "Moving",
        OrderStatus::Blocked => "Blocked",
        OrderStatus::Completed => "Completed",
        OrderStatus::Cancelled => "Cancelled",
    }
}

/// Reuses the production local-inspector adapters in a headless input fixture.
#[cfg(test)]
pub(crate) fn install_local_inspector_test_input(app: &mut App) {
    use bevy::ecs::system::RunSystemOnce;
    let mut macros = crate::macro_units::MacroUnitCache::default();
    macros.refresh(
        app.world().resource::<SimulationResource>().state(),
        None,
        crate::combat::CombatVisibilityPolicy::default(),
    );
    app.insert_resource(macros)
        .init_resource::<crate::units::micro_stacks::MicroStackCache>()
        .init_resource::<crate::camera::OperationalCameraSettings>()
        .init_resource::<crate::overview::Overview>()
        .add_systems(
            Update,
            (
                local_inspector::interact,
                update_inspector_layout,
                unit_inspector::update,
                local_inspector::update,
            )
                .chain(),
        );
    app.world_mut()
        .run_system_once(setup_operational_ui)
        .expect("spawn production inspector");
}

/// Opens the real cached page and returns its retained member button.
#[cfg(test)]
pub(crate) fn local_inspector_member_test_button(app: &mut App, id: UnitId) -> Entity {
    let (key, index) = app
        .world()
        .resource::<crate::macro_units::MacroUnitCache>()
        .summaries
        .iter()
        .find_map(|(key, summary)| {
            summary
                .units
                .iter()
                .position(|unit| *unit == id)
                .map(|index| (*key, index))
        })
        .expect("cached local membership contains fixture unit");
    {
        let mut inspector = app.world_mut().resource_mut::<InspectorState>();
        inspector.focus_macro(key);
        inspector.local_page = index / LOCAL_INSPECTOR_PAGE_SIZE;
    }
    app.update();
    app.world_mut()
        .query::<(Entity, &local_inspector::Action)>()
        .iter(app.world())
        .find_map(|(entity, action)| {
            (*action == local_inspector::Action::Unit(id)).then_some(entity)
        })
        .expect("retained local member button")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulation::SimulationResource;
    use ech_core::{SyntheticMapConfig, generate_synthetic_map};
    use ech_sim::{
        CommandResult, FactionId, FormationId, GameCommand, MovementProfile, Unit,
        build_provisional_scenario,
    };

    fn simulation() -> SimulationResource {
        SimulationResource::new(
            build_provisional_scenario(
                generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
            )
            .unwrap(),
        )
    }

    #[test]
    fn reserve_inspector_reads_snapshot_owner_commitment_and_cached_ready_power() {
        let mut state = simulation().state().clone();
        let owner = crate::simulation::create_test_corps(&mut state, FactionId::SideA);
        let formation = FormationId::new(115);
        let result = state.apply_command(&GameCommand::SetReserveFormation {
            issuing_faction: FactionId::SideA,
            owner,
            formation,
            designated: true,
        });
        assert_eq!(
            result,
            CommandResult::ReserveFormation(ech_sim::ReserveFormationResult::Updated(formation))
        );
        state.advance_ticks(100);
        let before = state.clone();
        let work = state.work_diagnostics();
        let mut cache = ReserveInspectorCache::default();
        let output = reserve_inspector_text(
            &state,
            formation,
            &PresentationInvalidations::default(),
            &mut cache,
        )
        .unwrap()
        .to_owned();
        assert!(output.contains("Operational Reserve"));
        assert!(output.contains(&format!(
            "Owner: {} [{}]",
            state.oob().formation(owner).unwrap().technical_label(),
            owner
        )));
        assert!(output.contains("State: Coherent"), "{output}");
        assert!(output.contains("Committed subordinates: 0/4 Battalions"));
        assert!(!output.contains("Available power: 0"), "{output}");
        assert_eq!(
            reserve_inspector_text(
                &state,
                formation,
                &PresentationInvalidations::default(),
                &mut cache
            ),
            Some(output.as_str())
        );
        assert_eq!(cache.rebuild_count, 1);
        assert_eq!(state, before);
        assert_eq!(state.work_diagnostics(), work);

        let result = state.apply_command(&GameCommand::CommitReserveFormation {
            issuing_faction: FactionId::SideA,
            owner,
            formation,
        });
        assert_eq!(
            result,
            CommandResult::ReserveFormation(ech_sim::ReserveFormationResult::Updated(formation))
        );
        let output = reserve_inspector_text(
            &state,
            formation,
            &PresentationInvalidations::default(),
            &mut cache,
        )
        .unwrap();
        assert!(output.contains("State: Fully committed"));
        assert!(output.contains("Available power: 0"));
        assert!(output.contains("Committed subordinates: 4/4 Battalions"));
        assert_eq!(cache.rebuild_count, 2);
    }

    #[test]
    fn formation_selection_replaces_and_ctrl_toggle_builds_a_stable_command_group() {
        let simulation = simulation();
        let oob = simulation.state().oob();
        let tick = simulation.clock().elapsed();
        let mut selection = FormationSelection::default();

        selection.select(FormationId::new(110));
        assert_eq!(
            selection.iter().collect::<Vec<_>>(),
            vec![FormationId::new(110)]
        );
        assert!(selection.toggle_corps_candidate(FormationId::new(112), oob, tick));
        assert_eq!(
            selection.iter().collect::<Vec<_>>(),
            vec![FormationId::new(110), FormationId::new(112)]
        );
        assert_eq!(selection.selected(), Some(FormationId::new(112)));

        assert!(selection.toggle_corps_candidate(FormationId::new(112), oob, tick));
        assert_eq!(
            selection.iter().collect::<Vec<_>>(),
            vec![FormationId::new(110)]
        );
        assert_eq!(selection.selected(), Some(FormationId::new(110)));

        selection.select(FormationId::new(210));
        assert_eq!(
            selection.iter().collect::<Vec<_>>(),
            vec![FormationId::new(210)]
        );
    }

    #[test]
    fn formation_group_rejects_wrong_faction_and_non_commandable_candidates() {
        let simulation = simulation();
        let oob = simulation.state().oob();
        let tick = simulation.clock().elapsed();
        let mut selection = FormationSelection::default();
        selection.select(FormationId::new(110));

        assert!(!selection.toggle_corps_candidate(FormationId::new(212), oob, tick));
        assert!(!selection.toggle_corps_candidate(FormationId::new(111), oob, tick));
        assert_eq!(
            selection.iter().collect::<Vec<_>>(),
            vec![FormationId::new(110)]
        );
    }

    #[test]
    fn canonical_selection_keeps_an_ancestor_instead_of_double_representing_descendants() {
        let simulation = simulation();
        assert_eq!(
            simulation.state().oob().canonicalise_formation_selection(
                &[FormationId::new(111), FormationId::new(110)],
                simulation.clock().elapsed(),
            ),
            vec![FormationId::new(110)]
        );
    }

    #[test]
    fn formation_summary_reflects_the_standard_division_roster() {
        let simulation = simulation();
        let summary =
            build_formation_summary(&simulation, FormationId::new(110), SimTick::ZERO).unwrap();
        assert_eq!(summary.organic_units, 9);
        assert_eq!(summary.detached_units, 0);
        assert_eq!(summary.attached_units, 0);
        assert_eq!(summary.idle_units, 9);
        assert!(summary.detached.is_empty());
        assert!(
            summary
                .operational_summary
                .contains("Available within owner")
        );
        assert!(summary.operational_summary.contains("Manual 0"));
    }

    #[test]
    fn ownership_page_exposes_physical_authority_and_wait_reason_without_simulation_work() {
        let simulation = simulation();
        let unit = simulation
            .state()
            .oob()
            .effective_descendant_unit_ids(FormationId::new(110), SimTick::ZERO)[0];
        let before = simulation.state().clone();
        let work = simulation.state().work_diagnostics();
        let text = ownership_inspector_text(simulation.state(), unit);
        for label in [
            "OPERATIONAL OWNERSHIP",
            "Idle",
            "Owner",
            "Offensive",
            "Defence",
            "Fallback",
            "task",
            "Role:",
            "Last ended task:",
            "Next:",
            "Order reason:",
        ] {
            assert!(text.contains(label), "{label}: {text}");
        }
        assert!(!text.contains("Some("));
        assert_eq!(simulation.state(), &before);
        assert_eq!(simulation.state().work_diagnostics(), work);
    }

    #[test]
    fn ownership_page_uses_readable_panel_bounds() {
        let mut app = App::new();
        app.insert_resource(crate::ui_theme::OperationalUiTheme::default())
            .insert_resource(InspectorState {
                focus: InspectorFocus::Formation,
                ownership_details: true,
                ..default()
            })
            .add_systems(Startup, setup_operational_ui)
            .add_systems(Update, update_inspector_layout);
        app.update();
        let node = app
            .world_mut()
            .query_filtered::<&Node, With<InspectorViewport>>()
            .single(app.world())
            .unwrap();
        assert_eq!(node.left, px(10.));
        assert_eq!(node.width, px(INSPECTOR_WIDTH - 20.));
        assert_eq!(node.max_height, px(310.));
    }

    #[test]
    fn short_hud_inspector_keeps_footer_inside_a_scrollable_minimum_body() {
        let mut app = App::new();
        app.insert_resource(SimulationResource::provisional())
            .init_resource::<crate::ui_theme::OperationalUiTheme>()
            .init_resource::<InspectorState>()
            .init_resource::<MapSelection>()
            .init_resource::<crate::hud::HudLayout>()
            .insert_resource(UiScale(2.0))
            .add_systems(Startup, setup_operational_ui)
            .add_systems(Update, update_inspector_layout);
        app.world_mut().resource_mut::<MapSelection>().select_unit(
            UnitId::new(1001),
            FactionId::SideA,
            false,
        );
        app.world_mut().spawn((
            Window {
                resolution: (1280, 720).into(),
                ..default()
            },
            bevy::window::PrimaryWindow,
        ));
        app.world_mut()
            .resource_mut::<crate::hud::HudLayout>()
            .open_details(crate::hud::HudDetails::Selection);
        crate::hud::refresh_layout(app.world_mut());
        app.update();
        let rect = app
            .world()
            .resource::<crate::hud::HudLayout>()
            .rect(crate::hud::HudPanel::Inspector)
            .unwrap();
        assert!(rect.height() < MIN_INSPECTOR_BODY_HEIGHT);
        let body = app
            .world_mut()
            .query_filtered::<&Node, With<InspectorBody>>()
            .single(app.world())
            .unwrap();
        assert_eq!(body.height, px(MIN_INSPECTOR_BODY_HEIGHT));
        let viewport = app
            .world_mut()
            .query_filtered::<&Node, With<InspectorViewport>>()
            .single(app.world())
            .unwrap();
        assert_eq!(viewport.top, px(61.0));
        assert_eq!(viewport.height, px(MIN_INSPECTOR_BODY_HEIGHT - 144.0));
        let panel = app
            .world_mut()
            .query_filtered::<(&Node, &ScrollPosition), With<InspectorPanel>>()
            .single(app.world())
            .unwrap();
        assert_eq!(panel.0.overflow, Overflow::scroll_y());
    }

    #[test]
    fn short_hud_inspector_scrolls_all_inner_text_then_outer_footer_once() {
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.insert_resource(SimulationResource::provisional());
        world.init_resource::<crate::hud::HudLayout>();
        world.init_resource::<MapSelection>();
        world.insert_resource(UiScale(2.0));
        world.insert_resource(bevy::input::mouse::AccumulatedMouseScroll {
            delta: Vec2::new(0.0, -1.0),
            unit: bevy::input::mouse::MouseScrollUnit::Line,
        });
        world.resource_mut::<MapSelection>().select_unit(
            UnitId::new(1001),
            FactionId::SideA,
            false,
        );
        let window = world
            .spawn((
                Window {
                    resolution: (1280, 720).into(),
                    ..default()
                },
                bevy::window::PrimaryWindow,
            ))
            .id();
        crate::hud::refresh_layout(&mut world);
        let rect = world
            .resource::<crate::hud::HudLayout>()
            .rect(crate::hud::HudPanel::Inspector)
            .unwrap();
        assert!(rect.height() < MIN_INSPECTOR_BODY_HEIGHT);
        let center = rect.center() * 2.0;
        world
            .get_mut::<Window>(window)
            .unwrap()
            .set_physical_cursor_position(Some(center.as_dvec2()));
        // Published physical layout at scale two, including long text in the
        // retained inner viewport. No renderer or authoritative work is needed.
        let outer = world
            .spawn((
                InspectorPanel,
                ComputedNode {
                    size: rect.size() * 2.0,
                    content_size: Vec2::new(rect.width(), MIN_INSPECTOR_BODY_HEIGHT) * 2.0,
                    inverse_scale_factor: 0.5,
                    ..default()
                },
                UiGlobalTransform::from(bevy::math::Affine2::from_translation(center)),
                ScrollPosition::default(),
            ))
            .id();
        let inner = world
            .spawn((
                InspectorViewport,
                ComputedNode {
                    size: Vec2::new(rect.width() - 20.0, 156.0) * 2.0,
                    content_size: Vec2::new(rect.width() - 20.0, 600.0) * 2.0,
                    inverse_scale_factor: 0.5,
                    ..default()
                },
                UiGlobalTransform::from(bevy::math::Affine2::from_translation(
                    rect.min * 2.0 + Vec2::new(rect.width(), 61.0 * 2.0 + 156.0),
                )),
                ScrollPosition::default(),
            ))
            .id();
        let before = world.resource::<SimulationResource>().state().clone();
        world.run_system_once(scroll_inspector).unwrap();
        assert_eq!(world.get::<ScrollPosition>(inner).unwrap().y, 36.0);
        assert_eq!(world.get::<ScrollPosition>(outer).unwrap().y, 0.0);
        for _ in 0..30 {
            world.run_system_once(scroll_inspector).unwrap();
        }
        assert_eq!(world.get::<ScrollPosition>(inner).unwrap().y, 444.0);
        assert_eq!(
            world.get::<ScrollPosition>(outer).unwrap().y,
            MIN_INSPECTOR_BODY_HEIGHT - rect.height()
        );
        world
            .get_mut::<Window>(window)
            .unwrap()
            .set_physical_cursor_position(Some((rect.max * 2.0 + Vec2::ONE).as_dvec2()));
        world
            .resource_mut::<bevy::input::mouse::AccumulatedMouseScroll>()
            .delta
            .y = 1.0;
        world.run_system_once(scroll_inspector).unwrap();
        assert_eq!(world.get::<ScrollPosition>(inner).unwrap().y, 444.0);
        assert_eq!(world.resource::<SimulationResource>().state(), &before);
    }

    #[test]
    fn inspector_region_consumes_pointer_input() {
        for (viewport, scale) in [
            (Vec2::new(1280.0, 720.0), 0.75),
            (Vec2::new(1920.0, 1080.0), 1.0),
            (Vec2::new(3840.0, 2160.0), 2.0),
        ] {
            let ui = crate::ui_theme::UiScaleContext::new(viewport, scale);
            let logical = ui.logical_size();
            let inside = ui.ui_to_screen(Vec2::new(20.0, logical.y - 20.0)).unwrap();
            let outside = ui.ui_to_screen(Vec2::new(500.0, logical.y - 20.0)).unwrap();
            assert!(cursor_over_inspector(Some(inside), ui));
            assert!(!cursor_over_inspector(Some(outside), ui));
        }
    }

    #[test]
    fn inspector_builds_real_bars_and_placeholder_without_a_minimap() {
        let mut app = App::new();
        app.insert_resource(crate::ui_theme::OperationalUiTheme::default());
        app.add_systems(Startup, setup_operational_ui);
        app.update();
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<PortraitPlaceholder>>()
                .iter(app.world())
                .count(),
            1
        );
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<InspectorStrengthFill>>()
                .iter(app.world())
                .count(),
            1
        );
        assert!(
            app.world_mut()
                .query::<&Name>()
                .iter(app.world())
                .all(|name| !name.as_str().to_ascii_lowercase().contains("minimap"))
        );
    }

    #[test]
    fn offensive_inspector_uses_panel_bounds_and_restores_other_contexts() {
        let mut app = App::new();
        app.insert_resource(crate::ui_theme::OperationalUiTheme::default())
            .init_resource::<crate::toolbar::ToolbarState>()
            .add_systems(Startup, setup_operational_ui)
            .add_systems(Update, update_inspector_layout);
        app.world_mut()
            .resource_mut::<crate::toolbar::ToolbarState>()
            .activate(crate::toolbar::ToolbarContext::OffensivePlan);
        app.update();
        let text = app
            .world_mut()
            .query_filtered::<&Node, With<InspectorViewport>>()
            .single(app.world())
            .unwrap();
        assert_eq!(text.left, px(10.));
        assert_eq!(text.width, px(INSPECTOR_WIDTH - 20.));
        assert_eq!(text.max_height, px(310.));
        assert_eq!(
            app.world_mut()
                .query_filtered::<&Visibility, Or<(
                    With<PortraitPlaceholder>,
                    With<InspectorReadinessDecoration>
                )>>()
                .iter(app.world())
                .copied()
                .collect::<Vec<_>>(),
            [Visibility::Hidden; 5]
        );
        app.world_mut()
            .resource_mut::<crate::toolbar::ToolbarState>()
            .activate(crate::toolbar::ToolbarContext::FormationSelection);
        app.update();
        let text = app
            .world_mut()
            .query_filtered::<&Node, With<InspectorViewport>>()
            .single(app.world())
            .unwrap();
        assert_eq!(text.left, px(76.));
        assert_eq!(text.width, px(INSPECTOR_WIDTH - 86.));
        assert_eq!(text.max_height, px(245.));
        assert_eq!(
            app.world_mut()
                .query_filtered::<&Visibility, Or<(
                    With<PortraitPlaceholder>,
                    With<InspectorReadinessDecoration>
                )>>()
                .iter(app.world())
                .copied()
                .collect::<Vec<_>>(),
            [Visibility::Inherited; 5]
        );
    }

    #[test]
    fn frontline_inspector_exposes_the_typed_unresolved_reason() {
        let mut state = build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap();
        let edge = state.territorial_boundary(FactionId::SideA).edges()[0];
        let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: FormationId::new(110),
            edges: vec![edge],
        });
        let CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
            order_id,
            ..
        }) = result
        else {
            panic!("valid frontline should be created");
        };
        assert!(
            !state
                .front_line_order(order_id)
                .unwrap()
                .deployment()
                .unit_ids()
                .is_empty()
        );
        let coordinates = state
            .control()
            .map(|(coordinate, _)| coordinate)
            .collect::<Vec<_>>();
        for coordinate in coordinates {
            state
                .set_control(
                    coordinate,
                    ech_sim::TerritorialControl::Controlled(FactionId::SideA),
                )
                .unwrap();
        }
        state.advance_one_tick();
        let effective = state.effective_front_line(order_id);
        let order = state.front_line_order(order_id).unwrap();
        assert!(matches!(
            effective,
            ech_sim::EffectiveFrontLineResult::Unresolved { .. }
        ));
        assert!(order.deployment().is_unresolved());
        assert!(order.deployment().unit_ids().is_empty());
        let output = front_line_inspector_text(&state, order, &effective);

        assert!(output.contains("Effective geometry: Unresolved"));
        assert!(output.contains("Deployment: Unresolved"));
        assert!(!output.contains("Deployment: No deployment"));
        assert!(output.contains("Coverage:"));
        assert!(output.contains("Assigned units:"));
        assert!(output.contains("Use Edit or Delete"));
        let player = player_front_line_text(&state, order, Some(&effective));
        assert!(player.contains("UNRESOLVED:"));
        assert!(player.contains("Edit or Delete"));
        assert!(!player.contains("Generation"));
        assert!(!player.contains("Created: tick"));
        assert!(!player.contains("Assigned units:"));
    }

    fn state_with_corps_frontline() -> (ech_sim::GameState, ech_sim::FrontLineOrderId) {
        let mut state = build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap();
        let corps_id = match state.apply_command(&GameCommand::CreateCorps {
            issuing_faction: FactionId::SideA,
            subordinate_formations: vec![FormationId::new(110), FormationId::new(112)],
        }) {
            CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Created {
                corps_id,
                ..
            }) => corps_id,
            result => panic!("valid Corps creation expected, got {result:?}"),
        };
        let edge = state.territorial_boundary(FactionId::SideA).edges()[0];
        let order_id = match state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: corps_id,
            edges: vec![edge],
        }) {
            CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
                order_id,
                ..
            }) => order_id,
            result => panic!("valid Corps frontline expected, got {result:?}"),
        };
        (state, order_id)
    }

    #[test]
    fn player_inspector_hides_enemy_intent_but_keeps_public_formation_condition() {
        let mut state = simulation().state().clone();
        let edge = state.territorial_boundary(FactionId::SideA).edges()[0];
        let source = match state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: FormationId::new(110),
            edges: vec![edge],
        }) {
            CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
                order_id,
                ..
            }) => order_id,
            result => panic!("legal Division frontline expected: {result:?}"),
        };
        let result = state.apply_command(&GameCommand::CreateOffensivePlan {
            issuing_faction: FactionId::SideA,
            source,
            objective_cells: vec![
                ech_core::MicroHexCoord::new(4, 0),
                ech_core::MicroHexCoord::new(4, 1),
            ],
        });
        assert!(matches!(
            result,
            CommandResult::OffensivePlan(ech_sim::OffensivePlanCommandResult::Created(_))
        ));
        let owner = state
            .front_line_order(source)
            .unwrap()
            .commanding_formation();
        let mut tool = crate::offensive::OffensiveTool::default();
        assert!(tool.open(&state, source));
        tool.inspector = "LEGACY PRIVATE OFFENSIVE OBSERVATIONS".into();
        let before = state.clone();
        let work = state.work_diagnostics();
        let mut app = App::new();
        app.insert_resource(SimulationResource::for_player(
            state.clone(),
            FactionId::SideB,
        ))
        .insert_resource(tool)
        .init_resource::<FormationSelection>()
        .init_resource::<FormationSummaryCache>()
        .init_resource::<ReserveInspectorCache>()
        .init_resource::<InspectorState>()
        .init_resource::<MapSelection>()
        .init_resource::<PresentationInvalidations>()
        .init_resource::<SelectionReadinessCache>()
        .init_resource::<crate::frontline::FrontLineToolState>()
        .init_resource::<FrontLineInspectorCache>()
        .init_resource::<crate::toolbar::ToolbarState>()
        .init_resource::<crate::hud::HudLayout>()
        .add_systems(
            Update,
            (
                update_summary_cache,
                update_selection_readiness_cache,
                update_inspector,
            )
                .chain(),
        );
        app.world_mut().spawn((
            Window {
                resolution: (1280, 720).into(),
                ..default()
            },
            bevy::window::PrimaryWindow,
        ));
        let mut text = app.world_mut().spawn((InspectorText, Text::default())).id();
        app.world_mut()
            .resource_mut::<crate::toolbar::ToolbarState>()
            .activate(crate::toolbar::ToolbarContext::OffensivePlan);
        app.world_mut()
            .resource_mut::<crate::hud::HudLayout>()
            .open_details(crate::hud::HudDetails::Selection);
        crate::hud::refresh_layout(app.world_mut());
        app.update();
        assert_eq!(
            app.world().get::<Text>(text).unwrap().as_str(),
            "Enemy operational details are unavailable."
        );
        app.insert_resource(SimulationResource::for_player(
            state.clone(),
            FactionId::SideA,
        ));
        app.update();
        assert!(app.world().get::<Text>(text).unwrap().contains("OFFENSIVE"));

        let expected = app.world().get::<Text>(text).unwrap().0.clone();
        app.world_mut()
            .resource_mut::<crate::hud::HudLayout>()
            .open_browser();
        crate::hud::refresh_layout(app.world_mut());
        app.world_mut().despawn(text);
        text = app.world_mut().spawn((InspectorText, Text::default())).id();
        app.update();
        app.update();
        app.world_mut()
            .resource_mut::<crate::hud::HudLayout>()
            .open_details(crate::hud::HudDetails::Selection);
        crate::hud::refresh_layout(app.world_mut());
        app.update();
        assert_eq!(app.world().get::<Text>(text).unwrap().0, expected);

        app.world_mut()
            .resource_mut::<crate::frontline::FrontLineToolState>()
            .select_order(Some(source));
        app.world_mut()
            .resource_mut::<crate::toolbar::ToolbarState>()
            .activate(crate::toolbar::ToolbarContext::FrontLineSelection);
        app.insert_resource(SimulationResource::for_player(
            state.clone(),
            FactionId::SideB,
        ));
        app.update();
        assert_eq!(
            app.world().get::<Text>(text).unwrap().as_str(),
            "Enemy operational details are unavailable."
        );
        app.insert_resource(SimulationResource::for_player(
            state.clone(),
            FactionId::SideA,
        ));
        app.update();
        assert!(app.world().get::<Text>(text).unwrap().contains("FRONTLINE"));

        app.world_mut()
            .resource_mut::<FormationSelection>()
            .select(owner);
        app.world_mut()
            .resource_mut::<InspectorState>()
            .focus_formation();
        app.world_mut()
            .resource_mut::<crate::toolbar::ToolbarState>()
            .activate(crate::toolbar::ToolbarContext::FormationSelection);
        app.insert_resource(SimulationResource::for_player(
            state.clone(),
            FactionId::SideB,
        ));
        app.update();
        let public = app.world().get::<Text>(text).unwrap();
        assert!(public.contains(state.oob().formation(owner).unwrap().technical_label()));
        assert!(public.contains("Strength") && public.contains("Organisation"));
        assert!(!public.contains("Power ") && !public.contains("Frontage "));
        let operational = &app
            .world()
            .resource::<FormationSummaryCache>()
            .summary
            .as_ref()
            .unwrap()
            .operational_summary;
        assert!(!operational.is_empty());
        assert!(!public.contains(operational));

        // Explicit labelled Developer reads and the legacy fixture retain raw facts.
        assert!(
            developer_inspector_text(&state, None, Some(owner)).contains("OPERATIONAL OWNERSHIP")
        );
        app.world_mut().remove_resource::<crate::hud::HudLayout>();
        app.world_mut()
            .resource_mut::<crate::toolbar::ToolbarState>()
            .activate(crate::toolbar::ToolbarContext::OffensivePlan);
        app.update();
        assert_eq!(
            app.world().get::<Text>(text).unwrap().as_str(),
            "LEGACY PRIVATE OFFENSIVE OBSERVATIONS"
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .work_diagnostics(),
            work
        );
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .player_faction(),
            Some(FactionId::SideB)
        );
    }

    #[test]
    fn corps_frontline_inspector_compacts_all_sector_rows_inside_the_text_budget() {
        let (state, order_id) = state_with_corps_frontline();
        let effective = state.effective_front_line(order_id);
        let order = state.front_line_order(order_id).unwrap();
        let output = front_line_inspector_text(&state, order, &effective);

        assert!(output.contains("Corps participation / derived sectors:"));
        assert!(output.contains("[110]"));
        assert!(output.contains("[112]"));
        assert!(output.contains("reserve"));
        assert!(output.contains("Assigned units:"));
        assert!(output.contains("Use Edit or Delete"));
        assert!(
            output.lines().count() <= 12,
            "compact Corps inspector should not consume the fixed panel with detailed deployment rows: {output}",
        );
    }

    #[test]
    fn delegated_army_rows_use_real_corps_spans_without_parent_understaffing_warning() {
        let mut state = simulation().state().clone();
        let issuing_faction = FactionId::SideA;
        let CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Created { army, .. }) =
            state.apply_command(&GameCommand::FormArmy {
                issuing_faction,
                subordinate_formations: [110, 130, 140, 115, 112].map(FormationId::new).to_vec(),
            })
        else {
            panic!("army fixture")
        };
        let edges = crate::frontline::army_sectors::verification_frontage(&state);
        let CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
            order_id,
            ..
        }) = state.apply_command(&GameCommand::CreateDefensiveFrontLineOrder {
            issuing_faction,
            commanding_formation: army,
            edges,
        })
        else {
            panic!("army frontline fixture")
        };
        let before = state.clone();
        let order = state.front_line_order(order_id).unwrap();
        assert!(order.deployment().unit_ids().is_empty());
        let text = player_front_line_text(
            &state,
            order,
            state.committed_effective_front_line_result(order_id),
        );
        for sector in state.army_frontage_audit(order_id).unwrap().sectors {
            assert!(
                text.contains(
                    state
                        .oob()
                        .formation(sector.corps)
                        .unwrap()
                        .technical_label()
                )
            );
            assert!(text.contains(&format!("{} edges", sector.edges.len())));
        }
        assert!(!text.contains("Assigned 0") && !text.contains("no assigned Battalions"));
        assert_eq!(state, before);
    }

    #[test]
    fn player_frontline_keeps_pending_warning_and_actions_without_raw_identifiers() {
        let (state, order_id) = state_with_corps_frontline();
        let before = state.clone();
        let order = state.front_line_order(order_id).unwrap();
        let pending = player_front_line_text(&state, order, None);
        assert!(pending.contains("PENDING:"));
        assert!(pending.contains("next simulation tick"));
        let effective = state.effective_front_line(order_id);
        let current = player_front_line_text(&state, order, Some(&effective));
        assert!(current.contains("Coverage:"));
        if state
            .physical_frontage_observation(order_id)
            .is_some_and(|p| p.resolved)
        {
            assert!(
                current.contains("held")
                    && current.contains("incoming")
                    && current.contains("committed")
            );
        }
        assert!(current.contains("F5 Enable defensive operations"));
        assert!(current.contains("Use Edit or Delete"));
        assert!(!current.contains("Generation"));
        assert!(!current.contains("[110]"));
        assert_eq!(state, before);
    }

    #[test]
    fn player_frontline_defers_raw_sector_formatting_until_diagnostics_open() {
        let (state, order_id) = state_with_corps_frontline();
        let before = state.clone();
        let order = state.front_line_order(order_id).unwrap();
        let invalidations = PresentationInvalidations::default();
        let mut cache = FrontLineInspectorCache::default();
        let player = cached_front_line_inspector_text_with_mode(
            &state,
            order,
            None,
            &invalidations,
            0,
            &mut cache,
            false,
        );
        assert!(!player.is_empty());
        assert!(cache.output.is_empty());
        assert!(cache.raw_stamp.is_none());
        assert!(cache.sector_text.is_none());
        assert_eq!(cache.sector_rebuild_count, 0);
        let diagnostic =
            cached_front_line_inspector_text(&state, order, None, &invalidations, 0, &mut cache);
        assert!(diagnostic.contains("FRONTLINE INSPECTOR"));
        assert!(cache.raw_stamp.is_some());
        assert_eq!(state, before);
    }

    #[test]
    fn corps_frontline_inspector_lists_assigned_and_unassigned_direct_subordinates() {
        let (mut state, order_id) = state_with_corps_frontline();
        assert!(matches!(
            state.apply_command(&GameCommand::SetFrontLineParticipation {
                issuing_faction: FactionId::SideA,
                order_id,
                formation: FormationId::new(110),
                participating: false,
            }),
            CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::ParticipationSet { .. })
        ));
        let effective = state.effective_front_line(order_id);
        let order = state.front_line_order(order_id).unwrap();
        let output = front_line_inspector_text(&state, order, &effective);

        assert!(output.contains("[110]: unassigned"), "{output}");
        assert!(output.contains("[112]: assigned"), "{output}");
    }

    #[test]
    fn deployment_only_inspector_refresh_reuses_the_exact_corps_sector_text() {
        let (mut state, order_id) = state_with_corps_frontline();
        let order = state.front_line_order(order_id).unwrap();
        let assigned = order.deployment().unit_ids()[0];
        let mut projections = crate::frontline::EffectiveFrontLineCache::default();
        let mut cache = FrontLineInspectorCache::default();

        let _ = cached_front_line_inspector_text(
            &state,
            order,
            Some(&mut projections),
            &PresentationInvalidations::default(),
            0,
            &mut cache,
        );
        assert_eq!(cache.rebuild_count, 1);
        assert_eq!(cache.sector_rebuild_count, 1);

        let mut invalidations = PresentationInvalidations::default();
        invalidations.mark_unit(assigned);
        let _ = cached_front_line_inspector_text(
            &state,
            order,
            Some(&mut projections),
            &invalidations,
            0,
            &mut cache,
        );
        assert_eq!(cache.rebuild_count, 2);
        assert_eq!(cache.sector_rebuild_count, 1);

        assert!(matches!(
            state.apply_command(&GameCommand::CreateCorps {
                issuing_faction: FactionId::SideB,
                subordinate_formations: vec![FormationId::new(210), FormationId::new(212)],
            }),
            CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Created { .. })
        ));
        let order = state.front_line_order(order_id).unwrap();
        let _ = cached_front_line_inspector_text(
            &state,
            order,
            Some(&mut projections),
            &PresentationInvalidations::default(),
            0,
            &mut cache,
        );
        assert_eq!(cache.rebuild_count, 3);
        assert_eq!(cache.sector_rebuild_count, 1);
    }

    #[test]
    fn frontline_inspector_cache_uses_the_focused_projection_revision() {
        let (mut state, order_id) = state_with_corps_frontline();
        let reference = state.front_line_order(order_id).unwrap().reference_edges()[0];
        let mut projections = crate::frontline::EffectiveFrontLineCache::default();
        let mut cache = FrontLineInspectorCache::default();

        let _ = cached_front_line_inspector_text(
            &state,
            state.front_line_order(order_id).unwrap(),
            Some(&mut projections),
            &PresentationInvalidations::default(),
            0,
            &mut cache,
        );
        assert_eq!(cache.rebuild_count, 1);
        assert_eq!(cache.sector_rebuild_count, 1);
        assert_eq!(projections.recomputation_count(), 1);

        let focused_revision = state.front_line_projection_revision(order_id);
        let global_control_revision = state.control_revision();
        let (distant, changed_control) = state
            .control()
            .filter(|(coordinate, _)| {
                coordinate.distance_to(reference.friendly()) >= 4
                    && coordinate.distance_to(reference.opposing()) >= 4
            })
            .find_map(|(coordinate, current)| {
                let changed = match current {
                    ech_sim::TerritorialControl::Neutral => {
                        ech_sim::TerritorialControl::Controlled(FactionId::SideA)
                    }
                    ech_sim::TerritorialControl::Controlled(_) => {
                        ech_sim::TerritorialControl::Neutral
                    }
                };
                let mut probe = state.clone();
                probe.set_control(coordinate, changed).unwrap();
                (probe.front_line_projection_revision(order_id) == focused_revision)
                    .then_some((coordinate, changed))
            })
            .expect("the demonstration map has control outside this line's projection corridor");
        state.set_control(distant, changed_control).unwrap();
        assert_eq!(state.control_revision(), global_control_revision + 1);
        assert_eq!(
            state.front_line_projection_revision(order_id),
            focused_revision
        );

        let _ = cached_front_line_inspector_text(
            &state,
            state.front_line_order(order_id).unwrap(),
            Some(&mut projections),
            &PresentationInvalidations::default(),
            0,
            &mut cache,
        );
        assert_eq!(cache.rebuild_count, 1);
        assert_eq!(cache.sector_rebuild_count, 1);
        assert_eq!(projections.recomputation_count(), 1);

        state
            .set_control(
                reference.opposing(),
                ech_sim::TerritorialControl::Controlled(FactionId::SideA),
            )
            .unwrap();
        assert_ne!(
            state.front_line_projection_revision(order_id),
            focused_revision
        );

        let _ = cached_front_line_inspector_text(
            &state,
            state.front_line_order(order_id).unwrap(),
            Some(&mut projections),
            &PresentationInvalidations::default(),
            0,
            &mut cache,
        );
        assert_eq!(cache.rebuild_count, 2);
        assert_eq!(
            cache.sector_rebuild_count, 1,
            "pending geometry has no live sectors"
        );
        assert!(cache.output.contains("PENDING"));
        assert!(cache.assigned_ids.is_empty());
        assert_eq!(projections.recomputation_count(), 1);
        state.advance_one_tick();
        let _ = cached_front_line_inspector_text(
            &state,
            state.front_line_order(order_id).unwrap(),
            Some(&mut projections),
            &PresentationInvalidations::default(),
            0,
            &mut cache,
        );
        assert_eq!(cache.rebuild_count, 3);
        assert_eq!(cache.sector_rebuild_count, 2);
        assert_eq!(projections.recomputation_count(), 2);
        assert!(!cache.output.contains("PENDING"));
    }

    #[test]
    fn frontline_inspector_cache_ignores_unrelated_unit_invalidations() {
        let mut state = build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap();
        let edge = state.territorial_boundary(FactionId::SideA).edges()[0];
        let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: FormationId::new(110),
            edges: vec![edge],
        });
        let CommandResult::FrontLineOrder(ech_sim::FrontLineCommandResult::Created {
            order_id,
            ..
        }) = result
        else {
            panic!("valid frontline should be created");
        };
        let order = state.front_line_order(order_id).unwrap();
        let assigned = order.deployment().assignments()[0].unit_id();
        let mut projections = crate::frontline::EffectiveFrontLineCache::default();
        let mut cache = FrontLineInspectorCache::default();
        let mut invalidations = PresentationInvalidations::default();

        let first = cached_front_line_inspector_text(
            &state,
            order,
            Some(&mut projections),
            &invalidations,
            0,
            &mut cache,
        );
        assert_eq!(cache.rebuild_count, 1);
        invalidations.mark_unit(UnitId::new(2001));
        assert_eq!(
            cached_front_line_inspector_text(
                &state,
                order,
                Some(&mut projections),
                &invalidations,
                0,
                &mut cache,
            ),
            first
        );
        assert_eq!(cache.rebuild_count, 1);

        invalidations.mark_unit(assigned);
        let _ = cached_front_line_inspector_text(
            &state,
            order,
            Some(&mut projections),
            &invalidations,
            0,
            &mut cache,
        );
        assert_eq!(cache.rebuild_count, 2);
        assert_eq!(projections.recomputation_count(), 1);

        let _ = cached_front_line_inspector_text(
            &state,
            order,
            Some(&mut projections),
            &PresentationInvalidations::default(),
            1,
            &mut cache,
        );
        assert_eq!(cache.rebuild_count, 3);
        assert_eq!(projections.recomputation_count(), 1);
    }

    #[test]
    fn summary_cache_does_not_require_unconditional_rebuilds() {
        let simulation = simulation();
        let summary =
            build_formation_summary(&simulation, FormationId::new(110), SimTick::ZERO).unwrap();
        let mut invalidations = PresentationInvalidations::default();
        invalidations.mark_unit(UnitId::new(2001));
        assert!(!summary_dependencies_changed(&summary, &invalidations));
        invalidations.mark_unit(UnitId::new(1001));
        assert!(summary_dependencies_changed(&summary, &invalidations));
    }

    #[test]
    fn readiness_cache_changes_only_for_selection_or_dependencies() {
        let cache = SelectionReadinessCache {
            unit_ids: vec![UnitId::new(1001)],
            initialized: true,
            ..default()
        };
        let mut invalidations = PresentationInvalidations::default();
        assert!(!selection_readiness_needs_rebuild(
            &cache,
            &[UnitId::new(1001)],
            &invalidations,
        ));
        invalidations.mark_unit(UnitId::new(2001));
        assert!(!selection_readiness_needs_rebuild(
            &cache,
            &[UnitId::new(1001)],
            &invalidations,
        ));
        invalidations.mark_unit(UnitId::new(1001));
        assert!(selection_readiness_needs_rebuild(
            &cache,
            &[UnitId::new(1001)],
            &invalidations,
        ));
        assert!(selection_readiness_needs_rebuild(
            &cache,
            &[UnitId::new(1002)],
            &PresentationInvalidations::default(),
        ));
    }

    #[test]
    fn stack_selection_and_formation_readiness_agree_for_the_same_ids() {
        let simulation = simulation();
        let ids = simulation
            .state()
            .oob()
            .descendant_unit_ids(FormationId::new(111));
        let stack = derive_readiness(simulation.state(), ids.iter().copied());
        let selection = derive_readiness(simulation.state(), ids.iter().copied());
        let formation = derive_readiness(simulation.state(), ids.iter().copied());
        assert_eq!(stack, selection);
        assert_eq!(selection, formation);
        let summary = build_formation_summary(
            &simulation,
            FormationId::new(112),
            simulation.clock().elapsed(),
        )
        .unwrap();
        assert_eq!(summary.readiness.combat_unit_count, 3);
        assert_eq!(summary.readiness.headquarters_count, 1);
    }

    #[test]
    fn command_selection_uses_effective_operational_descendants_and_excludes_hq() {
        let simulation = simulation();
        let mut selection = MapSelection::default();
        select_descendant_units(FormationId::new(110), false, &simulation, &mut selection);
        assert_eq!(
            selection.units().iter().collect::<Vec<_>>(),
            (1001..=1009).map(UnitId::new).collect::<Vec<_>>()
        );
        assert!(!selection.units().contains(UnitId::new(1090)));
    }

    #[test]
    fn attack_target_rejection_is_exposed_only_in_attack_mode() {
        let simulation = simulation();
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(1001), FactionId::SideA, false);
        selection.set_hovered(Some(ech_core::MicroHexCoord::new(4, 2)));

        assert_eq!(
            attack_readiness_text(
                &simulation,
                &selection,
                crate::toolbar::ActiveMapTool::Attack,
            ),
            "Cannot attack: Not adjacent"
        );
        for tool in [
            crate::toolbar::ActiveMapTool::None,
            crate::toolbar::ActiveMapTool::Move,
            crate::toolbar::ActiveMapTool::FrontLineDraw,
            crate::toolbar::ActiveMapTool::FrontLineEdit,
        ] {
            assert_eq!(
                attack_readiness_text(&simulation, &selection, tool),
                "Ready; choose Attack to validate a target"
            );
        }
    }

    #[test]
    fn moving_and_blocked_counts_follow_authoritative_orders() {
        let destination = ech_core::MicroHexCoord::new(-2, -2);
        let mut state = build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap();
        for id in 9001..=9003 {
            state
                .insert_unit(Unit::new(
                    UnitId::new(id),
                    FactionId::SideA,
                    format!("STACK-{id}"),
                    destination,
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        let mut simulation = SimulationResource::new(state);
        for unit_id in [UnitId::new(1001), UnitId::new(1002)] {
            assert!(matches!(
                simulation.apply_command(&GameCommand::ReplaceMovementPlan {
                    unit_id,
                    destination,
                }),
                CommandResult::MovementPlanReplaced { .. }
            ));
        }
        let waiting =
            build_formation_summary(&simulation, FormationId::new(110), SimTick::ZERO).unwrap();
        assert_eq!(waiting.moving_units, 2);
        for _ in 0..100 {
            simulation.advance_one_tick();
        }
        let blocked = build_formation_summary(
            &simulation,
            FormationId::new(110),
            simulation.clock().elapsed(),
        )
        .unwrap();
        assert_eq!(blocked.blocked_units, 1);
    }

    #[test]
    fn debug_readouts_toggle_with_f3() {
        let mut app = App::new();
        app.init_resource::<DebugOverlayState>()
            .insert_resource(ButtonInput::<KeyCode>::default())
            .add_systems(Update, toggle_debug_overlay);
        let entity = app
            .world_mut()
            .spawn((DevelopmentReadout, Visibility::Hidden))
            .id();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F3);
        app.update();
        assert!(app.world().resource::<DebugOverlayState>().visible);
        assert_eq!(
            app.world().entity(entity).get::<Visibility>(),
            Some(&Visibility::Visible)
        );
    }

    #[test]
    fn additive_descendant_selection_rejects_the_opposing_faction() {
        let mut selection = MapSelection::default();
        selection.select_unit(UnitId::new(2001), FactionId::SideB, false);
        let simulation = simulation();
        select_descendant_units(FormationId::new(110), true, &simulation, &mut selection);
        assert_eq!(selection.units().faction(), Some(FactionId::SideB));
        assert_eq!(selection.units().len(), 1);
    }
}
