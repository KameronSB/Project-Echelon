//! Retained local formation presences. Cached world membership is shared with
//! macro totals; camera motion only projects anchors and publishes click geometry.
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Instant,
};

use bevy::{ecs::system::SystemParam, prelude::*, window::PrimaryWindow};
use ech_sim::{CombatProfileId, UnitId};

use crate::{
    combat::CombatVisibilityPolicy,
    counter_style::{self, CounterAnchor, CounterContent, CounterSymbol, OPERATIONAL_SIZE},
    macro_units::{LocalFormationKey, LocalFormationPresence, MacroUnitCache},
    operational_ui::{InspectorFocus, InspectorState, LocalInspection},
    overview::{Overview, RepresentationLevel},
    selection::{
        CounterClick, CounterClickTarget, CounterClickTracker, MapSelection, SelectionContext,
    },
    session::SessionAppExt,
    simulation::SimulationResource,
    ui_theme::{UiInputCapture, UiPointerSurface, UiScaleContext},
};

pub(crate) struct FormationOverviewUiPlugin;
impl Plugin for FormationOverviewUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<FormationCounterPool>()
            .init_session_resource::<FormationCounterDiagnostics>()
            .init_session_resource::<FormationCounterHover>()
            .add_session_systems(
                Update,
                reconcile_counters.after(crate::macro_units::update_macro_cache),
            )
            .add_session_systems(
                PostUpdate,
                project_counters
                    .after(bevy::camera::CameraUpdateSystems)
                    .after(bevy::transform::TransformSystems::Propagate)
                    .after(crate::overview::OverviewResolved)
                    .after(crate::units::micro_stacks::MicroCountersResolved)
                    .before(bevy::ui::UiSystems::Layout)
                    .in_set(crate::selection::PointerUiGeometryResolved),
            );
    }
}

#[derive(Component)]
pub(crate) struct FormationCounter(pub(crate) LocalFormationKey);

#[derive(Clone, Debug)]
pub(crate) struct PublishedFormationCounter {
    pub(crate) key: LocalFormationKey,
    pub(crate) members: Vec<UnitId>,
    pub(crate) anchor: Vec2,
    pub(crate) rect: Rect,
}

/// Presentation evidence only. These observations are never simulation inputs.
#[derive(Resource, Default)]
pub(crate) struct FormationCounterDiagnostics {
    pub(crate) enabled: bool,
    pub(crate) cached: BTreeSet<UnitId>,
    pub(crate) eligible: BTreeSet<UnitId>,
    pub(crate) published: BTreeSet<UnitId>,
    pub(crate) offscreen: BTreeSet<UnitId>,
    pub(crate) counters: Vec<PublishedFormationCounter>,
    pub(crate) projection_micros: u128,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FormationHoverTarget {
    pub(crate) key: LocalFormationKey,
    pub(crate) min: Vec2,
    pub(crate) max: Vec2,
}
#[derive(Resource, Default)]
pub(crate) struct FormationCounterHover {
    pub(crate) target: Option<FormationHoverTarget>,
    pub(crate) summary: String,
}

struct Entry {
    entity: Entity,
    slot: usize,
    count: usize,
    summary: String,
}
#[derive(Resource, Default)]
struct FormationCounterPool {
    layer: Option<Entity>,
    generation: Option<u64>,
    entries: BTreeMap<LocalFormationKey, Entry>,
}

#[derive(Default)]
struct FormationSelectedCounters {
    stamp: crate::macro_overview_ui::CounterSelectionStamp,
    keys: BTreeMap<LocalFormationKey, Option<Color>>,
}

fn content(key: LocalFormationKey, presence: &LocalFormationPresence) -> CounterContent {
    CounterContent {
        faction: key.faction,
        symbol: if presence.profile_counts.len() == 1
            && presence
                .profile_counts
                .contains_key(&CombatProfileId::InfantryBattalion)
        {
            CounterSymbol::Infantry
        } else {
            CounterSymbol::Mixed
        },
        echelon: presence.echelon,
        count: format!(
            "{}/{}",
            presence.units.len(),
            presence
                .total_battalions
                .map_or_else(|| "?".into(), |n| n.to_string())
        ),
        activity: "",
        supplement: String::new(),
        bars: None,
        selected: false,
    }
}

fn reconcile_counters(
    mut commands: Commands,
    cache: Res<MacroUnitCache>,
    mut pool: ResMut<FormationCounterPool>,
    mut widgets: Query<&mut CounterContent, With<FormationCounter>>,
    mut diagnostics: ResMut<FormationCounterDiagnostics>,
) {
    if pool.generation == Some(cache.generation) {
        return;
    }
    diagnostics.cached = cache
        .local_formations
        .values()
        .flat_map(|p| p.units.iter().copied())
        .collect();
    let layer = *pool.layer.get_or_insert_with(|| {
        commands
            .spawn((
                Name::new("Local formation presence layer"),
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                GlobalZIndex(11),
                bevy::ui::FocusPolicy::Pass,
            ))
            .id()
    });
    let removed = pool
        .entries
        .keys()
        .filter(|k| !cache.local_formations.contains_key(k))
        .copied()
        .collect::<Vec<_>>();
    for key in removed {
        if let Some(entry) = pool.entries.remove(&key) {
            commands.entity(entry.entity).despawn();
        }
    }
    let mut shared = BTreeMap::<_, Vec<_>>::new();
    for (&key, presence) in &cache.local_formations {
        shared.entry(presence.anchor).or_default().push(key);
    }
    for (&key, presence) in &cache.local_formations {
        let keys = &shared[&presence.anchor];
        let slot = keys.binary_search(&key).unwrap_or(0);
        let content = content(key, presence);
        // The hover card displays at most three lines of 31 characters.
        let summary = if key.formation.is_some() {
            format!(
                "{}\nClick for {} of {} BN here\n2× for command · Ctrl toggles",
                presence.label,
                presence.units.len(),
                presence
                    .total_battalions
                    .map_or_else(|| "?".into(), |n| n.to_string())
            )
        } else {
            format!(
                "{}\nClick for {} local BN",
                presence.label,
                presence.units.len()
            )
        };
        if let Some(entry) = pool.entries.get_mut(&key) {
            entry.slot = slot;
            entry.count = keys.len();
            entry.summary = summary;
            if let Ok(mut current) = widgets.get_mut(entry.entity)
                && !current.same_summary(&content)
            {
                let selected = current.selected;
                *current = content;
                current.selected = selected;
            }
        } else {
            let entity = counter_style::spawn_counter(&mut commands, OPERATIONAL_SIZE);
            commands.entity(entity).insert((
                Name::new(format!("{} local presence", presence.label)),
                FormationCounter(key),
                content,
                ZIndex(0),
                crate::units::CounterLabelObstacle,
            ));
            commands.entity(layer).add_child(entity);
            pool.entries.insert(
                key,
                Entry {
                    entity,
                    slot,
                    count: keys.len(),
                    summary,
                },
            );
        }
    }
    pool.generation = Some(cache.generation);
}

#[derive(SystemParam)]
struct View<'w, 's> {
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cameras: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<Camera3d>>,
    scale: Res<'w, UiScale>,
    overview: Res<'w, Overview>,
    cache: Res<'w, MacroUnitCache>,
    selection: ResMut<'w, MapSelection>,
    highlight: Option<Res<'w, crate::units::FormationHighlight>>,
    simulation: Res<'w, SimulationResource>,
    policy: Res<'w, CombatVisibilityPolicy>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    micro_hover: Res<'w, crate::units::micro_stacks::MicroCounterHover>,
    micro_regions: ResMut<'w, crate::units::micro_stacks::MicroCounterRegions>,
    hud: Option<Res<'w, crate::hud::HudLayout>>,
    keyboard: Res<'w, ButtonInput<KeyCode>>,
    time: Option<Res<'w, Time>>,
    scroll: Option<Res<'w, bevy::input::mouse::AccumulatedMouseScroll>>,
    motion: Option<Res<'w, crate::selection::CameraGestureMotion>>,
    frontline_capture: Option<Res<'w, crate::frontline::FrontLinePointerCapture>>,
}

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
    With<FormationCounter>,
>;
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
    (With<UiPointerSurface>, Without<FormationCounter>),
>;

/// Shared anchors use a deterministic diagonal fan bounded to 22 UI pixels.
/// Overlap never removes a presence; every face keeps a visible edge and its
/// world anchor remains unchanged as the viewport pans or resizes.
fn counter_rect(anchor: Vec2, slot: usize, count: usize) -> Rect {
    let fraction = if count <= 1 {
        0.
    } else {
        slot as f32 / (count - 1) as f32 * 2. - 1.
    };
    let offset = Vec2::splat(fraction * 22.);
    let min = anchor + offset - OPERATIONAL_SIZE * 0.5;
    Rect::from_corners(min, min + OPERATIONAL_SIZE)
}

#[allow(clippy::too_many_arguments)]
fn project_counters(
    mut view: View,
    pool: Res<FormationCounterPool>,
    mut inspector: ResMut<InspectorState>,
    mut context: SelectionContext,
    mut widgets: Widgets,
    surfaces: Surfaces,
    mut capture: ResMut<UiInputCapture>,
    mut diagnostics: ResMut<FormationCounterDiagnostics>,
    mut clicks: Local<CounterClickTracker>,
    mut hover: ResMut<FormationCounterHover>,
    mut selected_cache: Local<FormationSelectedCounters>,
) {
    let started = Instant::now();
    if let Some(overlaps) = context.overlaps.as_deref_mut() {
        overlaps.publish(RepresentationLevel::Formations, []);
    }
    hover.target = None;
    diagnostics.eligible.clear();
    diagnostics.published.clear();
    diagnostics.offscreen.clear();
    diagnostics.counters.clear();
    let Some((window, (camera, transform))) =
        view.windows.single().ok().zip(view.cameras.single().ok())
    else {
        return;
    };
    let ui = UiScaleContext::from_window(window, view.scale.0);
    let viewport = camera.logical_viewport_rect().unwrap_or(Rect::from_corners(
        Vec2::ZERO,
        Vec2::new(window.width(), window.height()),
    ));
    let viewport = Rect::from_corners(
        ui.screen_to_ui(viewport.min).unwrap_or(Vec2::ZERO),
        ui.screen_to_ui(viewport.max).unwrap_or(ui.logical_size()),
    );
    if selected_cache.stamp.refresh(
        view.cache.generation,
        &view.selection,
        view.highlight.as_deref(),
        context.formations.as_deref(),
        &inspector,
    ) {
        selected_cache.keys = view
            .cache
            .local_formations
            .iter()
            .filter_map(|(&key, presence)| {
                let local = inspector.focus() == InspectorFocus::Local
                    && inspector.local_inspection() == Some(LocalInspection::Formation(key));
                let accent = if local
                    || presence
                        .units
                        .iter()
                        .any(|id| view.selection.units().contains(*id))
                {
                    None
                } else if let Some(id) = key.formation.filter(|id| {
                    context
                        .formations
                        .as_deref()
                        .is_some_and(|f| f.contains(*id))
                }) {
                    Some(crate::military::accent(id))
                } else {
                    Some(view.highlight.as_deref()?.accent_for(&presence.units)?)
                };
                Some((key, accent))
            })
            .collect();
    }
    let active = view.overview.level == RepresentationLevel::Formations;
    let mut projected = BTreeMap::new();
    if active {
        let map = view
            .hud
            .as_deref()
            .and_then(|layout| {
                crate::playable_encounter::usable_map(viewport, |panel| layout.rect(panel))
            })
            .unwrap_or(viewport);
        for (rank, (&key, entry)) in pool.entries.iter().enumerate() {
            let Some(presence) = view.cache.local_formations.get(&key) else {
                continue;
            };
            if diagnostics.enabled {
                diagnostics.eligible.extend(presence.units.iter().copied());
            }
            let point = camera
                .world_to_viewport(transform, presence.world_anchor)
                .ok()
                .and_then(|p| ui.screen_to_ui(p));
            let Some(point) = point.filter(|p| p.is_finite() && viewport.contains(*p)) else {
                if diagnostics.enabled {
                    diagnostics.offscreen.extend(presence.units.iter().copied());
                }
                continue;
            };
            let selected = selected_cache.keys.contains_key(&key);
            let nominal = counter_rect(point, entry.slot, entry.count);
            let centre = crate::units::local_counter_point(
                camera,
                transform,
                ui,
                presence.world_anchor,
                point,
                nominal.center() - point,
            );
            let nominal = Rect::from_center_size(centre, OPERATIONAL_SIZE);
            let rect = view.micro_regions.slots.place(map, point, nominal);
            projected.insert(key, (point, rect, selected, rank));
        }
    }
    if let Some(overlaps) = context.overlaps.as_deref_mut() {
        overlaps.publish(
            RepresentationLevel::Formations,
            projected
                .iter()
                .map(|(key, (_, rect, _, _))| (LocalInspection::Formation(*key), *rect)),
        );
    }
    let cursor = ui.cursor_to_ui(window.cursor_position());
    let blocked = capture.blocks_counter_click()
        || view.micro_hover.target.is_some()
        || window.physical_cursor_position().is_some_and(|p| {
            surfaces.iter().any(|(n, t, i, v, l)| {
                *v != Visibility::Hidden
                    && i.get()
                    && l.display != Display::None
                    && n.contains_point(*t, p)
            })
        });
    let hovered = (!blocked).then_some(cursor).flatten().and_then(|p| {
        projected
            .iter()
            .filter(|(_, (_, r, _, _))| r.contains(p))
            .max_by_key(|(_, (_, _, s, r))| (*s, *r))
            .map(|(key, _)| *key)
    });
    if let Some(key) = hovered {
        if !context.terrain_drafting()
            && !crate::selection::direct_order_pointer(&view.mouse, Some(&view.keyboard))
        {
            capture.capture_counter_pointer(Some(&view.mouse));
        }
        if let Some((_, rect, _, _)) = projected.get(&key) {
            hover.target = Some(FormationHoverTarget {
                key,
                min: rect.min,
                max: rect.max,
            });
        }
        if let Some(entry) = pool.entries.get(&key)
            && hover.summary != entry.summary
        {
            hover.summary.clone_from(&entry.summary);
        }
    }
    let click = clicks.observe_modified(
        &view.mouse,
        hovered.map(CounterClickTarget::local_formation),
        cursor,
        view.time.as_deref().map_or(0., Time::elapsed_secs_f64),
        crate::selection::SelectionModifiers::from_keys(Some(&view.keyboard)),
        !context.terrain_drafting()
            && window.focused
            && view.motion.as_deref().is_none_or(|motion| !motion.moving)
            && !crate::selection::selection_cancel_key(&view.keyboard)
            && view
                .scroll
                .as_deref()
                .is_none_or(|scroll| scroll.delta == Vec2::ZERO)
            && view
                .frontline_capture
                .as_deref()
                .is_none_or(|capture| !capture.blocks_map_pointer()),
    );
    if let Some(key) = hovered {
        if click.is_some()
            && let Some(overlaps) = context.overlaps.as_deref_mut()
        {
            overlaps.request(LocalInspection::Formation(key));
        }
        if let Some(gesture) = click {
            if (gesture.modifiers.control || gesture.click == CounterClick::Double)
                && let Some(formation) = key.formation
            {
                context.select_explicit_formation(
                    formation,
                    &view.simulation,
                    *view.policy,
                    &mut view.selection,
                    &mut inspector,
                    gesture.modifiers.control,
                );
            } else {
                context.activate_inspection();
                inspector.focus_local_formation(key);
            }
        }
    }
    for (&key, entry) in &pool.entries {
        let Ok((mut node, mut visible, mut border, mut content, mut anchor, mut z)) =
            widgets.get_mut(entry.entity)
        else {
            continue;
        };
        if let Some((point, rect, selected, rank)) = projected.get(&key) {
            if node.left != px(rect.min.x) {
                node.left = px(rect.min.x);
            }
            if node.top != px(rect.min.y) {
                node.top = px(rect.min.y);
            }
            if node.display != Display::Flex {
                node.display = Display::Flex;
            }
            visible.set_if_neq(Visibility::Inherited);
            if content.selected != *selected {
                content.selected = *selected;
            }
            anchor.set_if_neq(CounterAnchor(Some(*point - rect.min)));
            let priority = rank + if *selected { pool.entries.len() } else { 0 };
            z.set_if_neq(ZIndex(i32::try_from(priority).unwrap_or(i32::MAX)));
            border.set_if_neq(BorderColor::all(counter_style::selection_outline(
                selected_cache.keys.get(&key),
                hovered == Some(key),
            )));
            if diagnostics.enabled
                && let Some(presence) = view.cache.local_formations.get(&key)
            {
                diagnostics.published.extend(presence.units.iter().copied());
                diagnostics.counters.push(PublishedFormationCounter {
                    key,
                    members: presence.units.clone(),
                    anchor: *point,
                    rect: *rect,
                });
            }
        } else {
            if node.display != Display::None {
                node.display = Display::None;
            }
            visible.set_if_neq(Visibility::Hidden);
        }
    }
    diagnostics.projection_micros = started.elapsed().as_micros();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formation_shared_anchor_slots_are_symmetric_and_click_geometry_matches_faces() {
        let anchor = Vec2::new(520., 310.);
        let a = counter_rect(anchor, 0, 2);
        let b = counter_rect(anchor, 1, 2);
        assert_eq!((a.min + b.max) * 0.5, anchor);
        assert_eq!(a.center().distance(anchor), Vec2::splat(22.).length());
        assert_eq!(b.center().distance(anchor), Vec2::splat(22.).length());
        for rect in [a, b, counter_rect(anchor, 0, 1)] {
            assert_eq!(rect.size(), OPERATIONAL_SIZE);
            assert!(rect.contains(rect.min + Vec2::splat(0.01)));
            assert!(rect.contains(rect.max - Vec2::splat(0.01)));
        }
    }

    #[test]
    fn formation_overview_pool_retains_entities_and_exact_members_beyond_old_caps() {
        let mut app = App::new();
        app.init_resource::<MacroUnitCache>()
            .init_resource::<FormationCounterPool>()
            .init_resource::<FormationCounterDiagnostics>()
            .add_systems(Update, reconcile_counters);
        {
            let mut cache = app.world_mut().resource_mut::<MacroUnitCache>();
            for n in 0..300 {
                let key = LocalFormationKey {
                    faction: ech_sim::FactionId::SideA,
                    formation: None,
                    component: UnitId::new(n),
                };
                cache.local_formations.insert(
                    key,
                    LocalFormationPresence {
                        units: vec![key.component],
                        label: "Local".into(),
                        anchor: ech_core::MicroHexCoord::new(n as i32, 0),
                        world_anchor: Vec3::ZERO,
                        total_battalions: None,
                        echelon: None,
                        profile_counts: BTreeMap::from([(CombatProfileId::InfantryBattalion, 1)]),
                    },
                );
            }
            cache.generation = 1;
        }
        app.update();
        let before = app
            .world()
            .resource::<FormationCounterPool>()
            .entries
            .iter()
            .map(|(k, e)| (*k, e.entity))
            .collect::<BTreeMap<_, _>>();
        assert_eq!(before.len(), 300);
        assert_eq!(
            app.world()
                .resource::<FormationCounterDiagnostics>()
                .cached
                .len(),
            300
        );
        app.update();
        assert!(
            app.world()
                .resource::<FormationCounterPool>()
                .entries
                .iter()
                .all(|(k, e)| before.get(k) == Some(&e.entity))
        );
    }
}
