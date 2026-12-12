//! Original procedural contour paper for the scenario desk only. It carries
//! no geography or simulation data. One cached texture serves every menu.
use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

#[derive(Resource)]
struct Chart(Handle<Image>);

pub(crate) fn chart(world: &mut World, root: Entity) {
    if !world.contains_resource::<Assets<Image>>() {
        return;
    }
    if !world.contains_resource::<Chart>() {
        let handle = world.resource_mut::<Assets<Image>>().add(texture());
        world.insert_resource(Chart(handle));
    }
    let image = world.resource::<Chart>().0.clone();
    world.entity_mut(root).with_child((
        ImageNode::new(image),
        Node {
            position_type: PositionType::Absolute,
            left: px(0.),
            top: px(0.),
            width: percent(100.),
            height: percent(100.),
            ..default()
        },
        ZIndex(-1),
        bevy::ui::FocusPolicy::Pass,
    ));
}

fn texture() -> Image {
    let width = 1152;
    let height = 648;
    let mut pixels = Vec::with_capacity((4 * width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let u = x as f32 / width as f32;
            let v = y as f32 / height as f32;
            let contour = 3.6 * (u * 11. + (v * 5.).cos()).cos()
                + 2.3 * (v * 9. + u * 5.).sin()
                + 0.8 * (u * 39. + v * 21.).cos()
                + 0.48 * (v * 40. - u * 10.).sin()
                + 0.15 * (u * 67. - v * 60.).sin();
            let line = (1. - (contour - contour.round()).abs() * 9.).max(0.);
            let edge = ((u - 0.5).abs() * 3. - 0.4).clamp(0., 1.);
            let grid = if x % 54 == 0 || y % 54 == 0 { 7. } else { 0. };
            let light = (6. + contour + grid + line * 23.) * edge + 4. * (1. - v);
            pixels.extend_from_slice(&[
                (16. + light * 0.68) as u8,
                (25. + light) as u8,
                (33. + light * 1.09) as u8,
                255,
            ]);
        }
    }
    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}
