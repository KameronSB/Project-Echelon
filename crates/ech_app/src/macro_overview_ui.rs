//! One force total per occupied macro/faction at its canonical world anchor.
//! Clicking changes inspector context; totals never become command groups.
use std::collections::BTreeMap;

use crate::{
    counter_style::{
        self, CounterAnchor, CounterContent, CounterSymbol, FORCE_TOTAL_SIZE, STACK_GAP,
    },
    macro_units::{MacroKey, MacroSummary, MacroUnitCache, RegionalCommand, profile_composition},
    operational_ui::{InspectorFocus, InspectorState, LocalInspection},
    overview::Overview,
    selection::{MapSelection, SelectionContext, SelectionGestureInput, UiSelectionGesture},
    session::SessionAppExt,
    ui_theme::{UiInputCapture, UiPointerSurface, UiScaleContext},
};
use bevy::{ecs::system::SystemParam, prelude::*, window::PrimaryWindow};

pub(crate) struct MacroOverviewUiPlugin;
impl Plugin for MacroOverviewUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<MacroUnitCache>()
            .init_session_resource::<MacroOverviewState>()
            .init_session_resource::<MacroCounterPool>()
            .init_session_resource::<MacroCounterHover>()
            .init_session_resource::<MacroCounterDiagnostics>()
            .add_session_systems(
                Update,
                crate::macro_units::update_macro_cache.after(crate::clock::AuthoritativeTick),
            )
            .add_session_systems(
                PostUpdate,
                (reconcile_counters, project_counters)
                    .chain()
                    .after(bevy::camera::CameraUpdateSystems)
                    .after(bevy::transform::TransformSystems::Propagate)
                    .after(crate::overview::OverviewResolved)
                    .after(crate::units::micro_stacks::MicroCountersResolved)
                    .before(bevy::ui::UiSystems::Layout)
                    .in_set(crate::selection::PointerUiGeometryResolved),
            );
    }
}

/// Explicit navigation requests now open the fixed inspector, never a map panel.
#[derive(Default, Resource)]
pub(crate) struct MacroOverviewState {
    requested: Option<MacroKey>,
}
impl MacroOverviewState {
    pub(crate) fn show_macro(&mut self, key: MacroKey) {
        self.requested = Some(key);
    }
}

/// Stable area/faction identity on each retained production counter.
#[derive(Component)]
pub(crate) struct MacroCounter(pub(crate) MacroKey);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MacroHoverTarget {
    pub(crate) key: MacroKey,
    pub(crate) min: Vec2,
    pub(crate) max: Vec2,
}

/// Current geometry and cached text for the shared delayed tooltip. Hovering
/// alone never changes inspector, selection, commands, membership or camera.
#[derive(Default, Resource)]
pub(crate) struct MacroCounterHover {
    pub(crate) target: Option<MacroHoverTarget>,
    pub(crate) summary: String,
}

/// Only the facts printed on a badge and its hover card. Moving within a
/// region or exchanging two equivalent occupants does not change its text.
struct Caption {
    transporting: usize,
    battalions: usize,
    headquarters: usize,
    profiles: BTreeMap<ech_sim::CombatProfileId, usize>,
    command: Option<(ech_sim::FormationId, RegionalCommand)>,
}
impl Caption {
    fn new(summary: &MacroSummary, transporting: usize) -> Self {
        Self {
            transporting,
            battalions: summary.battalions,
            headquarters: summary.headquarters,
            profiles: summary.profile_counts.clone(),
            command: leading_command(summary).map(|(id, c)| (id, c.clone())),
        }
    }

    fn matches(&self, summary: &MacroSummary, transporting: usize) -> bool {
        self.transporting == transporting
            && self.battalions == summary.battalions
            && self.headquarters == summary.headquarters
            && self.profiles == summary.profile_counts
            && self.command.as_ref().map(|(id, c)| (*id, c)) == leading_command(summary)
    }
}

struct RetainedCounter {
    caption: Caption,
    entity: Entity,
    summary: String,
    slot: FactionSlot,
}

#[derive(Clone, Copy, Debug)]
struct FactionSlot {
    rank: usize,
    count: usize,
}

/// Exceptional zoom/density observations, independent of membership and counts.
/// These let inspection/verification report obscured totals instead of silently
/// treating retained-but-covered widgets as readable map information.
#[derive(Default, Resource)]
pub(crate) struct MacroCounterDiagnostics {
    pub(crate) visible: usize,
    projection: Vec<(MacroKey, Region, bool)>,
    pub(crate) overlapping_pairs: usize,
    pub(crate) completely_covered: Vec<MacroKey>,
    by_top: Vec<(usize, f32)>,
    covering: Vec<Region>,
}

impl MacroCounterDiagnostics {
    /// Sweep in screen Y. The prefix maximum bottom edge bounds the earliest
    /// possible overlap even for shifted or variable-height counters. Retain
    /// the original paint order when breaking ties and publishing results.
    fn update_overlap(&mut self) {
        self.visible = self.projection.len();
        self.overlapping_pairs = 0;
        self.completely_covered.clear();
        self.by_top.clear();
        self.by_top.extend((0..self.visible).map(|i| (i, 0.)));
        let faces = &self.projection;
        self.by_top
            .sort_unstable_by(|a, b| faces[a.0].1.min.y.total_cmp(&faces[b.0].1.min.y));
        let mut bottom = f32::NEG_INFINITY;
        for (i, prefix) in &mut self.by_top {
            bottom = bottom.max(faces[*i].1.max.y);
            *prefix = bottom;
        }
        for (i, &(key, rect, selected)) in faces.iter().enumerate() {
            let first = self.by_top.partition_point(|&(_, max)| max <= rect.min.y);
            self.covering.clear();
            for &(j, _) in &self.by_top[first..] {
                let (_, other, above) = faces[j];
                if other.min.y >= rect.max.y {
                    break;
                }
                if (above, j) > (selected, i) && rect.overlaps(other) {
                    self.covering.push(other);
                }
            }
            self.overlapping_pairs += self.covering.len();
            if !self.covering.is_empty() && completely_covered(rect, &self.covering) {
                self.completely_covered.push(key);
            }
        }
    }
}

/// Source changes reconcile keys. Camera movement only projects these widgets.
/// Capacity follows the actual known occupied macro/faction set, without a cap.
#[derive(Default, Resource)]
struct MacroCounterPool {
    layer: Option<Entity>,
    entries: BTreeMap<MacroKey, RetainedCounter>,
    generation: Option<u64>,
}

/// Largest local higher command first, with stable-ID tie breaking. Remaining
/// Battalions may be independent, never infer an Army from a regional total.
fn leading_command(summary: &MacroSummary) -> Option<(ech_sim::FormationId, &RegionalCommand)> {
    summary
        .commands
        .iter()
        .min_by_key(|(id, command)| (std::cmp::Reverse(command.battalions), **id))
        .map(|(&id, command)| (id, command))
}

fn command_label(key: MacroKey, command: &RegionalCommand) -> &str {
    command
        .label
        .strip_prefix(key.faction.technical_label())
        .and_then(|label| label.strip_prefix(' '))
        .unwrap_or(&command.label)
}

pub(crate) fn total_content(key: MacroKey, summary: &MacroSummary) -> CounterContent {
    let command = leading_command(summary);
    CounterContent {
        faction: key.faction,
        symbol: crate::counter_style::SupportCaption::read(&summary.profile_counts)
            .mark
            .map_or(CounterSymbol::ForceTotal, CounterSymbol::RegionalSupport),
        echelon: None,
        count: if summary.battalions == 0 {
            "HQ only".into()
        } else if command.is_some() && summary.headquarters != 0 {
            format!("{} BN HQ{}", summary.battalions, summary.headquarters)
        } else {
            format!("{} BN", summary.battalions)
        },
        supplement: if let Some((id, command)) = command {
            let mixed = if command.battalions < summary.battalions {
                " +"
            } else {
                ""
            };
            let label = command_label(key, command);
            if label.chars().count() <= 9 {
                format!("{label}{mixed}")
            } else {
                let grade = if command.kind == ech_sim::FormationKind::Army {
                    "A"
                } else {
                    "C"
                };
                format!("{grade}{}{mixed}", id.value())
            }
        } else {
            // A fixed-size badge must also fit mixed stacks. Detailed
            // counts stay on the local inspection and breakdown surfaces.
            let mut composition = if summary.profile_counts.len() > 1 {
                "MIX".to_owned()
            } else {
                profile_composition(&summary.profile_counts)
            };
            if summary.headquarters > 0 {
                if !composition.is_empty() {
                    composition.push(' ');
                }
                composition.push_str(&format!("HQ{}", summary.headquarters));
            }
            composition
        },
        activity: "",
        bars: None,
        selected: false,
    }
}

fn total_summary(key: MacroKey, summary: &MacroSummary) -> String {
    if let Some((_, command)) = leading_command(summary) {
        let others = summary.battalions.saturating_sub(command.battalions);
        let suffix = if others == 0 {
            "Click to inspect local forces".to_owned()
        } else {
            format!("Other forces · {others} BN · Inspect")
        };
        return format!(
            "{} · {} BN · {} HQ\n{}/{} BN · {}\n{suffix}",
            key.faction,
            summary.battalions,
            summary.headquarters,
            command.battalions,
            command.total_battalions,
            command_label(key, command),
        );
    }
    let headquarters = if summary.headquarters == 0 {
        String::new()
    } else {
        format!(" | {} physical HQs", summary.headquarters)
    };
    format!(
        "Macro {} | Side {}\n{} local combat BN{} | {}\nClick: inspect local forces",
        key.macro_id,
        key.faction,
        summary.battalions,
        headquarters,
        profile_composition(&summary.profile_counts)
    )
}

fn regional_caption(
    key: MacroKey,
    summary: &MacroSummary,
    transporting: usize,
) -> (CounterContent, String) {
    let mut content = total_content(key, summary);
    let mut text = total_summary(key, summary);
    if let Some(label) = crate::counter_style::SupportCaption::read(&summary.profile_counts).label()
    {
        text = format!(
            "{} · {} BN · {} HQ\n{label}\nClick to inspect local forces",
            key.faction, summary.battalions, summary.headquarters
        );
    }
    if transporting > 0 {
        content.count.insert_str(0, "» ");
        if let Some(last) = text.rfind('\n') {
            text.truncate(last);
        }
        text.push_str(&format!("\n{transporting} redeploying · Inspect"));
    }
    (content, text)
}

fn selected_total(
    key: MacroKey,
    inspector: &InspectorState,
    selection: &MapSelection,
    summary: Option<&MacroSummary>,
) -> bool {
    (inspector.focus() == InspectorFocus::Local
        && inspector.local_inspection() == Some(LocalInspection::Macro(key)))
        || summary.is_some_and(|summary| {
            // Both lists use stable sorted IDs. A large box selection should
            // not be traversed in full once per region.
            let selected = selection.units();
            if selected.len() <= summary.units.len() {
                selected
                    .iter()
                    .any(|id| summary.units.binary_search(&id).is_ok())
            } else {
                summary.units.iter().any(|&id| selected.contains(id))
            }
        })
}

/// Selection changes invalidate summary outlines. Camera/hover changes do not
/// traverse cached members again, and never query effective hierarchy.
#[derive(Default)]
pub(crate) struct CounterSelectionStamp {
    generation: Option<u64>,
    units: crate::selection::UnitSelection,
    highlight: Option<u64>,
    formations: Option<u64>,
    local: Option<LocalInspection>,
}
impl CounterSelectionStamp {
    pub(crate) fn refresh(
        &mut self,
        generation: u64,
        selection: &MapSelection,
        highlight: Option<&crate::units::FormationHighlight>,
        formations: Option<&crate::operational_ui::FormationSelection>,
        inspector: &InspectorState,
    ) -> bool {
        let highlight = highlight.map(|h| h.rebuilds);
        let formations = formations.map(|f| f.revision());
        let local = (inspector.focus() == InspectorFocus::Local)
            .then(|| inspector.local_inspection())
            .flatten();
        if self.generation == Some(generation)
            && self.units == *selection.units()
            && self.highlight == highlight
            && self.formations == formations
            && self.local == local
        {
            return false;
        }
        self.generation = Some(generation);
        if self.units != *selection.units() {
            self.units = selection.units().clone();
        }
        self.highlight = highlight;
        self.formations = formations;
        self.local = local;
        true
    }
}
#[derive(Default)]
struct MacroSelectedCounters {
    stamp: CounterSelectionStamp,
    keys: BTreeMap<MacroKey, Option<Color>>,
}

fn reconcile_counters(
    mut commands: Commands,
    cache: Res<MacroUnitCache>,
    mut pool: ResMut<MacroCounterPool>,
    mut contents: Query<&mut CounterContent, With<MacroCounter>>,
    overview: Option<Res<Overview>>,
) {
    // The source cache stays current for the inspector. A hidden layer
    // needs neither its first allocation nor repeated text reconciliation.
    if overview.is_some_and(|view| !view.enabled) || pool.generation == Some(cache.generation) {
        return;
    }
    let layer = *pool.layer.get_or_insert_with(|| {
        commands
            .spawn((
                Name::new("Macro force counter layer"),
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                GlobalZIndex(12),
                bevy::ui::FocusPolicy::Pass,
            ))
            .id()
    });
    let removed = pool
        .entries
        .keys()
        .filter(|key| !cache.summaries.contains_key(key))
        .copied()
        .collect::<Vec<_>>();
    for key in removed {
        if let Some(old) = pool.entries.remove(&key) {
            commands.entity(old.entity).despawn();
        }
    }
    for (&key, summary) in &cache.summaries {
        let transporting = cache.transport_count(&summary.units);
        let paired = cache.summaries.contains_key(&MacroKey {
            faction: key.faction.opposite(),
            ..key
        });
        let slot = FactionSlot {
            rank: usize::from(paired && key.faction > key.faction.opposite()),
            count: 1 + usize::from(paired),
        };
        if let Some(entry) = pool.entries.get_mut(&key) {
            entry.slot = slot;
            if entry.caption.matches(summary, transporting) {
                continue;
            }
            entry.caption = Caption::new(summary, transporting);
            let (content, text) = regional_caption(key, summary, transporting);
            if let Ok(mut current) = contents.get_mut(entry.entity)
                && !current.same_summary(&content)
            {
                let selected = current.selected;
                *current = content;
                current.selected = selected;
            }
            if entry.summary != text {
                entry.summary = text;
            }
        } else {
            let (content, text) = regional_caption(key, summary, transporting);
            let entity = counter_style::spawn_counter(&mut commands, FORCE_TOTAL_SIZE);
            commands.entity(entity).insert((
                Name::new(format!(
                    "Macro {} Side {} force total",
                    key.macro_id, key.faction
                )),
                MacroCounter(key),
                content,
                ZIndex(0),
                crate::units::CounterLabelObstacle,
            ));
            commands.entity(layer).add_child(entity);
            pool.entries.insert(
                key,
                RetainedCounter {
                    caption: Caption::new(summary, transporting),
                    entity,
                    summary: text,
                    slot,
                },
            );
        }
    }
    pool.generation = Some(cache.generation);
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Region {
    min: Vec2,
    max: Vec2,
}
impl Region {
    fn contains(self, point: Vec2) -> bool {
        point.cmpge(self.min).all() && point.cmple(self.max).all()
    }

    fn overlaps(self, other: Self) -> bool {
        self.min.x < other.max.x
            && self.max.x > other.min.x
            && self.min.y < other.max.y
            && self.max.y > other.min.y
    }
}

/// Visible anchors always receive their fixed faction slot. Optional labels,
/// physical HQs, other totals and inspector surfaces never remove a summary.
fn projected_region(slot: FactionSlot, point: Vec2, viewport: Region) -> Option<Region> {
    if !point.is_finite() || !viewport.contains(point) {
        return None;
    }
    let height =
        FORCE_TOTAL_SIZE.y * slot.count as f32 + STACK_GAP * slot.count.saturating_sub(1) as f32;
    let offset = Vec2::new(
        -FORCE_TOTAL_SIZE.x * 0.5,
        -height * 0.5 + slot.rank as f32 * (FORCE_TOTAL_SIZE.y + STACK_GAP),
    );
    let min = point + offset;
    Some(Region {
        min,
        max: min + FORCE_TOTAL_SIZE,
    })
}

/// Exact rectangular union coverage for the small projected counter set. Each
/// stripe uses only rectangle edges; no pixels or simulation facts are scanned.
fn completely_covered(target: Region, covering: &[Region]) -> bool {
    let mut edges = vec![target.min.x, target.max.x];
    for region in covering.iter().filter(|region| target.overlaps(**region)) {
        edges.extend([
            region.min.x.max(target.min.x),
            region.max.x.min(target.max.x),
        ]);
    }
    edges.sort_by(f32::total_cmp);
    edges.dedup();
    edges.windows(2).all(|edge| {
        let x = (edge[0] + edge[1]) * 0.5;
        let mut spans = covering
            .iter()
            .filter(|region| region.min.x <= x && region.max.x >= x)
            .map(|region| {
                (
                    region.min.y.max(target.min.y),
                    region.max.y.min(target.max.y),
                )
            })
            .filter(|(min, max)| max > min)
            .collect::<Vec<_>>();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut top = target.min.y;
        for (start, end) in spans {
            if start > top {
                return false;
            }
            top = top.max(end);
        }
        top >= target.max.y
    })
}

#[derive(SystemParam)]
struct View<'w, 's> {
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cameras: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<Camera3d>>,
    scale: Res<'w, UiScale>,
    hud: Option<Res<'w, crate::hud::HudLayout>>,
    overview: Res<'w, Overview>,
    cache: Res<'w, MacroUnitCache>,
    selection: Res<'w, MapSelection>,
    highlight: Option<Res<'w, crate::units::FormationHighlight>>,
}

type Surfaces<'w, 's> = Query<
    'w,
    's,
    (
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
        &'static Visibility,
        &'static Node,
    ),
    (With<UiPointerSurface>, Without<MacroCounter>),
>;

type Widgets<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Node,
        &'static mut Visibility,
        &'static mut BorderColor,
        &'static mut CounterContent,
        &'static mut CounterAnchor,
        &'static mut ZIndex,
    ),
    With<MacroCounter>,
>;

fn complete_macro_browse(
    input: &SelectionGestureInput,
    gesture: &mut UiSelectionGesture<MacroKey>,
    hovered: Option<MacroKey>,
    context: &mut SelectionContext,
    inspector: &mut InspectorState,
) {
    if context.terrain_drafting() {
        gesture.cancel();
        return;
    }
    let Some((key, _)) = input.complete_action(gesture, hovered) else {
        return;
    };
    context.activate_inspection();
    inspector.focus_macro(key);
    if let Some(overlaps) = context.overlaps.as_deref_mut() {
        overlaps.request(LocalInspection::Macro(key));
    }
}

#[allow(clippy::too_many_arguments)]
fn project_counters(
    view: View,
    input: SelectionGestureInput,
    mut gesture: Local<UiSelectionGesture<MacroKey>>,
    mut requests: ResMut<MacroOverviewState>,
    pool: Res<MacroCounterPool>,
    mut hover: ResMut<MacroCounterHover>,
    mut inspector: ResMut<InspectorState>,
    mut context: SelectionContext,
    mut widgets: Widgets,
    surfaces: Surfaces,
    mut capture: ResMut<UiInputCapture>,
    mut diagnostics: ResMut<MacroCounterDiagnostics>,
    mut selected_cache: Local<MacroSelectedCounters>,
) {
    hover.target = None;
    if let Some(overlaps) = context.overlaps.as_deref_mut() {
        overlaps.publish(crate::overview::RepresentationLevel::Macro, []);
    }
    if let Some(key) = requests.requested.take()
        && view.cache.summaries.contains_key(&key)
    {
        context.activate_inspection();
        inspector.focus_macro(key);
    }
    // A transition out hides the last projected rows once. On subsequent
    // frames there is no hidden regional geometry to lay out or hit-test.
    if !view.overview.enabled && diagnostics.projection.is_empty() {
        gesture.cancel();
        return;
    }
    let Some((window, (camera, transform))) =
        view.windows.single().ok().zip(view.cameras.single().ok())
    else {
        gesture.cancel();
        return;
    };
    let ui = UiScaleContext::from_window(window, view.scale.0);
    let viewport = camera.logical_viewport_rect().unwrap_or(Rect::from_corners(
        Vec2::ZERO,
        Vec2::new(window.width(), window.height()),
    ));
    let viewport = Region {
        min: ui.screen_to_ui(viewport.min).unwrap_or(Vec2::ZERO),
        max: ui.screen_to_ui(viewport.max).unwrap_or(ui.logical_size()),
    };
    let view_rect = Rect::from_corners(viewport.min, viewport.max);
    let playable = view
        .hud
        .as_deref()
        .and_then(|hud| crate::playable_encounter::usable_map(view_rect, |role| hud.rect(role)))
        .unwrap_or(view_rect);
    if view.overview.enabled
        && selected_cache.stamp.refresh(
            view.cache.generation,
            &view.selection,
            view.highlight.as_deref(),
            context.formations.as_deref(),
            &inspector,
        )
    {
        selected_cache.keys = view
            .cache
            .summaries
            .iter()
            .filter_map(|(&key, summary)| {
                let accent = if selected_total(key, &inspector, &view.selection, Some(summary)) {
                    None
                } else {
                    Some(
                        view.highlight
                            .as_deref()
                            .filter(|h| !h.units.is_empty())?
                            .accent_for(&summary.units)?,
                    )
                };
                Some((key, accent))
            })
            .collect();
    }
    let mut projected = Vec::new();
    if view.overview.enabled {
        for (rank, (&key, entry)) in pool.entries.iter().enumerate() {
            let Some(geometry) = view.cache.geometry.get(&key.macro_id) else {
                continue;
            };
            let Some(point) = camera
                .world_to_viewport(transform, geometry.center)
                .ok()
                .and_then(|point| ui.screen_to_ui(point))
            else {
                continue;
            };
            let Some(mut region) = projected_region(entry.slot, point, viewport) else {
                continue;
            };
            // Translate the pair as a unit, retaining one world anchor and
            // the same screen rectangles for paint, overlap cycling and picking.
            let stack_height = FORCE_TOTAL_SIZE.y * entry.slot.count as f32
                + STACK_GAP * entry.slot.count.saturating_sub(1) as f32;
            let stack = Rect::from_center_size(point, Vec2::new(FORCE_TOTAL_SIZE.x, stack_height));
            let delta = crate::counter_access::keep_in_map(playable, point, stack).min - stack.min;
            region.min += delta;
            region.max += delta;
            let selected = selected_cache.keys.contains_key(&key);
            projected.push((key, entry, point, region, selected, rank));
        }
    }
    if let Some(overlaps) = context.overlaps.as_deref_mut() {
        overlaps.publish(
            crate::overview::RepresentationLevel::Macro,
            projected.iter().map(|(key, _, _, rect, _, _)| {
                (
                    LocalInspection::Macro(*key),
                    Rect::from_corners(rect.min, rect.max),
                )
            }),
        );
    }
    let geometry = projected
        .iter()
        .map(|(key, _, _, rect, selected, _)| (*key, *rect, *selected));
    if !diagnostics.projection.iter().copied().eq(geometry.clone()) {
        diagnostics.projection.clear();
        diagnostics.projection.extend(geometry);
        diagnostics.update_overlap();
    }
    let pointer_blocked = capture.blocks_counter_click()
        || window.physical_cursor_position().is_some_and(|point| {
            surfaces
                .iter()
                .any(|(node, transform, inherited, visible, layout)| {
                    *visible != Visibility::Hidden
                        && inherited.get()
                        && layout.display != Display::None
                        && node.contains_point(*transform, point)
                })
        });
    // One priority determines both draw order and clicks where fixed slots
    // overlap. Neither summary is relocated or discarded.
    let hovered = (!pointer_blocked)
        .then(|| ui.cursor_to_ui(window.cursor_position()))
        .flatten()
        .and_then(|cursor| {
            projected
                .iter()
                .filter(|(_, _, _, region, _, _)| region.contains(cursor))
                .max_by_key(|(_, _, _, _, selected, rank)| (*selected, *rank))
        });
    if let Some((key, entry, _, region, _, _)) = hovered {
        hover.target = Some(MacroHoverTarget {
            key: *key,
            min: region.min,
            max: region.max,
        });
        if hover.summary != entry.summary {
            hover.summary.clone_from(&entry.summary);
        }
        if !context.terrain_drafting()
            && !input.mouse.as_deref().is_some_and(|mouse| {
                crate::selection::direct_order_pointer(mouse, input.keys.as_deref())
            })
        {
            capture.capture_counter_pointer(input.mouse.as_deref());
        }
    }
    complete_macro_browse(
        &input,
        &mut gesture,
        hovered.map(|(key, _, _, _, _, _)| *key),
        &mut context,
        &mut inspector,
    );
    for (id, entry) in &pool.entries {
        let Ok((mut node, mut visible, mut border, mut content, mut anchor, mut z)) =
            widgets.get_mut(entry.entity)
        else {
            continue;
        };
        let found = projected
            .binary_search_by_key(id, |item| item.0)
            .ok()
            .and_then(|i| projected.get(i));
        if let Some((key, _, point, region, selected, rank)) = found {
            if node.left != px(region.min.x) {
                node.left = px(region.min.x);
            }
            if node.top != px(region.min.y) {
                node.top = px(region.min.y);
            }
            if node.display != Display::Flex {
                node.display = Display::Flex;
            }
            visible.set_if_neq(Visibility::Inherited);
            if content.selected != *selected {
                content.selected = *selected;
            }
            anchor.set_if_neq(CounterAnchor(Some(*point - region.min)));
            let priority = rank + if *selected { pool.entries.len() } else { 0 };
            z.set_if_neq(ZIndex(i32::try_from(priority).unwrap_or(i32::MAX)));
            border.set_if_neq(BorderColor::all(counter_style::selection_outline(
                selected_cache.keys.get(key),
                hover.target.is_some_and(|target| target.key == *key),
            )));
        } else {
            if node.display != Display::None {
                node.display = Display::None;
            }
            visible.set_if_neq(Visibility::Hidden);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macro_units::MacroId;
    use ech_sim::FactionId;
    fn key(id: u32, faction: FactionId) -> MacroKey {
        MacroKey {
            macro_id: MacroId::Imported(id),
            faction,
        }
    }

    #[test]
    fn macro_browse_history_does_not_leave_an_old_area_highlighted_after_member_moves() {
        let previous = key(7, FactionId::SideA);
        let current = key(8, FactionId::SideA);
        let mut inspector = InspectorState::default();
        inspector.focus_macro(previous);
        let mut selection = MapSelection::default();
        selection.select_unit(ech_sim::UnitId::new(1001), FactionId::SideA, false);
        let empty = MacroSummary::default();
        let occupied = MacroSummary {
            battalions: 1,
            units: vec![ech_sim::UnitId::new(1001)],
            ..default()
        };
        assert!(selected_total(
            previous,
            &inspector,
            &selection,
            Some(&empty)
        ));
        inspector.focus_unit();
        assert_eq!(
            inspector.local_inspection(),
            Some(LocalInspection::Macro(previous))
        );
        assert!(!selected_total(
            previous,
            &inspector,
            &selection,
            Some(&empty)
        ));
        assert!(selected_total(
            current,
            &inspector,
            &selection,
            Some(&occupied)
        ));
        inspector.focus_formation();
        assert!(!selected_total(
            previous,
            &inspector,
            &selection,
            Some(&empty)
        ));
    }

    #[test]
    fn macro_browse_request_preserves_unit_and_formation_selection_without_commands() {
        let target = key(7, FactionId::SideA);
        let mut app = App::new();
        app.init_resource::<MacroOverviewState>()
            .init_resource::<MacroCounterPool>()
            .init_resource::<MacroCounterHover>()
            .init_resource::<MacroCounterDiagnostics>()
            .init_resource::<MacroUnitCache>()
            .init_resource::<InspectorState>()
            .init_resource::<MapSelection>()
            .init_resource::<Overview>()
            .init_resource::<UiScale>()
            .init_resource::<UiInputCapture>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<crate::operational_ui::FormationSelection>()
            .init_resource::<crate::toolbar::ToolbarState>()
            .init_resource::<crate::toolbar::ActiveMapTool>()
            .init_resource::<crate::simulation::CommandQueue>()
            .add_systems(Update, project_counters);
        app.world_mut()
            .resource_mut::<MacroUnitCache>()
            .summaries
            .insert(
                target,
                MacroSummary {
                    battalions: 1,
                    ..default()
                },
            );
        app.world_mut().resource_mut::<MapSelection>().select_unit(
            ech_sim::UnitId::new(1001),
            FactionId::SideA,
            false,
        );
        app.world_mut()
            .resource_mut::<crate::operational_ui::FormationSelection>()
            .select(ech_sim::FormationId::new(110));
        *app.world_mut()
            .resource_mut::<crate::toolbar::ActiveMapTool>() = crate::toolbar::ActiveMapTool::Move;
        app.world_mut()
            .resource_mut::<MacroOverviewState>()
            .show_macro(target);
        app.update();
        assert_eq!(
            app.world().resource::<InspectorState>().focus(),
            InspectorFocus::Local
        );
        assert_eq!(
            app.world().resource::<InspectorState>().local_inspection(),
            Some(LocalInspection::Macro(target))
        );
        assert_eq!(
            app.world().resource::<MapSelection>().selected_unit(),
            Some(ech_sim::UnitId::new(1001))
        );
        assert_eq!(
            app.world()
                .resource::<crate::operational_ui::FormationSelection>()
                .selected(),
            Some(ech_sim::FormationId::new(110))
        );
        assert_eq!(
            *app.world().resource::<crate::toolbar::ActiveMapTool>(),
            crate::toolbar::ActiveMapTool::None
        );
        assert!(
            app.world()
                .resource::<crate::simulation::CommandQueue>()
                .is_empty()
        );
        assert!(app.world().resource::<MacroCounterHover>().target.is_none());
    }

    #[test]
    fn macro_mixed_command_badge_keeps_regional_total_and_independent_remainder() {
        let region = key(7, FactionId::SideA);
        let mut summary = MacroSummary {
            battalions: 13,
            headquarters: 2,
            ..default()
        };
        for id in [3, 2] {
            summary.commands.insert(
                ech_sim::FormationId::new(id),
                RegionalCommand {
                    label: format!("{} Corps {id}", region.faction.technical_label()),
                    kind: ech_sim::FormationKind::ArmyCorps,
                    battalions: 5,
                    total_battalions: 12,
                },
            );
        }
        let face = total_content(region, &summary);
        assert_eq!(face.count, "13 BN HQ2");
        assert_eq!(face.supplement, "Corps 2 +");
        assert_eq!(face.echelon, None);
        let hint = total_summary(region, &summary);
        assert!(hint.contains("5/12 BN · Corps 2"));
        assert!(hint.contains("Other forces · 8 BN"));
    }

    #[test]
    fn macro_combat_support_captions_follow_actual_profiles_and_bound_mixed_labels() {
        use ech_sim::{BattalionType, CombatProfileId};
        let region = key(7, FactionId::SideA);
        for kind in BattalionType::SUPPORT {
            let summary = MacroSummary {
                battalions: 3,
                profile_counts: BTreeMap::from([(CombatProfileId::for_battalion(kind), 3)]),
                ..default()
            };
            let (face, hint) = regional_caption(region, &summary, 1);
            assert!(face.symbol.force_total());
            assert_eq!(face.symbol.label(), CounterSymbol::from(kind).label());
            assert!(hint.contains(face.symbol.label()) && hint.contains("redeploying"));
        }
        let summary = MacroSummary {
            battalions: BattalionType::ALL.len(),
            profile_counts: BattalionType::ALL
                .into_iter()
                .map(|kind| (CombatProfileId::for_battalion(kind), 1))
                .collect(),
            ..default()
        };
        let (face, hint) = regional_caption(region, &summary, 0);
        assert_eq!(face.count, format!("{} BN", BattalionType::ALL.len()));
        let label = hint.lines().nth(1).unwrap();
        assert_eq!(label, "Art LMHS · AT LH · AA LH · Eng");
        assert!(label.chars().count() <= 31);
    }

    #[test]
    fn macro_artillery_keeps_the_same_force_total_and_named_classes_at_regional_zoom() {
        use ech_sim::{BattalionType::*, CombatProfileId};
        let region = key(7, FactionId::SideB);
        let mut summary = MacroSummary {
            battalions: 2,
            headquarters: 1,
            profile_counts: BTreeMap::from([(CombatProfileId::for_battalion(HeavyArtillery), 2)]),
            ..default()
        };
        let (face, hint) = regional_caption(region, &summary, 0);
        assert!(face.symbol.force_total());
        assert_eq!(face.symbol.label(), "heavy artillery");
        assert_eq!(face.count, "2 BN");
        assert_eq!(face.echelon, None);
        assert!(hint.contains("heavy artillery"));
        summary
            .profile_counts
            .insert(CombatProfileId::for_battalion(LightArtillery), 1);
        summary.battalions += 1;
        let (mixed, hint) = regional_caption(region, &summary, 1);
        assert!(mixed.symbol.force_total());
        assert_eq!(mixed.symbol.label(), "mixed with artillery");
        assert!(hint.contains("Artillery · L/H") && hint.contains("redeploying"));
        assert_eq!(
            crate::counter_style::counter_size(&mixed, Vec2::ZERO),
            crate::counter_style::FORCE_TOTAL_SIZE
        );
    }

    #[test]
    fn macro_force_total_keeps_battalions_and_hqs_separate_without_invented_formation() {
        let summary = MacroSummary {
            battalions: 12,
            headquarters: 2,
            ..default()
        };
        let content = total_content(key(7, FactionId::SideA), &summary);
        assert_eq!(content.count, "12 BN");
        assert_eq!(content.supplement, "HQ2");
        assert_eq!(content.echelon, None);
        assert_eq!(content.bars, None);
        assert_eq!(content.symbol, CounterSymbol::ForceTotal);
        let hq_only = total_content(
            key(7, FactionId::SideB),
            &MacroSummary {
                headquarters: 1,
                ..default()
            },
        );
        assert_eq!(hq_only.count, "HQ only");
        assert_eq!(hq_only.supplement, "HQ1");
    }

    #[test]
    fn macro_force_projection_keeps_every_visible_anchor_and_both_fixed_faction_slots() {
        let viewport = Region {
            min: Vec2::ZERO,
            max: Vec2::new(1000., 800.),
        };
        for point in [
            Vec2::new(1., 1.),
            Vec2::new(500., 400.),
            Vec2::new(999., 799.),
        ] {
            let a = projected_region(FactionSlot { rank: 0, count: 2 }, point, viewport).unwrap();
            let b = projected_region(FactionSlot { rank: 1, count: 2 }, point, viewport).unwrap();
            let only =
                projected_region(FactionSlot { rank: 0, count: 1 }, point, viewport).unwrap();
            assert_eq!((only.min + only.max) * 0.5, point);
            assert_eq!((a.min + b.max) * 0.5, point);
            assert_eq!(b.min.y - a.max.y, STACK_GAP);
            assert!(!a.overlaps(b));
            assert_eq!(a.max - a.min, FORCE_TOTAL_SIZE);
            assert_eq!(b.max - b.min, FORCE_TOTAL_SIZE);
            assert_eq!(
                projected_region(FactionSlot { rank: 0, count: 2 }, point, viewport),
                Some(a)
            );
        }
        assert!(
            projected_region(
                FactionSlot { rank: 0, count: 1 },
                Vec2::new(-1., 400.),
                viewport
            )
            .is_none()
        );
    }

    #[test]
    fn macro_overlap_sweep_matches_all_pairs_including_selected_and_edge_touches() {
        let mut d = MacroCounterDiagnostics::default();
        for i in 0u32..240 {
            let min = Vec2::new(
                ((i * 37) % 12) as f32 * 45. - 80.,
                ((i * 17) % 25) as f32 * 12. - 45.,
            );
            let rect = Region {
                min,
                max: min + Vec2::new(112., if i.is_multiple_of(7) { 80. } else { 36. }),
            };
            d.projection
                .push((key(i, FactionId::SideA), rect, i.is_multiple_of(6)));
        }
        d.projection
            .push((key(240, FactionId::SideA), d.projection[0].1, true));
        d.update_overlap();
        let mut pairs = 0;
        let mut covered = Vec::new();
        for (i, &(key, target, selected)) in d.projection.iter().enumerate() {
            pairs += d.projection[i + 1..]
                .iter()
                .filter(|(_, other, _)| target.overlaps(*other))
                .count();
            let above = d
                .projection
                .iter()
                .enumerate()
                .filter_map(|(j, &(_, other, chosen))| {
                    ((chosen, j) > (selected, i) && target.overlaps(other)).then_some(other)
                })
                .collect::<Vec<_>>();
            if completely_covered(target, &above) {
                covered.push(key);
            }
        }
        assert!(pairs > 0 && !covered.is_empty());
        assert_eq!(d.overlapping_pairs, pairs);
        assert_eq!(d.completely_covered, covered);
        d.projection.clear();
        d.update_overlap();
        assert!(d.completely_covered.is_empty());
        assert_eq!(d.overlapping_pairs, 0);
    }

    #[test]
    fn macro_force_diagnostics_detect_union_occlusion_without_culling_the_source() {
        let target = Region {
            min: Vec2::ZERO,
            max: Vec2::new(112., 36.),
        };
        let left = Region {
            min: Vec2::ZERO,
            max: Vec2::new(56., 36.),
        };
        let right = Region {
            min: Vec2::new(56., 0.),
            max: Vec2::new(112., 36.),
        };
        assert!(!completely_covered(target, &[]));
        assert!(!completely_covered(target, &[left]));
        assert!(completely_covered(target, &[left, right]));
        assert!(completely_covered(target, &[target]));
        let gap = Region {
            min: Vec2::new(57., 0.),
            ..right
        };
        assert!(!completely_covered(target, &[left, gap]));
    }

    #[test]
    fn macro_hidden_layer_delays_allocation_and_text_updates_until_visible() {
        let mut app = App::new();
        app.init_resource::<MacroUnitCache>()
            .init_resource::<MacroCounterPool>()
            .init_resource::<Overview>()
            .add_systems(Update, reconcile_counters);
        let region = key(7, FactionId::SideA);
        app.world_mut()
            .resource_mut::<MacroUnitCache>()
            .summaries
            .insert(region, MacroSummary::default());
        app.update();
        assert!(
            app.world()
                .resource::<MacroCounterPool>()
                .entries
                .is_empty()
        );
        app.world_mut().resource_mut::<Overview>().toggle();
        app.update();
        let entity = app.world().resource::<MacroCounterPool>().entries[&region].entity;
        app.world_mut().resource_mut::<Overview>().force_micro();
        {
            let mut cache = app.world_mut().resource_mut::<MacroUnitCache>();
            cache.summaries.get_mut(&region).unwrap().battalions = 4;
            cache.generation += 1;
        }
        app.update();
        assert_eq!(
            app.world().get::<CounterContent>(entity).unwrap().count,
            "HQ only"
        );
        app.world_mut().resource_mut::<Overview>().toggle();
        app.world_mut().resource_mut::<Overview>().toggle();
        app.update();
        assert_eq!(
            app.world().get::<CounterContent>(entity).unwrap().count,
            "4 BN"
        );
    }

    #[test]
    fn macro_force_pool_has_no_32_entry_cap_and_source_changes_preserve_existing_entities() {
        let mut app = App::new();
        app.init_resource::<MacroUnitCache>()
            .init_resource::<MacroCounterPool>()
            .add_systems(Update, reconcile_counters);
        {
            let mut cache = app.world_mut().resource_mut::<MacroUnitCache>();
            for id in 0..70 {
                cache.summaries.insert(
                    key(id, FactionId::SideA),
                    MacroSummary {
                        battalions: id as usize + 1,
                        ..default()
                    },
                );
            }
            cache.generation = 1;
        }
        app.update();
        let entities = app
            .world()
            .resource::<MacroCounterPool>()
            .entries
            .iter()
            .map(|(key, entry)| (*key, entry.entity))
            .collect::<BTreeMap<_, _>>();
        assert_eq!(entities.len(), 70);
        app.update();
        assert_eq!(app.world().resource::<MacroCounterPool>().entries.len(), 70);
        {
            let mut cache = app.world_mut().resource_mut::<MacroUnitCache>();
            cache
                .summaries
                .get_mut(&key(0, FactionId::SideA))
                .unwrap()
                .battalions = 9;
            cache.generation += 1;
        }
        app.update();
        for (key, entity) in &entities {
            assert_eq!(
                app.world().resource::<MacroCounterPool>().entries[key].entity,
                *entity
            );
        }
        assert_eq!(
            app.world()
                .get::<CounterContent>(entities[&key(0, FactionId::SideA)])
                .unwrap()
                .count,
            "9 BN"
        );
    }
    #[test]
    fn macro_force_composition_uses_existing_profiles_with_separate_hq_total() {
        let summary = MacroSummary {
            battalions: 12,
            headquarters: 2,
            profile_counts: BTreeMap::from([(ech_sim::CombatProfileId::InfantryBattalion, 12)]),
            ..default()
        };
        let content = total_content(key(7, FactionId::SideA), &summary);
        assert_eq!(content.count, "12 BN");
        assert_eq!(content.supplement, "INF12 HQ2");
    }
    #[test]
    fn overview_selection_cache_ignores_camera_modes_and_hex_hover_but_tracks_membership() {
        let mut stamp = CounterSelectionStamp::default();
        let mut selection = MapSelection::default();
        let mut inspector = InspectorState::default();
        let mut formations = crate::operational_ui::FormationSelection::default();
        let mut highlight = crate::units::FormationHighlight::default();
        assert!(stamp.refresh(
            1,
            &selection,
            Some(&highlight),
            Some(&formations),
            &inspector
        ));
        for q in -5..5 {
            selection.set_hovered(Some(ech_core::MicroHexCoord::new(q, 0)));
            selection.set_selected(Some(ech_core::MicroHexCoord::new(q, 1)));
            assert!(!stamp.refresh(
                1,
                &selection,
                Some(&highlight),
                Some(&formations),
                &inspector
            ));
        }
        selection.select_unit(ech_sim::UnitId::new(1001), FactionId::SideA, false);
        assert!(stamp.refresh(
            1,
            &selection,
            Some(&highlight),
            Some(&formations),
            &inspector
        ));
        assert!(!stamp.refresh(
            1,
            &selection,
            Some(&highlight),
            Some(&formations),
            &inspector
        ));
        formations.select(ech_sim::FormationId::new(110));
        assert!(stamp.refresh(
            1,
            &selection,
            Some(&highlight),
            Some(&formations),
            &inspector
        ));
        highlight.rebuilds += 1;
        assert!(stamp.refresh(
            1,
            &selection,
            Some(&highlight),
            Some(&formations),
            &inspector
        ));
        inspector.focus_macro(key(7, FactionId::SideA));
        assert!(stamp.refresh(
            1,
            &selection,
            Some(&highlight),
            Some(&formations),
            &inspector
        ));
        assert!(stamp.refresh(
            2,
            &selection,
            Some(&highlight),
            Some(&formations),
            &inspector
        ));
        assert!(!stamp.refresh(
            2,
            &selection,
            Some(&highlight),
            Some(&formations),
            &inspector
        ));
    }
    #[test]
    fn macro_pointer_browse_completes_once_and_cancelled_drags_keep_source_selection() {
        #[derive(Resource)]
        struct Target(MacroKey);
        fn input(
            input: SelectionGestureInput,
            target: Res<Target>,
            mut gesture: Local<UiSelectionGesture<MacroKey>>,
            mut context: SelectionContext,
            mut inspector: ResMut<InspectorState>,
        ) {
            complete_macro_browse(
                &input,
                &mut gesture,
                Some(target.0),
                &mut context,
                &mut inspector,
            );
        }
        let simulation = crate::simulation::SimulationResource::provisional();
        let before = simulation.state().clone();
        let mut app = App::new();
        app.insert_resource(simulation)
            .insert_resource(Target(key(7, FactionId::SideA)))
            .init_resource::<MapSelection>()
            .init_resource::<InspectorState>()
            .init_resource::<crate::operational_ui::FormationSelection>()
            .init_resource::<crate::simulation::CommandQueue>()
            .init_resource::<crate::toolbar::ActiveMapTool>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, input);
        app.world_mut().resource_mut::<MapSelection>().select_unit(
            ech_sim::UnitId::new(1090),
            FactionId::SideA,
            false,
        );
        app.world_mut()
            .resource_mut::<crate::operational_ui::FormationSelection>()
            .select(ech_sim::FormationId::new(110));
        let mut window = Window::default();
        let point = Vec2::new(300., 200.);
        window.set_cursor_position(Some(point));
        let window = app.world_mut().spawn((window, PrimaryWindow)).id();
        for (cancel, map_tool) in [
            (true, crate::toolbar::ActiveMapTool::Move),
            (false, crate::toolbar::ActiveMapTool::Move),
            (false, crate::toolbar::ActiveMapTool::ObjectivePick),
            (false, crate::toolbar::ActiveMapTool::OffensiveDraw),
            (false, crate::toolbar::ActiveMapTool::OffensiveEdit),
            (false, crate::toolbar::ActiveMapTool::FallbackDraw),
        ] {
            *app.world_mut().resource_mut::<InspectorState>() = InspectorState::default();
            *app.world_mut()
                .resource_mut::<crate::toolbar::ActiveMapTool>() = map_tool;
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::ControlLeft);
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Left);
            app.update();
            assert_eq!(
                app.world().resource::<InspectorState>().local_inspection(),
                None,
                "press never opens a macro browser"
            );
            if cancel {
                app.world_mut()
                    .get_mut::<Window>(window)
                    .unwrap()
                    .set_cursor_position(Some(point + Vec2::new(40., 0.)));
                app.world_mut()
                    .resource_mut::<ButtonInput<MouseButton>>()
                    .clear();
                app.update();
                app.world_mut()
                    .get_mut::<Window>(window)
                    .unwrap()
                    .set_cursor_position(Some(point));
            }
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear();
            mouse.release(MouseButton::Left);
            app.update();
            let browse = !cancel && map_tool == crate::toolbar::ActiveMapTool::Move;
            assert_eq!(
                app.world().resource::<InspectorState>().local_inspection(),
                browse.then_some(LocalInspection::Macro(key(7, FactionId::SideA)))
            );
            assert_eq!(
                *app.world().resource::<crate::toolbar::ActiveMapTool>(),
                if browse {
                    crate::toolbar::ActiveMapTool::None
                } else {
                    map_tool
                }
            );
            assert_eq!(
                app.world()
                    .resource::<MapSelection>()
                    .units()
                    .iter()
                    .collect::<Vec<_>>(),
                [ech_sim::UnitId::new(1090)]
            );
            assert_eq!(
                app.world()
                    .resource::<crate::operational_ui::FormationSelection>()
                    .iter()
                    .collect::<Vec<_>>(),
                [ech_sim::FormationId::new(110)]
            );
            assert_eq!(
                app.world()
                    .resource::<crate::simulation::SimulationResource>()
                    .state(),
                &before
            );
            assert!(
                app.world()
                    .resource::<crate::simulation::CommandQueue>()
                    .is_empty()
            );
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .clear();
        }
    }
}
