//! Hit tests and native verification use the actual retained nodes and inherited
//! clips. Gameplay hit tests take physical pixels. Probe output is in HUD units.
use super::*;
use bevy::ui::CalculatedClip;

pub(super) fn command_identity(entry: &Entry) -> Option<ech_sim::FormationId> {
    match entry.key {
        Key::Formation(id) => Some(id),
        // An HQ row lives only beneath its actual owner. A shared host does not
        // become an additional owner and an uncommanded unit has no fallback.
        Key::Unit(_) if entry.symbol == "HQ" => match entry.parent {
            Some(Key::Formation(id)) => Some(id),
            _ => None,
        },
        _ => None,
    }
}

fn layout(world: &mut World) -> Option<(Layout, f32)> {
    let panel = world.get_resource::<OobPanelState>()?;
    let hud = world.get_resource::<crate::hud::HudLayout>();
    if !hud.map_or(panel.visible, |h| h.visible(crate::hud::HudPanel::Oob)) {
        return None;
    }
    let window = world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .single(world)
        .ok()?;
    let scale = world.resource::<UiScale>().0;
    let ui = UiScaleContext::from_window(window, scale);
    let ratio = window.scale_factor() * scale;
    Some((
        Layout::for_hud(world.resource::<OobPanelState>(), ui, world.get_resource()),
        ratio,
    ))
}

fn row_at(world: &mut World, point: Vec2) -> Option<(Key, Layout, Vec2)> {
    let (layout, scale) = layout(world)?;
    let p = point / scale;
    if !layout.contains(p) {
        return None;
    }
    let slot = layout.row(p)?;
    let hit = world
        .query::<(
            &Widget,
            &ComputedNode,
            &UiGlobalTransform,
            Option<&CalculatedClip>,
            &InheritedVisibility,
            &Visibility,
        )>()
        .iter(world)
        .any(|(widget, node, transform, clip, inherited, visible)| {
            *widget == Widget::Row(slot)
                && inherited.get()
                && *visible != Visibility::Hidden
                && crate::ui_theme::ui_node_contains_point(node, transform, clip, point)
        });
    if !hit {
        return None;
    }
    let state = world.resource::<OobPanelState>();
    let cache = world.resource::<BrowserCache>();
    let key = cache.rows.get(state.scroll + slot)?.key;
    let entry = cache.catalog.entries.get(&key)?;
    if state.view == View::Hierarchy
        && !entry.children.is_empty()
        && p.x - layout.left < 32. + indent(entry)
    {
        return None;
    }
    Some((key, layout, p))
}

pub(crate) fn hierarchy_at(world: &mut World, point: Vec2) -> Option<ech_sim::FormationId> {
    let (key, _, _) = row_at(world, point)?;
    command_identity(world.resource::<BrowserCache>().catalog.entries.get(&key)?)
}

/// Called after a dwell by the shared drag owner. Never collapse a hovered row.
pub(crate) fn auto_expand_scroll(world: &mut World, point: Vec2) {
    let Some((key, layout, p)) = row_at(world, point) else {
        return;
    };
    let cache = world.resource::<BrowserCache>();
    let last = cache.rows.len().saturating_sub(layout.rows);
    let expandable = cache
        .catalog
        .entries
        .get(&key)
        .is_some_and(|entry| !entry.children.is_empty());
    let mut panel = world.resource_mut::<OobPanelState>();
    let start = layout.top + LIST_TOP;
    let bottom =
        (start + layout.rows as f32 * ROW_HEIGHT).min(layout.viewport_top + layout.viewport_height);
    if p.y <= start.max(layout.viewport_top) + 15. && panel.scroll > 0 {
        panel.scroll -= 1;
    } else if p.y >= bottom - 15. && panel.scroll < last {
        panel.scroll += 1;
    } else if expandable && panel.view == View::Hierarchy && !panel.expanded_for_view(key) {
        toggle_expansion(&mut panel, key);
    }
}

fn probe_point(world: &mut World, target: Widget) -> Option<Vec2> {
    let (layout, scale) = layout(world)?;
    let point = world
        .query::<(
            &Widget,
            &ComputedNode,
            &UiGlobalTransform,
            Option<&CalculatedClip>,
            &InheritedVisibility,
            &Visibility,
        )>()
        .iter(world)
        .find_map(|(widget, node, transform, clip, inherited, visible)| {
            if *widget != target || !inherited.get() || *visible == Visibility::Hidden {
                return None;
            }
            let bounds = crate::ui_clipping::visible_bounds(node, transform, clip)?;
            (bounds.size().min_element() > 3.).then_some(bounds.center() / scale)
        })?;
    layout.contains(point).then_some(point)
}

fn probe_row(world: &mut World, key: Key) -> Option<Vec2> {
    let scroll = probe_scroll(world);
    let slot = world
        .resource::<BrowserCache>()
        .rows
        .iter()
        .skip(scroll)
        .take(MAX_ROWS)
        .position(|row| row.key == key)?;
    probe_point(world, Widget::Name(slot))
}

pub(crate) fn probe_formation_row_point(
    world: &mut World,
    formation: ech_sim::FormationId,
) -> Option<Vec2> {
    probe_row(world, Key::Formation(formation))
}

#[cfg(any(debug_assertions, test))]
pub(crate) fn probe_unit_row_point(world: &mut World, unit: ech_sim::UnitId) -> Option<Vec2> {
    let key = *world
        .resource::<BrowserCache>()
        .catalog
        .unit_keys
        .get(&unit)?;
    probe_row(world, key)
}

#[cfg(any(debug_assertions, test))]
pub(crate) fn probe_view_point(world: &mut World, index: usize) -> Option<Vec2> {
    probe_point(world, Widget::Tab(*View::ALL.get(index)?))
}
#[cfg(any(debug_assertions, test))]
pub(crate) fn probe_search_point(world: &mut World) -> Option<Vec2> {
    probe_point(world, Widget::Search)
}
#[cfg(any(debug_assertions, test))]
pub(crate) fn probe_next_point(world: &mut World) -> Option<Vec2> {
    probe_point(world, Widget::Next)
}
#[cfg(any(debug_assertions, test))]
pub(crate) fn probe_filter_point(world: &mut World, index: usize) -> Option<Vec2> {
    probe_point(world, *FILTERS.get(index)?)
}
#[cfg(any(debug_assertions, test))]
pub(crate) fn probe_view(world: &World) -> (usize, usize) {
    (
        world.resource::<OobPanelState>().view as usize,
        world.resource::<BrowserCache>().rows.len(),
    )
}
pub(crate) fn probe_scroll(world: &World) -> usize {
    world.resource::<OobPanelState>().scroll
}
#[cfg(any(debug_assertions, test))]
pub(crate) fn probe_visible_units(world: &World) -> Vec<ech_sim::UnitId> {
    let cache = world.resource::<BrowserCache>();
    cache
        .rows
        .iter()
        .filter_map(|row| cache.catalog.entries.get(&row.key)?.unit)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::{HudAction, HudLayout, HudPanel};
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn oob_menu_overlap_releases_text_focus_and_preserves_overlay_input() {
        let mut app = App::new();
        app.init_resource::<OobPanelState>()
            .init_resource::<BrowserCache>()
            .init_resource::<HudLayout>()
            .init_resource::<UiScale>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<AccumulatedMouseScroll>()
            .init_resource::<crate::ui_theme::UiInputCapture>()
            .init_resource::<crate::combat::CombatPanelState>()
            .add_message::<KeyboardInput>();
        let world = app.world_mut();
        let mut window = Window::default();
        window.resolution.set(640., 720.);
        let id = world.spawn((window, PrimaryWindow)).id();
        world.spawn((HudAction::Menu, Interaction::Pressed));
        world.resource_mut::<HudLayout>().open_browser();
        world.resource_mut::<HudLayout>().set_dock_width(420.);
        crate::hud::handle_actions(world);
        crate::hud::refresh_layout(world);
        let hud = world.resource::<HudLayout>();
        let oob = hud.rect(HudPanel::Oob).unwrap();
        let menu = hud.rect(HudPanel::Menu).unwrap();
        let point = (oob.min.max(menu.min) + oob.max.min(menu.max)) * 0.5;
        assert!(oob.contains(point) && menu.contains(point));
        world
            .get_mut::<Window>(id)
            .unwrap()
            .set_cursor_position(Some(point));
        let mut panel = world.resource_mut::<OobPanelState>();
        panel.focus = Focus::Search;
        panel.scroll = 3;
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Enter);
        world.resource_mut::<AccumulatedMouseScroll>().delta.y = 1.;
        world.run_system_once(browser_input).unwrap();
        let panel = world.resource::<OobPanelState>();
        assert_eq!(panel.focus, Focus::None);
        assert_eq!(panel.scroll, 3);
        assert!(panel.pending.is_empty());
        assert!(
            world
                .resource::<ButtonInput<KeyCode>>()
                .just_pressed(KeyCode::Enter)
        );
    }
}
