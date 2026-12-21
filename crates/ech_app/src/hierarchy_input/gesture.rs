//! One pointer lifetime for the organisation browser, OOB, shelf and trays.
//! A drop only opens the personnel review. The simulation validates it again.
use super::{FormationId, FormationSelection, MapSelection, SimulationResource};
use crate::{
    command_cards::{self, CorpsCommandCardCache, CorpsCommandCardPointerCapture},
    command_tray,
    hud::{HudLayout, HudPanel},
    oob_panel, personnel_ui,
    selection::UnitSelection,
    ui_theme::{OperationalUiTheme, UiScaleContext},
};
use bevy::{prelude::*, window::PrimaryWindow};
use ech_sim::CountryId;
use std::{collections::BTreeSet, time::Duration};

pub(crate) fn modal(world: &World) -> bool {
    crate::session::menu_visible(world)
        || personnel_ui::overlap_open(world)
        || world
            .get_resource::<crate::save_load::SaveLoad>()
            .is_some_and(|s| s.blocks_gameplay())
        || world
            .get_resource::<crate::battle_groups::BattleGroupUi>()
            .is_some_and(|group| group.blocks_simulation())
}

pub(crate) fn over_menu(hud: Option<&HudLayout>, point: Option<Vec2>) -> bool {
    hud.and_then(|h| h.rect(HudPanel::Menu))
        .zip(point)
        .is_some_and(|(menu, point)| menu.contains(point))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Target {
    pub panel: HudPanel,
    pub parent: Option<FormationId>,
}

/// Layout and selection are captured at press time. Dwell paging may change a
/// slot, never the identities that were pressed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Stamp {
    owner: CountryId,
    revisions: [u64; 4],
    size: UVec2,
    scale: [u32; 2],
}

impl Stamp {
    pub(crate) fn current(world: &mut World) -> Option<(Self, Vec2)> {
        if modal(world) {
            return None;
        }
        let window = world
            .query_filtered::<&Window, With<PrimaryWindow>>()
            .single(world)
            .ok()?;
        if !window.focused {
            return None;
        }
        let sim = world.resource::<SimulationResource>();
        let state = sim.state();
        let ui = world.get_resource::<UiScale>().map_or(1., |s| s.0);
        Some((
            Self {
                owner: sim.strategic_country()?,
                revisions: [
                    state.operational_membership_revision(),
                    state.oob_structure_revision(),
                    state.manoeuvre_roster_revision(),
                    world.resource::<FormationSelection>().revision(),
                ],
                size: UVec2::new(window.physical_width(), window.physical_height()),
                scale: [window.scale_factor().to_bits(), ui.to_bits()],
            },
            window.physical_cursor_position()?,
        ))
    }

    pub(crate) fn ratio(self) -> f32 {
        f32::from_bits(self.scale[0]) * f32::from_bits(self.scale[1])
    }
}

/// Commands are identified from clipped faces, never a neighbouring offscreen
/// row. Only the independent heading and its shelf launcher have no parent.
pub(crate) fn hit(world: &mut World, point: Vec2) -> Option<Target> {
    if modal(world) {
        return None;
    }
    let window = world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .single(world)
        .ok()?;
    let scale =
        UiScaleContext::from_window(window, world.get_resource::<UiScale>().map_or(1., |s| s.0));
    let screen = point / window.scale_factor();
    let logical = scale.screen_to_ui(screen)?;
    if world
        .get_resource::<crate::combat::CombatPanelState>()
        .is_some_and(|battle| battle.contains_pointer(Some(screen), scale))
    {
        return None;
    }
    let hud = world.resource::<HudLayout>();
    if over_menu(Some(hud), Some(logical)) {
        return None;
    }
    if hud
        .rect(HudPanel::CommandTray)
        .is_some_and(|area| area.contains(logical))
    {
        return command_tray::hit(world, logical).map(|parent| Target {
            panel: HudPanel::CommandTray,
            parent,
        });
    }
    if hud.visible(HudPanel::Assignment)
        && let Some(parent) = personnel_ui::organisation_at(world, point)
    {
        return Some(Target {
            panel: HudPanel::Assignment,
            parent,
        });
    }
    if let Some(id) = oob_panel::hierarchy_at(world, point) {
        return Some(Target {
            panel: HudPanel::Oob,
            parent: Some(id),
        });
    }
    let independent = world
        .get_resource::<CorpsCommandCardPointerCapture>()
        .is_some_and(CorpsCommandCardPointerCapture::independent_at_point);
    Some(Target {
        panel: HudPanel::CommandCards,
        parent: if independent {
            None
        } else {
            Some(command_cards::card_at_point(world, point)?)
        },
    })
}

fn cancel_click(world: &mut World) {
    command_tray::cancel_click(world);
    if let Some(mut oob) = world.get_resource_mut::<oob_panel::OobPanelState>() {
        oob.cancel_click();
    }
    if let Some(mut cards) = world.get_resource_mut::<CorpsCommandCardCache>() {
        cards.cancel_click();
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Drag {
    stamp: Stamp,
    origin: IVec2,
    units: UnitSelection,
    pub source: FormationId,
    pub selected: Vec<FormationId>,
    pub active: bool,
    pub battalions: usize,
    dwell: Option<(IVec2, Duration)>,
    expanded: Option<(IVec2, Option<Target>)>,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Outcome {
    Held,
    Click,
    Cancel(&'static str),
    Review(Option<FormationId>),
}

impl Drag {
    pub(crate) fn begin(
        world: &mut World,
        source: FormationId,
        selected: Vec<FormationId>,
    ) -> Option<Self> {
        let (stamp, point) = Stamp::current(world)?;
        Some(Self {
            stamp,
            origin: point.as_ivec2(),
            units: world.resource::<MapSelection>().units().clone(),
            source,
            selected,
            active: false,
            battalions: 0,
            dwell: None,
            expanded: None,
        })
    }

    pub(crate) fn update(&mut self, world: &mut World) -> Outcome {
        let Some((stamp, point)) = Stamp::current(world) else {
            return self.abort(
                world,
                "Transfer cancelled. The window or active session changed.",
            );
        };
        if stamp != self.stamp || &self.units != world.resource::<MapSelection>().units() {
            return self.abort(
                world,
                "Transfer cancelled. Selection, command structure or layout changed.",
            );
        }
        let mouse = world.resource::<ButtonInput<MouseButton>>();
        let released = mouse.just_released(MouseButton::Left);
        if mouse.pressed(MouseButton::Right)
            || mouse.pressed(MouseButton::Middle)
            || (!released && !mouse.pressed(MouseButton::Left))
            || world
                .resource::<ButtonInput<KeyCode>>()
                .pressed(KeyCode::Escape)
        {
            return self.abort(world, "Transfer cancelled.");
        }
        let threshold = 6. * stamp.ratio();
        if !self.active && point.distance(self.origin.as_vec2()) > threshold {
            cancel_click(world);
            self.active = true;
            if self.selected.is_empty() {
                return self.abort(
                    world,
                    "Select commands together or drag one physical battalion.",
                );
            }
            let state = world.resource::<SimulationResource>().state();
            self.battalions = self
                .selected
                .iter()
                .flat_map(|&id| state.effective_operational_manoeuvre_battalion_ids(id))
                .collect::<BTreeSet<_>>()
                .len();
        }
        if !self.active {
            return if released {
                Outcome::Click
            } else {
                Outcome::Held
            };
        }
        if self
            .expanded
            .is_some_and(|(at, _)| point.distance(at.as_vec2()) > threshold)
        {
            self.expanded = None;
        }
        if !released {
            self.hover(world, point);
            return Outcome::Held;
        }
        let destination = hit(world, point);
        if self
            .expanded
            .is_some_and(|(_, target)| target != destination)
        {
            return self.abort(
                world,
                "Transfer cancelled. The target moved. Point to the new row before dropping.",
            );
        }
        let Some(target) = destination else {
            return self.abort(
                world,
                "Transfer cancelled. Drop on a command or the Independent heading.",
            );
        };
        if target.parent.is_some_and(|id| self.selected.contains(&id)) {
            return self.abort(world, "Choose a destination outside the selected commands.");
        }
        Outcome::Review(target.parent)
    }

    fn abort(&self, world: &mut World, reason: &'static str) -> Outcome {
        cancel_click(world);
        Outcome::Cancel(reason)
    }

    fn hover(&mut self, world: &mut World, point: Vec2) {
        let Some(time) = world.get_resource::<Time<Real>>() else {
            return;
        };
        let now = time.elapsed();
        let at = point.as_ivec2();
        let Some((last, due)) = self
            .dwell
            .filter(|(p, _)| point.distance(p.as_vec2()) <= 6. * self.stamp.ratio())
        else {
            self.dwell = Some((at, now + Duration::from_millis(480)));
            return;
        };
        if now < due {
            return;
        }
        self.dwell = Some((last, now + Duration::from_millis(260)));
        let target = hit(world, point);
        self.expanded.get_or_insert((at, target));
        if let Some(forward) = world
            .get_resource::<CorpsCommandCardPointerCapture>()
            .and_then(CorpsCommandCardPointerCapture::edge_scroll_direction)
            && let Some(mut cards) = world.get_resource_mut::<CorpsCommandCardCache>()
        {
            cards.page_for_drag(forward);
            return;
        }
        match target {
            Some(Target {
                panel: HudPanel::CommandCards,
                parent: Some(id),
            }) => {
                world.resource_scope(|world, mut cards: Mut<CorpsCommandCardCache>| {
                    cards.expand_for_drag(id, world.resource());
                });
            }
            Some(Target {
                panel: HudPanel::CommandCards,
                parent: None,
            }) => command_tray::open(world, None),
            Some(Target {
                panel: HudPanel::Oob,
                ..
            }) => oob_panel::auto_expand_scroll(world, point),
            Some(Target {
                panel: HudPanel::Assignment,
                ..
            }) => personnel_ui::scroll_organisation(world, point),
            _ => command_tray::drag_scroll(world, point / self.stamp.ratio()),
        }
    }
}

pub(crate) type Hint = Result<(String, bool), String>;

#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub(crate) enum Availability {
    Ready,
    Conditional,
    Blocked,
}

impl Availability {
    pub(crate) fn of(hint: &Hint) -> Self {
        match hint {
            Ok((_, false)) => Self::Ready,
            Ok((_, true)) => Self::Conditional,
            Err(_) => Self::Blocked,
        }
    }
    pub(crate) fn color(self, theme: &OperationalUiTheme) -> Color {
        match self {
            Self::Ready => theme.ready,
            Self::Conditional => theme.warning,
            Self::Blocked => theme.critical,
        }
    }
    pub(crate) fn mark(self) -> &'static str {
        match self {
            Self::Ready => "+ ",
            Self::Conditional => "~ ",
            Self::Blocked => "× ",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ech_sim::FactionId;

    fn fixture() -> (World, Entity, Drag) {
        let mut world = World::new();
        world.insert_resource(SimulationResource::provisional());
        world.init_resource::<FormationSelection>();
        world.init_resource::<MapSelection>();
        world.init_resource::<HudLayout>();
        world.init_resource::<ButtonInput<KeyCode>>();
        world.init_resource::<ButtonInput<MouseButton>>();
        world.init_resource::<UiScale>();
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        let mut window = Window::default();
        window.set_cursor_position(Some(Vec2::splat(50.)));
        let entity = world.spawn((window, PrimaryWindow)).id();
        let id = FormationId::new(110);
        let drag = Drag::begin(&mut world, id, vec![id, FormationId::new(130)]).unwrap();
        (world, entity, drag)
    }

    #[test]
    fn drag_threshold_latches_even_after_returning_to_the_press_position() {
        let (mut world, window, mut drag) = fixture();
        let before = world.resource::<SimulationResource>().state().clone();
        assert_eq!(drag.update(&mut world), Outcome::Held);
        assert!(!drag.active);
        world
            .get_mut::<Window>(window)
            .unwrap()
            .set_cursor_position(Some(Vec2::splat(70.)));
        assert_eq!(drag.update(&mut world), Outcome::Held);
        assert!(drag.active);
        assert_eq!(drag.battalions, 18);
        world
            .get_mut::<Window>(window)
            .unwrap()
            .set_cursor_position(Some(Vec2::splat(50.)));
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        assert!(matches!(drag.update(&mut world), Outcome::Cancel(_)));
        assert_eq!(world.resource::<SimulationResource>().state(), &before);
    }

    #[test]
    fn cancel_drag_on_escape_focus_layout_selection_country_and_lost_release() {
        for change in 0..7 {
            let (mut world, window, mut drag) = fixture();
            match change {
                0 => world
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .press(KeyCode::Escape),
                1 => world.get_mut::<Window>(window).unwrap().focused = false,
                2 => world
                    .get_mut::<Window>(window)
                    .unwrap()
                    .resolution
                    .set(800., 600.),
                3 => world.resource_mut::<UiScale>().0 = 1.5,
                4 => {
                    world
                        .resource_mut::<FormationSelection>()
                        .select(FormationId::new(130));
                }
                5 => world
                    .resource_mut::<SimulationResource>()
                    .set_player_faction(FactionId::SideB),
                _ => world.resource_mut::<ButtonInput<MouseButton>>().reset_all(),
            }
            assert!(
                matches!(drag.update(&mut world), Outcome::Cancel(_)),
                "change {change}"
            );
        }
    }

    #[test]
    fn immediate_conditional_and_invalid_previews_have_distinct_markers() {
        let marks = [
            Ok((String::new(), false)),
            Ok((String::new(), true)),
            Err("blocked".into()),
        ]
        .map(|hint| Availability::of(&hint).mark());
        assert_eq!(marks, ["+ ", "~ ", "× "]);
    }
}
