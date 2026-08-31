use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology,
};

/// CPU-side result of building presentation geometry.
///
/// Empty geometry is explicit so callers never construct or upload a zero-vertex
/// Bevy mesh.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum GeneratedGeometry {
    Empty,
    NonEmpty(MeshData),
}

impl GeneratedGeometry {
    pub(crate) fn from_mesh_data(data: MeshData) -> Self {
        if data.is_valid() {
            Self::NonEmpty(data)
        } else {
            Self::Empty
        }
    }
}

/// Validatable triangle-list data shared by generated presentation layers.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct MeshData {
    pub(crate) positions: Vec<[f32; 3]>,
    pub(crate) normals: Vec<[f32; 3]>,
    pub(crate) indices: Vec<u32>,
}

impl MeshData {
    pub(crate) fn is_valid(&self) -> bool {
        !self.positions.is_empty()
            && self.normals.len() == self.positions.len()
            && !self.indices.is_empty()
            && self.indices.len().is_multiple_of(3)
            && self
                .indices
                .iter()
                .all(|&index| (index as usize) < self.positions.len())
    }

    fn into_mesh(self) -> Mesh {
        debug_assert!(self.is_valid());
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// Stable presentation entity and mesh asset for one generated geometry layer.
///
/// The layer is absent until it first receives valid geometry. Thereafter the
/// same asset handle is updated in place and the same entity is hidden/shown.
#[derive(Clone, Debug, Default)]
pub(crate) struct ManagedMeshLayer {
    entity: Option<Entity>,
    mesh: Option<Handle<Mesh>>,
}

pub(crate) enum ManagedMeshChange {
    None,
    Hide(Entity),
    Show(Entity),
    Spawn(Handle<Mesh>),
}

impl ManagedMeshLayer {
    #[cfg(test)]
    pub(crate) const fn entity(&self) -> Option<Entity> {
        self.entity
    }

    #[cfg(test)]
    pub(crate) fn mesh(&self) -> Option<&Handle<Mesh>> {
        self.mesh.as_ref()
    }

    pub(crate) fn set_entity(&mut self, entity: Entity) {
        self.entity = Some(entity);
    }

    /// Applies geometry and returns a handle only when the caller must spawn the
    /// layer's entity for its first valid geometry.
    pub(crate) fn apply(
        &mut self,
        geometry: GeneratedGeometry,
        meshes: &mut Assets<Mesh>,
    ) -> ManagedMeshChange {
        match geometry {
            GeneratedGeometry::Empty => self
                .entity
                .map_or(ManagedMeshChange::None, ManagedMeshChange::Hide),
            GeneratedGeometry::NonEmpty(data) => {
                if let Some(handle) = self.mesh.as_ref() {
                    if let Some(mut existing) = meshes.get_mut(handle) {
                        *existing = data.into_mesh();
                    }
                    self.entity
                        .map_or(ManagedMeshChange::None, ManagedMeshChange::Show)
                } else {
                    let handle = meshes.add(data.into_mesh());
                    self.mesh = Some(handle.clone());
                    ManagedMeshChange::Spawn(handle)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;

    use super::{GeneratedGeometry, ManagedMeshChange, ManagedMeshLayer, MeshData};

    fn triangle(offset: f32) -> GeneratedGeometry {
        GeneratedGeometry::NonEmpty(MeshData {
            positions: vec![
                [offset, 0.0, 0.0],
                [offset + 1.0, 0.0, 0.0],
                [offset, 0.0, 1.0],
            ],
            normals: vec![[0.0, 1.0, 0.0]; 3],
            indices: vec![0, 1, 2],
        })
    }

    #[test]
    fn empty_geometry_never_uploads_or_spawns() {
        let mut app = App::new();
        app.insert_resource(Assets::<Mesh>::default());
        let mut layer = ManagedMeshLayer::default();
        let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
        assert!(matches!(
            layer.apply(GeneratedGeometry::Empty, &mut meshes),
            ManagedMeshChange::None
        ));
        assert!(meshes.is_empty());
        assert!(layer.entity().is_none());
        assert!(layer.mesh().is_none());
    }

    #[test]
    fn valid_updates_reuse_handle_and_empty_hides_entity() {
        let mut app = App::new();
        app.insert_resource(Assets::<Mesh>::default());
        let entity = app.world_mut().spawn(Visibility::Visible).id();
        let mut layer = ManagedMeshLayer::default();
        let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
        let ManagedMeshChange::Spawn(handle) = layer.apply(triangle(0.0), &mut meshes) else {
            panic!("first valid geometry should request a spawn");
        };
        layer.set_entity(entity);
        let original = handle.id();
        assert!(matches!(
            layer.apply(triangle(2.0), &mut meshes),
            ManagedMeshChange::Show(changed) if changed == entity
        ));
        assert_eq!(layer.mesh().unwrap().id(), original);
        assert!(matches!(
            layer.apply(GeneratedGeometry::Empty, &mut meshes),
            ManagedMeshChange::Hide(changed) if changed == entity
        ));
    }
}
