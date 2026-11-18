use crate::session::SessionAppExt;
use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
use bevy::{prelude::*, window::PrimaryWindow};
use ech_sim::{FormationId, FormationKind};

use crate::{
    operational_ui::{FormationSelection, InspectorState},
    simulation::SimulationResource,
};

const TRACK_LEFT: f32 = 404.0;
const TRACK_BOTTOM: f32 = crate::toolbar::selection_toolbar_top_from_bottom() + 8.0;
const TRACK_PADDING: f32 = 6.0;
const CARD_WIDTH: f32 = 184.0;
const CARD_HEIGHT: f32 = 64.0;
const CARD_GAP: f32 = 8.0;
const TRACK_HEIGHT: f32 = CARD_HEIGHT + TRACK_PADDING * 2.0;

pub(crate) struct CorpsCommandCardsPlugin;

impl Plugin for CorpsCommandCardsPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<CorpsCommandCardCache>()
            .init_session_resource::<CorpsCommandCardPointerCapture>()
            .add_session_systems(Startup, setup_command_card_track)
            .add_session_systems(
                Update,
                (
                    rebuild_command_cards,
                    handle_command_card_clicks,
                    update_command_card_visuals,
                    update_command_card_pointer_capture,
                )
                    .chain()
                    .before(crate::clock::GameplayCommandCollection::Toolbar)
                    .before(crate::hud::HudApplied),
            );
    }
}

#[derive(Clone, Copy, Debug, Default, Resource)]
pub(crate) struct CorpsCommandCardPointerCapture {
    active: bool,
}

impl CorpsCommandCardPointerCapture {
    pub(crate) const fn blocks_map_pointer(&self) -> bool {
        self.active
    }
}

#[derive(Component)]
struct CorpsCommandCardTrack;

#[derive(Clone, Copy, Component, Debug, Eq, PartialEq)]
struct CorpsCommandCard(FormationId);
#[derive(Component, Clone, Copy)]
enum CardPage {
    Previous,
    Next,
}

impl CorpsCommandCardCache {
    pub(crate) fn count(&self) -> usize {
        self.cards.len()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct CorpsCommandCardModel {
    kind: FormationKind,
    id: FormationId,
    label: String,
    direct_subordinates: usize,
}

#[derive(Default, Resource)]
pub(crate) struct CorpsCommandCardCache {
    oob_structure_revision: u64,
    operational_revision: u64,
    initialized: bool,
    cards: Vec<CorpsCommandCardModel>,
    selection_revision: u64,
    page: usize,
    displayed_page: usize,
    displayed_width: f32,
    #[cfg(test)]
    rebuild_count: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct CardRect {
    min: Vec2,
    max: Vec2,
}

impl CardRect {
    fn contains(self, point: Vec2) -> bool {
        point.x >= self.min.x
            && point.x <= self.max.x
            && point.y >= self.min.y
            && point.y <= self.max.y
    }
}

fn setup_command_card_track(mut commands: Commands, hud: Option<Res<crate::hud::HudLayout>>) {
    let mut root = commands.spawn((
        Name::new("Created command formations"),
        CorpsCommandCardTrack,
        GlobalZIndex(crate::ui_theme::PERSISTENT_PANEL_Z),
        Node {
            position_type: PositionType::Absolute,
            left: px(TRACK_LEFT),
            bottom: px(TRACK_BOTTOM),
            height: px(TRACK_HEIGHT),
            padding: UiRect::all(px(TRACK_PADDING)),
            column_gap: px(CARD_GAP),
            align_items: AlignItems::Center,
            ..default()
        },
        Visibility::Hidden,
    ));
    if hud.is_some() {
        root.insert((
            crate::hud::HudPanel::CommandCards,
            crate::ui_theme::UiPointerSurface,
        ));
    }
}

fn runtime_corps_cards(simulation: &SimulationResource) -> Vec<CorpsCommandCardModel> {
    let state = simulation.state();
    let tick = simulation.clock().elapsed();
    state
        .oob()
        .formations()
        .filter(|record| {
            record.is_active()
                && matches!(
                    record.kind(),
                    FormationKind::ArmyCorps | FormationKind::Army
                )
                && record.is_runtime_created()
        })
        .map(|record| CorpsCommandCardModel {
            kind: record.kind(),
            id: record.id(),
            label: record.technical_label().to_owned(),
            direct_subordinates: state
                .oob()
                .effective_children(record.id(), tick)
                .into_iter()
                .filter(|child| child.is_active())
                .count(),
        })
        .collect()
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn rebuild_command_cards(
    mut commands: Commands,
    hud: Option<Res<crate::hud::HudLayout>>,
    navigation: Query<(&Interaction, &CardPage), Changed<Interaction>>,
    simulation: Res<SimulationResource>,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
    mut cache: ResMut<CorpsCommandCardCache>,
    mut track: Query<(Entity, &mut Node, &mut Visibility), With<CorpsCommandCardTrack>>,
    cards: Query<Entity, Or<(With<CorpsCommandCard>, With<CardPage>)>>,
) {
    for (interaction, action) in &navigation {
        if *interaction == Interaction::Pressed {
            match action {
                CardPage::Previous => cache.page = cache.page.saturating_sub(1),
                CardPage::Next => {
                    cache.page = (cache.page + 1).min(cache.cards.len().saturating_sub(1) / 2)
                }
            }
        }
    }
    let display_width = hud.as_ref().map_or(380., |h| h.dock_width());
    let oob_structure_revision = simulation.state().oob_structure_revision();
    let operational_revision = simulation.state().operational_membership_revision();
    if cache.initialized
        && cache.oob_structure_revision == oob_structure_revision
        && cache.operational_revision == operational_revision
        && cache.displayed_page == cache.page
        && cache.displayed_width == display_width
    {
        return;
    }
    let Ok((track_entity, mut node, mut visibility)) = track.single_mut() else {
        return;
    };
    for entity in &cards {
        commands.entity(entity).despawn();
    }
    if !cache.initialized
        || cache.oob_structure_revision != oob_structure_revision
        || cache.operational_revision != operational_revision
    {
        cache.cards = runtime_corps_cards(&simulation);
    }
    cache.page = cache.page.min(cache.cards.len().saturating_sub(1) / 2);
    cache.displayed_page = cache.page;
    cache.displayed_width = display_width;
    cache.oob_structure_revision = oob_structure_revision;
    cache.operational_revision = operational_revision;
    cache.initialized = true;
    // Force selected-state refresh after deferred card entities are spawned.
    cache.selection_revision = u64::MAX;
    #[cfg(test)]
    {
        cache.rebuild_count = cache.rebuild_count.saturating_add(1);
    }

    let width = command_card_track_width(cache.cards.len());
    node.width = px(width);
    *visibility = if cache.cards.is_empty() {
        Visibility::Hidden
    } else {
        Visibility::Visible
    };
    if hud.is_some() {
        node.flex_wrap = FlexWrap::Wrap;
        node.row_gap = px(4);
        node.padding = UiRect::all(px(4));
        node.overflow = Overflow::clip();
    }
    commands.entity(track_entity).with_children(|track| {
        let (first, end) = if hud.is_some() {
            (cache.page * 2, (cache.page * 2 + 2).min(cache.cards.len()))
        } else {
            (0, cache.cards.len())
        };
        for (index, model) in cache.cards[first..end].iter().enumerate() {
            track
                .spawn((
                    Name::new(format!("{} command card", model.label)),
                    CorpsCommandCard(model.id),
                    crate::ui_theme::UiPointerSurface,
                    Button,
                    Node {
                        position_type: if hud.is_some() {
                            PositionType::Absolute
                        } else {
                            PositionType::Relative
                        },
                        left: if hud.is_some() {
                            px(4. + index as f32 * ((display_width - 16.) / 2. + 8.))
                        } else {
                            Val::Auto
                        },
                        top: if hud.is_some() { px(4.) } else { Val::Auto },
                        width: px(if hud.is_some() {
                            (display_width - 16.) / 2.
                        } else {
                            CARD_WIDTH
                        }),
                        height: px(if hud.is_some() { 52. } else { CARD_HEIGHT }),
                        flex_shrink: 0.,
                        padding: UiRect::all(px(7.0)),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(theme.button_normal),
                ))
                .with_child((
                    Text::new(if hud.is_some() {
                        let label: String = model.label.chars().take(14).collect();
                        format!(
                            "{}{}\n{} | {} commands",
                            label,
                            if model.label.chars().count() > 14 {
                                "..."
                            } else {
                                ""
                            },
                            if model.kind == FormationKind::Army {
                                "Army"
                            } else {
                                "Corps"
                            },
                            model.direct_subordinates
                        )
                    } else {
                        command_card_text(model)
                    }),
                    TextFont {
                        font_size: FontSize::Px(if hud.is_some() { 13. } else { theme.body_size }),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
        }
        if hud.is_some() && cache.cards.len() > 2 {
            for (index, (label, action)) in [
                ("Previous", CardPage::Previous),
                ("More formations", CardPage::Next),
            ]
            .into_iter()
            .enumerate()
            {
                track
                    .spawn((
                        Button,
                        action,
                        crate::ui_theme::UiButtonEnabled(true),
                        crate::ui_theme::UiPointerSurface,
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(4. + index as f32 * ((display_width - 16.) / 2. + 8.)),
                            top: px(60),
                            width: px((display_width - 16.) / 2.),
                            height: px(24),
                            ..default()
                        },
                        BackgroundColor(theme.button_normal),
                    ))
                    .with_child((
                        Text::new(label),
                        TextFont {
                            font_size: FontSize::Px(13.),
                            ..default()
                        },
                        TextColor(theme.text),
                    ));
            }
        }
    });
}

fn command_card_text(model: &CorpsCommandCardModel) -> String {
    format!(
        "{}\n{} | {} commands",
        model.label,
        model.kind.technical_label().to_uppercase(),
        model.direct_subordinates
    )
}

fn command_card_track_width(card_count: usize) -> f32 {
    if card_count == 0 {
        return 0.0;
    }
    TRACK_PADDING * 2.0
        + card_count as f32 * CARD_WIDTH
        + card_count.saturating_sub(1) as f32 * CARD_GAP
}

fn command_card_rect(index: usize, ui: crate::ui_theme::UiScaleContext) -> Option<CardRect> {
    let logical_size = ui.logical_size();
    let left = TRACK_LEFT + TRACK_PADDING + index as f32 * (CARD_WIDTH + CARD_GAP);
    let top = logical_size.y - TRACK_BOTTOM - TRACK_PADDING - CARD_HEIGHT;
    let min = ui.ui_to_screen(Vec2::new(left, top))?;
    let max = ui.ui_to_screen(Vec2::new(left + CARD_WIDTH, top + CARD_HEIGHT))?;
    Some(CardRect { min, max })
}

pub(crate) fn cursor_over_command_cards(
    cursor: Option<Vec2>,
    ui: crate::ui_theme::UiScaleContext,
    card_count: usize,
) -> bool {
    cursor.is_some_and(|cursor| {
        (0..card_count)
            .any(|index| command_card_rect(index, ui).is_some_and(|rect| rect.contains(cursor)))
    })
}

#[expect(
    clippy::too_many_arguments,
    reason = "Bevy injects each selection resource"
)]
fn handle_command_card_clicks(
    interactions: Query<(&Interaction, &CorpsCommandCard), Changed<Interaction>>,
    mut selection: ResMut<crate::selection::MapSelection>,
    mut formations: ResMut<FormationSelection>,
    mut inspector: ResMut<InspectorState>,
    mut front_line: ResMut<crate::frontline::FrontLineToolState>,
    mut combat: ResMut<crate::combat::CombatPanelState>,
    mut toolbar: ResMut<crate::toolbar::ToolbarState>,
    mut map_tool: ResMut<crate::toolbar::ActiveMapTool>,
) {
    for (interaction, card) in &interactions {
        if *interaction != Interaction::Pressed {
            continue;
        }
        formations.select(card.0);
        selection.clear_units();
        selection.set_selected(None);
        inspector.focus_formation();
        front_line.cancel();
        front_line.select_order(None);
        combat.close();
        toolbar.activate(crate::toolbar::ToolbarContext::FormationSelection);
        *map_tool = crate::toolbar::ActiveMapTool::None;
    }
}

fn update_command_card_visuals(
    formations: Res<FormationSelection>,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
    mut cache: ResMut<CorpsCommandCardCache>,
    mut cards: Query<(&CorpsCommandCard, Ref<Interaction>, &mut BackgroundColor)>,
) {
    let selection_changed = cache.selection_revision != formations.revision();
    let theme_changed = theme.is_changed();
    cache.selection_revision = formations.revision();
    for (card, interaction, mut background) in &mut cards {
        if !selection_changed && !theme_changed && !interaction.is_changed() {
            continue;
        }
        background.0 = if formations.contains(card.0) {
            theme.selection_highlight
        } else {
            match *interaction {
                Interaction::None => theme.button_normal,
                Interaction::Hovered => theme.button_hovered,
                Interaction::Pressed => theme.button_pressed,
            }
        };
    }
}

fn update_command_card_pointer_capture(
    hud: Option<Res<crate::hud::HudLayout>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    ui_scale: Option<Res<bevy::ui::UiScale>>,
    cache: Res<CorpsCommandCardCache>,
    mut capture: ResMut<CorpsCommandCardPointerCapture>,
) {
    capture.active = windows.single().ok().is_some_and(|window| {
        if let Some(hud) = &hud {
            return hud
                .rect(crate::hud::HudPanel::CommandCards)
                .is_some_and(|r| {
                    crate::ui_theme::UiScaleContext::from_window(
                        window,
                        ui_scale.as_deref().map_or(1., |s| s.0),
                    )
                    .cursor_to_ui(window.cursor_position())
                    .is_some_and(|p| r.contains(p))
                });
        }
        cursor_over_command_cards(
            window.cursor_position(),
            crate::ui_theme::UiScaleContext::from_window(
                window,
                ui_scale.as_deref().map_or(1.0, |scale| scale.0),
            ),
            cache.cards.len(),
        )
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use ech_core::{SyntheticMapConfig, generate_synthetic_map};
    use ech_sim::{
        CommandResult, CorpsCreationRejection, CorpsCreationResult, FactionId, GameCommand,
    };

    fn simulation_with_created_corps() -> (SimulationResource, FormationId) {
        let mut state = ech_sim::build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap();
        let result = state.apply_command(&GameCommand::CreateCorps {
            issuing_faction: FactionId::SideA,
            subordinate_formations: vec![FormationId::new(110), FormationId::new(112)],
        });
        let CommandResult::CorpsCreation(CorpsCreationResult::Created { corps_id, .. }) = result
        else {
            panic!("valid prototype commands should create a Corps");
        };
        (SimulationResource::new(state), corps_id)
    }

    #[test]
    fn only_runtime_created_corps_receive_cards() {
        let (simulation, corps_id) = simulation_with_created_corps();
        let cards = runtime_corps_cards(&simulation);
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].id, corps_id);
        assert_eq!(cards[0].direct_subordinates, 2);
        assert!(command_card_text(&cards[0]).contains("ARMY CORPS | 2 commands"));
    }

    #[test]
    fn rejected_duplicate_corps_creation_does_not_add_an_empty_command_card() {
        let (mut simulation, corps_id) = simulation_with_created_corps();
        assert_eq!(
            simulation.apply_command(&GameCommand::CreateCorps {
                issuing_faction: FactionId::SideA,
                subordinate_formations: vec![FormationId::new(112), FormationId::new(110)],
            }),
            CommandResult::CorpsCreation(CorpsCreationResult::Rejected(
                CorpsCreationRejection::AlreadyDirectlyCommandedByRuntimeCorps {
                    formation: FormationId::new(110),
                    corps: corps_id,
                }
            ))
        );

        let cards = runtime_corps_cards(&simulation);
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].id, corps_id);
        assert_eq!(cards[0].direct_subordinates, 2);
    }

    #[test]
    fn command_card_drawing_and_hit_bounds_clear_selection_toolbar() {
        let mut app = App::new();
        app.add_systems(Startup, setup_command_card_track);
        app.update();
        let node = app
            .world_mut()
            .query_filtered::<&Node, With<CorpsCommandCardTrack>>()
            .single(app.world())
            .unwrap();
        assert_eq!(node.bottom, px(TRACK_BOTTOM));
        for scale in [0.75, 1., 1.25, 2.] {
            let ui = crate::ui_theme::UiScaleContext::new(Vec2::new(1920., 1080.) * scale, scale);
            let card = command_card_rect(0, ui).unwrap();
            let toolbar_top = ui
                .ui_to_screen(Vec2::new(
                    TRACK_LEFT,
                    ui.logical_size().y - crate::toolbar::selection_toolbar_top_from_bottom(),
                ))
                .unwrap();
            assert!(card.max.y < toolbar_top.y);
            assert!(cursor_over_command_cards(
                Some((card.min + card.max) * 0.5),
                ui,
                1
            ));
            assert!(!cursor_over_command_cards(Some(toolbar_top), ui, 1));
        }
    }

    #[test]
    fn card_hit_testing_uses_ui_scale_and_does_not_block_outside_cards() {
        for (viewport, scale) in [
            (Vec2::new(1280.0, 720.0), 0.75),
            (Vec2::new(1920.0, 1080.0), 1.0),
            (Vec2::new(3840.0, 2160.0), 2.0),
        ] {
            let ui = crate::ui_theme::UiScaleContext::new(viewport, scale);
            let first = command_card_rect(0, ui).unwrap();
            let center = (first.min + first.max) * 0.5;
            assert!(cursor_over_command_cards(Some(center), ui, 1));
            assert!(!cursor_over_command_cards(
                Some(Vec2::new(first.max.x + scale, center.y)),
                ui,
                1,
            ));
            assert!(!cursor_over_command_cards(Some(center), ui, 0));
        }
    }

    #[test]
    fn card_track_width_covers_only_visible_cards() {
        assert_eq!(command_card_track_width(0), 0.0);
        assert_eq!(
            command_card_track_width(2),
            TRACK_PADDING * 2.0 + CARD_WIDTH * 2.0 + CARD_GAP
        );
    }

    #[test]
    fn pressing_a_card_selects_the_corps_and_restores_formation_commands() {
        let (_, corps_id) = simulation_with_created_corps();
        let mut app = App::new();
        app.init_resource::<FormationSelection>()
            .init_resource::<crate::selection::MapSelection>()
            .init_resource::<InspectorState>()
            .init_resource::<crate::frontline::FrontLineToolState>()
            .init_resource::<crate::combat::CombatPanelState>()
            .init_resource::<crate::toolbar::ToolbarState>()
            .insert_resource(crate::toolbar::ActiveMapTool::Attack)
            .add_systems(Update, handle_command_card_clicks);
        app.world_mut()
            .resource_mut::<crate::selection::MapSelection>()
            .select_unit(ech_sim::UnitId::new(1090), ech_sim::FactionId::SideA, false);
        app.world_mut()
            .spawn((Interaction::Pressed, CorpsCommandCard(corps_id)));

        app.update();

        assert!(
            app.world()
                .resource::<crate::selection::MapSelection>()
                .units()
                .is_empty()
        );
        assert_eq!(
            app.world().resource::<FormationSelection>().selected(),
            Some(corps_id)
        );
        assert_eq!(
            app.world().resource::<InspectorState>().focus(),
            crate::operational_ui::InspectorFocus::Formation
        );
        assert_eq!(
            app.world()
                .resource::<crate::toolbar::ToolbarState>()
                .context(),
            crate::toolbar::ToolbarContext::FormationSelection
        );
        assert_eq!(
            *app.world().resource::<crate::toolbar::ActiveMapTool>(),
            crate::toolbar::ActiveMapTool::None
        );
    }
}
