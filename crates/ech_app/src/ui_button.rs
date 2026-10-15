//! Temporary input compatibility boundary for the Bevy 0.20 migration.
//!
//! Keep the released legacy focus backend and its native interaction component
//! so existing pointer timing, keyboard activation and capture stay unchanged.
//! Headless widget event/focus adoption belongs to a separate UI milestone.

use bevy::{
    a11y::{AccessibilityNode, AccessibilitySystems},
    prelude::*,
    text::TextElement,
    ui::{AccessibilityUiSystems, FocusPolicy, experimental::UiChildren, widget::TextUiReader},
};

/// Native retained interaction state, still updated by Bevy's UI focus system.
#[allow(
    deprecated,
    reason = "Retain verified input semantics while migrating the engine; widget adoption is separate."
)]
pub(crate) type UiInteraction = bevy::ui::Interaction;

/// App-owned marker retaining the released legacy button's input components.
///
/// Bevy 0.20's legacy button alias exposes a private marker. Its focus backend
/// consumes interaction state, so replacing that marker requires no new input
/// observers or picking features. This identity is presentation-only.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect)]
#[require(Node, UiInteraction, FocusPolicy::Block)]
#[require(AccessibilityNode(accesskit::Node::new(accesskit::Role::Button)))]
pub(crate) struct UiButton;

/// Retains native button metadata without adopting a new input backend.
pub(crate) struct UiButtonAccessibilityPlugin;

impl Plugin for UiButtonAccessibilityPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            update_button_accessibility
                .in_set(bevy::ui::UiSystems::PostLayout)
                .after(AccessibilityUiSystems)
                .before(AccessibilitySystems::Update),
        );
    }
}

/// Match the released legacy button's last nonempty text-child label policy.
fn button_label(
    text_reader: &mut TextUiReader,
    children: impl Iterator<Item = Entity>,
) -> Option<Box<str>> {
    let mut label = None;
    for child in children {
        let values = text_reader
            .iter(child)
            .filter_map(|(_, _, item)| match item {
                TextElement::Text { text, .. } => Some(text.to_owned()),
                TextElement::Box(_) => None,
            })
            .collect::<Vec<_>>();
        if !values.is_empty() {
            label = Some(values.join(" ").into_boxed_str());
        }
    }
    label
}

#[allow(clippy::type_complexity)]
fn update_button_accessibility(
    mut commands: Commands,
    mut buttons: Query<
        (Entity, Option<&mut AccessibilityNode>),
        (With<UiButton>, Or<(Changed<UiButton>, Changed<ImageNode>)>),
    >,
    children: UiChildren,
    mut text_reader: TextUiReader,
) {
    // The required node lets Bevy publish bounds/transforms on the first frame.
    // Run after its accessibility phase: image_changed excludes only the private
    // legacy marker, so an image-backed app button needs its role restored.
    for (entity, accessible) in &mut buttons {
        let label = button_label(&mut text_reader, children.iter_ui_children(entity));
        if let Some(mut accessible) = accessible {
            accessible.set_role(accesskit::Role::Button);
            if let Some(label) = label {
                accessible.set_label(label);
            } else {
                accessible.clear_label();
            }
        } else {
            let mut node = accesskit::Node::new(accesskit::Role::Button);
            if let Some(label) = label {
                node.set_label(label);
            }
            commands
                .entity(entity)
                .try_insert(AccessibilityNode::from(node));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use accesskit::{Action, Rect, Role};

    #[test]
    fn required_accessibility_metadata_exists_before_native_bounds_publication() {
        let mut world = World::new();
        let button = world.spawn(UiButton).id();
        let accessible = world.get::<AccessibilityNode>(button).unwrap();
        assert_eq!(accessible.role(), Role::Button);
        assert!(!accessible.supports_action(Action::Focus));
        assert!(!accessible.supports_action(Action::Click));
    }

    #[derive(Default, Resource)]
    struct PublishedChanges(usize);

    fn count_accessibility_changes(
        buttons: Query<(), (With<UiButton>, Changed<AccessibilityNode>)>,
        mut changes: ResMut<PublishedChanges>,
    ) {
        changes.0 += buttons.iter().count();
    }

    /// Represent the native image-role and bounds phase to prove our phase runs
    /// later and preserves geometry and unrelated attributes. The real engine
    /// system is private and uses the inaccessible legacy button marker.
    fn native_image_accessibility_phase(
        mut buttons: Query<&mut AccessibilityNode, (With<UiButton>, Changed<ImageNode>)>,
    ) {
        for mut accessible in &mut buttons {
            accessible.set_role(Role::Image);
            accessible.set_bounds(Rect::new(10.0, 20.0, 90.0, 50.0));
        }
    }

    #[test]
    fn image_button_keeps_native_label_attributes_and_updates_only_on_changes() {
        let mut app = App::new();
        app.init_resource::<PublishedChanges>()
            .add_plugins(UiButtonAccessibilityPlugin)
            .add_systems(
                PostUpdate,
                native_image_accessibility_phase.in_set(AccessibilityUiSystems),
            )
            .add_systems(
                PostUpdate,
                count_accessibility_changes.after(update_button_accessibility),
            );
        let mut node = accesskit::Node::new(Role::Unknown);
        node.set_label("old label");
        node.set_description("retained description");
        node.add_action(Action::Focus);
        let button = app
            .world_mut()
            .spawn((
                UiButton,
                ImageNode::default(),
                AccessibilityNode::from(node),
            ))
            .with_children(|parent| {
                parent.spawn(Text::new("first"));
                parent.spawn(Node::default());
                parent
                    .spawn(Text::new("last"))
                    .with_child(TextSpan::new("span"));
            })
            .id();
        app.update();
        let accessible = app.world().get::<AccessibilityNode>(button).unwrap();
        assert_eq!(accessible.role(), Role::Button);
        assert_eq!(accessible.label(), Some("last span"));
        assert_eq!(accessible.description(), Some("retained description"));
        assert!(accessible.supports_action(Action::Focus));
        assert!(!accessible.supports_action(Action::Click));
        assert_eq!(accessible.bounds(), Some(Rect::new(10.0, 20.0, 90.0, 50.0)));
        assert_eq!(app.world().resource::<PublishedChanges>().0, 1);
        app.update();
        assert_eq!(app.world().resource::<PublishedChanges>().0, 1);

        app.world_mut()
            .get_mut::<ImageNode>(button)
            .unwrap()
            .set_changed();
        app.update();
        let accessible = app.world().get::<AccessibilityNode>(button).unwrap();
        assert_eq!(accessible.role(), Role::Button);
        assert_eq!(accessible.label(), Some("last span"));
        assert_eq!(accessible.description(), Some("retained description"));
        assert_eq!(app.world().resource::<PublishedChanges>().0, 2);
    }

    #[test]
    fn button_without_text_clears_stale_label_and_preserves_other_attributes() {
        let mut app = App::new();
        app.add_plugins(UiButtonAccessibilityPlugin);
        let mut node = accesskit::Node::new(Role::Unknown);
        node.set_label("stale label");
        node.set_description("retained description");
        let button = app
            .world_mut()
            .spawn((UiButton, AccessibilityNode::from(node)))
            .id();
        app.update();
        let accessible = app.world().get::<AccessibilityNode>(button).unwrap();
        assert_eq!(accessible.role(), Role::Button);
        assert_eq!(accessible.label(), None);
        assert_eq!(accessible.description(), Some("retained description"));
    }
}
